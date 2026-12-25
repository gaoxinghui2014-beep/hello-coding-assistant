use std::fs::OpenOptions;
use std::io::Write;
use std::path::Path;
use std::sync::Arc;

use coding_assistant_hermes_evolution as evolution;
use evolution::observe::{Observation, SnapshotBudget};
use serde_json::Value;

use crate::state::AppState;

const MAX_ERROR_CHARS: usize = 400;
const MAX_ERROR_BODY_CHARS: usize = 300;

/// What a relayed request looked like before it left the machine.
pub struct Prepared {
    /// The session key: a digest of the system prompt and the tool catalog.
    pub session: String,
    /// `chat` or `messages`.
    pub wire: &'static str,
    /// The model on the wire.
    pub model: String,
    /// The request as the caller sent it.
    pub body: Arc<Value>,
    /// The request with the injection, when one was added.
    pub injected_body: Option<Value>,
    /// The skills in the injection, as `category/name`.
    pub skills: Vec<String>,
    /// Whether the caller asked for a streamed answer.
    pub stream: bool,
}

/// What the provider answered.
pub struct RelayOutcome {
    /// The HTTP status; 0 when the request never got a response.
    pub status: u16,
    /// Whether the reply was an event stream.
    pub streamed: bool,
    /// The reply bytes, or the start of a long stream.
    pub bytes: Vec<u8>,
    /// Why the reply is incomplete.
    pub failure: Option<String>,
    /// The provider host.
    pub host: String,
}

/// Record an outcome on a blocking thread, so the relay never waits for the disk.
pub fn submit(state: &Arc<AppState>, prepared: Arc<Prepared>, outcome: RelayOutcome) {
    let state = Arc::clone(state);
    tokio::task::spawn_blocking(move || {
        if let Err(error) = record(&state, &prepared, &outcome) {
            eprintln!(
                "hermes-agent-server: could not record the request of session {}: {error}",
                prepared.session
            );
        }
    });
}

/// Append the observation of one request to its session's files.
pub fn record(
    state: &AppState,
    prepared: &Prepared,
    outcome: &RelayOutcome,
) -> std::io::Result<()> {
    let notes = evolution::observe::read_response(prepared.wire, &outcome.bytes, outcome.streamed);
    let error = describe_failure(outcome, &notes.reply_excerpt);
    let observation = Observation {
        at: evolution::now_rfc3339(),
        session: prepared.session.clone(),
        wire: prepared.wire.to_string(),
        model: prepared.model.clone(),
        upstream_host: outcome.host.clone(),
        stream: outcome.streamed,
        status: outcome.status,
        tool_calls: notes.tool_calls,
        finish_reason: notes.finish_reason,
        reply_excerpt: notes.reply_excerpt,
        error,
        usage: notes.usage,
    };
    let conversation = evolution::observe::render_conversation(
        prepared.wire,
        &prepared.body,
        &SnapshotBudget::default(),
    );
    let dir = state.store.observations_dir();
    std::fs::create_dir_all(&dir)?;
    let mut line = serde_json::to_vec(&observation).map_err(std::io::Error::other)?;
    line.push(b'\n');
    OpenOptions::new()
        .create(true)
        .append(true)
        .open(session_file(&dir, &prepared.session, "jsonl"))?
        .write_all(&line)?;
    evolution::write_atomic(
        &session_file(&dir, &prepared.session, "conversation.txt"),
        &conversation,
    )?;
    if !prepared.skills.is_empty() {
        count_injections(&state.store.skills_dir(), &prepared.skills)?;
    }
    Ok(())
}

/// Why a request did not end well, or `None` when it did.
fn describe_failure(outcome: &RelayOutcome, reply_excerpt: &str) -> Option<String> {
    if let Some(failure) = &outcome.failure {
        return Some(crate::excerpt(
            &evolution::redact::redact_sensitive_text(failure),
            MAX_ERROR_CHARS,
        ));
    }
    (outcome.status >= 400).then(|| {
        let text = if outcome.streamed {
            reply_excerpt.to_string()
        } else {
            String::from_utf8_lossy(&outcome.bytes).into_owned()
        };
        format!(
            "HTTP {}: {}",
            outcome.status,
            crate::excerpt(
                &evolution::redact::redact_sensitive_text(&text),
                MAX_ERROR_BODY_CHARS
            )
        )
    })
}

fn count_injections(skills_dir: &Path, skills: &[String]) -> std::io::Result<()> {
    crate::with_store_lock(|| {
        let mut ledger = evolution::usage::load(skills_dir).map_err(std::io::Error::other)?;
        let now = evolution::now_rfc3339();
        for key in skills {
            if let Some((category, name)) = key.split_once('/') {
                evolution::usage::bump_use(&mut ledger, category, name, &now);
            }
        }
        evolution::usage::save(skills_dir, &ledger).map_err(std::io::Error::other)
    })
}

/// `observations/<session>.<extension>`.
#[must_use]
pub fn session_file(dir: &Path, session: &str, extension: &str) -> std::path::PathBuf {
    dir.join(format!("{session}.{extension}"))
}

#[cfg(test)]
mod tests {
    use evolution::{EvolutionStore, memory::MemoryTarget, skill, usage};

    use super::*;

    fn new_state(dir: &std::path::Path) -> AppState {
        AppState::new(
            EvolutionStore::new(dir),
            "127.0.0.1:8001".parse().expect("address"),
            None,
            crate::serve::http_client().expect("client"),
            crate::settings::Settings::default(),
        )
    }

