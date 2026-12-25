use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use axum::http::header;
use chrono::{DateTime, SecondsFormat, Utc};
use coding_assistant_hermes_evolution as evolution;
use evolution::distill::DistillReport;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::state::AppState;

/// The file under `state/` that describes the last distillation.
pub const LAST_DISTILLATION_FILE: &str = "last_distillation.json";
/// The most sessions one distillation reads.
pub const MAX_SESSIONS: usize = 8;
/// The most characters kept of one session's conversation.
pub const MAX_SESSION_CHARS: usize = 24_000;
/// The most characters of conversation one distillation reads.
pub const MAX_MATERIAL_CHARS: usize = 90_000;
const DISTILL_TIMEOUT: Duration = Duration::from_secs(180);
const MAX_ANSWER_CHARS: usize = 4_096;
const MAX_ERROR_CHARS: usize = 400;

/// How one distillation went.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DistillRecord {
    /// When it started.
    pub at: String,
    /// Whether the model's answer was applied.
    pub ok: bool,
    /// `timer` or `api`.
    pub trigger: String,
    /// Conversations written after this were not covered yet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub through: Option<String>,
    /// The sessions that were read.
    pub sessions: Vec<String>,
    /// Why nothing was done, when nothing was done.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skipped: Option<String>,
    /// What the store gained.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub report: Option<DistillReport>,
    /// Why it failed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// The model that was asked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// What the distillation cost, as the provider counted it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usage: Option<Value>,
}

impl DistillRecord {
    fn failed(mut self, error: &str) -> Self {
        self.error = Some(crate::excerpt(error, MAX_ERROR_CHARS));
        self
    }
}

/// Where the record of the last distillation is kept.
#[must_use]
pub fn record_path(store: &evolution::EvolutionStore) -> PathBuf {
    store.state_dir().join(LAST_DISTILLATION_FILE)
}

/// The last distillation that was written down, if any.
#[must_use]
pub fn last_record(store: &evolution::EvolutionStore) -> Option<DistillRecord> {
    let text = std::fs::read_to_string(record_path(store)).ok()?;
    serde_json::from_str(&text).ok()
}

struct Material {
    sessions: Vec<String>,
    text: String,
    newest: Option<SystemTime>,
}

impl Material {
    fn is_empty(&self) -> bool {
        self.sessions.is_empty()
    }

    /// The record's `through`: the time of the newest conversation that was
    /// read, exact to the file system's own clock tick.
    fn through(&self) -> Option<String> {
        self.newest.map(|newest| {
            DateTime::<Utc>::from(newest).to_rfc3339_opts(SecondsFormat::AutoSi, true)
        })
    }
}

fn tail(text: &str, limit: usize) -> String {
    let total = text.chars().count();
    if total <= limit {
        return text.to_string();
    }
    let mut kept: String = text.chars().skip(total - limit).collect();
    kept.insert_str(0, "…\n");
    kept
}

/// The conversations written after `through`, newest first, within the budget.
fn gather(store: &evolution::EvolutionStore, through: Option<SystemTime>) -> Material {
    let dir = store.observations_dir();
    let mut files: Vec<(SystemTime, PathBuf, String)> = Vec::new();
    for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
        let path = entry.path();
        let Some(name) = path
            .file_name()
            .and_then(|name| name.to_str())
            .and_then(|name| name.strip_suffix(".conversation.txt"))
            .map(str::to_string)
        else {
            continue;
        };
        let Ok(modified) = entry.metadata().and_then(|meta| meta.modified()) else {
            continue;
        };
        if through.is_some_and(|through| modified <= through) {
            continue;
        }
        files.push((modified, path, name));
    }
    files.sort_by(|left, right| right.0.cmp(&left.0).then_with(|| right.2.cmp(&left.2)));
    let mut material = Material {
        sessions: Vec::new(),
        text: String::new(),
        newest: None,
    };
    for (modified, path, name) in files {
        if material.sessions.len() >= MAX_SESSIONS {
            break;
        }
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let text = tail(&text, MAX_SESSION_CHARS);
        if text.trim().is_empty() {
            continue;
        }
        let section = format!("## Session {name}\n\n{text}\n\n");
        if material.text.chars().count() + section.chars().count() > MAX_MATERIAL_CHARS {
            break;
        }
        material.text.push_str(&section);
        material.sessions.push(name);
        material.newest = Some(match material.newest {
            Some(newest) if newest > modified => newest,
            _ => modified,
        });
    }
    material
}

