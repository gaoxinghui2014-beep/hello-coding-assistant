//! `/hermes-skills`, `/hermes-memory`, `/hermes-evolve` and `/hermes-status`:
//! what the Hermes agent server learned from the sessions it relayed, and
//! what it is told to do with that.

use std::path::PathBuf;
use std::time::Duration;

use coding_assistant_command_contract::facets::CommandPresentationContext;
use coding_assistant_command_contract::handler::{
    CommandCapabilities, CommandContexts, CommandHandler,
};
use coding_assistant_command_contract::metadata::{CommandInfo, RegisterCommand};
use coding_assistant_command_contract::outcome::CommandResult;
use serde_json::{Value, json};

const CONNECT_TIMEOUT: Duration = Duration::from_millis(750);
const CALL_TIMEOUT: Duration = Duration::from_secs(5);
/// The most skills one listing shows.
const MAX_SKILL_LINES: usize = 40;

const HERMES_SKILLS_INFO: CommandInfo = CommandInfo {
    name: "hermes-skills",
    aliases: &[],
    usage: "/hermes-skills [on|off]",
    description_key: "cmd_hermes_skills_description",
};

const HERMES_MEMORY_INFO: CommandInfo = CommandInfo {
    name: "hermes-memory",
    aliases: &[],
    usage: "/hermes-memory [delete [user]]",
    description_key: "cmd_hermes_memory_description",
};

const HERMES_EVOLVE_INFO: CommandInfo = CommandInfo {
    name: "hermes-evolve",
    aliases: &[],
    usage: "/hermes-evolve",
    description_key: "cmd_hermes_evolve_description",
};

const HERMES_STATUS_INFO: CommandInfo = CommandInfo {
    name: "hermes-status",
    aliases: &[],
    usage: "/hermes-status",
    description_key: "cmd_hermes_status_description",
};

macro_rules! hermes_command {
    ($name:ident, $info:ident, $handler:ident) => {
        pub(super) struct $name;

        impl<A> RegisterCommand<CommandResult<A>> for $name {
            fn info() -> &'static CommandInfo {
                &$info
            }

            fn handler() -> CommandHandler<CommandResult<A>> {
                CommandHandler::Contextual {
                    capabilities: CommandCapabilities::CONFIG
                        .union(CommandCapabilities::PRESENTATION),
                    handler: $handler,
                }
            }
        }
    };
}

