use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::redact::redact_sensitive_text;

/// The wire of an OpenAI Chat Completions request.
pub const WIRE_CHAT: &str = "chat";
/// The wire of an Anthropic Messages request.
pub const WIRE_MESSAGES: &str = "messages";
const REPLY_EXCERPT_CHARS: usize = 600;
const ARGUMENT_EXCERPT_CHARS: usize = 300;
const SYSTEM_EXCERPT_CHARS: usize = 500;

/// How much of each message, and of the whole conversation, a snapshot keeps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SnapshotBudget {
    /// The most characters kept from any one message.
    pub per_message: usize,
    /// The most characters kept from the whole conversation; the tail wins.
    pub total: usize,
}

impl Default for SnapshotBudget {
    fn default() -> Self {
        Self {
            per_message: 6_000,
            total: 120_000,
        }
    }
}

/// One tool call the model made, as seen from the relay.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolCallNote {
    /// The tool's wire name.
    pub name: String,
    /// The start of the arguments, with credentials removed.
    pub arguments_excerpt: String,
}

/// What one relayed model request looked like.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Observation {
    /// RFC 3339 time the response completed.
    pub at: String,
    /// The session key: a digest of the system prompt and the tool catalog.
    pub session: String,
    /// `chat` or `messages`.
    pub wire: String,
    /// The model id on the wire.
    pub model: String,
    /// The provider host the request went to.
    pub upstream_host: String,
    /// Whether the answer was streamed.
    pub stream: bool,
    /// The HTTP status the provider answered with.
    pub status: u16,
    /// The tool calls of the reply.
    #[serde(default)]
    pub tool_calls: Vec<ToolCallNote>,
    /// The provider's finish or stop reason.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finish_reason: Option<String>,
    /// The start of the reply text.
    #[serde(default)]
    pub reply_excerpt: String,
    /// Why the request failed, when it did.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// The provider's usage object.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usage: Option<Value>,
}

/// `chat` for a Chat Completions path, `messages` for an Anthropic Messages path.
#[must_use]
pub fn wire_for_path(path: &str) -> Option<&'static str> {
    let path = path.split('?').next().unwrap_or(path);
    if path.ends_with("/chat/completions") {
        Some(WIRE_CHAT)
    } else if path.ends_with("/messages") {
        Some(WIRE_MESSAGES)
    } else {
        None
    }
}

