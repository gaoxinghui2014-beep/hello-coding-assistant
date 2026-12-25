use std::sync::Arc;

use axum::extract::{Path, Query, RawQuery, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use coding_assistant_hermes_evolution as evolution;
use evolution::memory::MemoryTarget;
use evolution::skill::skill_key;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::state::AppState;

/// The routes under `/hermes` that show and edit the store.
pub fn router() -> Router<Arc<AppState>> {
    Router::new()
        .route("/hermes/health", get(health))
        .route("/hermes/settings", get(show_settings).post(change_settings))
        .route("/hermes/skills", get(list_skills))
        .route(
            "/hermes/skills/{category}/{name}",
            get(show_skill).delete(remove_skill),
        )
        .route(
            "/hermes/memory",
            get(show_memory).post(change_memory).delete(clear_memory),
        )
        .route("/hermes/evolve", post(evolve))
        .route(
            "/hermes/observations",
            get(list_observations).delete(clear_observations),
        )
}

async fn blocking<T, F>(state: Arc<AppState>, work: F) -> Result<T, axum::response::Response>
where
    F: FnOnce(&AppState) -> T + Send + 'static,
    T: Send + 'static,
{
    tokio::task::spawn_blocking(move || work(&state))
        .await
        .map_err(|error| {
            crate::json_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                &json!({ "error": format!("the store did not answer: {error}") }),
            )
        })
}

/// What the server is and what it holds.
#[must_use]
pub fn health_snapshot(state: &AppState) -> Value {
    let skills = evolution::skill::list_skills(&state.store.skills_dir()).unwrap_or_default();
    let ledger = evolution::usage::load(&state.store.skills_dir()).unwrap_or_default();
    let active = skills
        .iter()
        .filter(|skill| {
            ledger
                .get(&skill_key(&skill.meta.category, &skill.meta.name))
                .is_none_or(|usage| usage.state != evolution::usage::SkillState::Archived)
        })
        .count();
    json!({
        "status": "ok",
        "version": crate::VERSION,
        "uptime_s": state.started.elapsed().as_secs(),
        "listen": state.listen().to_string(),
        "data_dir": state.store.root().display().to_string(),
        "upstream": state.upstream,
        "requests_relayed": state.relayed(),
        "settings": state.settings(),
        "memory": {
            "memory": memory_view(state, MemoryTarget::Memory),
            "user": memory_view(state, MemoryTarget::User),
        },
        "skills": skills.len(),
        "skills_active": active,
        "sessions": count_sessions(state),
        "last_distillation": crate::evolve::last_record(&state.store).map(|record| serde_json::to_value(record).expect("a record serializes")),
        "distillation_ready": state.last_upstream().is_some(),
        "distillation_running": state.distilling(),
    })
}

fn memory_view(state: &AppState, target: MemoryTarget) -> Value {
    let file = evolution::memory::load(&state.store.memory_dir(), target);
    let mut view = json!({ "file": target.file_name(), "label": target.label(), "limit": target.char_limit() });
    match file {
        Ok(file) => {
            view["chars_in_use"] = json!(file.chars_in_use());
            view["entries"] = json!(file.entries);
        }
        Err(error) => view["error"] = json!(error.to_string()),
    }
    view
}

fn count_sessions(state: &AppState) -> usize {
    std::fs::read_dir(state.store.observations_dir())
        .map(|entries| {
            entries
                .flatten()
                .filter(|entry| {
                    entry
                        .file_name()
                        .to_str()
                        .is_some_and(|name| name.ends_with(".conversation.txt"))
                })
                .count()
        })
        .unwrap_or(0)
}