/// The request that asks a model to distil `material`.
#[must_use]
pub fn distill_request(wire: &str, model: &str, material: &str, knowledge: &str) -> Value {
    let instructions = format!(
        "{}\n\n{knowledge}",
        evolution::distill::DISTILL_INSTRUCTIONS
    );
    match wire {
        evolution::observe::WIRE_MESSAGES => json!({
            "model": model,
            "max_tokens": 4096,
            "stream": false,
            "system": [{ "type": "text", "text": instructions }],
            "messages": [{ "role": "user", "content": material }],
        }),
        _ => json!({
            "model": model,
            "stream": false,
            "messages": [
                { "role": "system", "content": instructions },
                { "role": "user", "content": material }
            ],
        }),
    }
}

/// The text a model answered, on either wire.
pub fn reply_text(wire: &str, body: &[u8]) -> Result<String, String> {
    let value: Value =
        serde_json::from_slice(body).map_err(|error| format!("the answer is not JSON: {error}"))?;
    let text = match wire {
        evolution::observe::WIRE_MESSAGES => value.get("content").map(evolution::observe::text_of),
        _ => value
            .pointer("/choices/0/message/content")
            .map(evolution::observe::text_of),
    }
    .unwrap_or_default();
    if text.trim().is_empty() {
        let shown = evolution::redact::redact_sensitive_text(&String::from_utf8_lossy(body));
        return Err(format!(
            "the model returned no text: {}",
            crate::excerpt(&shown, MAX_ERROR_CHARS)
        ));
    }
    Ok(text)
}

struct Distilling<'a> {
    state: &'a AppState,
}

impl Drop for Distilling<'_> {
    fn drop(&mut self) {
        self.state.end_distillation();
    }
}

/// Distil what has been observed since the last distillation into memory
/// notes and skills, using the endpoint of the most recent model request.
/// One distillation runs at a time.
pub async fn distill(state: &Arc<AppState>, trigger: &str) -> DistillRecord {
    let _serial = state.distill.lock().await;
    let _flag = Distilling { state };
    let mut record = DistillRecord {
        at: evolution::now_rfc3339(),
        trigger: trigger.to_string(),
        ..DistillRecord::default()
    };
    let Some(upstream) = state.last_upstream() else {
        return finish(state, record.failed("no model request has passed through the relay yet, so there is no endpoint to distil with"));
    };
    let previous_through = last_record(&state.store).and_then(|record| record.through);
    let through = previous_through
        .as_deref()
        .and_then(|through| DateTime::parse_from_rfc3339(through).ok())
        .map(|through| through.with_timezone(&Utc).into());
    let store = state.store.clone();
    let material = match tokio::task::spawn_blocking(move || gather(&store, through)).await {
        Ok(material) => material,
        Err(error) => {
            return finish(
                state,
                record.failed(&format!("could not read the observations: {error}")),
            );
        }
    };
    let covered = material.through().or_else(|| previous_through.clone());
    record.through = previous_through;
    if material.is_empty() {
        record.skipped = Some("nothing has been observed since the last distillation".to_string());
        return finish(state, record);
    }
    record.sessions = material.sessions;
    let model = state
        .settings()
        .distill_model
        .unwrap_or_else(|| upstream.model.clone());
    let knowledge = evolution::distill::current_knowledge(state.store.root());
    let body = distill_request(&upstream.wire, &model, &material.text, &knowledge);
    let mut headers = upstream.headers.clone();
    headers.remove(header::ACCEPT);
    headers.remove(header::CONTENT_TYPE);
    headers.remove(crate::relay::RELAYED_HEADER);
    let host = crate::relay::host_of(&upstream.url);
    let send = state
        .client
        .post(&upstream.url)
        .headers(headers)
        .header(header::ACCEPT, "application/json")
        .timeout(DISTILL_TIMEOUT)
        .json(&body)
        .send()
        .await;
    let response = match send {
        Ok(response) => response,
        Err(error) => {
            return finish(
                state,
                record.failed(&format!(
                    "the distillation request to {host} failed: {}",
                    evolution::redact::redact_sensitive_text(&error.to_string())
                )),
            );
        }
    };
    let status = response.status();
    let bytes = match response.bytes().await {
        Ok(bytes) => bytes,
        Err(error) => {
            return finish(
                state,
                record.failed(&format!(
                    "the distillation answer from {host} was cut short: {error}"
                )),
            );
        }
    };
    if !status.is_success() {
        let shown = evolution::redact::redact_sensitive_text(&String::from_utf8_lossy(&bytes));
        return finish(
            state,
            record.failed(&format!(
                "the model answered HTTP {status}: {}",
                crate::excerpt(&shown, MAX_ERROR_CHARS)
            )),
        );
    }
    record.usage = serde_json::from_slice::<Value>(&bytes)
        .ok()
        .and_then(|value| value.get("usage").cloned());
    let answer = match reply_text(&upstream.wire, &bytes) {
        Ok(answer) => answer,
        Err(error) => return finish(state, record.failed(&error)),
    };
    let output = match evolution::distill::parse_distill_output(&answer) {
        Ok(output) => output,
        Err(error) => {
            return finish(
                state,
                record.failed(&format!(
                    "the model's answer was not a distillation: {error}; it started: {}",
                    crate::excerpt(&answer, MAX_ANSWER_CHARS)
                )),
            );
        }
    };
    let root = state.store.root().to_path_buf();
    let now = evolution::now_rfc3339();
    let applied = tokio::task::spawn_blocking(move || {
        crate::with_store_lock(|| evolution::distill::apply_distillation(&root, &output, &now))
    })
    .await;
    match applied {
        Ok(report) => record.report = Some(report),
        Err(error) => {
            return finish(
                state,
                record.failed(&format!("could not apply the distillation: {error}")),
            );
        }
    }
    record.model = Some(model);
    record.through = covered;
    finish(state, record)
}

