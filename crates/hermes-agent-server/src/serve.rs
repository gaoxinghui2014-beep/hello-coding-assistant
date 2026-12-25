use std::net::SocketAddr;
use std::path::PathBuf;
use std::time::Duration;

use axum::Router;
use axum::extract::DefaultBodyLimit;
use coding_assistant_hermes_evolution as evolution;

use crate::manage;
use crate::relay;
use crate::settings::Settings;
use crate::state::AppState;

/// The port the server listens on unless told otherwise.
pub const DEFAULT_PORT: u16 = 8001;

/// What `serve` was asked to do.
#[derive(Debug, Clone)]
pub struct ServeOptions {
    /// The address to listen on. It has to be on this machine.
    pub listen: SocketAddr,
    /// Where memory, skills and observations are kept.
    pub data_dir: PathBuf,
    /// Where requests without an endpoint of their own are forwarded.
    pub upstream: Option<String>,
    /// Memory injection, when the command line or the settings say so.
    pub memory_inject: Option<bool>,
    /// Skill injection, when the command line or the settings say so.
    pub skills_inject: Option<bool>,
    /// Background distillation, when the command line or the settings say so.
    pub evolve: Option<bool>,
    /// Seconds between two distillations.
    pub evolve_interval_s: Option<u64>,
    /// The model the distillation asks.
    pub distill_model: Option<String>,
    /// Days observations are kept.
    pub observation_retention_days: Option<u64>,
}

/// Where the store lives when `--data-dir` is not given: `HERMES_DATA_DIR`, or
/// `hermes/data` under the Coding Assistant home directory.
#[must_use]
pub fn default_data_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("HERMES_DATA_DIR").filter(|value| !value.is_empty()) {
        return PathBuf::from(dir);
    }
    let home = std::env::var_os("CODING_ASSISTANT_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .or_else(|| dirs::home_dir().map(|home| home.join(".coding-assistant")));
    home.map(|root| root.join("hermes").join("data"))
        .unwrap_or_else(|| PathBuf::from("hermes/data"))
}

/// Create the store, read the settings and apply what the command line
/// overrides.
pub fn build_state(
    options: &ServeOptions,
    listen: SocketAddr,
) -> Result<std::sync::Arc<AppState>, String> {
    let store = evolution::EvolutionStore::new(&options.data_dir);
    for dir in [
        store.memory_dir(),
        store.skills_dir(),
        store.observations_dir(),
        store.state_dir(),
    ] {
        std::fs::create_dir_all(&dir)
            .map_err(|error| format!("could not create {}: {error}", dir.display()))?;
    }
    let mut settings = Settings::load(&store)?.normalized();
    if let Some(memory_inject) = options.memory_inject {
        settings.memory_inject = memory_inject;
    }
    if let Some(skills_inject) = options.skills_inject {
        settings.skills_inject = skills_inject;
    }
    if let Some(evolve) = options.evolve {
        settings.evolve_enabled = evolve;
    }
    if let Some(interval) = options.evolve_interval_s {
        settings.evolve_interval_s = interval;
    }
    if options.distill_model.is_some() {
        settings.distill_model = options.distill_model.clone();
    }
    if let Some(days) = options.observation_retention_days {
        settings.observation_retention_days = days;
    }
    settings = settings.normalized();
    settings.save(&store)?;
    let client = http_client()?;
    Ok(std::sync::Arc::new(AppState::new(
        store,
        listen,
        options.upstream.clone(),
        client,
        settings,
    )))
}

/// The client the server reaches providers with. The workspace's TLS stack
/// has no crypto provider built in, so the `ring` provider is installed first.
pub fn http_client() -> Result<reqwest::Client, String> {
    let _unused = rustls::crypto::ring::default_provider().install_default();
    reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(15))
        .tcp_nodelay(true)
        .build()
        .map_err(|error| format!("could not build the HTTP client: {error}"))
}

/// The management API, and the relay for everything else.
pub fn build_app(state: std::sync::Arc<AppState>) -> Router {
    manage::router()
        .fallback(relay::relay)
        .layer(DefaultBodyLimit::max(relay::MAX_REQUEST_BYTES))
        .with_state(state)
}

