use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Instant, SystemTime};

use axum::http::HeaderMap;
use serde::{Deserialize, Serialize};

use coding_assistant_hermes_evolution::{EvolutionStore, write_atomic};

use crate::settings::Settings;

/// The directory under `state/` that holds one frozen injection per session.
pub const INJECTIONS_DIR: &str = "injections";

/// The system prompt block a session was given at its first request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FrozenInjection {
    /// The text appended to the system prompt.
    pub block: String,
    /// The skills in the block, as `category/name`.
    pub skills: Vec<String>,
    /// When the block was built.
    pub created_at: String,
}

/// The endpoint and the credentials of the last model request that passed
/// through. They are kept in memory only.
#[derive(Debug, Clone)]
pub struct Upstream {
    /// The full URL, path included.
    pub url: String,
    /// The headers the request carried, hop-by-hop headers removed.
    pub headers: HeaderMap,
    /// The model on the wire.
    pub model: String,
    /// `chat` or `messages`.
    pub wire: String,
}

#[derive(Default)]
struct SettingsCache {
    modified: Option<SystemTime>,
    settings: Option<Settings>,
}

/// Everything a running server shares between its handlers.
pub struct AppState {
    /// The directory tree with memory, skills and observations.
    pub store: EvolutionStore,
    /// The client used to reach providers.
    pub client: reqwest::Client,
    listen: Mutex<SocketAddr>,
    /// The base URL requests without an endpoint of their own are forwarded to.
    pub upstream: Option<String>,
    /// When the server started.
    pub started: Instant,
    settings: Mutex<SettingsCache>,
    frozen: Mutex<HashMap<String, Arc<FrozenInjection>>>,
    last_upstream: Mutex<Option<Upstream>>,
    /// Held while a distillation runs.
    pub distill: tokio::sync::Mutex<()>,
    distilling: AtomicBool,
    relayed: AtomicU64,
}

impl AppState {
    /// Build the state of a server that listens on `listen`.
    pub fn new(
        store: EvolutionStore,
        listen: SocketAddr,
        upstream: Option<String>,
        client: reqwest::Client,
        settings: Settings,
    ) -> Self {
        Self {
            store,
            client,
            listen: Mutex::new(listen),
            upstream,
            started: Instant::now(),
            settings: Mutex::new(SettingsCache {
                modified: None,
                settings: Some(settings),
            }),
            frozen: Mutex::new(HashMap::new()),
            last_upstream: Mutex::new(None),
            distill: tokio::sync::Mutex::new(()),
            distilling: AtomicBool::new(false),
            relayed: AtomicU64::new(0),
        }
    }

    /// The settings as they are on disk; the file is read again whenever it changed.
    #[must_use]
    pub fn settings(&self) -> Settings {
        let mut cache = self.settings.lock().unwrap_or_else(PoisonError::into_inner);
        let path = Settings::path(&self.store);
        let modified = std::fs::metadata(&path)
            .and_then(|meta| meta.modified())
            .ok();
        if cache.settings.is_none() || cache.modified != modified {
            let previous = cache.settings.take().unwrap_or_default();
            cache.settings = Some(Settings::load(&self.store).unwrap_or(previous));
            cache.modified = modified;
        }
        cache.settings.clone().unwrap_or_default()
    }

    /// Forget what was read, so the next lookup reads the settings file again.
    pub fn reload_settings(&self) {
        self.settings
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .modified = None;
    }