/// Write the record down, and forget observations that are too old.
fn finish(state: &AppState, mut record: DistillRecord) -> DistillRecord {
    record.ok = record.error.is_none();
    let text = serde_json::to_string_pretty(&record).expect("a distillation record serializes");
    if let Err(error) = evolution::write_atomic(&record_path(&state.store), &text) {
        eprintln!("hermes-agent-server: could not write the distillation record: {error}");
    }
    if record.ok {
        prune(state);
    }
    record
}

/// Forget the sessions nobody has talked to for longer than the retention.
pub fn prune(state: &AppState) {
    let retention = state.settings().observation_retention_days;
    if let Some(cutoff) = SystemTime::now().checked_sub(Duration::from_secs(retention * 86_400)) {
        prune_before(state, cutoff);
    }
}

/// Forget every session whose last request is older than `cutoff`.
pub fn prune_before(state: &AppState, cutoff: SystemTime) {
    let dir = state.store.observations_dir();
    for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        let Some(session) = name.strip_suffix(".conversation.txt") else {
            continue;
        };
        let Ok(modified) = entry.metadata().and_then(|meta| meta.modified()) else {
            continue;
        };
        if modified < cutoff && crate::state::is_session_key(session) {
            let _unused =
                std::fs::remove_file(crate::observe_store::session_file(&dir, session, "jsonl"));
            let _unused = std::fs::remove_file(&path);
            state.forget_session(session);
        }
    }
}

/// Distil in the background, each time the interval has passed.
pub async fn run_loop(state: Arc<AppState>) {
    loop {
        let settings = state.settings();
        tokio::time::sleep(Duration::from_secs(settings.evolve_interval_s)).await;
        if !state.settings().evolve_enabled {
            continue;
        }
        let record = distill(&state, "timer").await;
        if let Some(error) = &record.error {
            eprintln!("hermes-agent-server: background distillation failed: {error}");
        }
    }
}

/// Start a distillation in the background; a second one is refused while the
/// first runs.
pub fn spawn(state: &Arc<AppState>) -> bool {
    if !state.begin_distillation() {
        return false;
    }
    let state = Arc::clone(state);
    tokio::spawn(async move {
        let record = distill(&state, "api").await;
        if let Some(error) = &record.error {
            eprintln!("hermes-agent-server: distillation failed: {error}");
        }
    });
    true
}

#[cfg(test)]
mod tests {
    use coding_assistant_hermes_evolution::EvolutionStore;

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

    fn observe(store: &EvolutionStore, session: &str, text: &str) {
        evolution::write_atomic(
            &crate::observe_store::session_file(
                &store.observations_dir(),
                session,
                "conversation.txt",
            ),
            text,
        )
        .expect("conversation");
    }

    #[tokio::test]
    async fn a_distillation_without_an_endpoint_reports_why() {
        let dir = tempfile::tempdir().expect("tempdir");
        let state = Arc::new(new_state(dir.path()));
        let record = distill(&state, "api").await;
        assert!(!record.ok);
        assert!(
            record
                .error
                .as_deref()
                .expect("error")
                .contains("no model request"),
            "{record:?}"
        );
        assert_eq!(last_record(&state.store), Some(record));
        assert!(!state.distilling());
    }

