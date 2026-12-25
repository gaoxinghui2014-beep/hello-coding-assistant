use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, Mutex, PoisonError};

use axum::body::Body;
use axum::extract::State;
use axum::http::{HeaderMap, HeaderName, Method, StatusCode, Uri, header};
use axum::response::Response;
use bytes::{Bytes, BytesMut};
use coding_assistant_hermes_evolution as evolution;
use serde_json::Value;

use crate::observe_store::{Prepared, RelayOutcome};
use crate::settings::Settings;
use crate::state::{AppState, FrozenInjection, Upstream};

/// The header Coding Assistant sends with the provider endpoint a request is
/// meant for.
pub const UPSTREAM_HEADER: &str = "x-coding-assistant-upstream";
/// The header a relay adds to what it forwards. A request that arrives with it
/// has been relayed already, so forwarding it again would loop.
pub const RELAYED_HEADER: &str = "x-coding-assistant-relayed";
/// The largest request body accepted, so that screenshots still fit.
pub const MAX_REQUEST_BYTES: usize = 64 * 1024 * 1024;
/// The largest reply read into memory.
const MAX_REPLY_BYTES: usize = 64 * 1024 * 1024;
/// The most that is kept of a streamed reply for the observation log.
const MAX_NOTED_STREAM_BYTES: usize = 2 * 1024 * 1024;

const DROPPED_REQUEST_HEADERS: &[&str] = &[
    "host",
    "content-length",
    "connection",
    "keep-alive",
    "proxy-authenticate",
    "proxy-authorization",
    "te",
    "trailers",
    "transfer-encoding",
    "upgrade",
    "expect",
    "accept-encoding",
];
const DROPPED_REPLY_HEADERS: &[&str] = &[
    "content-length",
    "connection",
    "keep-alive",
    "proxy-authenticate",
    "proxy-authorization",
    "te",
    "trailer",
    "transfer-encoding",
    "upgrade",
];

fn is_dropped(name: &HeaderName, dropped: &[&str]) -> bool {
    dropped
        .iter()
        .any(|candidate| name.as_str().eq_ignore_ascii_case(candidate))
}

/// Whether the host is this machine.
#[must_use]
pub fn is_loopback_host(host: Option<&str>) -> bool {
    match host {
        Some("localhost") => true,
        Some(host) => host
            .trim_matches(['[', ']'])
            .parse::<IpAddr>()
            .is_ok_and(|address| address.is_loopback()),
        None => false,
    }
}

/// Accept the address a request is forwarded to: any HTTPS endpoint, plain HTTP
/// on this machine, and never the relay itself.
pub fn check_target(target: &str, listen: SocketAddr) -> Result<reqwest::Url, String> {
    let url = reqwest::Url::parse(target).map_err(|_| format!("{target:?} is not a URL"))?;
    match url.scheme() {
        "https" => {}
        "http" if is_loopback_host(url.host_str()) => {}
        "http" => {
            return Err(format!(
                "plain HTTP is only forwarded on this machine; use https for {}",
                url.host_str().unwrap_or("that host")
            ));
        }
        other => return Err(format!("{other:?} is not a scheme the relay forwards to")),
    }
    let same_port = url.port_or_known_default() == Some(listen.port());
    if url.scheme() == "http"
        && same_port
        && is_loopback_host(url.host_str())
        && listen.ip().is_loopback()
    {
        return Err(
            "the Hermes relay would forward to itself; check the upstream address".to_string(),
        );
    }
    Ok(url)
}

fn target_url(state: &AppState, uri: &Uri, headers: &HeaderMap) -> Result<String, Response> {
    let named = headers
        .get(UPSTREAM_HEADER)
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let target = match (named, state.upstream.as_deref()) {
        (Some(url), _) => url.to_string(),
        (None, Some(base)) => format!(
            "{}{}",
            base.trim_end_matches('/'),
            uri.path_and_query()
                .map(|path| path.as_str())
                .unwrap_or("/")
        ),
        (None, None) => {
            return Err(crate::json_response(
                StatusCode::BAD_REQUEST,
                &serde_json::json!({ "error": { "message": "this request does not say where it should go: start the server with --upstream <url>, or send the x-coding-assistant-upstream header", "type": "invalid_request_error" } }),
            ));
        }
    };
    check_target(&target, state.listen()).map_err(|message| {
        crate::json_response(
            StatusCode::BAD_REQUEST,
            &serde_json::json!({ "error": { "message": message, "type": "invalid_request_error" } }),
        )
    })?;
    Ok(target)
}

