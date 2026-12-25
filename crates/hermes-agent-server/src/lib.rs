//! The Hermes agent server: the loopback relay that Coding Assistant's `hermes`
//! mode sends its model traffic through. Every request is forwarded to the
//! provider it names, unchanged unless memory or skills are injected; what the
//! session did is written to an observation log, and a distillation step turns
//! that log into memory notes and skills in the background. A management API
//! under `/hermes` shows and edits the store.

pub mod cli;
pub mod evolve;
pub mod manage;
pub mod observe_store;
pub mod relay;
pub mod serve;
pub mod settings;
pub mod state;

use axum::body::Body;
use axum::http::{StatusCode, header};
use axum::response::Response;
use serde_json::Value;

/// The version of this server.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

static STORE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Change the files of the store one change at a time, so that two writers
/// never read the same file and write it back over each other. Only called
/// from blocking threads: the lock is held across the file operations.
pub fn with_store_lock<T>(work: impl FnOnce() -> T) -> T {
    let _guard = STORE_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    work()
}

/// A JSON reply, in the shape providers use for errors as well.
pub fn json_response(status: StatusCode, value: &Value) -> Response {
    let body = serde_json::to_vec(value).expect("a JSON value serializes");
    Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body))
        .expect("a response with a valid status builds")
}

/// The first `limit` characters of `text`, with an ellipsis when something was cut.
#[must_use]
pub fn excerpt(text: &str, limit: usize) -> String {
    let total = text.chars().count();
    let mut kept: String = text.chars().take(limit).collect();
    if total > kept.chars().count() {
        kept.push('…');
    }
    kept
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn excerpts_mark_what_was_cut() {
        assert_eq!(excerpt("short", 10), "short");
        assert_eq!(excerpt("a longer text", 8), "a longer…");
        assert_eq!(excerpt("汉字汉字汉字", 3), "汉字汉…");
    }
}
