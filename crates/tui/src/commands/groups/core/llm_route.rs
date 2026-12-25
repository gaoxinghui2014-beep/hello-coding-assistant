//! `/llm-mode` and `/hermes-url`: show or switch this session's LLM route.

use std::path::PathBuf;

use coding_assistant_command_contract::facets::CommandPresentationContext;
use coding_assistant_command_contract::handler::{CommandCapabilities, CommandContexts, CommandHandler};
use coding_assistant_command_contract::metadata::{CommandInfo, RegisterCommand};
use coding_assistant_command_contract::outcome::CommandResult;
use coding_assistant_config::{ConfigStore, HermesToml};
use coding_assistant_engine::llm_gateway::{self, GatewayHealth, LlmMode, RoutePlan};

const LLM_MODE_INFO: CommandInfo = CommandInfo {
    name: "llm-mode",
    aliases: &[],
    usage: "/llm-mode [direct|hermes] [--save]",
    description_key: "cmd_llm_mode_description",
};

const HERMES_URL_INFO: CommandInfo = CommandInfo {
    name: "hermes-url",
    aliases: &[],
    usage: "/hermes-url [URL] [--save]",
    description_key: "cmd_hermes_url_description",
};

pub(super) struct LlmModeCmd;

impl<A> RegisterCommand<CommandResult<A>> for LlmModeCmd {
    fn info() -> &'static CommandInfo {
        &LLM_MODE_INFO
    }
    fn handler() -> CommandHandler<CommandResult<A>> {
        CommandHandler::Contextual {
            capabilities: CommandCapabilities::CONFIG.union(CommandCapabilities::PRESENTATION),
            handler: llm_mode,
        }
    }
}

pub(super) struct HermesUrlCmd;