/// `host:port` of a URL, without anything that could hold a credential.
#[must_use]
pub fn host_of(url: &str) -> String {
    let Ok(parsed) = reqwest::Url::parse(url) else {
        return String::from("an invalid URL");
    };
    match (parsed.host_str(), parsed.port()) {
        (Some(host), Some(port)) => format!("{host}:{port}"),
        (Some(host), None) => host.to_string(),
        (None, _) => String::from("an invalid URL"),
    }
}

fn parse_object(body: &[u8]) -> Option<Value> {
    serde_json::from_slice::<Value>(body)
        .ok()
        .filter(|value| value.is_object())
}

/// The text of the latest user message that says something: what the session
/// is working on now. A message that only carries tool results is passed over.
#[must_use]
pub fn last_user_text(body: &Value) -> String {
    body.get("messages")
        .and_then(Value::as_array)
        .and_then(|messages| {
            messages
                .iter()
                .rev()
                .filter(|message| message.get("role").and_then(Value::as_str) == Some("user"))
                .map(|message| {
                    evolution::observe::message_text(message.get("content").unwrap_or(&Value::Null))
                })
                .find(|text| !text.trim().is_empty())
        })
        .unwrap_or_default()
}

/// The injection a session gets: what it started with, or a block built from
/// the store on its first request and kept for the rest of the session, so
/// that the system prompt, and with it the provider's prompt cache, stays put.
pub fn frozen_injection(
    state: &AppState,
    session: &str,
    query: &str,
    settings: &Settings,
) -> (String, Vec<String>) {
    if let Some(frozen) = state.frozen(session) {
        return (frozen.block.clone(), frozen.skills.clone());
    }
    let memory_dir = state.store.memory_dir();
    let memory = settings
        .memory_inject
        .then(|| evolution::memory::load(&memory_dir, evolution::memory::MemoryTarget::Memory).ok())
        .flatten();
    let user = settings
        .memory_inject
        .then(|| evolution::memory::load(&memory_dir, evolution::memory::MemoryTarget::User).ok())
        .flatten();
    let skills_dir = state.store.skills_dir();
    let skills = if settings.skills_inject {
        let skills = evolution::skill::list_skills(&skills_dir).unwrap_or_default();
        let ledger = evolution::usage::load(&skills_dir).unwrap_or_default();
        evolution::select::relevant_skills(
            &skills,
            &ledger,
            query,
            &evolution::select::SelectionBudget::default(),
        )
    } else {
        Vec::new()
    };
    let keys = skills
        .iter()
        .map(|skill| evolution::skill::skill_key(&skill.meta.category, &skill.meta.name))
        .collect::<Vec<_>>();
    let block = evolution::inject::render_block(
        memory.as_ref(),
        user.as_ref(),
        &skills,
        &evolution::inject::InjectionBudget::default(),
    );
    state.freeze(
        session,
        FrozenInjection {
            block: block.clone(),
            skills: keys.clone(),
            created_at: evolution::now_rfc3339(),
        },
    );
    (block, keys)
}

/// Look at a request before it leaves: its session, the model, and whether
/// memory or skills are added to it.
pub async fn prepare(
    state: &Arc<AppState>,
    wire: &'static str,
    parsed: &Value,
) -> std::io::Result<Prepared> {
    let system = evolution::observe::system_text(wire, parsed);
    let tools = evolution::observe::tool_names(wire, parsed);
    let session = evolution::observe::session_key(&system, &tools);
    let for_task = session.clone();
    let settings = state.settings();
    let (block, skills) = if settings.memory_inject || settings.skills_inject {
        let query = last_user_text(parsed);
        let state = Arc::clone(state);
        tokio::task::spawn_blocking(move || frozen_injection(&state, &for_task, &query, &settings))
            .await?
    } else {
        (String::new(), Vec::new())
    };
    let mut injected_body = None;
    if !block.trim().is_empty() {
        let mut body = parsed.clone();
        if evolution::inject::inject(wire, &mut body, &block) {
            injected_body = Some(body);
        }
    }
    Ok(Prepared {
        session,
        wire,
        model: evolution::observe::model_of(parsed),
        stream: evolution::observe::is_streaming(parsed),
        body: Arc::new(parsed.clone()),
        injected_body,
        skills,
    })
}