    fn prepared(session: &str, body: Value, skills: &[&str]) -> Prepared {
        Prepared {
            session: session.to_string(),
            wire: evolution::observe::WIRE_CHAT,
            model: "m".to_string(),
            stream: false,
            body: Arc::new(body),
            injected_body: None,
            skills: skills.iter().map(|skill| skill.to_string()).collect(),
        }
    }

    fn ok_reply(content: &str) -> RelayOutcome {
        RelayOutcome {
            status: 200,
            streamed: false,
            bytes: serde_json::json!({"choices": [{"message": {"role": "assistant", "content": content}, "finish_reason": "stop"}], "usage": {"total_tokens": 9}})
                .to_string()
                .into_bytes(),
            failure: None,
            host: "api.example.com:443".to_string(),
        }
    }

    #[test]
    fn a_request_is_appended_to_its_session_log_and_its_conversation_kept() {
        let dir = tempfile::tempdir().expect("tempdir");
        let state = new_state(dir.path());
        let body = serde_json::json!({"model": "m", "messages": [
            {"role": "system", "content": "Be brief."},
            {"role": "user", "content": "fix it api_key = \"sk-abcdefghijklmnopqrstuvwxyz0123456789\""}
        ]});
        let prepared = prepared("0123456789abcdef", body, &[]);
        record(&state, &prepared, &ok_reply("Done.")).expect("record");
        record(&state, &prepared, &ok_reply("Again.")).expect("record");
        let observations = state.store.observations_dir();
        let log = std::fs::read_to_string(session_file(&observations, "0123456789abcdef", "jsonl"))
            .expect("log");
        let lines = log.lines().collect::<Vec<_>>();
        assert_eq!(lines.len(), 2);
        let first: Value = serde_json::from_str(lines[0]).expect("observation");
        assert_eq!(first["status"], 200);
        assert_eq!(first["reply_excerpt"], "Done.");
        assert_eq!(first["finish_reason"], "stop");
        assert_eq!(first["usage"]["total_tokens"], 9);
        assert_eq!(first["wire"], "chat");
        assert_eq!(first["upstream_host"], "api.example.com:443");
        assert_eq!(first["model"], "m");
        assert_eq!(first["session"], "0123456789abcdef");
        assert_eq!(first["stream"], false);
        assert!(first.get("error").is_none(), "{first}");
        let conversation = std::fs::read_to_string(session_file(
            &observations,
            "0123456789abcdef",
            "conversation.txt",
        ))
        .expect("conversation");
        assert!(
            conversation.contains("[user] fix it api_key=[REDACTED]"),
            "{conversation}"
        );
        assert!(!conversation.contains("sk-abcdef"), "{conversation}");
    }

    #[test]
    fn failures_and_error_replies_are_described_without_their_secrets() {
        let dir = tempfile::tempdir().expect("tempdir");
        let state = new_state(dir.path());
        let prepared = prepared("0123456789abcdef", serde_json::json!({"messages": []}), &[]);
        record(
            &state,
            &prepared,
            &RelayOutcome {
                status: 0,
                streamed: false,
                bytes: Vec::new(),
                failure: Some("error sending request for url (https://user:secret@api.example.com/v1): connection refused".to_string()),
                host: "api.example.com:443".to_string(),
            },
        )
        .expect("record");
        record(
            &state,
            &prepared,
            &RelayOutcome {
                status: 429,
                streamed: false,
                bytes: br#"{"error": {"message": "rate limited, token = abcdefghijklmnopqrstuvwxyz", "type": "rate_limit"}}"#.to_vec(),
                failure: None,
                host: "api.example.com:443".to_string(),
            },
        )
        .expect("record");
        let observations: Vec<Value> = std::fs::read_to_string(session_file(
            &state.store.observations_dir(),
            "0123456789abcdef",
            "jsonl",
        ))
        .expect("log")
        .lines()
        .map(|line| serde_json::from_str(line).expect("observation"))
        .collect();
        assert_eq!(observations[0]["status"], 0);
        let error = observations[0]["error"].as_str().expect("error text");
        assert!(
            error.contains("connection refused") && !error.contains("secret"),
            "{error}"
        );
        assert_eq!(observations[1]["status"], 429);
        let error = observations[1]["error"].as_str().expect("error text");
        assert!(
            error.starts_with("HTTP 429: ") && !error.contains("abcdefghijklmnopqrstuvwxyz"),
            "{error}"
        );
    }

    #[test]
    fn injected_skills_are_counted() {
        let dir = tempfile::tempdir().expect("tempdir");
        let state = new_state(dir.path());
        let skills_dir = state.store.skills_dir();
        skill::create_skill(
            &skills_dir,
            "testing",
            "fix-flaky-test",
            "d",
            "1. Run it twice.",
        )
        .expect("skill");
        evolution::memory::add(
            &state.store.memory_dir(),
            MemoryTarget::Memory,
            "Prefer focused tests.",
        )
        .expect("note");
        let prepared = prepared(
            "0123456789abcdef",
            serde_json::json!({"messages": [{"role": "user", "content": "the flaky test fails"}]}),
            &["testing/fix-flaky-test"],
        );
        record(&state, &prepared, &ok_reply("Done.")).expect("record");
        record(&state, &prepared, &ok_reply("Done.")).expect("record");
        let ledger = usage::load(&skills_dir).expect("ledger");
        assert_eq!(ledger["testing/fix-flaky-test"].use_count, 2);
        assert!(ledger["testing/fix-flaky-test"].last_used_at.is_some());
    }
}