    /// The address the server listens on.
    #[must_use]
    pub fn listen(&self) -> SocketAddr {
        *self.listen.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Note the address the server turned out to listen on, so the relay can
    /// tell when a request would come back to itself.
    pub fn set_listen(&self, listen: SocketAddr) {
        *self.listen.lock().unwrap_or_else(PoisonError::into_inner) = listen;
    }

    /// How many requests the relay has handled.
    #[must_use]
    pub fn relayed(&self) -> u64 {
        self.relayed.load(Ordering::Relaxed)
    }

    /// Count one relayed request.
    pub fn count_relayed(&self) {
        self.relayed.fetch_add(1, Ordering::Relaxed);
    }

    /// The endpoint of the most recent successful model request.
    #[must_use]
    pub fn last_upstream(&self) -> Option<Upstream> {
        self.last_upstream
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Remember the endpoint of a successful model request for the distillation.
    pub fn remember_upstream(&self, upstream: Upstream) {
        *self
            .last_upstream
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(upstream);
    }

    /// The injection a session started with, from memory or from disk.
    #[must_use]
    pub fn frozen(&self, session: &str) -> Option<Arc<FrozenInjection>> {
        if let Some(frozen) = self
            .frozen
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(session)
            .cloned()
        {
            return Some(frozen);
        }
        let text = std::fs::read_to_string(frozen_path(&self.store, session)).ok()?;
        let frozen = Arc::new(serde_json::from_str::<FrozenInjection>(&text).ok()?);
        self.frozen
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(session.to_string(), Arc::clone(&frozen));
        Some(frozen)
    }

    /// Fix the injection of a session, on disk as well.
    pub fn freeze(&self, session: &str, frozen: FrozenInjection) -> Arc<FrozenInjection> {
        let frozen = Arc::new(frozen);
        let text = serde_json::to_string(frozen.as_ref()).expect("a frozen injection serializes");
        let _unused = write_atomic(&frozen_path(&self.store, session), &text);
        self.frozen
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(session.to_string(), Arc::clone(&frozen));
        frozen
    }

    /// Drop the injection of a session from memory and from disk.
    pub fn forget_session(&self, session: &str) {
        self.frozen
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(session);
        let _unused = std::fs::remove_file(frozen_path(&self.store, session));
    }

    /// Drop every frozen injection from memory and from disk.
    pub fn forget_every_session(&self) {
        self.frozen
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
        let dir = self.store.state_dir().join(INJECTIONS_DIR);
        for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let _unused = std::fs::remove_file(entry.path());
        }
    }

    /// Whether a distillation is running.
    #[must_use]
    pub fn distilling(&self) -> bool {
        self.distilling.load(Ordering::Acquire)
    }

    /// Mark the start of a distillation; a second one is refused while the first runs.
    pub fn begin_distillation(&self) -> bool {
        self.distilling
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
    }

    /// Mark the end of a distillation.
    pub fn end_distillation(&self) {
        self.distilling.store(false, Ordering::Release);
    }
}

fn frozen_path(store: &EvolutionStore, session: &str) -> PathBuf {
    store
        .state_dir()
        .join(INJECTIONS_DIR)
        .join(format!("{session}.json"))
}

/// A session key as the file systems see it: hexadecimal, so it is always a safe file name.
#[must_use]
pub fn is_session_key(value: &str) -> bool {
    value.len() == 16 && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

#[cfg(test)]
mod tests {
    use coding_assistant_hermes_evolution::{EvolutionStore, now_rfc3339};

    use super::*;

    fn new_state(dir: &std::path::Path, settings: Settings) -> AppState {
        AppState::new(
            EvolutionStore::new(dir),
            "127.0.0.1:8001".parse().expect("address"),
            None,
            crate::serve::http_client().expect("client"),
            settings,
        )
    }

    fn frozen(block: &str, skills: &[&str]) -> FrozenInjection {
        FrozenInjection {
            block: block.to_string(),
            skills: skills.iter().map(|skill| skill.to_string()).collect(),
            created_at: now_rfc3339(),
        }
    }

    #[test]
    fn a_frozen_injection_survives_a_restart_and_can_be_forgotten() {
        let dir = tempfile::tempdir().expect("tempdir");
        let state = new_state(dir.path(), Settings::default());
        assert!(state.frozen("0123456789abcdef").is_none());
        let stored = state.freeze("0123456789abcdef", frozen("NOTES", &["testing/fix"]));
        assert_eq!(state.frozen("0123456789abcdef").expect("frozen"), stored);
        let restarted = new_state(dir.path(), Settings::default());
        let loaded = restarted
            .frozen("0123456789abcdef")
            .expect("frozen after restart");
        assert_eq!(loaded.block, "NOTES");
        assert_eq!(loaded.skills, ["testing/fix"]);
        assert_eq!(
            std::fs::read_dir(dir.path().join("state").join(INJECTIONS_DIR))
                .expect("directory")
                .count(),
            1
        );
        restarted.forget_session("0123456789abcdef");
        assert!(restarted.frozen("0123456789abcdef").is_none());
        assert!(
            dir.path()
                .join("state")
                .join(INJECTIONS_DIR)
                .join("0123456789abcdef.json")
                .exists()
                == false
        );
    }

    #[test]
    fn settings_are_reread_when_the_file_changes() {
        let dir = tempfile::tempdir().expect("tempdir");
        let state = new_state(dir.path(), Settings::default());
        assert!(!state.settings().memory_inject);
        Settings {
            memory_inject: true,
            ..Settings::default()
        }
        .save(&state.store)
        .expect("save");
        assert!(state.settings().memory_inject);
    }

    #[test]
    fn one_distillation_at_a_time_and_only_hexadecimal_session_keys() {
        let dir = tempfile::tempdir().expect("tempdir");
        let state = new_state(dir.path(), Settings::default());
        assert!(state.begin_distillation());
        assert!(!state.begin_distillation());
        state.end_distillation();
        assert!(state.begin_distillation());
        assert!(is_session_key("0123456789abcdef"));
        assert!(!is_session_key("../etc/passwd"));
        assert!(!is_session_key("0123456789abcde"));
        assert!(!is_session_key("0123456789abcdeg"));
    }
}