fn is_event_stream(headers: &HeaderMap) -> bool {
    headers
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.to_ascii_lowercase().starts_with("text/event-stream"))
}

fn with_headers(status: StatusCode, headers: HeaderMap, body: Body) -> Response {
    let mut response = Response::builder()
        .status(status)
        .body(body)
        .expect("a response with a valid status builds");
    *response.headers_mut() = headers;
    response
}

async fn read_all(upstream: &mut reqwest::Response) -> (Bytes, Option<String>) {
    let mut buffer = BytesMut::new();
    loop {
        match upstream.chunk().await {
            Ok(Some(chunk)) => {
                let keep = chunk
                    .len()
                    .min(MAX_REPLY_BYTES.saturating_sub(buffer.len()));
                buffer.extend_from_slice(&chunk[..keep]);
            }
            Ok(None) => break,
            Err(error) => return (buffer.freeze(), Some(error.to_string())),
        }
    }
    (buffer.freeze(), None)
}

/// Records the reply when the stream ends, or when the caller goes away first.
struct StreamGuard {
    state: Arc<AppState>,
    prepared: Option<Arc<Prepared>>,
    host: String,
    status: u16,
    tail: Arc<Mutex<Vec<u8>>>,
    failure: Option<String>,
    recorded: bool,
}

impl StreamGuard {
    fn finish(&mut self) {
        self.recorded = true;
        let Some(prepared) = self.prepared.clone() else {
            return;
        };
        let bytes = std::mem::take(&mut *self.tail.lock().unwrap_or_else(PoisonError::into_inner));
        crate::observe_store::submit(
            &self.state,
            prepared,
            RelayOutcome {
                status: self.status,
                streamed: true,
                bytes,
                failure: self.failure.clone(),
                host: self.host.clone(),
            },
        );
    }
}

impl Drop for StreamGuard {
    fn drop(&mut self) {
        if !self.recorded {
            self.failure.get_or_insert_with(|| {
                "the caller closed the stream before the reply finished".to_string()
            });
            self.finish();
        }
    }
}

fn note_bytes(tail: &Mutex<Vec<u8>>, bytes: &[u8]) {
    let mut tail = tail.lock().unwrap_or_else(PoisonError::into_inner);
    let keep = bytes
        .len()
        .min(MAX_NOTED_STREAM_BYTES.saturating_sub(tail.len()));
    tail.extend_from_slice(&bytes[..keep]);
}

fn streamed_body(
    state: Arc<AppState>,
    mut upstream: reqwest::Response,
    prepared: Option<Arc<Prepared>>,
    host: String,
    status: u16,
) -> Body {
    let tail = Arc::new(Mutex::new(Vec::new()));
    let guard = StreamGuard {
        state,
        prepared,
        host,
        status,
        tail: Arc::clone(&tail),
        failure: None,
        recorded: false,
    };
    let stream = async_stream::stream! {
        let mut guard = guard;
        loop {
            match upstream.chunk().await {
                Ok(Some(bytes)) => {
                    note_bytes(&tail, &bytes);
                    yield Ok::<Bytes, std::io::Error>(bytes);
                }
                Ok(None) => break,
                Err(error) => {
                    guard.failure = Some(error.to_string());
                    break;
                }
            }
        }
        guard.finish();
    };
    Body::from_stream(stream)
}