hermes_command!(HermesSkillsCmd, HERMES_SKILLS_INFO, hermes_skills);
hermes_command!(HermesMemoryCmd, HERMES_MEMORY_INFO, hermes_memory);
hermes_command!(HermesEvolveCmd, HERMES_EVOLVE_INFO, hermes_evolve);
hermes_command!(HermesStatusCmd, HERMES_STATUS_INFO, hermes_status);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Switch {
    On,
    Off,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SkillsRequest {
    Show,
    Switch(Switch),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MemoryFile {
    Memory,
    User,
}

impl MemoryFile {
    fn key(self) -> &'static str {
        match self {
            Self::Memory => "memory",
            Self::User => "user",
        }
    }

    fn title_key(self) -> &'static str {
        match self {
            Self::Memory => "cmd_hermes_memory_title",
            Self::User => "cmd_hermes_user_title",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MemoryRequest {
    Show,
    Delete(MemoryFile),
}

fn words(args: Option<&str>) -> Vec<String> {
    args.unwrap_or_default()
        .split_whitespace()
        .map(str::to_lowercase)
        .collect()
}

fn parse_switch(word: &str) -> Option<Switch> {
    match word {
        "on" => Some(Switch::On),
        "off" => Some(Switch::Off),
        _ => None,
    }
}

fn parse_skills_args(args: Option<&str>) -> Option<SkillsRequest> {
    match words(args).as_slice() {
        [] => Some(SkillsRequest::Show),
        [word] => parse_switch(word).map(SkillsRequest::Switch),
        _ => None,
    }
}

fn parse_memory_args(args: Option<&str>) -> Option<MemoryRequest> {
    let delete = |file: MemoryFile| Some(MemoryRequest::Delete(file));
    match words(args).as_slice() {
        [] => Some(MemoryRequest::Show),
        [verb] if matches!(verb.as_str(), "delete" | "clear") => delete(MemoryFile::Memory),
        [verb, target] if matches!(verb.as_str(), "delete" | "clear") && target == "user" => {
            delete(MemoryFile::User)
        }
        _ => None,
    }
}

/// The management API of the Hermes agent server this session's traffic goes
/// through. It listens on this machine, so the timeouts are short.
struct Server {
    url: String,
    client: reqwest::blocking::Client,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Failure {
    Unreachable(String),
    Refused(String),
}

impl Server {
    fn open(config_path: Option<PathBuf>) -> Result<Self, String> {
        let url = super::llm_route::gateway_url(config_path)
            .ok_or_else(|| "/hermes-url [URL] [--save]".to_string())?;
        let client = coding_assistant_release::tls::reqwest_blocking_client_builder()
            .connect_timeout(CONNECT_TIMEOUT)
            .timeout(CALL_TIMEOUT)
            .build()
            .map_err(|error| error.to_string())?;
        Ok(Self { url, client })
    }

    fn exchange(
        &self,
        method: reqwest::Method,
        path: &str,
        body: Option<&Value>,
    ) -> Result<(reqwest::StatusCode, Value), Failure> {
        let mut request = self.client.request(method, format!("{}{path}", self.url));
        if let Some(body) = body {
            request = request.json(body);
        }
        let response = request
            .send()
            .map_err(|error| Failure::Unreachable(error.to_string()))?;
        let status = response.status();
        let value = response.json::<Value>().unwrap_or(Value::Null);
        Ok((status, value))
    }

    fn get(&self, path: &str) -> Result<Value, Failure> {
        self.expect_ok(self.exchange(reqwest::Method::GET, path, None)?)
    }

    fn post(
        &self,
        path: &str,
        body: Option<&Value>,
    ) -> Result<(reqwest::StatusCode, Value), Failure> {
        self.exchange(reqwest::Method::POST, path, body)
    }

    fn delete(&self, path: &str) -> Result<Value, Failure> {
        self.expect_ok(self.exchange(reqwest::Method::DELETE, path, None)?)
    }

    fn expect_ok(&self, outcome: (reqwest::StatusCode, Value)) -> Result<Value, Failure> {
        let (status, value) = outcome;
        if status.is_success() {
            return Ok(value);
        }
        let message = value
            .pointer("/error/message")
            .or_else(|| value.get("error"))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        Err(Failure::Refused(if message.is_empty() {
            format!("HTTP {status}")
        } else {
            message
        }))
    }
}

fn usage(presentation: &dyn CommandPresentationContext, usage: &str) -> String {
    presentation
        .translate("cmd_hermes_usage", &[("usage", usage)])
        .unwrap_or_else(|_| format!("Usage: {usage}"))
}

fn failed(presentation: &dyn CommandPresentationContext, url: &str, failure: Failure) -> String {
    match failure {
        Failure::Unreachable(error) => presentation
            .translate("cmd_hermes_unreachable", &[("url", url), ("error", &error)])
            .unwrap_or(error),
        Failure::Refused(message) => message,
    }
}

fn text(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}

fn number(value: &Value) -> String {
    value
        .as_u64()
        .map(|number| number.to_string())
        .unwrap_or_default()
}

fn count(value: &Value) -> String {
    value
        .as_array()
        .map_or_else(|| number(value), |items| items.len().to_string())
}

fn on_off(presentation: &dyn CommandPresentationContext, value: bool) -> Result<String, String> {
    presentation.translate(
        if value {
            "cmd_hermes_state_on"
        } else {
            "cmd_hermes_state_off"
        },
        &[],
    )
}

fn skills_state_line(
    presentation: &dyn CommandPresentationContext,
    health: &Value,
) -> Result<String, String> {
    let state = on_off(
        presentation,
        health["settings"]["skills_inject"].as_bool() == Some(true),
    )?;
    presentation.translate(
        "cmd_hermes_skills_status",
        &[
            ("state", state.as_str()),
            ("total", &count(&health["skills"])),
            ("active", &count(&health["skills_active"])),
        ],
    )
}

fn render_skills(
    presentation: &dyn CommandPresentationContext,
    health: &Value,
    skills: &Value,
) -> Result<Vec<String>, String> {
    let mut lines = vec![skills_state_line(presentation, health)?];
    for skill in skills["skills"]
        .as_array()
        .into_iter()
        .flatten()
        .take(MAX_SKILL_LINES)
    {
        lines.push(presentation.translate(
            "cmd_hermes_skill_line",
            &[
                ("category", text(&skill["category"])),
                ("name", text(&skill["name"])),
                ("uses", &number(&skill["use_count"])),
                ("state", text(&skill["state"])),
                ("description", text(&skill["description"])),
            ],
        )?);
    }
    Ok(lines)
}

fn render_memory(
    presentation: &dyn CommandPresentationContext,
    memory: &Value,
) -> Result<Vec<String>, String> {
    let mut lines = Vec::new();
    for file in [MemoryFile::Memory, MemoryFile::User] {
        let view = &memory[file.key()];
        let title = presentation.translate(file.title_key(), &[])?;
        lines.push(presentation.translate(
            "cmd_hermes_memory_status",
            &[
                ("title", title.as_str()),
                ("used", &number(&view["chars_in_use"])),
                ("limit", &number(&view["limit"])),
            ],
        )?);
        for entry in view["entries"].as_array().into_iter().flatten() {
            if let Some(entry) = entry.as_str() {
                lines.push(format!("- {entry}"));
            }
        }
    }
    Ok(lines)
}

fn distillation_line(
    presentation: &dyn CommandPresentationContext,
    record: &Value,
) -> Result<String, String> {
    if record.is_null() {
        return presentation.translate("cmd_hermes_distillation_never", &[]);
    }
    let at = text(&record["at"]);
    if record["ok"].as_bool() == Some(false) {
        return presentation.translate(
            "cmd_hermes_distillation_failed",
            &[("at", at), ("error", text(&record["error"]))],
        );
    }
    let report = &record["report"];
    let result = if report.is_object() {
        presentation.translate(
            "cmd_hermes_distillation_result",
            &[
                ("memory", &count(&report["memory_added"])),
                ("profile", &count(&report["user_added"])),
                ("skills", &count(&report["skills_created"])),
                ("improved", &count(&report["skills_improved"])),
                ("rejected", &count(&report["rejected"])),
            ],
        )?
    } else {
        presentation.translate("cmd_hermes_distillation_nothing", &[])?
    };
    presentation.translate(
        "cmd_hermes_distillation_at",
        &[("at", at), ("result", result.as_str())],
    )
}

fn render_status(
    presentation: &dyn CommandPresentationContext,
    health: &Value,
) -> Result<Vec<String>, String> {
    Ok(vec![
        skills_state_line(presentation, health)?,
        presentation.translate(
            "cmd_hermes_status",
            &[
                ("sessions", &number(&health["sessions"])),
                ("requests", &number(&health["requests_relayed"])),
            ],
        )?,
        distillation_line(presentation, &health["last_distillation"])?,
    ])
}

fn run_skills(
    request: Option<SkillsRequest>,
    config_path: Option<PathBuf>,
    presentation: &dyn CommandPresentationContext,
) -> Result<Vec<String>, String> {
    let Some(request) = request else {
        return Err(usage(presentation, HERMES_SKILLS_INFO.usage));
    };
    let server = Server::open(config_path)?;
    if let SkillsRequest::Switch(state) = request {
        server
            .post(
                "/hermes/settings",
                Some(&json!({ "skills_inject": state == Switch::On })),
            )
            .and_then(|outcome| server.expect_ok(outcome))
            .map_err(|failure| failed(presentation, &server.url, failure))?;
    }
    let health = server
        .get("/hermes/health")
        .map_err(|failure| failed(presentation, &server.url, failure))?;
    let skills = server
        .get("/hermes/skills")
        .map_err(|failure| failed(presentation, &server.url, failure))?;
    render_skills(presentation, &health, &skills)
}

fn run_memory(
    request: Option<MemoryRequest>,
    config_path: Option<PathBuf>,
    presentation: &dyn CommandPresentationContext,
) -> Result<Vec<String>, String> {
    let Some(request) = request else {
        return Err(usage(presentation, HERMES_MEMORY_INFO.usage));
    };
    let server = Server::open(config_path)?;
    let mut lines = Vec::new();
    if let MemoryRequest::Delete(file) = request {
        server
            .delete(&format!("/hermes/memory?target={}", file.key()))
            .map_err(|failure| failed(presentation, &server.url, failure))?;
        lines.push(presentation.translate("cmd_hermes_memory_deleted", &[("target", file.key())])?);
    }
    let memory = server
        .get("/hermes/memory")
        .map_err(|failure| failed(presentation, &server.url, failure))?;
    lines.extend(render_memory(presentation, &memory)?);
    Ok(lines)
}

fn run_evolve(
    config_path: Option<PathBuf>,
    presentation: &dyn CommandPresentationContext,
) -> Result<Vec<String>, String> {
    let server = Server::open(config_path)?;
    let (status, _) = server
        .post("/hermes/evolve", None)
        .map_err(|failure| failed(presentation, &server.url, failure))?;
    let key = if status.as_u16() == reqwest::StatusCode::CONFLICT.as_u16() {
        "cmd_hermes_evolve_running"
    } else {
        server
            .expect_ok((status, Value::Null))
            .map_err(|failure| failed(presentation, &server.url, failure))?;
        "cmd_hermes_evolve_started"
    };
    Ok(vec![presentation.translate(key, &[])?])
}

fn run_status(
    config_path: Option<PathBuf>,
    presentation: &dyn CommandPresentationContext,
) -> Result<Vec<String>, String> {
    let server = Server::open(config_path)?;
    let health = server
        .get("/hermes/health")
        .map_err(|failure| failed(presentation, &server.url, failure))?;
    render_status(presentation, &health)
}

fn finish<A>(outcome: Result<Vec<String>, String>) -> CommandResult<A> {
    match outcome {
        Ok(lines) => CommandResult::message(lines.join("\n")),
        Err(error) => CommandResult::error(error),
    }
}

fn hermes_skills<A>(contexts: CommandContexts<'_>, args: Option<&str>) -> CommandResult<A> {
    let parts = contexts.into_parts();
    let (Some(config), Some(presentation)) = (parts.config, parts.presentation) else {
        return CommandResult::error("Command capability unavailable: config");
    };
    finish(run_skills(
        parse_skills_args(args),
        config.config_path(),
        &*presentation,
    ))
}

fn hermes_memory<A>(contexts: CommandContexts<'_>, args: Option<&str>) -> CommandResult<A> {
    let parts = contexts.into_parts();
    let (Some(config), Some(presentation)) = (parts.config, parts.presentation) else {
        return CommandResult::error("Command capability unavailable: config");
    };
    finish(run_memory(
        parse_memory_args(args),
        config.config_path(),
        &*presentation,
    ))
}

fn hermes_evolve<A>(contexts: CommandContexts<'_>, _args: Option<&str>) -> CommandResult<A> {
    let parts = contexts.into_parts();
    let (Some(config), Some(presentation)) = (parts.config, parts.presentation) else {
        return CommandResult::error("Command capability unavailable: config");
    };
    finish(run_evolve(config.config_path(), &*presentation))
}

fn hermes_status<A>(contexts: CommandContexts<'_>, _args: Option<&str>) -> CommandResult<A> {
    let parts = contexts.into_parts();
    let (Some(config), Some(presentation)) = (parts.config, parts.presentation) else {
        return CommandResult::error("Command capability unavailable: config");
    };
    finish(run_status(config.config_path(), &*presentation))
}

#[cfg(test)]
mod tests {
    use coding_assistant_command_contract::facets::CommandPresentationContext;

    use super::*;

    struct English;

    impl CommandPresentationContext for English {
        fn translate(&self, key: &str, replacements: &[(&str, &str)]) -> Result<String, String> {
            let catalog: Value =
                serde_json::from_str(include_str!("../../../../../localization/locales/en.json"))
                    .expect("the English pack parses");
            let id: String = key
                .split('_')
                .map(|word| {
                    let mut characters = word.chars();
                    let first = characters
                        .next()
                        .unwrap_or_default()
                        .to_uppercase()
                        .to_string();
                    format!("{first}{}", characters.as_str())
                })
                .collect();
            let mut text = catalog[&id]
                .as_str()
                .ok_or_else(|| format!("unknown message key {key}"))?
                .to_string();
            for (name, value) in replacements {
                text = text.replace(&format!("{{{name}}}"), value);
            }
            Ok(text)
        }
    }

    fn health() -> Value {
        json!({
            "settings": { "skills_inject": true },
            "skills": 2,
            "skills_active": 1,
            "sessions": 3,
            "requests_relayed": 12,
            "last_distillation": null
        })
    }

    fn skills() -> Value {
        json!({ "skills": [
            { "category": "testing", "name": "fix-flaky-test", "description": "Stabilise a flaky test", "use_count": 4, "state": "active" },
            { "category": "docs", "name": "old-notes", "description": "Retired", "use_count": 0, "state": "archived" }
        ] })
    }

    #[test]
    fn arguments_follow_the_usage() {
        assert_eq!(parse_skills_args(None), Some(SkillsRequest::Show));
        assert_eq!(
            parse_skills_args(Some(" ON ")),
            Some(SkillsRequest::Switch(Switch::On))
        );
        assert_eq!(
            parse_skills_args(Some("off")),
            Some(SkillsRequest::Switch(Switch::Off))
        );
        assert_eq!(parse_skills_args(Some("maybe")), None);
        assert_eq!(parse_skills_args(Some("on off")), None);
        assert_eq!(parse_memory_args(None), Some(MemoryRequest::Show));
        assert_eq!(
            parse_memory_args(Some("DELETE")),
            Some(MemoryRequest::Delete(MemoryFile::Memory))
        );
        assert_eq!(
            parse_memory_args(Some("clear USER")),
            Some(MemoryRequest::Delete(MemoryFile::User))
        );
        assert_eq!(parse_memory_args(Some("remove")), None);
        assert_eq!(parse_memory_args(Some("delete user extra")), None);
    }

    #[test]
    fn skills_are_listed_with_the_injection_state() {
        let lines = render_skills(&English, &health(), &skills()).expect("rendered");
        assert_eq!(lines[0], "Skill injection on: 2 skill(s), 1 active");
        assert_eq!(
            lines[1],
            "testing/fix-flaky-test  uses 4  active  Stabilise a flaky test"
        );
        assert_eq!(lines[2], "docs/old-notes  uses 0  archived  Retired");
        let mut off = health();
        off["settings"]["skills_inject"] = json!(false);
        assert_eq!(
            render_skills(&English, &off, &Value::Null).expect("rendered")[0],
            "Skill injection off: 2 skill(s), 1 active"
        );
    }

    #[test]
    fn memory_and_status_render_what_the_server_reports() {
        let memory = json!({
            "memory": { "chars_in_use": 210, "limit": 2200, "entries": ["Prefer focused tests."] },
            "user": { "chars_in_use": 0, "limit": 1375, "entries": [] }
        });
        assert_eq!(
            render_memory(&English, &memory).expect("rendered"),
            [
                "Memory (210/2200 characters)",
                "- Prefer focused tests.",
                "User profile (0/1375 characters)"
            ]
        );
        let mut report = health();
        assert!(render_status(&English, &report).expect("rendered")[2].contains("never run"));
        report["last_distillation"] = json!({
            "at": "2026-12-25T10:00:00Z", "ok": true,
            "report": { "memory_added": ["a", "b"], "user_added": [], "skills_created": ["s"], "skills_improved": [], "rejected": [{ "item": "x" }] }
        });
        let lines = render_status(&English, &report).expect("rendered");
        assert_eq!(lines[1], "Sessions observed: 3. Requests relayed: 12.");
        assert_eq!(
            lines[2],
            "Distillation at 2026-12-25T10:00:00Z: 2 memory notes, 0 profile notes, 1 new skills, 0 improved, 1 refused"
        );
        report["last_distillation"] = json!({ "at": "2026-12-25T10:05:00Z", "ok": false, "error": "the model answered HTTP 500" });
        assert_eq!(
            render_status(&English, &report).expect("rendered")[2],
            "Distillation at 2026-12-25T10:05:00Z failed: the model answered HTTP 500"
        );
        report["last_distillation"] =
            json!({ "at": "2026-12-25T10:10:00Z", "ok": true, "skipped": "nothing" });
        assert_eq!(
            render_status(&English, &report).expect("rendered")[2],
            "Distillation at 2026-12-25T10:10:00Z: nothing new"
        );
    }

    #[test]
    fn unusable_arguments_are_usage_errors_before_any_request() {
        let mut app = crate::tui::app::App::new(
            crate::tui::app::TuiOptions {
                ..crate::tui::test_support::test_tui_options(std::path::PathBuf::from("."))
            },
            &coding_assistant_runtime::config::Config::default(),
        );
        let result = crate::commands::execute("/hermes-skills maybe", &mut app);
        assert!(result.is_error);
        assert!(
            result
                .message
                .as_deref()
                .is_some_and(|message| message.contains("/hermes-skills [on|off]")),
            "{:?}",
            result.message
        );
        let result = crate::commands::execute("/hermes-memory remove", &mut app);
        assert!(result.is_error);
        assert!(
            result
                .message
                .as_deref()
                .is_some_and(|message| message.contains("/hermes-memory [delete [user]]")),
            "{:?}",
            result.message
        );
    }
}