async fn health(State(state): State<Arc<AppState>>) -> axum::Json<Value> {
    let snapshot = blocking(state, health_snapshot)
        .await
        .expect("a snapshot is built");
    Json(snapshot)
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
struct SettingsPatch {
    memory_inject: Option<bool>,
    skills_inject: Option<bool>,
    evolve_enabled: Option<bool>,
    evolve_interval_s: Option<u64>,
    distill_model: Option<String>,
    observation_retention_days: Option<u64>,
}

fn patched(
    current: &crate::settings::Settings,
    patch: &SettingsPatch,
) -> crate::settings::Settings {
    crate::settings::Settings {
        memory_inject: patch.memory_inject.unwrap_or(current.memory_inject),
        skills_inject: patch.skills_inject.unwrap_or(current.skills_inject),
        evolve_enabled: patch.evolve_enabled.unwrap_or(current.evolve_enabled),
        evolve_interval_s: patch.evolve_interval_s.unwrap_or(current.evolve_interval_s),
        distill_model: patch
            .distill_model
            .clone()
            .or_else(|| current.distill_model.clone()),
        observation_retention_days: patch
            .observation_retention_days
            .unwrap_or(current.observation_retention_days),
    }
    .normalized()
}

async fn show_settings(State(state): State<Arc<AppState>>) -> axum::Json<Value> {
    Json(serde_json::to_value(state.settings()).expect("settings serialize"))
}

async fn change_settings(
    State(state): State<Arc<AppState>>,
    Json(patch): Json<SettingsPatch>,
) -> axum::response::Response {
    match blocking(state, move |state| {
        let next = patched(&state.settings(), &patch);
        next.save(&state.store)?;
        state.reload_settings();
        Ok::<_, String>(next)
    })
    .await
    .expect("a task completes")
    {
        Ok(settings) => crate::json_response(
            StatusCode::OK,
            &serde_json::to_value(settings).expect("settings serialize"),
        ),
        Err(error) => crate::json_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            &json!({ "error": error }),
        ),
    }
}

fn skills_view(state: &AppState) -> Vec<Value> {
    let skills = evolution::skill::list_skills(&state.store.skills_dir()).unwrap_or_default();
    let ledger = evolution::usage::load(&state.store.skills_dir()).unwrap_or_default();
    skills
        .iter()
        .map(|skill| {
            let usage = ledger.get(&skill_key(&skill.meta.category, &skill.meta.name));
            json!({
                "category": skill.meta.category,
                "name": skill.meta.name,
                "description": skill.meta.description,
                "version": skill.meta.version,
                "use_count": usage.map_or(0, |usage| usage.use_count),
                "state": usage.map_or(evolution::usage::SkillState::Active, |usage| usage.state),
                "pinned": usage.is_some_and(|usage| usage.pinned),
                "agent_created": usage.is_some_and(|usage| usage.agent_created),
                "last_used_at": usage.and_then(|usage| usage.last_used_at.clone()),
            })
        })
        .collect()
}

async fn list_skills(State(state): State<Arc<AppState>>) -> axum::Json<Value> {
    let skills = blocking(state, skills_view).await.expect("a list is built");
    Json(json!({ "skills": skills }))
}

async fn show_skill(
    State(state): State<Arc<AppState>>,
    Path((category, name)): Path<(String, String)>,
) -> axum::response::Response {
    let skill_root = state.store.skills_dir();
    let found = blocking(state, move |state| {
        evolution::skill::load_skill(&state.store.skills_dir(), &category, &name)
    })
    .await
    .expect("a task completes");
    match found {
        Ok(skill) => {
            let text = std::fs::read_to_string(
                evolution::skill::skill_dir(&skill_root, &skill.meta.category, &skill.meta.name)
                    .join(evolution::skill::SKILL_FILE),
            )
            .unwrap_or_else(|_| evolution::skill::render_skill(&skill));
            crate::json_response(
                StatusCode::OK,
                &json!({ "meta": skill.meta, "body": skill.body, "text": text }),
            )
        }
        Err(error) => store_error(error),
    }
}

async fn remove_skill(
    State(state): State<Arc<AppState>>,
    Path((category, name)): Path<(String, String)>,
) -> axum::response::Response {
    let removed = blocking(state, move |state| {
        let deleted = evolution::skill::delete_skill(&state.store.skills_dir(), &category, &name)?;
        crate::with_store_lock(|| {
            let mut ledger = evolution::usage::load(&state.store.skills_dir()).map_err(store_io)?;
            evolution::usage::forget(&mut ledger, &category, &name);
            evolution::usage::save(&state.store.skills_dir(), &ledger).map_err(store_io)
        })?;
        Ok::<_, evolution::skill::SkillError>(deleted)
    })
    .await
    .expect("a task completes");
    match removed {
        Ok(deleted) => crate::json_response(StatusCode::OK, &json!({ "deleted": deleted })),
        Err(error) => store_error(error),
    }
}

fn store_io(error: evolution::usage::UsageError) -> evolution::skill::SkillError {
    evolution::skill::SkillError::Io {
        action: "write",
        path: error.path.clone(),
        source: std::io::Error::other(error),
    }
}

fn store_error(error: evolution::skill::SkillError) -> axum::response::Response {
    use evolution::skill::SkillError;
    let status = match &error {
        SkillError::NotFound(_) => StatusCode::NOT_FOUND,
        SkillError::Io {
            action: "read",
            source,
            ..
        } if source.kind() == std::io::ErrorKind::NotFound => StatusCode::NOT_FOUND,
        _ => StatusCode::BAD_REQUEST,
    };
    crate::json_response(status, &json!({ "error": error.to_string() }))
}