/// Forward any request to the provider it names, and note what happened.
pub async fn relay(
    State(state): State<Arc<AppState>>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    state.count_relayed();
    if headers.contains_key(RELAYED_HEADER) {
        return crate::json_response(
            StatusCode::LOOP_DETECTED,
            &serde_json::json!({ "error": { "message": "this request was relayed by a Hermes agent server already; check the upstream address", "type": "server_error" } }),
        );
    }
    let target = match target_url(&state, &uri, &headers) {
        Ok(target) => target,
        Err(response) => return response,
    };
    let parsed = parse_object(&body);
    let wire = if method == Method::POST {
        parsed
            .as_ref()
            .and_then(|_| evolution::observe::wire_for_path(uri.path()))
    } else {
        None
    };
    let prepared = match (wire, parsed.as_ref()) {
        (Some(wire), Some(parsed)) => match prepare(&state, wire, parsed).await {
            Ok(prepared) => Some(Arc::new(prepared)),
            Err(error) => {
                return crate::json_response(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    &serde_json::json!({ "error": { "message": format!("could not prepare the request: {error}"), "type": "server_error" } }),
                );
            }
        },
        _ => None,
    };
    let mut forwarded = HeaderMap::new();
    for (name, value) in &headers {
        if !is_dropped(name, DROPPED_REQUEST_HEADERS)
            && !name.as_str().eq_ignore_ascii_case(UPSTREAM_HEADER)
            && !name.as_str().eq_ignore_ascii_case(RELAYED_HEADER)
        {
            forwarded.append(name.clone(), value.clone());
        }
    }
    forwarded.insert(RELAYED_HEADER, axum::http::HeaderValue::from_static("1"));
    let request_body = match prepared
        .as_ref()
        .and_then(|prepared| prepared.injected_body.as_ref())
    {
        Some(injected) => {
            Bytes::from(serde_json::to_vec(injected).expect("a JSON body serializes"))
        }
        None => body,
    };
    let host = host_of(&target);
    let send = state
        .client
        .request(method, &target)
        .headers(forwarded.clone())
        .body(request_body)
        .send()
        .await;
    let mut upstream = match send {
        Ok(upstream) => upstream,
        Err(error) => {
            if let Some(prepared) = &prepared {
                crate::observe_store::submit(
                    &state,
                    Arc::clone(prepared),
                    RelayOutcome {
                        status: 0,
                        streamed: false,
                        bytes: Vec::new(),
                        failure: Some(error.to_string()),
                        host: host.clone(),
                    },
                );
            }
            return crate::json_response(
                StatusCode::BAD_GATEWAY,
                &serde_json::json!({ "error": { "message": format!("the Hermes relay could not reach {host}: {}", evolution::redact::redact_sensitive_text(&error.to_string())), "type": "server_error" } }),
            );
        }
    };
    let status =
        StatusCode::from_u16(upstream.status().as_u16()).unwrap_or(StatusCode::BAD_GATEWAY);
    let streaming = is_event_stream(upstream.headers());
    let mut reply_headers = HeaderMap::new();
    for (name, value) in upstream.headers() {
        if !is_dropped(name, DROPPED_REPLY_HEADERS) {
            reply_headers.append(name.clone(), value.clone());
        }
    }
    if let Some(prepared) = &prepared
        && status.is_success()
    {
        state.remember_upstream(Upstream {
            url: target.clone(),
            headers: forwarded,
            model: prepared.model.clone(),
            wire: prepared.wire.to_string(),
        });
    }
    if streaming {
        let body = streamed_body(
            Arc::clone(&state),
            upstream,
            prepared,
            host,
            status.as_u16(),
        );
        return with_headers(status, reply_headers, body);
    }
    let (bytes, failure) = read_all(&mut upstream).await;
    if let Some(prepared) = &prepared {
        crate::observe_store::submit(
            &state,
            Arc::clone(prepared),
            RelayOutcome {
                status: status.as_u16(),
                streamed: false,
                bytes: bytes.to_vec(),
                failure,
                host: host.clone(),
            },
        );
    }
    with_headers(status, reply_headers, Body::from(bytes))
}

#[cfg(test)]
mod tests {
    use coding_assistant_hermes_evolution as evolution;
    use evolution::memory::MemoryTarget;

    use super::*;

    fn listen() -> SocketAddr {
        "127.0.0.1:8001".parse().expect("address")
    }

    fn new_state(dir: &std::path::Path, settings: Settings) -> AppState {
        AppState::new(
            evolution::EvolutionStore::new(dir),
            listen(),
            None,
            crate::serve::http_client().expect("client"),
            settings,
        )
    }

    fn injection_on() -> Settings {
        Settings {
            memory_inject: true,
            ..Settings::default()
        }
    }

