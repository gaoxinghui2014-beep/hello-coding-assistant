//! Startup facts passed by the canonical CLI to the Engine library.
//!
//! One Clap definition serves the CLI and the library's command decoder. Paths
//! remain native paths; no stringified argv round trip owns startup settings.

use anyhow::{Result, bail};
use clap::Args;
use coding_assistant_execpolicy::ApprovalMode;
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PermissionMode {
    Ask,
    AcceptEdits,
    Plan,
    AutoReview,
    FullAccess,
}

impl PermissionMode {
    #[must_use]
    pub fn approval_mode(self) -> Option<ApprovalMode> {
        match self {
            Self::Ask => Some(ApprovalMode::Suggest),
            Self::AcceptEdits => Some(ApprovalMode::AcceptEdits),
            Self::Plan => None,
            Self::AutoReview => Some(ApprovalMode::Auto),
            Self::FullAccess => Some(ApprovalMode::Bypass),
        }
    }

    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ask => "ask",
            Self::AcceptEdits => "accept-edits",
            Self::Plan => "plan",
            Self::AutoReview => "auto-review",
            Self::FullAccess => "full-access",
        }
    }
}

pub fn parse_permission_mode(raw: &str) -> std::result::Result<PermissionMode, String> {
    if raw.trim().eq_ignore_ascii_case("plan") {
        return Ok(PermissionMode::Plan);
    }
    match ApprovalMode::from_config_value(raw) {
        Some(ApprovalMode::Suggest) => Ok(PermissionMode::Ask),
        Some(ApprovalMode::AcceptEdits) => Ok(PermissionMode::AcceptEdits),
        Some(ApprovalMode::Auto) => Ok(PermissionMode::AutoReview),
        Some(ApprovalMode::Bypass) => Ok(PermissionMode::FullAccess),
        Some(ApprovalMode::Never) | None => Err(format!(
            "invalid permission mode '{raw}'; expected ask, accept-edits, plan, auto-review, or full-access"
        )),
    }
}

pub fn parse_llm_mode(raw: &str) -> std::result::Result<crate::llm_gateway::LlmMode, String> {
    crate::llm_gateway::LlmMode::parse(raw)
        .ok_or_else(|| format!("invalid LLM mode '{raw}'; expected direct or hermes"))
}

#[derive(Args, Debug, Default, Clone, PartialEq, Eq)]
pub struct RuntimeOptions {
    /// Path to the config file to load instead of the default.
    #[arg(long)]
    pub config: Option<PathBuf>,
    /// Config profile to apply (a `[profiles.<name>]` table).
    #[arg(long)]
    pub profile: Option<String>,
    /// Workspace directory for Coding Assistant file tools (`-w` is a legacy alias).
    #[arg(
        short = 'C',
        short_alias = 'w',
        long = "workspace",
        alias = "cd",
        value_name = "DIR"
    )]
    pub workspace: Option<PathBuf>,
    /// Enable terminal mouse capture for scrolling and transcript selection.
    #[arg(long = "mouse-capture", conflicts_with = "no_mouse_capture")]
    pub mouse_capture: bool,
    /// Disable terminal mouse capture for terminal-native text selection.
    #[arg(long = "no-mouse-capture", conflicts_with = "mouse_capture")]
    pub no_mouse_capture: bool,
    /// Skip onboarding screens.
    #[arg(long)]
    pub skip_onboarding: bool,
    /// Start a fresh session without automatic resume or crash recovery.
    #[arg(long)]
    pub fresh: bool,
    /// Skip project config and workspace overlays for this run.
    #[arg(long)]
    pub no_project_config: bool,
    /// Enable a feature for this run (repeatable).
    #[arg(long = "enable", value_name = "FEATURE", action = clap::ArgAction::Append, global = true)]
    pub enable: Vec<String>,
    /// Disable a feature for this run (repeatable).
    #[arg(long = "disable", value_name = "FEATURE", action = clap::ArgAction::Append, global = true)]
    pub disable: Vec<String>,
    /// Run with Full Access: no approval prompts and no Coding Assistant sandbox
    /// (the same as `yolo = true`; `--yolo` is an alias).
    #[arg(long = "full-access", alias = "yolo")]
    pub yolo: bool,
    #[arg(
        long = "permission-mode",
        value_name = "MODE",
        value_parser = parse_permission_mode,
        global = true,
        help = "Start in this permission mode: ask, accept-edits, plan, auto-review, or full-access."
    )]
    pub permission_mode: Option<PermissionMode>,
    /// Maximum number of concurrent sub-agents (1-128; default 64).
    #[arg(long)]
    pub max_subagents: Option<usize>,
    /// Enable verbose logging.
    #[arg(short, long)]
    pub verbose: bool,
    /// Route model traffic through the LLM gateway for this run: direct or hermes.
    #[arg(
        long = "llm-mode",
        value_name = "MODE",
        value_parser = parse_llm_mode,
        global = true
    )]
    pub llm_mode: Option<crate::llm_gateway::LlmMode>,
    /// Base URL of the LLM gateway used while --llm-mode hermes applies.
    #[arg(long = "hermes-url", value_name = "URL", global = true)]
    pub hermes_url: Option<String>,
    /// Start account-owned web remote control for this interactive session.
    #[arg(long, hide = true)]
    pub remote_control: bool,
    #[arg(skip)]
    pub control_frontend: Option<coding_assistant_runtime::runtime_control::RuntimeControlFrontend>,
}