#[derive(Debug, Deserialize)]
struct MemoryQuery {
    target: MemoryTarget,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
enum MemoryChange {
    Add,
    Remove,
    Replace,
}

#[derive(Debug, Deserialize)]
struct MemoryAction {
    target: MemoryTarget,
    action: MemoryChange,
    #[serde(default)]
    text: String,
    #[serde(default)]
    new: String,
}

async fn show_memory(State(state): State<Arc<AppState>>) -> axum::Json<Value> {
    let memory = blocking(state.clone(), |state| {
        memory_view(state, MemoryTarget::Memory)
    })
    .await
    .expect("a view is built");
    let user = blocking(state, |state| memory_view(state, MemoryTarget::User))
        .await
        .expect("a view is built");
    Json(json!({ "memory": memory, "user": user }))
}

async fn change_memory(
    State(state): State<Arc<AppState>>,
    Json(action): Json<MemoryAction>,
) -> axum::response::Response {
    let target = action.target;
    let changed = blocking(state, move |state| {
        let dir = state.store.memory_dir();
        crate::with_store_lock(|| {
            let result = match action.action {
                MemoryChange::Add => evolution::memory::add(&dir, action.target, &action.text)
                    .map(|added| added.to_string()),
                MemoryChange::Remove => {
                    evolution::memory::remove(&dir, action.target, &action.text).and_then(
                        |removed| match removed {
                            0 => Err(evolution::memory::MemoryError::Missing(
                                action.target.label(),
                            )),
                            removed => Ok(removed.to_string()),
                        },
                    )
                }
                MemoryChange::Replace => {
                    evolution::memory::replace(&dir, action.target, &action.text, &action.new)
                        .map(|()| "replaced".to_string())
                }
            };
            result.map_err(|error| error.to_string())
        })
    })
    .await
    .expect("a task completes");
    match changed {
        Ok(result) => crate::json_response(
            StatusCode::OK,
            &json!({ "result": result, "target": target }),
        ),
        Err(error) => crate::json_response(StatusCode::BAD_REQUEST, &json!({ "error": error })),
    }
}

async fn clear_memory(
    State(state): State<Arc<AppState>>,
    Query(query): Query<MemoryQuery>,
) -> axum::response::Response {
    let target = query.target;
    let cleared = blocking(state, move |state| {
        evolution::memory::clear(&state.store.memory_dir(), target)
            .map_err(|error| error.to_string())
    })
    .await
    .expect("a task completes");
    match cleared {
        Ok(()) => crate::json_response(StatusCode::OK, &json!({ "cleared": target })),
        Err(error) => crate::json_response(StatusCode::BAD_REQUEST, &json!({ "error": error })),
    }
}

async fn evolve(
    State(state): State<Arc<AppState>>,
    RawQuery(query): RawQuery,
) -> axum::response::Response {
    let wait = query
        .as_deref()
        .unwrap_or("")
        .split('&')
        .filter_map(|pair| pair.strip_prefix("wait="))
        .find_map(crate::settings::parse_switch)
        .unwrap_or(false);
    if wait {
        let record = crate::evolve::distill(&state, "api").await;
        return crate::json_response(
            StatusCode::OK,
            &serde_json::to_value(record).expect("a record serializes"),
        );
    }
    if crate::evolve::spawn(&state) {
        crate::json_response(StatusCode::ACCEPTED, &json!({ "started": true }))
    } else {
        crate::json_response(
            StatusCode::CONFLICT,
            &json!({ "started": false, "running": true }),
        )
    }
}

fn observations_view(state: &AppState) -> Vec<Value> {
    let dir = state.store.observations_dir();
    let mut sessions: Vec<(String, Value)> = Vec::new();
    for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
        let path = entry.path();
        let Some(session) = entry
            .file_name()
            .to_str()
            .and_then(|name| name.strip_suffix(".jsonl"))
            .map(str::to_string)
        else {
            continue;
        };
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let lines: Vec<&str> = text
            .lines()
            .filter(|line| !line.trim().is_empty())
            .collect();
        let Some(last) = lines
            .last()
            .and_then(|last| serde_json::from_str::<Value>(last).ok())
        else {
            continue;
        };
        let conversation = crate::observe_store::session_file(&dir, &session, "conversation.txt");
        sessions.push((
            last["at"].as_str().unwrap_or_default().to_string(),
            json!({
                "session": session,
                "requests": lines.len(),
                "last_at": last["at"],
                "model": last["model"],
                "upstream_host": last["upstream_host"],
                "wire": last["wire"],
                "conversation_chars": std::fs::read_to_string(&conversation).map(|text| text.chars().count()).unwrap_or(0),
            }),
        ));
    }
    sessions.sort_by(|left, right| right.0.cmp(&left.0));
    sessions
        .into_iter()
        .take(500)
        .map(|(_, session)| session)
        .collect()
}