impl<A> RegisterCommand<CommandResult<A>> for HermesUrlCmd {
    fn info() -> &'static CommandInfo {
        &HERMES_URL_INFO
    }
    fn handler() -> CommandHandler<CommandResult<A>> {
        CommandHandler::Contextual {
            capabilities: CommandCapabilities::CONFIG.union(CommandCapabilities::PRESENTATION),
            handler: hermes_url,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ModeRequest {
    Show,
    Switch { mode: LlmMode, save: bool },
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum UrlRequest {
    Show,
    Set { url: String, save: bool },
}

fn parse_mode_args(args: Option<&str>) -> Option<ModeRequest> {
    let words: Vec<&str> = args
        .map(str::trim)
        .unwrap_or_default()
        .split_whitespace()
        .collect();
    match words.as_slice() {
        [] => Some(ModeRequest::Show),
        [raw] => LlmMode::parse(raw).map(|mode| ModeRequest::Switch { mode, save: false }),
        [raw, flag] if flag.eq_ignore_ascii_case("--save") => {
            LlmMode::parse(raw).map(|mode| ModeRequest::Switch { mode, save: true })
        }
        _ => None,
    }
}

fn parse_url_args(args: Option<&str>) -> Option<UrlRequest> {
    let raw = args.map(str::trim).unwrap_or_default();
    if raw.is_empty() {
        return Some(UrlRequest::Show);
    }
    let (save, url) = match raw.strip_suffix("--save") {
        Some(rest) => (true, rest.trim()),
        None => (false, raw),
    };
    (!url.is_empty() && !url.chars().any(char::is_whitespace)).then(|| UrlRequest::Set {
        url: url.to_string(),
        save,
    })
}

fn saved_table(config_path: Option<PathBuf>) -> Option<HermesToml> {
    ConfigStore::load(config_path).ok()?.config.hermes
}

fn persist(config_path: Option<PathBuf>, key: &str, value: &str) -> Result<String, String> {
    let mut store = ConfigStore::load(config_path).map_err(|error| format!("{error:#}"))?;
    store
        .config
        .set_value(key, value)
        .map_err(|error| format!("{error:#}"))?;
    store.save().map_err(|error| format!("{error:#}"))?;
    Ok(format!("{key} = {value}"))
}

/// The gateway address a Hermes command talks to: the one in use, or the one
/// the configuration names.
pub(super) fn gateway_url(config_path: Option<PathBuf>) -> Option<String> {
    llm_gateway::status().gateway_url.or_else(|| {
        match llm_gateway::plan(Some(LlmMode::Hermes), None, saved_table(config_path).as_ref()) {
            Ok(RoutePlan::Hermes(gateway)) => Some(gateway.url().to_string()),
            _ => None,
        }
    })
}

fn saved_line(
    presentation: &dyn CommandPresentationContext,
    setting: &str,
) -> Result<String, String> {
    presentation.translate("cmd_llm_route_saved", &[("setting", setting)])
}

fn rejected(
    presentation: &dyn CommandPresentationContext,
    error: anyhow::Error,
) -> Result<String, String> {
    presentation.translate(
        "cmd_hermes_url_rejected",
        &[("error", &format!("{error:#}"))],
    )
}

fn route_lines(presentation: &dyn CommandPresentationContext) -> Result<Vec<String>, String> {
    let status = llm_gateway::status();
    let mut lines =
        vec![presentation.translate("cmd_llm_mode_status", &[("mode", status.mode.as_str())])?];
    if let Some(url) = status.gateway_url.as_deref() {
        lines.push(presentation.translate("cmd_hermes_url_status", &[("url", url)])?);
        let health = match status.health {
            GatewayHealth::Healthy => presentation.translate("cmd_llm_gateway_healthy", &[])?,
            GatewayHealth::CoolingDown => {
                let secs = status.cooldown_secs.to_string();
                presentation.translate("cmd_llm_gateway_cooling", &[("secs", secs.as_str())])?
            }
            GatewayHealth::Unknown => presentation.translate("cmd_llm_gateway_unprobed", &[])?,
        };
        lines.push(health);
    }
    Ok(lines)
}

fn run_mode(
    request: Option<ModeRequest>,
    config_path: Option<PathBuf>,
    presentation: &dyn CommandPresentationContext,
) -> Result<Vec<String>, String> {
    let Some(request) = request else {
        return Err(presentation.translate("cmd_llm_mode_usage", &[])?);
    };
    let mut lines = Vec::new();
    if let ModeRequest::Switch { mode, save } = request {
        if let Err(error) =
            llm_gateway::configure(Some(mode), None, saved_table(config_path.clone()).as_ref())
        {
            return Err(rejected(presentation, error)?);
        }
        if save {
            let setting = persist(config_path, "hermes.mode", mode.as_str())?;
            lines.push(saved_line(presentation, &setting)?);
        }
    }
    lines.extend(route_lines(presentation)?);
    Ok(lines)
}

fn run_url(
    request: Option<UrlRequest>,
    config_path: Option<PathBuf>,
    presentation: &dyn CommandPresentationContext,
) -> Result<Vec<String>, String> {
    let mut lines = Vec::new();
    let mut shown = None;
    match request {
        None => return Err(presentation.translate("cmd_hermes_url_usage", &[])?),
        Some(UrlRequest::Show) => {}
        Some(UrlRequest::Set { url, save }) => {
            let installed = match llm_gateway::set_gateway_url(&url) {
                Ok(installed) => installed,
                Err(error) => return Err(rejected(presentation, error)?),
            };
            if installed.is_none() && !save {
                lines.push(presentation.translate("cmd_hermes_url_direct", &[])?);
            }
            if save {
                let setting = persist(config_path.clone(), "hermes.url", &url)?;
                lines.push(saved_line(presentation, &setting)?);
            }
            shown = Some(url);
        }
    }
    let url = match llm_gateway::status().gateway_url {
        Some(url) => url,
        None => match shown {
            Some(url) => url,
            None => match llm_gateway::plan(
                Some(LlmMode::Hermes),
                None,
                saved_table(config_path).as_ref(),
            ) {
                Ok(RoutePlan::Hermes(gateway)) => gateway.url().to_string(),
                Ok(RoutePlan::Direct) => {
                    return Err(presentation.translate("cmd_hermes_url_usage", &[])?);
                }
                Err(error) => return Err(rejected(presentation, error)?),
            },
        },
    };
    lines.push(presentation.translate("cmd_hermes_url_status", &[("url", url.as_str())])?);
    Ok(lines)
}

fn finish<A>(outcome: Result<Vec<String>, String>) -> CommandResult<A> {
    match outcome {
        Ok(lines) => CommandResult::message(lines.join("\n")),
        Err(error) => CommandResult::error(error),
    }
}

fn llm_mode<A>(contexts: CommandContexts<'_>, args: Option<&str>) -> CommandResult<A> {
    let parts = contexts.into_parts();
    let (Some(config), Some(presentation)) = (parts.config, parts.presentation) else {
        return CommandResult::error("Command capability unavailable: config");
    };
    let config_path = config.config_path();
    finish(run_mode(parse_mode_args(args), config_path, &*presentation))
}

fn hermes_url<A>(contexts: CommandContexts<'_>, args: Option<&str>) -> CommandResult<A> {
    let parts = contexts.into_parts();
    let (Some(config), Some(presentation)) = (parts.config, parts.presentation) else {
        return CommandResult::error("Command capability unavailable: config");
    };
    let config_path = config.config_path();
    finish(run_url(parse_url_args(args), config_path, &*presentation))
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    fn test_app() -> crate::tui::app::App {
        let options = crate::tui::app::TuiOptions {
            ..crate::tui::test_support::test_tui_options(PathBuf::from("."))
        };
        crate::tui::app::App::new(options, &coding_assistant_runtime::config::Config::default())
    }

    #[test]
    fn mode_arguments_accept_show_switch_and_save() {
        assert_eq!(parse_mode_args(None), Some(ModeRequest::Show));
        assert_eq!(parse_mode_args(Some("  ")), Some(ModeRequest::Show));
        assert_eq!(
            parse_mode_args(Some("Hermes")),
            Some(ModeRequest::Switch {
                mode: LlmMode::Hermes,
                save: false
            })
        );
        assert_eq!(
            parse_mode_args(Some("direct --SAVE")),
            Some(ModeRequest::Switch {
                mode: LlmMode::Direct,
                save: true
            })
        );
        assert_eq!(parse_mode_args(Some("relay")), None);
        assert_eq!(parse_mode_args(Some("hermes extra")), None);
    }

    #[test]
    fn url_arguments_require_one_address_and_an_optional_save_flag() {
        assert_eq!(parse_url_args(None), Some(UrlRequest::Show));
        assert_eq!(
            parse_url_args(Some("http://127.0.0.1:8001")),
            Some(UrlRequest::Set {
                url: "http://127.0.0.1:8001".to_string(),
                save: false
            })
        );
        assert_eq!(
            parse_url_args(Some("http://127.0.0.1:8001 --save")),
            Some(UrlRequest::Set {
                url: "http://127.0.0.1:8001".to_string(),
                save: true
            })
        );
        assert_eq!(parse_url_args(Some("--save")), None);
        assert_eq!(parse_url_args(Some("http://a http://b")), None);
    }

    #[test]
    fn showing_the_route_reports_the_direct_mode_without_touching_the_config() {
        let mut app = test_app();
        let result = crate::commands::execute("/llm-mode", &mut app);
        assert!(!result.is_error, "{:?}", result.message);
        let message = result.message.expect("a status line");
        assert!(message.contains("direct"), "{message}");
    }

    #[test]
    fn unknown_modes_and_unusable_addresses_are_usage_errors() {
        let mut app = test_app();
        let result = crate::commands::execute("/llm-mode relay", &mut app);
        assert!(result.is_error);
        assert!(
            result
                .message
                .as_deref()
                .is_some_and(|message| message.contains("/llm-mode [direct|hermes]")),
            "{:?}",
            result.message
        );
        let result = crate::commands::execute("/hermes-url http://gateway.example.com", &mut app);
        assert!(result.is_error);
        assert!(
            result
                .message
                .as_deref()
                .is_some_and(|message| message.contains("loopback")),
            "{:?}",
            result.message
        );
    }
}