/// The text of a `content` value, whatever shape the wire uses.
#[must_use]
pub fn text_of(content: &Value) -> String {
    match content {
        Value::String(text) => text.clone(),
        Value::Array(blocks) => blocks
            .iter()
            .filter_map(|block| {
                block
                    .get("text")
                    .and_then(Value::as_str)
                    .or_else(|| block.get("content").and_then(Value::as_str))
            })
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

/// The prose of a message. Tool calls, tool results and other non-text blocks
/// are left out; they are rendered on their own lines.
#[must_use]
pub fn message_text(content: &Value) -> String {
    match content {
        Value::String(text) => text.clone(),
        Value::Array(blocks) => blocks
            .iter()
            .filter(|block| {
                block
                    .get("type")
                    .and_then(Value::as_str)
                    .is_none_or(|kind| kind == "text")
            })
            .filter_map(|block| block.get("text").and_then(Value::as_str))
            .filter(|text| !text.is_empty())
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

fn excerpt(text: &str, limit: usize) -> String {
    let mut kept: String = text.chars().take(limit).collect();
    if kept.chars().count() < text.chars().count() {
        kept.push('…');
    }
    kept
}

/// A JSON value as text: a JSON string is shown unquoted, anything else as JSON.
fn json_text(value: &Value) -> String {
    value
        .as_str()
        .map(str::to_string)
        .unwrap_or_else(|| value.to_string())
}

/// The system prompt of a request.
#[must_use]
pub fn system_text(wire: &str, body: &Value) -> String {
    match wire {
        WIRE_MESSAGES => body.get("system").map(text_of).unwrap_or_default(),
        _ => body
            .get("messages")
            .and_then(Value::as_array)
            .map(|messages| {
                messages
                    .iter()
                    .filter(|message| message.get("role").and_then(Value::as_str) == Some("system"))
                    .map(|message| text_of(message.get("content").unwrap_or(&Value::Null)))
                    .collect::<Vec<_>>()
                    .join("\n\n")
            })
            .unwrap_or_default(),
    }
}

/// The names of the tools a request offers.
#[must_use]
pub fn tool_names(wire: &str, body: &Value) -> Vec<String> {
    body.get("tools")
        .and_then(Value::as_array)
        .map(|tools| {
            tools
                .iter()
                .filter_map(|tool| {
                    let name = match wire {
                        WIRE_MESSAGES => tool.get("name"),
                        _ => tool.pointer("/function/name").or_else(|| tool.get("name")),
                    };
                    name.and_then(Value::as_str).map(str::to_string)
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Whether the caller asked for a streamed answer.
#[must_use]
pub fn is_streaming(body: &Value) -> bool {
    body.get("stream").and_then(Value::as_bool) == Some(true)
}

/// The model id of a request.
#[must_use]
pub fn model_of(body: &Value) -> String {
    body.get("model")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

/// A stable key for the session a request belongs to: requests that share a
/// system prompt and a tool catalog belong together.
#[must_use]
pub fn session_key(system: &str, tools: &[String]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(system.as_bytes());
    hasher.update(b"\0");
    hasher.update(tools.join("\x1f").as_bytes());
    hasher
        .finalize()
        .iter()
        .take(8)
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn push_capped(lines: &mut String, line: &str) {
    lines.push_str(line);
    lines.push('\n');
}

/// A plain-text rendering of a conversation for the distiller. Each message is
/// cut to `per_message` characters; when the whole is longer than `total` the
/// head is dropped. Credentials are removed.
#[must_use]
pub fn render_conversation(wire: &str, body: &Value, budget: &SnapshotBudget) -> String {
    let mut lines = String::new();
    let system = excerpt(&system_text(wire, body), SYSTEM_EXCERPT_CHARS);
    if !system.is_empty() {
        push_capped(&mut lines, &format!("[system] {system}"));
    }
    let Some(messages) = body.get("messages").and_then(Value::as_array) else {
        return redact_sensitive_text(&lines);
    };
    for message in messages {
        let role = message
            .get("role")
            .and_then(Value::as_str)
            .unwrap_or("?")
            .to_string();
        if role == "system" {
            continue;
        }
        let content = message.get("content").unwrap_or(&Value::Null);
        let text = excerpt(&message_text(content), budget.per_message);
        if !text.is_empty() {
            push_capped(&mut lines, &format!("[{role}] {text}"));
        }
        for block in content.as_array().into_iter().flatten() {
            match block.get("type").and_then(Value::as_str) {
                Some("tool_use") => {
                    let name = block.get("name").and_then(Value::as_str).unwrap_or("?");
                    let input = excerpt(
                        &json_text(block.get("input").unwrap_or(&Value::Null)),
                        ARGUMENT_EXCERPT_CHARS,
                    );
                    push_capped(&mut lines, &format!("[{role} tool_call {name}] {input}"));
                }
                Some("tool_result") => {
                    let result = excerpt(
                        &text_of(block.get("content").unwrap_or(&Value::Null)),
                        budget.per_message,
                    );
                    push_capped(&mut lines, &format!("[tool_result] {result}"));
                }
                _ => {}
            }
        }
        for call in message
            .get("tool_calls")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let name = call
                .pointer("/function/name")
                .and_then(Value::as_str)
                .unwrap_or("?");
            let arguments = excerpt(
                &json_text(call.pointer("/function/arguments").unwrap_or(&Value::Null)),
                ARGUMENT_EXCERPT_CHARS,
            );
            push_capped(
                &mut lines,
                &format!("[{role} tool_call {name}] {arguments}"),
            );
        }
    }
    let text = redact_sensitive_text(&lines);
    if text.chars().count() <= budget.total {
        return text;
    }
    let skip = text.chars().count() - budget.total;
    let mut tail: String = text.chars().skip(skip).collect();
    tail.insert_str(0, "…\n");
    tail
}

/// What the relay could read out of one provider response.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct ResponseNotes {
    /// The tool calls of the reply.
    pub tool_calls: Vec<ToolCallNote>,
    /// The provider's finish or stop reason.
    pub finish_reason: Option<String>,
    /// The start of the reply text.
    pub reply_excerpt: String,
    /// The provider's usage object.
    pub usage: Option<Value>,
}

fn string_at(value: &Value, pointer: &str) -> Option<String> {
    value
        .pointer(pointer)
        .and_then(Value::as_str)
        .map(str::to_string)
}

fn note(name: Option<String>, arguments: &str) -> ToolCallNote {
    ToolCallNote {
        name: name.unwrap_or_else(|| "?".to_string()),
        arguments_excerpt: excerpt(&redact_sensitive_text(arguments), ARGUMENT_EXCERPT_CHARS),
    }
}

fn finish(mut notes: ResponseNotes) -> ResponseNotes {
    notes.reply_excerpt = excerpt(
        &redact_sensitive_text(&notes.reply_excerpt),
        REPLY_EXCERPT_CHARS,
    );
    notes
}

/// Read the tool calls, stop reason, reply text and usage out of a provider
/// response body, streamed or not.
#[must_use]
pub fn read_response(wire: &str, body: &[u8], stream: bool) -> ResponseNotes {
    let text = String::from_utf8_lossy(body);
    let frames = if stream {
        text.lines()
            .filter_map(|line| line.strip_prefix("data:").map(str::trim))
            .filter(|data| *data != "[DONE]" && !data.is_empty())
            .filter_map(|data| serde_json::from_str::<Value>(data).ok())
            .collect::<Vec<_>>()
    } else {
        serde_json::from_str::<Value>(text.trim())
            .into_iter()
            .collect()
    };
    let mut notes = ResponseNotes::default();
    let mut reply = String::new();
    match wire {
        WIRE_MESSAGES => {
            let mut calls: Vec<(String, String)> = Vec::new();
            for frame in &frames {
                match frame.get("type").and_then(Value::as_str) {
                    Some("message_start") => notes.usage = frame.pointer("/message/usage").cloned(),
                    Some("content_block_start") => {
                        let block = frame.get("content_block").unwrap_or(&Value::Null);
                        if block.get("type").and_then(Value::as_str) == Some("tool_use") {
                            calls.push((
                                string_at(block, "/name").unwrap_or_else(|| "?".to_string()),
                                String::new(),
                            ));
                        }
                    }
                    Some("content_block_delta") => {
                        let delta = frame.get("delta").unwrap_or(&Value::Null);
                        match delta.get("type").and_then(Value::as_str) {
                            Some("text_delta") => reply.push_str(
                                delta
                                    .get("text")
                                    .and_then(Value::as_str)
                                    .unwrap_or_default(),
                            ),
                            Some("input_json_delta") => {
                                if let Some(last) = calls.last_mut() {
                                    last.1.push_str(
                                        delta
                                            .get("partial_json")
                                            .and_then(Value::as_str)
                                            .unwrap_or_default(),
                                    );
                                }
                            }
                            _ => {}
                        }
                    }
                    Some("message_delta") => {
                        notes.finish_reason = string_at(frame, "/delta/stop_reason")
                            .or_else(|| string_at(frame, "/stop_reason"));
                        if let Some(usage) = frame.get("usage").filter(|usage| !usage.is_null()) {
                            notes.usage = Some(usage.clone());
                        }
                    }
                    _ => {}
                }
                if !stream {
                    for block in frame
                        .get("content")
                        .and_then(Value::as_array)
                        .into_iter()
                        .flatten()
                    {
                        match block.get("type").and_then(Value::as_str) {
                            Some("text") => reply.push_str(
                                block
                                    .get("text")
                                    .and_then(Value::as_str)
                                    .unwrap_or_default(),
                            ),
                            Some("tool_use") => calls.push((
                                string_at(block, "/name").unwrap_or_else(|| "?".to_string()),
                                block.get("input").map_or(String::new(), Value::to_string),
                            )),
                            _ => {}
                        }
                    }
                    notes.finish_reason = string_at(frame, "/stop_reason");
                    notes.usage = frame.get("usage").filter(|usage| !usage.is_null()).cloned();
                }
            }
            notes.tool_calls = calls
                .into_iter()
                .map(|(name, arguments)| note(Some(name), &arguments))
                .collect();
        }
        _ => {
            let mut calls: Vec<(usize, String, String)> = Vec::new();
            for frame in &frames {
                if !stream {
                    reply.push_str(
                        &string_at(frame, "/choices/0/message/content").unwrap_or_default(),
                    );
                    notes.finish_reason = string_at(frame, "/choices/0/finish_reason");
                    for call in frame
                        .pointer("/choices/0/message/tool_calls")
                        .and_then(Value::as_array)
                        .into_iter()
                        .flatten()
                    {
                        calls.push((
                            call.get("index").and_then(Value::as_u64).unwrap_or(0) as usize,
                            string_at(call, "/function/name").unwrap_or_default(),
                            string_at(call, "/function/arguments").unwrap_or_default(),
                        ));
                    }
                } else {
                    reply.push_str(
                        &string_at(frame, "/choices/0/delta/content").unwrap_or_default(),
                    );
                    if let Some(reason) = string_at(frame, "/choices/0/finish_reason") {
                        notes.finish_reason = Some(reason);
                    }
                    for call in frame
                        .pointer("/choices/0/delta/tool_calls")
                        .and_then(Value::as_array)
                        .into_iter()
                        .flatten()
                    {
                        let index = call.get("index").and_then(Value::as_u64).unwrap_or(0) as usize;
                        let name = string_at(call, "/function/name").unwrap_or_default();
                        let arguments = string_at(call, "/function/arguments").unwrap_or_default();
                        match calls.iter_mut().find(|(at, _, _)| *at == index) {
                            Some((_, known, seen)) => {
                                if !name.is_empty() {
                                    known.clone_from(&name);
                                }
                                seen.push_str(&arguments);
                            }
                            None => calls.push((index, name, arguments)),
                        }
                    }
                }
                if let Some(usage) = frame.get("usage").filter(|usage| usage.is_object()) {
                    notes.usage = Some(usage.clone());
                }
            }
            notes.tool_calls = calls
                .into_iter()
                .map(|(_, name, arguments)| note(Some(name), &arguments))
                .collect();
        }
    }
    notes.reply_excerpt = reply;
    finish(notes)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn the_wire_follows_the_path_and_the_session_follows_the_prompt() {
        assert_eq!(wire_for_path("/v1/chat/completions"), Some(WIRE_CHAT));
        assert_eq!(
            wire_for_path("/anthropic/v1/messages?beta=true"),
            Some(WIRE_MESSAGES)
        );
        assert_eq!(wire_for_path("/v1/models"), None);
        let body = json!({"model": "m", "messages": [{"role": "system", "content": "You are brief."}, {"role": "user", "content": "hi"}], "tools": [{"type": "function", "function": {"name": "shell"}}]});
        assert_eq!(system_text(WIRE_CHAT, &body), "You are brief.");
        assert_eq!(tool_names(WIRE_CHAT, &body), ["shell"]);
        let first = session_key(
            &system_text(WIRE_CHAT, &body),
            &tool_names(WIRE_CHAT, &body),
        );
        let other = session_key("You are verbose.", &["shell".to_string()]);
        assert_eq!(first.len(), 16);
        assert_ne!(first, other);
        assert_eq!(
            session_key(
                &system_text(WIRE_CHAT, &body),
                &tool_names(WIRE_CHAT, &body)
            ),
            first
        );
        assert!(!is_streaming(&body));
        assert_eq!(model_of(&body), "m");
    }

    #[test]
    fn a_conversation_renders_both_wires_with_its_tool_traffic() {
        let chat = json!({"messages": [
            {"role": "system", "content": "sys"},
            {"role": "user", "content": [{"type": "text", "text": "fix it"}]},
            {"role": "assistant", "content": null, "tool_calls": [{"id": "c1", "type": "function", "function": {"name": "shell", "arguments": "{\"cmd\":\"ls\"}"}}]},
            {"role": "tool", "content": "README.md"}
        ]});
        let text = render_conversation(WIRE_CHAT, &chat, &SnapshotBudget::default());
        assert_eq!(
            text,
            "[system] sys\n[user] fix it\n[assistant tool_call shell] {\"cmd\":\"ls\"}\n[tool] README.md\n"
        );
        let messages = json!({"system": "sys", "messages": [
            {"role": "user", "content": "fix it"},
            {"role": "assistant", "content": [{"type": "text", "text": "looking"}, {"type": "tool_use", "id": "t1", "name": "read_file", "input": {"path": "a.rs"}}]},
            {"role": "user", "content": [{"type": "tool_result", "tool_use_id": "t1", "content": "fn main() {}"}]}
        ]});
        let text = render_conversation(WIRE_MESSAGES, &messages, &SnapshotBudget::default());
        assert_eq!(
            text,
            "[system] sys\n[user] fix it\n[assistant] looking\n[assistant tool_call read_file] {\"path\":\"a.rs\"}\n[tool_result] fn main() {}\n"
        );
    }

    #[test]
    fn long_conversations_keep_their_tail_and_lose_their_secrets() {
        let body = json!({"messages": (0..50).map(|n| json!({"role": "user", "content": format!("message {n} api_key = \"sk-abcdefghijklmnopqrstuvwxyz0123456789\"")})).collect::<Vec<_>>()});
        let budget = SnapshotBudget {
            per_message: 1_000,
            total: 600,
        };
        let text = render_conversation(WIRE_CHAT, &body, &budget);
        assert!(text.starts_with("…\n"), "{text}");
        assert!(text.contains("message 49"), "{text}");
        assert!(!text.contains("sk-abcdef"), "{text}");
        assert!(text.contains("api_key=[REDACTED]"), "{text}");
        assert!(text.chars().count() <= budget.total + 2);
    }

    #[test]
    fn streamed_and_plain_chat_replies_are_read_the_same_way() {
        let plain = br#"{"choices":[{"message":{"role":"assistant","content":"Done.","tool_calls":[{"id":"c","type":"function","function":{"name":"shell","arguments":"{\"cmd\":\"ls\"}"}}]},"finish_reason":"tool_calls"}],"usage":{"total_tokens":42}}"#;
        let stream = concat!(
            r#"data: {"choices":[{"delta":{"role":"assistant","content":"Don"}}]}"#,
            "\n\n",
            r#"data: {"choices":[{"delta":{"content":"e.","tool_calls":[{"index":0,"function":{"name":"shell","arguments":"{\"cmd\":"}}]}}]}"#,
            "\n\n",
            r#"data: {"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"arguments":"\"ls\"}"}}]},"finish_reason":"tool_calls"}]}"#,
            "\n\n",
            r#"data: {"choices":[],"usage":{"total_tokens":42}}"#,
            "\n\n",
            "data: [DONE]\n\n"
        );
        let expected = ResponseNotes {
            tool_calls: vec![ToolCallNote {
                name: "shell".to_string(),
                arguments_excerpt: "{\"cmd\":\"ls\"}".to_string(),
            }],
            finish_reason: Some("tool_calls".to_string()),
            reply_excerpt: "Done.".to_string(),
            usage: Some(json!({"total_tokens": 42})),
        };
        assert_eq!(read_response(WIRE_CHAT, &plain[..], false), expected);
        assert_eq!(read_response(WIRE_CHAT, stream.as_bytes(), true), expected);
    }

    #[test]
    fn anthropic_replies_are_read_streamed_and_plain() {
        let plain = br#"{"content":[{"type":"text","text":"Reading."},{"type":"tool_use","id":"t","name":"read_file","input":{"path":"a.rs"}}],"stop_reason":"tool_use","usage":{"input_tokens":5,"output_tokens":7}}"#;
        let stream = concat!(
            "event: message_start\n",
            r#"data: {"type":"message_start","message":{"usage":{"input_tokens":5,"output_tokens":1}}}"#,
            "\n\n",
            r#"data: {"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}"#,
            "\n\n",
            r#"data: {"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Reading."}}"#,
            "\n\n",
            r#"data: {"type":"content_block_start","index":1,"content_block":{"type":"tool_use","id":"t","name":"read_file","input":{}}}"#,
            "\n\n",
            r#"data: {"type":"content_block_delta","index":1,"delta":{"type":"input_json_delta","partial_json":"{\"path\":\"a.rs\"}"}}"#,
            "\n\n",
            r#"data: {"type":"message_delta","delta":{"stop_reason":"tool_use"},"usage":{"output_tokens":7}}"#,
            "\n\n"
        );
        for (shape, body, streamed) in [
            ("plain", &plain[..], false),
            ("stream", stream.as_bytes(), true),
        ] {
            let notes = read_response(WIRE_MESSAGES, body, streamed);
            assert_eq!(notes.reply_excerpt, "Reading.", "{shape}");
            assert_eq!(
                notes.finish_reason.as_deref(),
                Some("tool_use"),
                "{shape}: {notes:?}"
            );
            assert_eq!(notes.tool_calls.len(), 1);
            assert_eq!(notes.tool_calls[0].name, "read_file");
            assert!(
                notes.tool_calls[0]
                    .arguments_excerpt
                    .contains("\"path\":\"a.rs\"")
            );
            assert_eq!(
                notes
                    .usage
                    .as_ref()
                    .and_then(|usage| usage.get("output_tokens"))
                    .and_then(Value::as_u64),
                Some(7)
            );
        }
    }
}