async fn list_observations(State(state): State<Arc<AppState>>) -> axum::Json<Value> {
    let sessions = blocking(state, observations_view)
        .await
        .expect("a list is built");
    Json(json!({ "sessions": sessions }))
}

async fn clear_observations(State(state): State<Arc<AppState>>) -> axum::response::Response {
    let removed = blocking(state, move |state| {
        let mut removed = 0;
        for entry in std::fs::read_dir(state.store.observations_dir())
            .into_iter()
            .flatten()
            .flatten()
        {
            if std::fs::remove_file(entry.path()).is_ok() {
                removed += 1;
            }
        }
        state.forget_every_session();
        removed
    })
    .await
    .expect("a task completes");
    crate::json_response(StatusCode::OK, &json!({ "removed": removed }))
}

#[cfg(test)]
mod tests {
    use crate::state::Upstream;
    use evolution::EvolutionStore;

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

    #[test]
    fn the_health_snapshot_shows_what_is_stored() {
        let dir = tempfile::tempdir().expect("tempdir");
        let state = new_state(dir.path());
        state.count_relayed();
        state.remember_upstream(Upstream {
            url: "https://api.example.com/v1/chat/completions".to_string(),
            headers: axum::http::HeaderMap::new(),
            model: "m".to_string(),
            wire: "chat".to_string(),
        });
        evolution::memory::add(
            &state.store.memory_dir(),
            MemoryTarget::Memory,
            "Prefer focused tests.",
        )
        .expect("note");
        evolution::skill::create_skill(
            &state.store.skills_dir(),
            "testing",
            "fix-flaky-test",
            "d",
            "1. Run twice.",
        )
        .expect("skill");
        evolution::write_atomic(
            &crate::observe_store::session_file(
                &state.store.observations_dir(),
                "0123456789abcdef",
                "conversation.txt",
            ),
            "[user] hi\n",
        )
        .expect("conversation");
        std::fs::write(
            crate::observe_store::session_file(&state.store.observations_dir(), "0123456789abcdef", "jsonl"),
            "{\"at\":\"2026-12-25T00:00:00Z\",\"session\":\"0123456789abcdef\",\"wire\":\"chat\",\"model\":\"m\",\"upstream_host\":\"h\",\"stream\":false,\"status\":200,\"tool_calls\":[],\"reply_excerpt\":\"\"}\n",
        )
        .expect("log");
        let snapshot = health_snapshot(&state);
        assert_eq!(snapshot["status"], "ok");
        assert_eq!(snapshot["requests_relayed"], 1);
        assert_eq!(snapshot["skills"], 1);
        assert_eq!(snapshot["skills_active"], 1);
        assert_eq!(snapshot["sessions"], 1);
        assert_eq!(snapshot["distillation_ready"], true);
        assert_eq!(
            snapshot["memory"]["memory"]["entries"][0],
            "Prefer focused tests."
        );
        assert!(snapshot["last_distillation"].is_null());
        let sessions = observations_view(&state);
        assert_eq!(sessions[0]["session"], "0123456789abcdef");
        assert_eq!(sessions[0]["requests"], 1);
        assert_eq!(sessions[0]["model"], "m");
        let skills = skills_view(&state);
        assert_eq!(skills[0]["category"], "testing");
        assert_eq!(skills[0]["name"], "fix-flaky-test");
        assert_eq!(skills[0]["use_count"], 0);
        assert_eq!(skills[0]["state"], "active");
    }

    #[test]
    fn a_patch_changes_only_what_it_names() {
        let current = crate::settings::Settings::default();
        let patch = patched(
            &current,
            &SettingsPatch {
                memory_inject: Some(true),
                evolve_interval_s: Some(1),
                ..SettingsPatch::default()
            },
        );
        assert!(patch.memory_inject);
        assert_eq!(
            patch.evolve_interval_s,
            crate::settings::EVOLVE_INTERVAL_RANGE.0
        );
        assert!(patch.skills_inject);
        let same = patched(&current, &SettingsPatch::default());
        assert_eq!(same, current);
    }
}
