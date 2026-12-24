use std::sync::{Arc, Mutex, MutexGuard, OnceLock, RwLock, RwLockWriteGuard};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use codewhale_config::HermesToml;

mod supervisor;
pub use supervisor::{GatewayServer, GatewayServerOptions};

pub const DEFAULT_URL: &str = "http://127.0.0.1:8001";
pub const MODE_ENV_VARS: [&str; 2] = ["CODEWHALE_LLM_MODE", "CODING_ASSISTANT_LLM_MODE"];
pub const URL_ENV_VARS: [&str; 2] = ["CODEWHALE_HERMES_URL", "CODING_ASSISTANT_HERMES_URL"];
pub const COOLDOWN: Duration = Duration::from_secs(60);
const PROBE_TIMEOUT: Duration = Duration::from_millis(750);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LlmMode {
    Direct,
    Hermes,
}

impl LlmMode {
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "direct" => Some(Self::Direct),
            "hermes" => Some(Self::Hermes),
            _ => None,
        }
    }

    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Direct => "direct",
            Self::Hermes => "hermes",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GatewayState {
    Unknown,
    Healthy,
    Down { until: Instant },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GatewayHealth {
    Unknown,
    Healthy,
    CoolingDown,
}

#[derive(Debug)]
pub struct TransportGateway {
    url: String,
    probe_target: String,
    probe_host: String,
    probe_port: u16,
    state: Mutex<GatewayState>,
}

impl TransportGateway {
    pub fn new(url: &str) -> Result<Self> {
        let trimmed = url.trim().trim_end_matches('/');
        let parsed = reqwest::Url::parse(trimmed)
            .with_context(|| format!("invalid LLM gateway URL '{trimmed}'"))?;
        fn bare(host: &str) -> &str {
            host.trim_matches(|character| character == '[' || character == ']')
        }
        let loopback = parsed.host_str().is_some_and(|host| {
            host.eq_ignore_ascii_case("localhost")
                || bare(host)
                    .parse::<std::net::IpAddr>()
                    .is_ok_and(|address| address.is_loopback())
        });
        if parsed.scheme() != "https" && !(parsed.scheme() == "http" && loopback) {
            bail!(
                "refusing LLM gateway URL '{trimmed}': plain HTTP is allowed for loopback hosts only"
            );
        }
        let host = parsed
            .host_str()
            .with_context(|| format!("LLM gateway URL '{trimmed}' has no host"))?;
        let port = parsed
            .port_or_known_default()
            .with_context(|| format!("LLM gateway URL '{trimmed}' has no port"))?;
        Ok(Self {
            url: trimmed.to_string(),
            probe_target: format!("{host}:{port}"),
            probe_host: bare(host).to_string(),
            probe_port: port,
            state: Mutex::new(GatewayState::Unknown),
        })
    }

    /// Block until the address accepts a TCP connection or `budget` runs out.
    pub fn wait_until_reachable(&self, budget: Duration) -> bool {
        use std::net::ToSocketAddrs;
        let deadline = Instant::now() + budget;
        loop {
            let reachable = (self.probe_host.as_str(), self.probe_port)
                .to_socket_addrs()
                .ok()
                .and_then(|mut addresses| addresses.next())
                .is_some_and(|address| {
                    std::net::TcpStream::connect_timeout(&address, PROBE_TIMEOUT).is_ok()
                });
            if reachable || Instant::now() >= deadline {
                return reachable;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    #[must_use]
    pub fn url(&self) -> &str {
        &self.url
    }

    #[must_use]
    pub fn is_available(&self) -> bool {
        match self.state() {
            GatewayState::Down { until } => Instant::now() >= until,
            GatewayState::Unknown | GatewayState::Healthy => true,
        }
    }

    #[must_use]
    pub fn needs_probe(&self) -> bool {
        matches!(self.state(), GatewayState::Unknown)
            || matches!(self.state(), GatewayState::Down { until } if Instant::now() >= until)
    }

    pub async fn probe(&self) -> bool {
        tokio::time::timeout(
            PROBE_TIMEOUT,
            tokio::net::TcpStream::connect(&self.probe_target),
        )
        .await
        .is_ok_and(|connected| connected.is_ok())
    }

    pub fn mark_healthy(&self) {
        *self.lock() = GatewayState::Healthy;
    }

    pub fn trip(&self) -> bool {
        let mut state = self.lock();
        let already_down = matches!(*state, GatewayState::Down { until } if Instant::now() < until);
        *state = GatewayState::Down {
            until: Instant::now() + COOLDOWN,
        };
        !already_down
    }

    #[must_use]
    pub fn cooldown_remaining(&self) -> Duration {
        match self.state() {
            GatewayState::Down { until } => until.saturating_duration_since(Instant::now()),
            GatewayState::Unknown | GatewayState::Healthy => Duration::ZERO,
        }
    }

    fn state(&self) -> GatewayState {
        *self.lock()
    }

    #[must_use]
    pub fn health(&self) -> GatewayHealth {
        match self.state() {
            GatewayState::Unknown => GatewayHealth::Unknown,
            GatewayState::Healthy => GatewayHealth::Healthy,
            GatewayState::Down { until } if Instant::now() < until => GatewayHealth::CoolingDown,
            GatewayState::Down { .. } => GatewayHealth::Unknown,
        }
    }

    fn lock(&self) -> MutexGuard<'_, GatewayState> {
        self.state.lock().expect("LLM gateway health lock")
    }

    #[cfg(test)]
    pub(crate) fn set_down_until(&self, until: Instant) {
        *self.lock() = GatewayState::Down { until };
    }
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct RouteInputs {
    pub cli_mode: Option<LlmMode>,
    pub cli_url: Option<String>,
    pub env_mode: Option<String>,
    pub env_url: Option<String>,
    pub table: Option<HermesToml>,
}

#[derive(Debug, Clone)]
pub enum RoutePlan {
    Direct,
    Hermes(Arc<TransportGateway>),
}

pub fn plan_route(inputs: &RouteInputs) -> Result<RoutePlan> {
    let candidates = [
        inputs.cli_mode.map(LlmMode::as_str).map(str::to_string),
        inputs.env_mode.clone(),
        inputs.table.as_ref().and_then(|table| table.mode.clone()),
    ];
    let mode = candidates
        .into_iter()
        .flatten()
        .find_map(|value| match LlmMode::parse(&value) {
            Some(mode) => Some(mode),
            None => {
                tracing::warn!("LLM mode '{value}' is not direct or hermes and is ignored");
                None
            }
        })
        .unwrap_or(LlmMode::Direct);
    if mode == LlmMode::Direct {
        return Ok(RoutePlan::Direct);
    }
    let url = inputs
        .cli_url
        .clone()
        .or(inputs.env_url.clone())
        .or_else(|| inputs.table.as_ref().and_then(|table| table.url.clone()))
        .unwrap_or_else(|| DEFAULT_URL.to_string());
    Ok(RoutePlan::Hermes(Arc::new(
        TransportGateway::new(&url).context("`hermes.url` is not a usable LLM gateway address")?,
    )))
}

fn env_value(keys: &[&str]) -> Option<String> {
    keys.iter()
        .find_map(|key| std::env::var(key).ok())
        .filter(|value| !value.trim().is_empty())
}

pub fn plan(
    cli_mode: Option<LlmMode>,
    cli_url: Option<&str>,
    table: Option<&HermesToml>,
) -> Result<RoutePlan> {
    plan_route(&RouteInputs {
        cli_mode,
        cli_url: cli_url.map(str::to_string),
        env_mode: env_value(&MODE_ENV_VARS),
        env_url: env_value(&URL_ENV_VARS),
        table: table.cloned(),
    })
}

pub fn configure(
    cli_mode: Option<LlmMode>,
    cli_url: Option<&str>,
    table: Option<&HermesToml>,
) -> Result<Option<Arc<TransportGateway>>> {
    match plan(cli_mode, cli_url, table)? {
        RoutePlan::Hermes(gateway) => {
            let gateway = install(gateway);
            supervise_server(table);
            Ok(Some(gateway))
        }
        RoutePlan::Direct => {
            clear();
            supervise_server(None);
            Ok(None)
        }
    }
}

static GATEWAY: RwLock<Option<Arc<TransportGateway>>> = RwLock::new(None);
static INITIALIZED: OnceLock<()> = OnceLock::new();
static SERVER: Mutex<Option<GatewayServer>> = Mutex::new(None);

fn lock_gateway() -> RwLockWriteGuard<'static, Option<Arc<TransportGateway>>> {
    GATEWAY.write().expect("LLM gateway registry lock")
}

pub fn install(gateway: Arc<TransportGateway>) -> Arc<TransportGateway> {
    *lock_gateway() = Some(Arc::clone(&gateway));
    let _ = INITIALIZED.set(());
    gateway
}

pub fn clear() {
    *lock_gateway() = None;
    let _ = INITIALIZED.set(());
}

/// Start, replace or stop the configured gateway server so it matches the
/// route: a `hermes` route keeps `[hermes] bin` running, anything else stops it.
/// A server that starts is given time to open its gateway port before the
/// first model request probes it.
pub fn supervise_server(table: Option<&HermesToml>) {
    let mut slot = SERVER.lock().expect("LLM gateway server lock");
    if let Some(previous) = slot.take() {
        previous.stop();
    }
    let Some(options) = table
        .filter(|_| current().is_some())
        .and_then(GatewayServerOptions::from_table)
    else {
        return;
    };
    let program = options.program.display().to_string();
    let server = GatewayServer::spawn(options);
    match server.first_start_outcome(Duration::from_secs(10)) {
        Some(Ok(())) => {
            let listening = current()
                .is_some_and(|gateway| gateway.wait_until_reachable(Duration::from_secs(5)));
            if !listening {
                tracing::warn!(
                    "Hermes gateway server '{program}' has not opened its gateway port yet; model requests use the direct route until it does"
                );
            }
        }
        Some(Err(error)) => {
            tracing::warn!("Hermes gateway server '{program}' could not be started: {error}")
        }
        None => tracing::warn!(
            "Hermes gateway server '{program}' did not report its first start attempt"
        ),
    }
    *slot = Some(server);
}

#[must_use]
pub fn current() -> Option<Arc<TransportGateway>> {
    INITIALIZED.get_or_init(load_from_env);
    GATEWAY.read().expect("LLM gateway registry lock").clone()
}

#[must_use]
pub fn mode() -> LlmMode {
    if current().is_some() {
        LlmMode::Hermes
    } else {
        LlmMode::Direct
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RouteStatus {
    pub mode: LlmMode,
    pub gateway_url: Option<String>,
    pub health: GatewayHealth,
    pub cooldown_secs: u64,
}

#[must_use]
pub fn status() -> RouteStatus {
    match current() {
        None => RouteStatus {
            mode: LlmMode::Direct,
            gateway_url: None,
            health: GatewayHealth::Unknown,
            cooldown_secs: 0,
        },
        Some(gateway) => RouteStatus {
            mode: LlmMode::Hermes,
            gateway_url: Some(gateway.url().to_string()),
            health: gateway.health(),
            cooldown_secs: gateway.cooldown_remaining().as_secs(),
        },
    }
}

/// Point this session at another gateway address. A session already in
/// `hermes` mode sends its next request there; in `direct` mode the address
/// is only checked, and nothing changes.
pub fn set_gateway_url(url: &str) -> Result<Option<Arc<TransportGateway>>> {
    let gateway =
        Arc::new(TransportGateway::new(url).context("the LLM gateway address is not usable")?);
    if current().is_some() {
        Ok(Some(install(gateway)))
    } else {
        Ok(None)
    }
}

fn load_from_env() {
    match plan(None, None, None) {
        Ok(RoutePlan::Hermes(gateway)) => *lock_gateway() = Some(gateway),
        Ok(RoutePlan::Direct) => {}
        Err(error) => tracing::warn!("{error:#}; staying on the direct route"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table(mode: Option<&str>, url: Option<&str>) -> Option<HermesToml> {
        Some(HermesToml {
            mode: mode.map(str::to_string),
            url: url.map(str::to_string),
            ..Default::default()
        })
    }

    #[test]
    fn mode_parses_case_insensitively_and_rejects_unknown_values() {
        assert_eq!(LlmMode::parse("direct"), Some(LlmMode::Direct));
        assert_eq!(LlmMode::parse(" Hermes "), Some(LlmMode::Hermes));
        assert_eq!(LlmMode::parse("relay"), None);
        assert_eq!(LlmMode::Hermes.as_str(), "hermes");
    }

    #[test]
    fn plain_http_gateways_are_restricted_to_loopback_hosts() {
        assert!(TransportGateway::new("http://127.0.0.1:8001").is_ok());
        assert!(TransportGateway::new("http://[::1]:8001/").is_ok());
        assert!(TransportGateway::new("https://gateway.example.com").is_ok());
        assert!(TransportGateway::new("http://gateway.example.com:8001").is_err());
        assert!(TransportGateway::new("ftp://127.0.0.1").is_err());
        assert!(TransportGateway::new("not a url").is_err());
    }

    #[test]
    fn trip_opens_the_cooldown_once_and_an_expired_cooldown_asks_for_a_probe() {
        let gateway = TransportGateway::new("http://127.0.0.1:8001").expect("gateway");
        assert!(gateway.is_available());
        assert!(gateway.needs_probe());

        gateway.mark_healthy();
        assert!(!gateway.needs_probe());

        assert!(gateway.trip());
        assert!(!gateway.is_available());
        assert!(!gateway.needs_probe());
        assert!(!gateway.trip());
        assert!(gateway.cooldown_remaining() <= COOLDOWN);

        gateway.set_down_until(Instant::now() - Duration::from_secs(1));
        assert!(gateway.is_available());
        assert!(gateway.needs_probe());
    }

    #[test]
    fn health_names_the_state_a_user_sees() {
        let gateway = TransportGateway::new("http://127.0.0.1:8001").expect("gateway");
        assert_eq!(gateway.health(), GatewayHealth::Unknown);
        gateway.mark_healthy();
        assert_eq!(gateway.health(), GatewayHealth::Healthy);
        gateway.trip();
        assert_eq!(gateway.health(), GatewayHealth::CoolingDown);
        assert!(gateway.cooldown_remaining() <= COOLDOWN);
        gateway.set_down_until(Instant::now() - Duration::from_secs(1));
        assert_eq!(gateway.health(), GatewayHealth::Unknown);
    }

    #[test]
    fn a_gateway_address_is_checked_before_it_is_used() {
        assert!(set_gateway_url("not a url").is_err());
        assert!(set_gateway_url("http://gateway.example.com:8001").is_err());
        assert!(set_gateway_url("http://127.0.0.1:9000/").is_ok());
    }

    fn planned_url(inputs: &RouteInputs) -> String {
        match plan_route(inputs).expect("plan") {
            RoutePlan::Hermes(gateway) => gateway.url().to_string(),
            RoutePlan::Direct => "direct".to_string(),
        }
    }

    #[test]
    fn the_mode_comes_from_the_flag_then_the_environment_then_the_table() {
        let flag_wins = RouteInputs {
            cli_mode: Some(LlmMode::Direct),
            env_mode: Some("hermes".to_string()),
            table: table(Some("hermes"), None),
            ..Default::default()
        };
        assert!(matches!(plan_route(&flag_wins).unwrap(), RoutePlan::Direct));
        assert!(matches!(
            plan_route(&RouteInputs {
                env_mode: Some("HERMES".to_string()),
                table: table(Some("direct"), None),
                ..Default::default()
            })
            .unwrap(),
            RoutePlan::Hermes(_)
        ));
        assert!(matches!(
            plan_route(&RouteInputs {
                table: table(Some("hermes"), None),
                ..Default::default()
            })
            .unwrap(),
            RoutePlan::Hermes(_)
        ));
        assert!(matches!(
            plan_route(&RouteInputs::default()).unwrap(),
            RoutePlan::Direct
        ));
    }

    #[test]
    fn an_unknown_mode_is_ignored_and_the_next_source_decides() {
        assert!(matches!(
            plan_route(&RouteInputs {
                env_mode: Some("relay".to_string()),
                table: table(Some("hermes"), None),
                ..Default::default()
            })
            .unwrap(),
            RoutePlan::Hermes(_)
        ));
        let unknown = RouteInputs {
            table: table(Some("relay"), None),
            ..Default::default()
        };
        assert!(matches!(plan_route(&unknown).unwrap(), RoutePlan::Direct));
    }

    #[test]
    fn the_gateway_address_follows_the_same_precedence_and_defaults_to_loopback() {
        let mut inputs = RouteInputs {
            cli_mode: Some(LlmMode::Hermes),
            cli_url: Some("http://127.0.0.1:9000".to_string()),
            env_mode: None,
            env_url: Some("http://127.0.0.1:9001".to_string()),
            table: table(None, Some("http://127.0.0.1:9002")),
        };
        assert_eq!(planned_url(&inputs), "http://127.0.0.1:9000");
        inputs.cli_url = None;
        assert_eq!(planned_url(&inputs), "http://127.0.0.1:9001");
        inputs.env_url = None;
        assert_eq!(planned_url(&inputs), "http://127.0.0.1:9002");
        inputs.table = None;
        assert_eq!(planned_url(&inputs), DEFAULT_URL);
    }

    #[test]
    fn an_insecure_gateway_address_is_refused_when_the_mode_is_hermes_only() {
        let insecure = RouteInputs {
            cli_mode: Some(LlmMode::Hermes),
            table: table(None, Some("http://gateway.example.com:8001")),
            ..Default::default()
        };
        let error = format!(
            "{:#}",
            plan_route(&insecure).expect_err("plain HTTP off-loopback")
        );
        assert!(error.contains("loopback"), "{error}");
        let direct = RouteInputs {
            cli_mode: Some(LlmMode::Direct),
            table: insecure.table,
            ..Default::default()
        };
        assert!(matches!(plan_route(&direct).unwrap(), RoutePlan::Direct));
    }
}
