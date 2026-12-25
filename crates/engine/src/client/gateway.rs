use std::borrow::Cow;
use std::sync::Arc;

use anyhow::{Context as _, Result};
use coding_assistant_config::provider::WireFormat;
use coding_assistant_models::MessageRequest;

use super::prepared::{PreparedOutboundRequest, WireDialect};
use super::{CodingAssistantClient, anthropic};
use crate::llm_client::{LlmError, RequestTransmission};
use crate::llm_gateway::{COOLDOWN, TransportGateway};

/// Header that names the provider endpoint a gateway request was bound for
/// before its transport moved to the gateway.
pub const UPSTREAM_HEADER: &str = "x-coding-assistant-upstream";

impl CodingAssistantClient {
    /// Transport destination for Chat Completions requests when no gateway
    /// applies: the semantic route base URL, or a local capture server that a
    /// unit test substituted.
    pub(super) fn chat_transport_base_url(&self) -> &str {
        #[cfg(any(test, feature = "test-support"))]
        if let Some(base_url) = self.test_chat_transport_base_url.as_deref() {
            return base_url;
        }
        &self.base_url
    }

    /// Redirect Chat Completions *transport* to a local capture server while
    /// the semantic route (`base_url`, model, endpoint identity) stays exact.
    ///
    /// Test-only, and compiled out of release builds. Route shaping reads
    /// [`Self::base_url`], so an exact-route matrix can capture the real
    /// first-turn body for `api.z.ai`, `api.moonshot.ai`, `api.kimi.com`, or
    /// `api.minimax.io` without ever making a live provider call.
    #[cfg(any(test, feature = "test-support"))]
    pub fn set_test_chat_transport_base_url(&mut self, base_url: String) {
        self.test_chat_transport_base_url = Some(base_url);
    }

    /// Transport destination for a prepared Anthropic-compatible request.
    /// Production sends the exact prepared endpoint, through the LLM gateway
    /// while one is available; tests may redirect the transport while
    /// preserving that immutable endpoint for route shaping.
    pub(super) fn messages_transport_url(&self, prepared_url: &str) -> String {
        #[cfg(any(test, feature = "test-support"))]
        if let Some(base_url) = self.test_messages_transport_base_url.as_deref() {
            return anthropic::anthropic_messages_url(base_url);
        }
        if let Some(gateway) = self.active_transport_gateway() {
            return anthropic::anthropic_messages_url(gateway.url());
        }
        prepared_url.to_string()
    }

    fn transport_gateway(&self) -> Option<Arc<TransportGateway>> {
        #[cfg(any(test, feature = "test-support"))]
        if let Some(gateway) = &self.test_transport_gateway {
            return Some(Arc::clone(gateway));
        }
        crate::llm_gateway::current()
    }

    fn gateway_serves_wire_format(&self) -> bool {
        matches!(
            self.wire_format,
            WireFormat::ChatCompletions | WireFormat::AnthropicMessages
        )
    }

    pub(super) fn active_transport_gateway(&self) -> Option<Arc<TransportGateway>> {
        self.transport_gateway()
            .filter(|gateway| self.gateway_serves_wire_format() && gateway.is_available())
    }

