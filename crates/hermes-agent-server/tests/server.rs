//! End-to-end tests: the server relays to a mock provider, observes what the
//! sessions did and answers its management API.

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use coding_assistant_hermes_agent_server as server;
use coding_assistant_hermes_evolution as evolution;
use serde_json::{Value, json};
use server::serve::ServeOptions;
use server::settings::Settings;
use server::state::AppState;
use wiremock::matchers::{body_string_contains, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const UPSTREAM: &str = "x-coding-assistant-upstream";

struct Running {
    dir: tempfile::TempDir,
    state: Arc<AppState>,
    address: SocketAddr,
    upstream: Option<MockServer>,
}

impl Running {
    fn url(&self, path: &str) -> String {
        format!("http://{}{path}", self.address)
    }

    fn endpoint(&self, path: &str) -> String {
        format!(
            "{}{path}",
            self.upstream.as_ref().expect("an upstream").uri()
        )
    }

    fn observations(&self) -> std::path::PathBuf {
        let observed = self.dir.path().join("data").join("observations");
        assert_eq!(observed, self.state.store.observations_dir());
        observed
    }
}

async fn start(settings: Settings, with_upstream: bool) -> Running {
    let dir = tempfile::tempdir().expect("tempdir");
    let store = evolution::EvolutionStore::new(dir.path().join("data"));
    settings.normalized().save(&store).expect("settings");
    let upstream = if with_upstream {
        Some(MockServer::start().await)
    } else {
        None
    };
    let state = server::serve::build_state(
        &ServeOptions {
            listen: "127.0.0.1:0".parse().expect("address"),
            data_dir: dir.path().join("data"),
            upstream: upstream.as_ref().map(MockServer::uri),
            memory_inject: None,
            skills_inject: None,
            evolve: None,
            evolve_interval_s: None,
            distill_model: None,
            observation_retention_days: None,
        },
        "127.0.0.1:0".parse().expect("address"),
    )
    .expect("state");
    let (address, _task) = server::serve::spawn(Arc::clone(&state))
        .await
        .expect("spawn");
    Running {
        dir,
        state,
        address,
        upstream,
    }
}

async fn wait_for(mut condition: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(15);
    while !condition() {
        assert!(
            Instant::now() < deadline,
            "the condition was not met in time"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

fn ok(content: &str) -> Value {
    json!({
        "id": "chatcmpl-1",
        "object": "chat.completion",
        "choices": [{"index": 0, "message": {"role": "assistant", "content": content}, "finish_reason": "stop"}],
        "usage": {"total_tokens": 12}
    })
}

fn chat_body(system: &str, user: &str) -> Value {
    json!({"model": "m", "messages": [{"role": "system", "content": system}, {"role": "user", "content": user}]})
}

async fn post_chat(running: &Running, body: &Value) -> reqwest::Response {
    reqwest::Client::new()
        .post(running.url("/v1/chat/completions"))
        .header(UPSTREAM, running.endpoint("/chat/completions"))
        .header("authorization", "Bearer secret-key")
        .json(body)
        .send()
        .await
        .expect("send")
}

async fn read_observation(running: &Running, session: &str) -> Value {
    let log = running.observations().join(format!("{session}.jsonl"));
    wait_for(|| log.is_file()).await;
    let text = std::fs::read_to_string(&log).expect("observation log");
    serde_json::from_str(text.trim()).expect("observation")
}

#[tokio::test]
async fn a_request_is_forwarded_unchanged_and_observed() {
    let running = start(Settings::default(), true).await;
    let upstream = running.upstream.as_ref().expect("an upstream");
    Mock::given(method("POST"))
        .and(path("/chat/completions"))
        .and(body_string_contains(r#""content":"hi""#))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(ok("Hello."))
                .insert_header("x-request-id", "req-1"),
        )
        .expect(1)
        .mount(upstream)
        .await;
    let body = chat_body("Be brief.", "hi");
    let response = reqwest::Client::new()
        .post(running.url("/v1/chat/completions"))
        .header(UPSTREAM, running.endpoint("/chat/completions"))
        .header("authorization", "Bearer secret-key")
        .header("accept-encoding", "gzip")
        .json(&body)
        .send()
        .await
        .expect("send");
    assert_eq!(response.status(), 200);
    assert_eq!(
        response.headers().get("x-request-id").expect("request id"),
        "req-1"
    );
    assert_eq!(response.json::<Value>().await.expect("json"), ok("Hello."));

    let received = upstream
        .received_requests()
        .await
        .expect("received requests");
    assert_eq!(received.len(), 1);
    assert_eq!(
        received[0]
            .headers
            .get("authorization")
            .expect("credential"),
        "Bearer secret-key"
    );
    assert!(received[0].headers.get(UPSTREAM).is_none());
    assert!(received[0].headers.get("accept-encoding").is_none());
    assert_eq!(
        received[0]
            .headers
            .get("x-coding-assistant-relayed")
            .expect("relay mark"),
        "1"
    );
    assert_eq!(
        String::from_utf8(received[0].body.clone()).expect("text"),
        body.to_string()
    );

    let session = evolution::observe::session_key("Be brief.", &[]);
    let observation = read_observation(&running, &session).await;
    assert_eq!(observation["session"], session);
    assert_eq!(observation["wire"], "chat");
    assert_eq!(observation["model"], "m");
    assert_eq!(observation["status"], 200);
    assert_eq!(observation["stream"], false);
    assert_eq!(observation["reply_excerpt"], "Hello.");
    assert_eq!(observation["finish_reason"], "stop");
    assert_eq!(observation["usage"]["total_tokens"], 12);
    assert_eq!(
        observation["upstream_host"],
        format!("127.0.0.1:{}", upstream.address().port())
    );
    assert!(observation.get("error").is_none(), "{observation}");
    let conversation = std::fs::read_to_string(
        running
            .observations()
            .join(format!("{session}.conversation.txt")),
    )
    .expect("conversation");
    assert_eq!(conversation, "[system] Be brief.\n[user] hi\n");
}

#[tokio::test]
async fn a_stream_is_passed_through_frame_by_frame_and_noted() {
    let running = start(Settings::default(), true).await;
    let sse = concat!(
        "data: {\"choices\":[{\"index\":0,\"delta\":{\"role\":\"assistant\",\"content\":\"Hel\"},\"finish_reason\":null}]}\n\n",
        "data: {\"choices\":[{\"index\":0,\"delta\":{\"content\":\"lo.\"},\"finish_reason\":null}]}\n\n",
        "data: {\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"stop\"}],\"usage\":{\"total_tokens\":7}}\n\n",
        "data: [DONE]\n\n"
    );
    Mock::given(method("POST"))
        .and(path("/chat/completions"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_raw(sse, "text/event-stream")
                .insert_header("cache-control", "no-cache"),
        )
        .mount(running.upstream.as_ref().expect("an upstream"))
        .await;
    let response = reqwest::Client::new()
        .post(running.url("/v1/chat/completions"))
        .header(UPSTREAM, running.endpoint("/chat/completions"))
        .json(&json!({"model": "m", "stream": true, "messages": [{"role": "user", "content": "streaming please"}]}))
        .send()
        .await
        .expect("send");
    assert_eq!(response.status(), 200);
    let content_type = response
        .headers()
        .get("content-type")
        .expect("content type")
        .to_str()
        .expect("text")
        .to_string();
    assert!(
        content_type.starts_with("text/event-stream"),
        "{content_type}"
    );
    assert_eq!(
        response
            .headers()
            .get("cache-control")
            .expect("cache control"),
        "no-cache"
    );
    assert_eq!(response.text().await.expect("body"), sse);
    let observation = read_observation(&running, &evolution::observe::session_key("", &[])).await;
    assert_eq!(observation["stream"], true);
    assert_eq!(observation["reply_excerpt"], "Hello.");
    assert_eq!(observation["finish_reason"], "stop");
    assert_eq!(observation["usage"]["total_tokens"], 7);
}

#[tokio::test]
async fn memory_is_added_once_per_session_and_stays_put() {
    let running = start(
        Settings {
            memory_inject: true,
            ..Settings::default()
        },
        true,
    )
    .await;
    let upstream = running.upstream.as_ref().expect("an upstream");
    let client = reqwest::Client::new();
    let added = client
        .post(running.url("/hermes/memory"))
        .json(&json!({"target": "memory", "action": "add", "text": "Prefer focused tests."}))
        .send()
        .await
        .expect("send");
    assert_eq!(added.status(), 200);
    Mock::given(method("POST"))
        .and(path("/chat/completions"))
        .respond_with(ResponseTemplate::new(200).set_body_json(ok("Done.")))
        .expect(2)
        .mount(upstream)
        .await;
    assert_eq!(
        post_chat(&running, &chat_body("Be brief.", "first"))
            .await
            .status(),
        200
    );
    assert_eq!(
        post_chat(&running, &chat_body("Be brief.", "second"))
            .await
            .status(),
        200
    );
    let received = upstream
        .received_requests()
        .await
        .expect("received requests");
    assert_eq!(received.len(), 2);
    let first: Value = serde_json::from_slice(&received[0].body).expect("json");
    let second: Value = serde_json::from_slice(&received[1].body).expect("json");
    let system = first["messages"][0]["content"].as_str().expect("system");
    assert!(
        system.starts_with("Be brief.\n\n# Coding Assistant memory\n"),
        "{system}"
    );
    assert!(system.contains("- Prefer focused tests."), "{system}");
    assert_eq!(
        second["messages"][0]["content"],
        first["messages"][0]["content"]
    );
    assert_eq!(first["messages"][1]["content"], "first");
    assert_eq!(second["messages"][1]["content"], "second");
}

#[tokio::test]
async fn a_matching_skill_is_injected_and_counted() {
    let running = start(Settings::default(), true).await;
    let upstream = running.upstream.as_ref().expect("an upstream");
    evolution::skill::create_skill(
        &running.state.store.skills_dir(),
        "testing",
        "fix-flaky-test",
        "Stabilise a flaky test before merging",
        "1. Run it twice.",
    )
    .expect("skill");
    Mock::given(method("POST"))
        .and(path("/chat/completions"))
        .respond_with(ResponseTemplate::new(200).set_body_json(ok("Done.")))
        .expect(3)
        .mount(upstream)
        .await;
    assert_eq!(
        post_chat(
            &running,
            &chat_body("Be brief.", "the flaky test fails again")
        )
        .await
        .status(),
        200
    );
    assert_eq!(
        post_chat(&running, &chat_body("Be brief.", "still failing"))
            .await
            .status(),
        200
    );
    assert_eq!(
        post_chat(
            &running,
            &chat_body("You are verbose.", "write the release notes")
        )
        .await
        .status(),
        200
    );
    let received = upstream
        .received_requests()
        .await
        .expect("received requests");
    let bodies: Vec<Value> = received
        .iter()
        .map(|request| serde_json::from_slice(&request.body).expect("json"))
        .collect();
    assert!(
        bodies[0]["messages"][0]["content"]
            .as_str()
            .expect("system")
            .contains(
                "### fix-flaky-test\nStabilise a flaky test before merging\n1. Run it twice."
            ),
        "{}",
        bodies[0]
    );
    assert_eq!(
        bodies[1]["messages"][0]["content"],
        bodies[0]["messages"][0]["content"]
    );
    assert_eq!(bodies[2]["messages"][0]["content"], "You are verbose.");
    let skills_dir = running.state.store.skills_dir();
    wait_for(|| {
        evolution::usage::load(&skills_dir)
            .expect("ledger")
            .get("testing/fix-flaky-test")
            .is_some_and(|usage| usage.use_count == 2)
    })
    .await;
}

#[tokio::test]
async fn anthropic_requests_keep_their_cache_marker_last() {
    let running = start(
        Settings {
            memory_inject: true,
            ..Settings::default()
        },
        true,
    )
    .await;
    let upstream = running.upstream.as_ref().expect("an upstream");
    let client = reqwest::Client::new();
    client
        .post(running.url("/hermes/memory"))
        .json(&json!({"target": "user", "action": "add", "text": "Answers in Chinese."}))
        .send()
        .await
        .expect("send");
    let reply = json!({
        "id": "msg_1",
        "type": "message",
        "role": "assistant",
        "model": "m",
        "content": [{"type": "text", "text": "Reading."}],
        "stop_reason": "end_turn",
        "stop_sequence": null,
        "usage": {"input_tokens": 5, "output_tokens": 2}
    });
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .respond_with(ResponseTemplate::new(200).set_body_json(&reply))
        .expect(1)
        .mount(upstream)
        .await;
    let body = json!({
        "model": "m",
        "max_tokens": 100,
        "system": [{"type": "text", "text": "Be brief.", "cache_control": {"type": "ephemeral"}}],
        "messages": [{"role": "user", "content": "hi"}]
    });
    let response = client
        .post(running.url("/v1/messages"))
        .header(UPSTREAM, running.endpoint("/v1/messages"))
        .header("x-api-key", "secret-key")
        .header("anthropic-version", "2023-06-01")
        .json(&body)
        .send()
        .await
        .expect("send");
    assert_eq!(response.status(), 200);
    assert_eq!(response.json::<Value>().await.expect("json"), reply);
    let received = upstream
        .received_requests()
        .await
        .expect("received requests");
    assert_eq!(
        received[0].headers.get("x-api-key").expect("api key"),
        "secret-key"
    );
    assert_eq!(
        received[0]
            .headers
            .get("anthropic-version")
            .expect("version"),
        "2023-06-01"
    );
    let sent: Value = serde_json::from_slice(&received[0].body).expect("json");
    let system = sent["system"].as_array().expect("system blocks");
    assert_eq!(system.len(), 2);
    assert!(
        system[0]["text"]
            .as_str()
            .expect("text")
            .contains("- Answers in Chinese.")
    );
    assert_eq!(system[1]["cache_control"]["type"], "ephemeral");
    let session = evolution::observe::session_key("Be brief.", &[]);
    let observation = read_observation(&running, &session).await;
    assert_eq!(observation["wire"], "messages");
    assert_eq!(observation["finish_reason"], "end_turn");
    assert_eq!(observation["reply_excerpt"], "Reading.");
    assert_eq!(observation["usage"]["input_tokens"], 5);
}

#[tokio::test]
async fn requests_without_a_safe_target_are_refused() {
    let running = start(Settings::default(), false).await;
    let client = reqwest::Client::new();
    let response = client
        .post(running.url("/v1/chat/completions"))
        .json(&json!({"model": "m", "messages": []}))
        .send()
        .await
        .expect("send");
    assert_eq!(response.status(), 400);
    let value: Value = response.json().await.expect("json");
    assert!(
        value["error"]["message"]
            .as_str()
            .expect("message")
            .contains("does not say where"),
        "{value}"
    );
    for target in [
        "http://10.0.0.5:9000/v1/messages".to_string(),
        format!("http://127.0.0.1:{}/v1/messages", running.address.port()),
        "ftp://example.com/v1/messages".to_string(),
    ] {
        let response = client
            .post(running.url("/v1/messages"))
            .header(UPSTREAM, &target)
            .json(&json!({"model": "m"}))
            .send()
            .await
            .expect("send");
        assert_eq!(response.status(), 400, "{target}");
    }
    let looped = client
        .post(running.url("/v1/messages"))
        .header(UPSTREAM, "https://api.example.com/v1/messages")
        .header("x-coding-assistant-relayed", "1")
        .json(&json!({"model": "m"}))
        .send()
        .await
        .expect("send");
    assert_eq!(looped.status(), 508);
    assert_eq!(running.state.relayed(), 5);
    assert_eq!(
        std::fs::read_dir(running.observations())
            .map(|entries| entries.count())
            .unwrap_or(0),
        0
    );
}

#[tokio::test]
async fn provider_errors_are_passed_through_and_noted() {
    let running = start(Settings::default(), true).await;
    let upstream = running.upstream.as_ref().expect("an upstream");
    let error = json!({"error": {"message": "rate limited", "type": "rate_limit_error"}});
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(429).set_body_json(&error))
        .mount(upstream)
        .await;
    let response = post_chat(&running, &chat_body("Be brief.", "hi")).await;
    assert_eq!(response.status(), 429);
    assert_eq!(response.json::<Value>().await.expect("json"), error);
    let session = evolution::observe::session_key("Be brief.", &[]);
    let observation = read_observation(&running, &session).await;
    assert_eq!(observation["status"], 429);
    assert!(
        observation["error"]
            .as_str()
            .expect("error")
            .starts_with("HTTP 429: "),
        "{observation}"
    );

    let unreachable = reqwest::Client::new()
        .post(running.url("/v1/chat/completions"))
        .header(UPSTREAM, "http://127.0.0.1:9/chat/completions")
        .json(&chat_body("Be brief.", "again"))
        .send()
        .await
        .expect("send");
    assert_eq!(unreachable.status(), 502);
    let value: Value = unreachable.json().await.expect("json");
    assert!(
        value["error"]["message"]
            .as_str()
            .expect("message")
            .contains("could not reach"),
        "{value}"
    );
}

#[tokio::test]
async fn the_management_api_shows_and_edits_the_store() {
    let running = start(Settings::default(), true).await;
    let client = reqwest::Client::new();
    let health: Value = client
        .get(running.url("/hermes/health"))
        .send()
        .await
        .expect("send")
        .json()
        .await
        .expect("json");
    assert_eq!(health["status"], "ok");
    assert_eq!(health["skills"], 0);
    assert_eq!(health["sessions"], 0);
    assert_eq!(health["distillation_ready"], false);
    assert_eq!(
        health["memory"]["memory"]["entries"]
            .as_array()
            .expect("list")
            .len(),
        0
    );

    let changed: Value = client
        .post(running.url("/hermes/settings"))
        .json(&json!({"memory_inject": true, "evolve_interval_s": 120}))
        .send()
        .await
        .expect("send")
        .json()
        .await
        .expect("json");
    assert_eq!(changed["memory_inject"], true);
    assert_eq!(changed["evolve_interval_s"], 120);
    assert_eq!(running.state.settings().memory_inject, true);
    let shown: Value = client
        .get(running.url("/hermes/settings"))
        .send()
        .await
        .expect("send")
        .json()
        .await
        .expect("json");
    assert_eq!(shown, changed);

    async fn memory_call(request: reqwest::RequestBuilder) -> Value {
        let response = request.send().await.expect("send");
        assert!(response.status().is_success(), "{}", response.status());
        response.json().await.expect("json")
    }
    let added = memory_call(
        client
            .post(running.url("/hermes/memory"))
            .json(&json!({"target": "memory", "action": "add", "text": "Prefer focused tests."})),
    )
    .await;
    assert_eq!(added, json!({"result": "true", "target": "memory"}));
    let duplicate = memory_call(
        client
            .post(running.url("/hermes/memory"))
            .json(&json!({"target": "memory", "action": "add", "text": "Prefer focused tests."})),
    )
    .await;
    assert_eq!(duplicate["result"], "false");
    let rejected = client
        .post(running.url("/hermes/memory"))
        .json(&json!({"target": "memory", "action": "remove", "text": "not there"}))
        .send()
        .await
        .expect("send");
    assert_eq!(rejected.status(), 400);
    assert_eq!(
        client
            .delete(running.url("/hermes/memory"))
            .send()
            .await
            .expect("send")
            .status(),
        400
    );
    let shown: Value = client
        .get(running.url("/hermes/memory"))
        .send()
        .await
        .expect("send")
        .json()
        .await
        .expect("json");
    assert_eq!(shown["memory"]["entries"][0], "Prefer focused tests.");
    assert_eq!(shown["memory"]["limit"], 2200);
    let cleared = memory_call(client.delete(running.url("/hermes/memory?target=user"))).await;
    assert_eq!(cleared, json!({"cleared": "user"}));
    let removed =
        memory_call(client.post(running.url("/hermes/memory")).json(
            &json!({"target": "memory", "action": "remove", "text": "Prefer focused tests."}),
        ))
        .await;
    assert_eq!(removed["result"], "1");
    let shown: Value = client
        .get(running.url("/hermes/memory"))
        .send()
        .await
        .expect("send")
        .json()
        .await
        .expect("json");
    assert_eq!(
        shown["memory"]["entries"].as_array().expect("list").len(),
        0
    );

    let skills_dir = running.state.store.skills_dir();
    evolution::skill::create_skill(
        &skills_dir,
        "testing",
        "fix-flaky-test",
        "Stabilise a flaky test",
        "1. Run it twice.",
    )
    .expect("skill");
    evolution::skill::create_skill(
        &skills_dir,
        "docs",
        "release-notes",
        "Write release notes",
        "1. Read the changelog.",
    )
    .expect("skill");
    let listed: Value = client
        .get(running.url("/hermes/skills"))
        .send()
        .await
        .expect("send")
        .json()
        .await
        .expect("json");
    let skills = listed["skills"].as_array().expect("list");
    assert_eq!(skills.len(), 2);
    assert_eq!(skills[0]["category"], "docs");
    assert_eq!(skills[1]["name"], "fix-flaky-test");
    assert_eq!(skills[0]["state"], "active");
    let skill: Value = client
        .get(running.url("/hermes/skills/testing/fix-flaky-test"))
        .send()
        .await
        .expect("send")
        .json()
        .await
        .expect("json");
    assert_eq!(skill["meta"]["name"], "fix-flaky-test");
    assert_eq!(skill["body"], "1. Run it twice.");
    assert!(
        skill["text"]
            .as_str()
            .expect("file")
            .starts_with("---\nname: \"fix-flaky-test\"\n")
    );
    assert_eq!(
        client
            .get(running.url("/hermes/skills/testing/missing"))
            .send()
            .await
            .expect("send")
            .status(),
        404
    );
    assert_eq!(
        client
            .get(running.url("/hermes/skills/..%2F..%2Fetc/passwd"))
            .send()
            .await
            .expect("send")
            .status(),
        404
    );
    let deleted: Value = client
        .delete(running.url("/hermes/skills/testing/fix-flaky-test"))
        .send()
        .await
        .expect("send")
        .json()
        .await
        .expect("json");
    assert_eq!(deleted, json!({"deleted": true}));
    let deleted: Value = client
        .delete(running.url("/hermes/skills/testing/fix-flaky-test"))
        .send()
        .await
        .expect("send")
        .json()
        .await
        .expect("json");
    assert_eq!(deleted, json!({"deleted": false}));
    assert_eq!(
        evolution::skill::list_skills(&skills_dir)
            .expect("skills")
            .len(),
        1
    );

    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(200).set_body_json(ok("Done.")))
        .mount(running.upstream.as_ref().expect("an upstream"))
        .await;
    assert_eq!(
        post_chat(&running, &chat_body("Be brief.", "hi"))
            .await
            .status(),
        200
    );
    let session = evolution::observe::session_key("Be brief.", &[]);
    read_observation(&running, &session).await;
    let observations: Value = client
        .get(running.url("/hermes/observations"))
        .send()
        .await
        .expect("send")
        .json()
        .await
        .expect("json");
    let sessions = observations["sessions"].as_array().expect("list");
    assert_eq!(sessions.len(), 1);
    assert_eq!(sessions[0]["session"], session);
    assert_eq!(sessions[0]["requests"], 1);
    assert_eq!(sessions[0]["model"], "m");
    let removed: Value = client
        .delete(running.url("/hermes/observations"))
        .send()
        .await
        .expect("send")
        .json()
        .await
        .expect("json");
    assert_eq!(removed["removed"], 2);
    let observations: Value = client
        .get(running.url("/hermes/observations"))
        .send()
        .await
        .expect("send")
        .json()
        .await
        .expect("json");
    assert_eq!(observations["sessions"].as_array().expect("list").len(), 0);
}

#[tokio::test]
async fn an_evolve_turns_the_observed_conversation_into_memory_and_skills() {
    let running = start(Settings::default(), true).await;
    let upstream = running.upstream.as_ref().expect("an upstream");
    Mock::given(method("POST"))
        .and(body_string_contains(r#""content":"hi""#))
        .respond_with(ResponseTemplate::new(200).set_body_json(ok("Done.")))
        .expect(1)
        .mount(upstream)
        .await;
    let answer = json!({"choices": [{"message": {"role": "assistant", "content": "```json\n{\"memory\": [\"The release gate runs the focused tests first.\"], \"user_profile\": [], \"skills\": [{\"name\": \"verify-before-push\", \"description\": \"Run the focused tests before pushing\", \"steps\": [\"Run them\", \"Read every failure\"]}], \"feedback\": []}\n```"}, "finish_reason": "stop"}], "usage": {"total_tokens": 400}});
    Mock::given(method("POST"))
        .and(body_string_contains("distil"))
        .respond_with(ResponseTemplate::new(200).set_body_json(&answer))
        .expect(1)
        .mount(upstream)
        .await;
    assert_eq!(
        post_chat(&running, &chat_body("Be brief.", "hi"))
            .await
            .status(),
        200
    );
    let session = evolution::observe::session_key("Be brief.", &[]);
    read_observation(&running, &session).await;

    let record: Value = reqwest::Client::new()
        .post(running.url("/hermes/evolve?wait=true"))
        .send()
        .await
        .expect("send")
        .json()
        .await
        .expect("json");
    assert_eq!(record["ok"], true, "{record}");
    assert_eq!(record["trigger"], "api");
    assert_eq!(record["sessions"][0], session);
    assert_eq!(
        record["report"]["memory_added"][0],
        "The release gate runs the focused tests first."
    );
    assert_eq!(
        record["report"]["skills_created"][0],
        "auto-generated/verify-before-push"
    );
    assert_eq!(record["model"], "m");
    assert_eq!(record["usage"]["total_tokens"], 400);
    assert!(record["through"].is_string());
    let store = &running.state.store;
    assert!(store.memory_dir().join("MEMORY.md").is_file());
    assert!(
        store
            .skills_dir()
            .join("auto-generated")
            .join("verify-before-push")
            .join(evolution::skill::SKILL_FILE)
            .is_file()
    );
    let distillations: Vec<_> = upstream
        .received_requests()
        .await
        .expect("received requests")
        .into_iter()
        .filter(|request| String::from_utf8_lossy(&request.body).contains("You distil"))
        .collect();
    assert_eq!(distillations.len(), 1);
    let sent: Value = serde_json::from_slice(&distillations[0].body).expect("json");
    assert_eq!(sent["model"], "m");
    assert_eq!(sent["stream"], false);
    assert!(
        sent["messages"][0]["content"]
            .as_str()
            .expect("instructions")
            .contains("Current memory:")
    );
    assert!(
        sent["messages"][1]["content"]
            .as_str()
            .expect("material")
            .contains("[user] hi")
    );
    assert_eq!(
        distillations[0]
            .headers
            .get("authorization")
            .map(|value| value.to_str().expect("header text")),
        Some("Bearer secret-key")
    );

    let again: Value = reqwest::Client::new()
        .post(running.url("/hermes/evolve?wait=true"))
        .send()
        .await
        .expect("send")
        .json()
        .await
        .expect("json");
    assert_eq!(again["ok"], true, "{again}");
    assert!(again["report"].is_null());
    assert!(
        again["skipped"]
            .as_str()
            .expect("skipped")
            .contains("nothing")
    );
}

#[tokio::test]
async fn an_evolve_without_a_remembered_endpoint_says_so() {
    let running = start(Settings::default(), true).await;
    let record: Value = reqwest::Client::new()
        .post(running.url("/hermes/evolve?wait=true"))
        .send()
        .await
        .expect("send")
        .json()
        .await
        .expect("json");
    assert_eq!(record["ok"], false);
    assert!(
        record["error"]
            .as_str()
            .expect("error")
            .contains("no model request"),
        "{record}"
    );
    let started: Value = reqwest::Client::new()
        .post(running.url("/hermes/evolve"))
        .send()
        .await
        .expect("send")
        .json()
        .await
        .expect("json");
    assert_eq!(started, json!({"started": true}));
}