impl RuntimeOptions {
    // A `run` passthrough can still carry startup flags. Preserve the old
    // duplicate/conflict refusal rather than silently picking an authority.
    pub fn merge(mut self, command: Self) -> Result<Self> {
        macro_rules! scalar {
            ($field:ident, $flag:literal) => {
                if self.$field.is_some() && command.$field.is_some() {
                    bail!(
                        "{} cannot be supplied both before and inside the command",
                        $flag
                    );
                }
                self.$field = self.$field.or(command.$field);
            };
        }
        macro_rules! flag {
            ($field:ident, $name:literal) => {
                if self.$field && command.$field {
                    bail!(
                        "{} cannot be supplied both before and inside the command",
                        $name
                    );
                }
                self.$field |= command.$field;
            };
        }
        scalar!(config, "--config");
        scalar!(profile, "--profile");
        scalar!(workspace, "--workspace");
        scalar!(max_subagents, "--max-subagents");
        scalar!(permission_mode, "--permission-mode");
        scalar!(control_frontend, "selected control frontend");
        scalar!(llm_mode, "--llm-mode");
        scalar!(hermes_url, "--hermes-url");
        flag!(mouse_capture, "--mouse-capture");
        flag!(no_mouse_capture, "--no-mouse-capture");
        flag!(skip_onboarding, "--skip-onboarding");
        flag!(fresh, "--fresh");
        flag!(no_project_config, "--no-project-config");
        flag!(yolo, "--full-access");
        flag!(verbose, "--verbose");
        flag!(remote_control, "--remote-control");
        if self.mouse_capture && self.no_mouse_capture {
            bail!("--mouse-capture conflicts with --no-mouse-capture");
        }
        if self.permission_mode.is_some() && self.yolo {
            bail!("--permission-mode cannot be combined with --full-access or --yolo");
        }
        self.enable.extend(command.enable);
        self.disable.extend(command.disable);
        Ok(self)
    }

    pub fn apply_features(&self, config: &mut coding_assistant_runtime::config::Config) -> Result<()> {
        for feature in &self.enable {
            config.set_feature(feature, true)?;
        }
        for feature in &self.disable {
            config.set_feature(feature, false)?;
        }
        self.apply_llm_route(config).map(|_| ())
    }

    pub fn apply_llm_route(
        &self,
        config: &coding_assistant_runtime::config::Config,
    ) -> Result<Option<Arc<crate::llm_gateway::TransportGateway>>> {
        crate::llm_gateway::configure(
            self.llm_mode,
            self.hermes_url.as_deref(),
            config.hermes.as_ref(),
        )
    }