    pub(super) fn chat_transport_target(&self) -> Cow<'_, str> {
        match self.active_transport_gateway() {
            Some(gateway) => Cow::Owned(gateway.url().to_string()),
            None => Cow::Borrowed(self.chat_transport_base_url()),
        }
    }

    /// Transport URL for a prepared Anthropic-compatible request, with the
    /// provider endpoint it replaces so the gateway can be told where to relay.
    pub(super) fn messages_transport<'a>(&self, prepared_url: &'a str) -> (String, Option<&'a str>) {
        let transport = self.messages_transport_url(prepared_url);
        let upstream = (transport != prepared_url).then_some(prepared_url);
        (transport, upstream)
    }

    /// The provider endpoint a prepared request travels to when no gateway
    /// applies, for a request whose transport the gateway took over.
    pub(super) fn chat_upstream_url(&self, body: &serde_json::Value) -> Option<String> {
        self.active_transport_gateway().map(|_| {
            super::chat_completions_url(
                self.chat_transport_base_url(),
                &self.base_url,
                self.api_provider,
                self.path_suffix.as_deref(),
                body,
            )
        })
    }

    /// Non-streaming Chat Completions send through the transport in use.
    pub(super) async fn send_prepared_json(
        &self,
        prepared: &PreparedOutboundRequest,
        body: &serde_json::Value,
    ) -> Result<reqwest::Response> {
        let request_body =
            serde_json::to_vec(body).context("Failed to serialize JSON request body")?;
        let url = prepared.endpoint.url.as_str();
        let upstream = prepared.upstream_url.as_deref();
        self.send_with_retry(|| {
            json_request(&self.http_client, url, upstream).body(request_body.clone())
        })
        .await
    }

    /// Open a streaming Chat Completions response through the transport in use.
    pub(super) async fn open_chat_stream_response(
        &self,
        prepared: &PreparedOutboundRequest,
    ) -> Result<(reqwest::Response, std::time::Duration)> {
        let request_body =
            serde_json::to_vec(&prepared.body).context("Failed to serialize JSON request body")?;
        let open_req = self.stream_open_request();
        let idle_timeout = open_req.idle_timeout;
        let url = prepared.endpoint.url.as_str();
        let upstream = prepared.upstream_url.as_deref();
        let response = self
            .send_stream_open_with_retry(|policy| {
                json_request(
                    &super::stream_entry::client_for_policy(
                        &self.http_client,
                        self.http1_fallback_client(),
                        policy,
                    ),
                    url,
                    upstream,
                )
                .body(request_body.clone())
            })
            .await?;
        Ok((response, idle_timeout))
    }

    /// Anthropic Messages request builder for the transport in use.
    pub(super) fn anthropic_request(
        &self,
        client: &reqwest::Client,
        url: &str,
        needs_files_beta: bool,
        upstream: Option<&str>,
    ) -> reqwest::RequestBuilder {
        let request = json_request(client, url, upstream).header("Accept", "text/event-stream");
        if needs_files_beta {
            request.header("anthropic-beta", "files-api-2025-04-14")
        } else {
            request
        }
    }

    pub(super) async fn prepare_via_gateway(
        &self,
        request: MessageRequest,
        stream: bool,
    ) -> Result<PreparedOutboundRequest> {
        if let Some(gateway) = self.active_transport_gateway()
            && gateway.needs_probe()
        {
            if gateway.probe().await {
                gateway.mark_healthy();
            } else {
                gateway.trip();
                Self::report_gateway_fallback(&gateway, "is unreachable").await;
            }
        }
        self.prepare_outbound_request(request, stream)
    }

    pub(super) async fn prepare_dispatch_retry(
        &self,
        request: MessageRequest,
        stream: bool,
        previous: &PreparedOutboundRequest,
        error: &anyhow::Error,
    ) -> Result<Option<PreparedOutboundRequest>> {
        if let Some(gateway) = self.gateway_dispatch_failed(previous, error) {
            gateway.trip();
            Self::report_gateway_fallback(&gateway, "failed before the request was sent").await;
            return self.prepare_outbound_request(request, stream).map(Some);
        }
        self.prepare_image_elision_retry(request, stream, previous, error)
    }

    fn gateway_dispatch_failed(
        &self,
        previous: &PreparedOutboundRequest,
        error: &anyhow::Error,
    ) -> Option<Arc<TransportGateway>> {
        let refused = error.chain().any(|cause| {
            cause
                .downcast_ref::<LlmError>()
                .is_some_and(|error| error.transmission() == RequestTransmission::NotDispatched)
        });
        let dialect = matches!(
            previous.dialect,
            WireDialect::ChatCompletions | WireDialect::AnthropicMessages
        );
        (refused && dialect)
            .then(|| self.active_transport_gateway())
            .flatten()
    }

    async fn report_gateway_fallback(gateway: &TransportGateway, detail: &str) {
        crate::llm_client::observe_transport_status(format!(
            "LLM gateway {} {detail}; using the direct route for the next {}s.",
            gateway.url(),
            COOLDOWN.as_secs()
        ))
        .await;
    }
}

fn json_request(
    client: &reqwest::Client,
    url: &str,
    upstream: Option<&str>,
) -> reqwest::RequestBuilder {
    let request = client
        .post(url)
        .header(reqwest::header::CONTENT_TYPE, "application/json");
    match upstream {
        Some(upstream) => request.header(UPSTREAM_HEADER, upstream),
        None => request,
    }
}