    #[test]
    fn targets_follow_the_forwarding_rules() {
        assert!(check_target("https://api.example.com/v1/chat/completions", listen()).is_ok());
        assert!(check_target("http://127.0.0.1:9000/chat/completions", listen()).is_ok());
        assert!(check_target("http://127.8.8.8:9000/v1/messages", listen()).is_ok());
        assert!(check_target("http://[::1]:9000/v1/messages", listen()).is_ok());
        assert!(check_target("http://localhost:9000/v1/messages", listen()).is_ok());
        assert!(check_target("https://127.0.0.1:8001/v1/messages", listen()).is_ok());
        assert!(
            check_target("http://10.0.0.5:9000/v1/messages", listen())
                .expect_err("remote plain HTTP")
                .contains("plain HTTP")
        );
        assert!(check_target("ftp://example.com/v1/messages", listen()).is_err());
        assert!(
            check_target("http://127.0.0.1:8001/v1/messages", listen())
                .expect_err("forwarding to itself")
                .contains("itself")
        );
        assert!(check_target("http://localhost:8001/v1/messages", listen()).is_err());
        assert!(check_target("not a url", listen()).is_err());
    }

    #[test]
    fn hosts_are_shown_without_the_rest_of_the_url() {
        assert_eq!(
            host_of("https://user:pass@api.example.com/v1/messages?key=secret"),
            "api.example.com"
        );
        assert_eq!(
            host_of("http://127.0.0.1:9000/chat/completions"),
            "127.0.0.1:9000"
        );
        assert_eq!(host_of("nonsense"), "an invalid URL");
    }

    #[test]
    fn the_query_is_the_last_user_message() {
        let body = serde_json::json!({"messages": [
            {"role": "user", "content": "first"},
            {"role": "assistant", "content": "working"},
            {"role": "user", "content": [{"type": "text", "text": "the flaky test fails"}]},
            {"role": "user", "content": [{"type": "tool_result", "tool_use_id": "t1", "content": "output"}]}
        ]});
        assert_eq!(last_user_text(&body), "the flaky test fails");
        assert_eq!(last_user_text(&serde_json::json!({})), "");
    }

    #[test]
    fn a_session_keeps_the_injection_it_started_with() {
        let dir = tempfile::tempdir().expect("tempdir");
        let state = new_state(dir.path(), injection_on());
        let memory_dir = state.store.memory_dir();
        evolution::memory::add(&memory_dir, MemoryTarget::Memory, "Prefer focused tests.")
            .expect("note");
        let (block, skills) =
            frozen_injection(&state, "0123456789abcdef", "anything", &injection_on());
        assert!(block.contains("Prefer focused tests."), "{block}");
        assert!(skills.is_empty());
        evolution::memory::add(&memory_dir, MemoryTarget::Memory, "A later note.").expect("note");
        let (again, _) = frozen_injection(
            &state,
            "0123456789abcdef",
            "another request",
            &injection_on(),
        );
        assert_eq!(again, block);
        let (fresh, _) = frozen_injection(&state, "1111111111111111", "anything", &injection_on());
        assert!(fresh.contains("A later note."), "{fresh}");
        let restarted = new_state(dir.path(), injection_on());
        let (reloaded, _) =
            frozen_injection(&restarted, "0123456789abcdef", "anything", &injection_on());
        assert_eq!(reloaded, block);
    }

    #[test]
    fn skills_follow_the_query_and_the_switch() {
        let dir = tempfile::tempdir().expect("tempdir");
        let state = new_state(dir.path(), Settings::default());
        evolution::skill::create_skill(
            &state.store.skills_dir(),
            "testing",
            "fix-flaky-test",
            "Stabilise a flaky test before merging",
            "1. Run it twice.",
        )
        .expect("skill");
        let (block, skills) = frozen_injection(
            &state,
            "0123456789abcdef",
            "the flaky test fails again",
            &Settings::default(),
        );
        assert_eq!(skills, ["testing/fix-flaky-test"]);
        assert!(
            block.contains(
                "### fix-flaky-test\nStabilise a flaky test before merging\n1. Run it twice."
            ),
            "{block}"
        );
        let (none, skills) = frozen_injection(
            &state,
            "1111111111111111",
            "release notes",
            &Settings::default(),
        );
        assert_eq!((none, skills), (String::new(), Vec::<String>::new()));
        let off = Settings {
            skills_inject: false,
            ..Settings::default()
        };
        let (none, skills) = frozen_injection(
            &state,
            "2222222222222222",
            "the flaky test fails again",
            &off,
        );
        assert_eq!((none, skills), (String::new(), Vec::<String>::new()));
    }
}