    #[must_use]
    pub fn llm_route_plan(
        &self,
        config: &coding_assistant_runtime::config::Config,
    ) -> Result<crate::llm_gateway::RoutePlan> {
        crate::llm_gateway::plan(
            self.llm_mode,
            self.hermes_url.as_deref(),
            config.hermes.as_ref(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::llm_gateway::{LlmMode, RoutePlan};

    #[test]
    fn typed_startup_rejects_competing_config_and_opposing_mouse_facts() {
        let root = RuntimeOptions {
            config: Some("root.toml".into()),
            ..Default::default()
        };
        let command = RuntimeOptions {
            config: Some("command.toml".into()),
            ..Default::default()
        };
        assert!(
            root.merge(command)
                .unwrap_err()
                .to_string()
                .contains("--config")
        );
        let root = RuntimeOptions {
            mouse_capture: true,
            ..Default::default()
        };
        let command = RuntimeOptions {
            no_mouse_capture: true,
            ..Default::default()
        };
        assert!(
            root.merge(command)
                .unwrap_err()
                .to_string()
                .contains("conflicts")
        );
    }

    #[test]
    fn command_scope_facts_and_feature_disables_preserve_the_config_floor() {
        let root = RuntimeOptions {
            enable: vec!["web_search".into()],
            ..Default::default()
        };
        let command = RuntimeOptions {
            workspace: Some("command workspace".into()),
            disable: vec!["web_search".into()],
            no_project_config: true,
            ..Default::default()
        };
        let merged = root.merge(command).unwrap();
        assert_eq!(merged.workspace, Some(PathBuf::from("command workspace")));
        assert!(merged.no_project_config);
        let mut config = coding_assistant_runtime::config::Config::default();
        merged.apply_features(&mut config).unwrap();
        assert!(
            !config
                .features()
                .enabled(coding_assistant_runtime::features::Feature::WebSearch)
        );
    }

    #[test]
    fn permission_mode_parses_all_five_modes_and_rejects_unknown_or_never() {
        assert_eq!(parse_permission_mode("ask"), Ok(PermissionMode::Ask));
        assert_eq!(
            parse_permission_mode("accept-edits"),
            Ok(PermissionMode::AcceptEdits)
        );
        assert_eq!(parse_permission_mode("plan"), Ok(PermissionMode::Plan));
        assert_eq!(
            parse_permission_mode("auto-review"),
            Ok(PermissionMode::AutoReview)
        );
        assert_eq!(
            parse_permission_mode("full-access"),
            Ok(PermissionMode::FullAccess)
        );
        assert!(parse_permission_mode("never").is_err());
        assert!(parse_permission_mode("bogus").is_err());
    }

    #[test]
    fn llm_mode_parses_both_modes_and_rejects_unknown_values() {
        assert_eq!(parse_llm_mode("direct"), Ok(LlmMode::Direct));
        assert_eq!(parse_llm_mode(" Hermes "), Ok(LlmMode::Hermes));
        assert!(parse_llm_mode("relay").is_err());
    }

    fn llm_route_test_config() -> coding_assistant_runtime::config::Config {
        let mut config = coding_assistant_runtime::config::Config::default();
        config.hermes = Some(coding_assistant_config::HermesToml {
            mode: Some("direct".into()),
            url: Some("http://127.0.0.1:9001".into()),
            ..Default::default()
        });
        config
    }

    #[test]
    fn llm_route_flags_merge_and_beat_the_configured_table() {
        let root = RuntimeOptions {
            hermes_url: Some("http://127.0.0.1:9000".into()),
            ..Default::default()
        };
        let command = RuntimeOptions {
            llm_mode: Some(LlmMode::Hermes),
            ..Default::default()
        };
        let merged = root.merge(command).unwrap();
        assert_eq!(merged.llm_mode, Some(LlmMode::Hermes));
        let config = llm_route_test_config();
        match merged.llm_route_plan(&config).unwrap() {
            RoutePlan::Hermes(gateway) => assert_eq!(gateway.url(), "http://127.0.0.1:9000"),
            RoutePlan::Direct => panic!("the hermes flag beats the table's direct mode"),
        }
        let direct = RuntimeOptions {
            llm_mode: Some(LlmMode::Direct),
            ..Default::default()
        };
        assert!(matches!(
            direct.llm_route_plan(&config).unwrap(),
            RoutePlan::Direct
        ));
        let conflicting = direct.clone();
        assert!(
            direct
                .merge(conflicting)
                .unwrap_err()
                .to_string()
                .contains("--llm-mode")
        );
    }
}