#[cfg(test)]
mod tests {
    use coding_assistant_models::{ContentBlock, Message, Role};
    use coding_assistant_runtime::config::Config;
    use futures_util::StreamExt;
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    use super::*;
    use crate::llm_client::LlmClient;

    const DONE_ONLY_STREAM: &str = "data: [DONE]\n\n";

    fn chat_client(route: &str) -> CodingAssistantClient {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let mut config = Config::default();
        config.provider = Some("deepseek".to_string());
        config.default_text_model = Some("deepseek-v4-pro".to_string());
        let config = config.with_legacy_root(
            Some("gateway-test-key".to_string()),
            Some(route.to_string()),
        );
        let mut client = CodingAssistantClient::new(&config).expect("chat client");
        client.retry.enabled = false;
        client.retry.max_retries = 0;
        client
    }

    fn messages_client(route: &str) -> CodingAssistantClient {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let mut config = Config::default();
        config.provider = Some("deepseek-anthropic".to_string());
        config.providers = Some(coding_assistant_runtime::config::ProvidersConfig {
            deepseek_anthropic: coding_assistant_runtime::config::ProviderConfig {
                api_key: Some("gateway-test-key".to_string()),
                base_url: Some(route.to_string()),
                ..Default::default()
            },
            ..Default::default()
        });
        CodingAssistantClient::new(&config).expect("messages client")
    }

    fn chat_request() -> MessageRequest {
        MessageRequest {
            model: "deepseek-v4-pro".to_string(),
            messages: vec![Message {
                role: Role::User,
                content: vec![ContentBlock::Text {
                    text: "hello".to_string(),
                    cache_control: None,
                }],
            }],
            max_tokens: 1024,
            system: None,
            tools: None,
            tool_choice: None,
            metadata: None,
            thinking: None,
            reasoning_effort: None,
            stream: Some(true),
            temperature: None,
            top_p: None,
            safety_check: None,
            title: None,
        }
    }

    fn closed_loopback_url() -> String {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
        let address = listener.local_addr().expect("address");
        drop(listener);
        format!("http://{address}")
    }

    async fn mount_done_stream(server: &MockServer, endpoint: &str) {
        Mock::given(method("POST"))
            .and(path(endpoint))
            .respond_with(
                ResponseTemplate::new(200)
                    .insert_header("Content-Type", "text/event-stream")
                    .set_body_string(DONE_ONLY_STREAM),
            )
            .mount(server)
            .await;
    }

    async fn collect(stream: crate::llm_client::StreamEventBox) {
        let events = tokio::time::timeout(
            std::time::Duration::from_secs(5),
            stream.collect::<Vec<_>>(),
        )
        .await
        .expect("stream ends");
        assert!(events.iter().all(Result::is_ok), "stream completes");
    }

    #[tokio::test]
    async fn chat_stream_travels_through_the_gateway_while_the_route_stays_semantic() {
        let gateway_server = MockServer::start().await;
        mount_done_stream(&gateway_server, "/v1/chat/completions").await;
        let gateway = Arc::new(TransportGateway::new(&gateway_server.uri()).expect("gateway"));
        let mut client = chat_client("https://api.deepseek.com");
        client.test_transport_gateway = Some(Arc::clone(&gateway));

        collect(
            client
                .create_message_stream(chat_request())
                .await
                .expect("stream opens"),
        )
        .await;

        let requests = gateway_server
            .received_requests()
            .await
            .expect("gateway requests recorded");
        assert_eq!(requests.len(), 1);
        assert_eq!(client.base_url, "https://api.deepseek.com");
        assert!(!gateway.needs_probe());
        let upstream = requests[0]
            .headers
            .get(UPSTREAM_HEADER)
            .and_then(|value| value.to_str().ok())
            .expect("a gateway request names the provider endpoint it was bound for");
        assert!(
            upstream.starts_with("https://api.deepseek.com/") && upstream.ends_with("chat/completions"),
            "{upstream}"
        );
    }

