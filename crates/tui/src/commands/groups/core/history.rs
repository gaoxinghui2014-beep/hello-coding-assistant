//! `/history`: the prompts submitted in this session, and clearing them.

use coding_assistant_command_contract::facets::CommandPresentationContext;
use coding_assistant_command_contract::handler::{
    CommandCapabilities, CommandContexts, CommandHandler,
};
use coding_assistant_command_contract::metadata::{CommandInfo, RegisterCommand};
use coding_assistant_command_contract::outcome::CommandResult;

const HISTORY_INFO: CommandInfo = CommandInfo {
    name: "history",
    aliases: &[],
    usage: "/history [clear]",
    description_key: "cmd_history_description",
};

/// The most characters of an entry shown in the listing.
const MAX_PREVIEW_CHARS: usize = 160;

pub(super) struct HistoryCmd;

impl<A> RegisterCommand<CommandResult<A>> for HistoryCmd {
    fn info() -> &'static CommandInfo {
        &HISTORY_INFO
    }
    fn handler() -> CommandHandler<CommandResult<A>> {
        CommandHandler::Contextual {
            capabilities: CommandCapabilities::SESSION.union(CommandCapabilities::PRESENTATION),
            handler: history,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HistoryRequest {
    Show,
    Clear,
}

fn parse_args(args: Option<&str>) -> Option<HistoryRequest> {
    let words: Vec<String> = args
        .unwrap_or_default()
        .split_whitespace()
        .map(str::to_ascii_lowercase)
        .collect();
    match words.as_slice() {
        [] => Some(HistoryRequest::Show),
        [word] if word == "clear" => Some(HistoryRequest::Clear),
        _ => None,
    }
}

fn preview(entry: &str) -> String {
    let single_line = entry.split_whitespace().collect::<Vec<_>>().join(" ");
    if single_line.chars().count() <= MAX_PREVIEW_CHARS {
        return single_line;
    }
    let mut kept: String = single_line.chars().take(MAX_PREVIEW_CHARS).collect();
    kept.push('…');
    kept
}

fn run_history(
    session: Option<String>,
    request: Option<HistoryRequest>,
    presentation: &dyn CommandPresentationContext,
) -> Result<String, String> {
    let Some(request) = request else {
        return Err(presentation.translate("cmd_history_usage", &[])?);
    };
    let Some(session) = session else {
        return presentation.translate("cmd_history_no_session", &[]);
    };
    if request == HistoryRequest::Clear {
        let cleared =
            crate::composer_history::clear_session_history(&session).map_err(|error| {
                presentation
                    .translate("cmd_history_clear_failed", &[("error", error.as_str())])
                    .unwrap_or(error)
            })?;
        let key = if cleared {
            "cmd_history_cleared"
        } else {
            "cmd_history_already_empty"
        };
        return presentation.translate(key, &[]);
    }
    let entries = crate::composer_history::load_session_history(&session);
    if entries.is_empty() {
        return presentation.translate("cmd_history_empty", &[]);
    }
    let count = entries.len().to_string();
    let mut lines =
        vec![presentation.translate("cmd_history_header", &[("count", count.as_str())])?];
    for (offset, entry) in entries.iter().enumerate() {
        let index = (offset + 1).to_string();
        let entry = preview(entry);
        lines.push(presentation.translate(
            "cmd_history_entry",
            &[("index", index.as_str()), ("entry", entry.as_str())],
        )?);
    }
    Ok(lines.join("\n"))
}

fn history<A>(contexts: CommandContexts<'_>, args: Option<&str>) -> CommandResult<A> {
    let parts = contexts.into_parts();
    let (Some(session), Some(presentation)) = (parts.session, parts.presentation) else {
        return CommandResult::error("Command capability unavailable: session");
    };
    let request = parse_args(args);
    let session_id = session.session_id();
    match run_history(session_id, request, &*presentation) {
        Ok(message) => CommandResult::message(message),
        Err(error) => CommandResult::error(error),
    }
}

#[cfg(test)]
mod tests {
    use coding_assistant_command_contract::facets::CommandPresentationContext;
    use coding_assistant_command_contract::facets::CommandSessionContext;
    use coding_assistant_protocol::request::Message;
    use serde_json::Value;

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

    struct Session(Option<String>);

    impl CommandSessionContext for Session {
        fn session_id(&self) -> Option<String> {
            self.0.clone()
        }
        fn api_messages(&self) -> Vec<Message> {
            Vec::new()
        }
        fn add_message(&mut self, _message: Message) {}
        fn queued_message_count(&self) -> usize {
            0
        }
        fn remove_queued_message(&mut self, _index: usize) -> Result<(), String> {
            Ok(())
        }
        fn total_tokens(&self) -> u64 {
            0
        }
    }

    #[test]
    fn arguments_accept_only_an_optional_clear() {
        assert_eq!(parse_args(None), Some(HistoryRequest::Show));
        assert_eq!(parse_args(Some("  CLEAR ")), Some(HistoryRequest::Clear));
        assert_eq!(parse_args(Some("all")), None);
        assert_eq!(parse_args(Some("clear now")), None);
    }

    #[test]
    fn entries_are_shown_on_one_line_and_cut_at_the_preview_length() {
        assert_eq!(
            preview("first line\n  second   line"),
            "first line second line"
        );
        let long = "x".repeat(MAX_PREVIEW_CHARS + 20);
        let shown = preview(&long);
        assert_eq!(shown.chars().count(), MAX_PREVIEW_CHARS + 1);
        assert!(shown.ends_with('…'));
    }

    #[test]
    fn a_session_lists_and_clears_only_its_own_prompts() {
        let _cleared = crate::composer_history::clear_session_history("history-test-session")
            .expect("clear at start");
        let _cleared = crate::composer_history::clear_session_history("other-history-session")
            .expect("clear at start");
        let request = Some(HistoryRequest::Show);
        assert_eq!(
            run_history(None, request, &English).expect("no session"),
            "No active session: there is no prompt history to show."
        );
        let session = || Session(Some("history-test-session".to_string()));
        assert_eq!(
            run_history(session().session_id(), request, &English).expect("empty"),
            "No prompts in this session's history yet."
        );
        assert!(crate::composer_history::record_session_entry(
            "history-test-session",
            "first prompt"
        ));
        assert!(crate::composer_history::record_session_entry(
            "history-test-session",
            "second prompt"
        ));
        assert!(crate::composer_history::record_session_entry(
            "other-history-session",
            "not mine"
        ));
        assert_eq!(
            run_history(session().session_id(), request, &English).expect("listed"),
            "Prompt history of this session (2):\n1. first prompt\n2. second prompt"
        );
        assert_eq!(
            run_history(
                session().session_id(),
                Some(HistoryRequest::Clear),
                &English
            )
            .expect("cleared"),
            "Cleared this session's prompt history."
        );
        assert_eq!(
            run_history(
                session().session_id(),
                Some(HistoryRequest::Clear),
                &English
            )
            .expect("already clear"),
            "This session has no prompt history to clear."
        );
        assert!(
            crate::composer_history::load_session_history("other-history-session")
                .iter()
                .any(|entry| entry == "not mine")
        );
        assert_eq!(
            run_history(session().session_id(), None, &English),
            Err("Usage: /history [clear]".to_string())
        );
    }
}