    #[test]
    fn material_covers_what_is_new_and_leaves_the_rest() {
        let dir = tempfile::tempdir().expect("tempdir");
        let state = new_state(dir.path());
        observe(&state.store, "0123456789abcdef", "[user] first\n");
        observe(&state.store, "1111111111111111", "[user] second\n");
        std::fs::write(
            state.store.observations_dir().join("notes.txt"),
            "not a conversation",
        )
        .expect("file");
        let all = gather(&state.store, None);
        assert_eq!(all.sessions, ["1111111111111111", "0123456789abcdef"]);
        assert!(
            all.text
                .starts_with("## Session 1111111111111111\n\n[user] second\n\n"),
            "{}",
            all.text
        );
        assert!(
            all.text
                .contains("## Session 0123456789abcdef\n\n[user] first\n")
        );
        assert!(!all.text.contains("not a conversation"));
        let through = std::fs::metadata(crate::observe_store::session_file(
            &state.store.observations_dir(),
            "0123456789abcdef",
            "conversation.txt",
        ))
        .and_then(|meta| meta.modified())
        .ok();
        let newer = gather(&state.store, through);
        assert_eq!(newer.sessions, ["1111111111111111"]);
        assert!(newer.text.contains("[user] second") && !newer.text.contains("first"));
    }

    #[test]
    fn pruning_forgets_old_sessions_and_keeps_newer_ones() {
        let dir = tempfile::tempdir().expect("tempdir");
        let state = new_state(dir.path());
        observe(&state.store, "0123456789abcdef", "old");
        observe(&state.store, "1111111111111111", "new");
        let old_log = crate::observe_store::session_file(
            &state.store.observations_dir(),
            "0123456789abcdef",
            "jsonl",
        );
        std::fs::write(&old_log, "{}\n").expect("log");
        std::fs::write(state.store.observations_dir().join("notes.txt"), "kept").expect("file");
        state.freeze(
            "0123456789abcdef",
            crate::state::FrozenInjection {
                block: "NOTES".to_string(),
                skills: Vec::new(),
                created_at: evolution::now_rfc3339(),
            },
        );
        prune_before(&state, SystemTime::now() - Duration::from_secs(3_600));
        assert!(state.frozen("0123456789abcdef").is_some());
        let dir = state.store.observations_dir();
        assert!(dir.join("0123456789abcdef.conversation.txt").exists());
        prune_before(&state, SystemTime::now() + Duration::from_secs(60));
        assert!(state.frozen("0123456789abcdef").is_none());
        assert!(!dir.join("0123456789abcdef.conversation.txt").exists());
        assert!(!dir.join("0123456789abcdef.jsonl").exists());
        assert!(!dir.join("1111111111111111.conversation.txt").exists());
        assert_eq!(
            std::fs::read_to_string(dir.join("notes.txt")).expect("kept"),
            "kept"
        );
    }

    #[test]
    fn requests_follow_the_wire_and_answers_are_read() {
        let chat = distill_request("chat", "m", "MATERIAL", "KNOWN");
        assert_eq!(chat["stream"], false);
        assert_eq!(chat["messages"][0]["role"], "system");
        assert!(
            chat["messages"][0]["content"]
                .as_str()
                .expect("system")
                .ends_with("KNOWN")
        );
        assert_eq!(chat["messages"][1]["content"], "MATERIAL");
        let messages = distill_request("messages", "m", "MATERIAL", "KNOWN");
        assert_eq!(messages["max_tokens"], 4096);
        assert_eq!(messages["system"][0]["type"], "text");
        assert_eq!(messages["messages"][0]["content"], "MATERIAL");
        let chat_answer = br#"{"choices":[{"message":{"content":"{\"memory\":[]}"}}],"usage":{"total_tokens":3}}"#;
        assert_eq!(
            reply_text("chat", chat_answer).expect("text"),
            "{\"memory\":[]}"
        );
        let messages_answer = br#"{"content":[{"type":"text","text":"done"}]}"#;
        assert_eq!(
            reply_text("messages", messages_answer).expect("text"),
            "done"
        );
        assert!(reply_text("chat", b"not json").is_err());
        assert!(
            reply_text("chat", br#"{"choices":[]}"#)
                .expect_err("empty")
                .contains("no text")
        );
    }

    #[test]
    fn the_tail_keeps_the_end_of_a_long_conversation() {
        assert_eq!(tail("short", 100), "short");
        let cut = tail("head\nmiddle\nend", 8);
        assert!(cut.starts_with("…\n") && cut.ends_with("end"), "{cut}");
    }
}