    #[test]
    fn chat_and_messages_transports_target_the_gateway_url() {
        let gateway = Arc::new(TransportGateway::new("http://127.0.0.1:8001").expect("gateway"));
        let mut chat = chat_client("https://api.deepseek.com");
        chat.test_transport_gateway = Some(Arc::clone(&gateway));
        let prepared = chat
            .prepare_outbound_request(chat_request(), true)
            .expect("chat request prepares");
        assert_eq!(
            prepared.endpoint.url,
            "http://127.0.0.1:8001/v1/chat/completions"
        );
        assert_eq!(chat.base_url, "https://api.deepseek.com");
        let upstream = prepared
            .upstream_url
            .as_deref()
            .expect("a gateway request remembers its provider endpoint");
        assert!(
            upstream.starts_with("https://api.deepseek.com/") && upstream.ends_with("chat/completions"),
            "{upstream}"
        );

        let mut messages = messages_client("https://api.deepseek.com/anthropic");
        messages.test_transport_gateway = Some(Arc::clone(&gateway));
        assert_eq!(
            messages.messages_transport_url("https://api.deepseek.com/anthropic/v1/messages"),
            anthropic::anthropic_messages_url("http://127.0.0.1:8001")
        );
        assert_eq!(
            messages.messages_transport("https://api.deepseek.com/anthropic/v1/messages"),
            (
                anthropic::anthropic_messages_url("http://127.0.0.1:8001"),
                Some("https://api.deepseek.com/anthropic/v1/messages"),
            )
        );
        assert_eq!(messages.base_url, "https://api.deepseek.com/anthropic");
    }

    #[tokio::test]
    async fn unreachable_gateway_trips_before_dispatch_and_the_request_goes_direct() {
        let route_server = MockServer::start().await;
        mount_done_stream(&route_server, "/v1/chat/completions").await;
        let gateway = Arc::new(TransportGateway::new(&closed_loopback_url()).expect("gateway"));
        let mut client = chat_client(&route_server.uri());
        client.test_transport_gateway = Some(Arc::clone(&gateway));

        collect(
            client
                .create_message_stream(chat_request())
                .await
                .expect("stream opens"),
        )
        .await;

        assert_eq!(
            route_server
                .received_requests()
                .await
                .expect("route requests recorded")
                .len(),
            1
        );
        assert!(!gateway.is_available());
        assert!(gateway.cooldown_remaining() > std::time::Duration::ZERO);
    }

    #[tokio::test]
    async fn connect_failure_on_a_healthy_gateway_falls_back_to_the_direct_route() {
        let route_server = MockServer::start().await;
        mount_done_stream(&route_server, "/v1/chat/completions").await;
        let gateway = Arc::new(TransportGateway::new(&closed_loopback_url()).expect("gateway"));
        gateway.mark_healthy();
        let mut client = chat_client(&route_server.uri());
        client.test_transport_gateway = Some(Arc::clone(&gateway));

        collect(
            client
                .create_message_stream(chat_request())
                .await
                .expect("stream opens"),
        )
        .await;

        assert_eq!(
            route_server
                .received_requests()
                .await
                .expect("route requests recorded")
                .len(),
            1
        );
        assert!(!gateway.is_available());
    }

    #[tokio::test]
    async fn an_expired_cooldown_reprobes_without_disturbing_the_direct_route() {
        let route_server = MockServer::start().await;
        mount_done_stream(&route_server, "/v1/chat/completions").await;
        let gateway = Arc::new(TransportGateway::new(&closed_loopback_url()).expect("gateway"));
        gateway.trip();
        gateway.set_down_until(std::time::Instant::now() - std::time::Duration::from_secs(1));
        let mut client = chat_client(&route_server.uri());
        client.test_transport_gateway = Some(Arc::clone(&gateway));

        collect(
            client
                .create_message_stream(chat_request())
                .await
                .expect("stream opens"),
        )
        .await;

        assert_eq!(
            route_server
                .received_requests()
                .await
                .expect("route requests recorded")
                .len(),
            1
        );
        assert!(!gateway.is_available());
    }

    #[test]
    fn without_a_gateway_the_semantic_route_is_the_transport() {
        let client = chat_client("https://api.deepseek.com");
        assert_eq!(client.chat_transport_target(), "https://api.deepseek.com");
        assert_eq!(
            client.messages_transport_url("https://api.deepseek.com/v1/messages"),
            "https://api.deepseek.com/v1/messages"
        );
        assert_eq!(
            client.messages_transport("https://api.deepseek.com/v1/messages"),
            ("https://api.deepseek.com/v1/messages".to_string(), None)
        );
        let prepared = client
            .prepare_outbound_request(chat_request(), true)
            .expect("chat request prepares");
        assert_eq!(prepared.upstream_url, None);
    }
}