/// Serve until the process is stopped.
pub async fn run(options: ServeOptions) -> Result<(), String> {
    if !options.listen.ip().is_loopback() {
        return Err(format!(
            "the Hermes agent server listens on this machine only; {} is not a loopback address",
            options.listen.ip()
        ));
    }
    let listener = tokio::net::TcpListener::bind(options.listen)
        .await
        .map_err(|error| format!("could not listen on {}: {error}", options.listen))?;
    let address = listener
        .local_addr()
        .map_err(|error| format!("could not name the listener: {error}"))?;
    if let Some(upstream) = &options.upstream {
        relay::check_target(upstream, address)?;
    }
    let state = build_state(&options, address)?;
    eprintln!(
        "Hermes agent server {} listening on http://{address}; data in {}",
        crate::VERSION,
        state.store.root().display()
    );
    let app = build_app(std::sync::Arc::clone(&state)).into_make_service();
    let distillation = tokio::spawn(crate::evolve::run_loop(std::sync::Arc::clone(&state)));
    let served = axum::serve(listener, app).await;
    distillation.abort();
    served.map_err(|error| format!("the Hermes agent server stopped: {error}"))
}

/// Serve on a free port of this machine for as long as the task lives. Tests
/// start the server with it; nothing is printed.
pub async fn spawn(
    state: std::sync::Arc<AppState>,
) -> Result<(SocketAddr, tokio::task::JoinHandle<()>), std::io::Error> {
    let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).await?;
    let address = listener.local_addr()?;
    state.set_listen(address);
    let app = build_app(state).into_make_service();
    let task = tokio::spawn(async move {
        let _unused = axum::serve(listener, app).await;
    });
    Ok((address, task))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn options(data_dir: std::path::PathBuf) -> ServeOptions {
        ServeOptions {
            listen: "127.0.0.1:0".parse().expect("address"),
            data_dir,
            upstream: None,
            memory_inject: None,
            skills_inject: None,
            evolve: None,
            evolve_interval_s: None,
            distill_model: None,
            observation_retention_days: None,
        }
    }

    #[test]
    fn the_command_line_overrides_the_saved_settings_and_the_rest_is_kept() {
        let dir = tempfile::tempdir().expect("tempdir");
        let listen: SocketAddr = "127.0.0.1:0".parse().expect("address");
        let saved = Settings {
            memory_inject: true,
            distill_model: Some("small-model".to_string()),
            ..Settings::default()
        };
        let mut first = options(dir.path().join("first"));
        first.memory_inject = Some(true);
        first.distill_model = Some("small-model".to_string());
        let state = build_state(&first, listen).expect("state");
        assert_eq!(state.settings(), saved);

        let mut again = options(dir.path().join("first"));
        again.evolve_interval_s = Some(5);
        again.evolve = Some(false);
        let state = build_state(&again, listen).expect("state");
        let settings = state.settings();
        assert!(settings.memory_inject, "kept from the settings file");
        assert_eq!(settings.distill_model.as_deref(), Some("small-model"));
        assert!(!settings.evolve_enabled);
        assert_eq!(
            settings.evolve_interval_s,
            crate::settings::EVOLVE_INTERVAL_RANGE.0
        );
        assert!(dir.path().join("first").join("memory").is_dir());
        assert!(dir.path().join("first").join("skills").is_dir());
        assert!(dir.path().join("first").join("observations").is_dir());

        let fresh = build_state(&options(dir.path().join("fresh")), listen).expect("state");
        assert_eq!(fresh.settings(), Settings::from_environment().normalized());
    }

    #[tokio::test]
    async fn a_listener_refuses_addresses_that_are_not_on_this_machine() {
        let options = ServeOptions {
            listen: "0.0.0.0:0".parse().expect("address"),
            ..options(tempfile::tempdir().expect("tempdir").path().join("data"))
        };
        let error = run(options).await.expect_err("refused");
        assert!(error.contains("loopback"), "{error}");
    }
}
