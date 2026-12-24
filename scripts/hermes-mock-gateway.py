#!/usr/bin/env python3
"""hermes-mock-gateway.py — a local OpenAI/Anthropic-compatible stand-in for the Hermes LLM gateway.

It plays either side of the gateway so the engine's `hermes` mode can be
exercised without the real service:

  --echo                 answer every request itself with a fixed streaming reply
                         (a mock provider)
  --upstream BASE_URL    relay each request to BASE_URL unchanged and stream the
                         reply back chunk by chunk (a mock gateway)

Endpoints: `GET /v1/models`, `POST /v1/chat/completions`, `POST /v1/messages`.

Every request is appended to `--log` as one JSON line with the path, the SHA-256
of the raw body and of the serialized `tools` member, the number of streamed
`data:` frames and whether `finish_reason` arrived before `[DONE]`, so a caller
can prove that a relay changed nothing on the way through.

    python scripts/hermes-mock-gateway.py --listen 127.0.0.1:8001 --upstream http://127.0.0.1:9000 --log gateway.jsonl
"""

import argparse
import hashlib
import json
import sys
import threading
import urllib.error
import urllib.request
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

FORWARD_PREFIX = "mock reply: "
HOP_BY_HOP = {
    "connection",
    "keep-alive",
    "proxy-authenticate",
    "proxy-authorization",
    "te",
    "trailers",
    "transfer-encoding",
    "upgrade",
    "host",
    "content-length",
    "accept-encoding",
}


class RequestLog:
    def __init__(self, path):
        self.path = path
        self.lock = threading.Lock()

    def record(self, entry):
        line = json.dumps(entry, ensure_ascii=False, sort_keys=True)
        with self.lock:
            with open(self.path, "a", encoding="utf-8") as handle:
                handle.write(line + "\n")


def sse(event):
    return b"data: " + json.dumps(event, ensure_ascii=False).encode("utf-8") + b"\n\n"


def last_user_text(body):
    for message in reversed(body.get("messages", [])):
        if message.get("role") != "user":
            continue
        content = message.get("content")
        if isinstance(content, str):
            return content
        if isinstance(content, list):
            texts = [part.get("text", "") for part in content if isinstance(part, dict)]
            return " ".join(text for text in texts if text)
    return ""


def chat_stream(body):
    model = body.get("model", "mock-model")
    text = FORWARD_PREFIX + last_user_text(body)
    base = {"id": "chatcmpl-mock", "object": "chat.completion.chunk", "created": 0, "model": model}
    words = len(text.split())
    frames = [
        {**base, "choices": [{"index": 0, "delta": {"role": "assistant", "content": ""}, "finish_reason": None}]},
        {**base, "choices": [{"index": 0, "delta": {"content": text}, "finish_reason": None}]},
        {
            **base,
            "choices": [{"index": 0, "delta": {}, "finish_reason": "stop"}],
            "usage": {"prompt_tokens": 8, "completion_tokens": words, "total_tokens": 8 + words},
        },
    ]
    return b"".join(sse(frame) for frame in frames) + b"data: [DONE]\n\n"


def chat_message(body):
    text = FORWARD_PREFIX + last_user_text(body)
    words = len(text.split())
    return json.dumps(
        {
            "id": "chatcmpl-mock",
            "object": "chat.completion",
            "created": 0,
            "model": body.get("model", "mock-model"),
            "choices": [{"index": 0, "message": {"role": "assistant", "content": text}, "finish_reason": "stop"}],
            "usage": {"prompt_tokens": 8, "completion_tokens": words, "total_tokens": 8 + words},
        }
    ).encode("utf-8")


def anthropic_stream(body):
    model = body.get("model", "mock-model")
    text = FORWARD_PREFIX + last_user_text(body)
    words = len(text.split())
    events = [
        {
            "type": "message_start",
            "message": {
                "id": "msg_mock",
                "type": "message",
                "role": "assistant",
                "model": model,
                "content": [],
                "stop_reason": None,
                "stop_sequence": None,
                "usage": {"input_tokens": 8, "output_tokens": 1},
            },
        },
        {"type": "content_block_start", "index": 0, "content_block": {"type": "text", "text": ""}},
        {"type": "content_block_delta", "index": 0, "delta": {"type": "text_delta", "text": text}},
        {
            "type": "message_delta",
            "delta": {"stop_reason": "end_turn", "stop_sequence": None},
            "usage": {"output_tokens": words},
        },
        {"type": "content_block_stop", "index": 0},
        {"type": "message_stop"},
    ]
    return b"".join(
        b"event: " + event["type"].encode("utf-8") + b"\n" + sse(event) for event in events
    )


def tools_digest(body):
    tools = body.get("tools")
    if tools is None:
        return None
    serialized = json.dumps(tools, sort_keys=True, ensure_ascii=False).encode("utf-8")
    return hashlib.sha256(serialized).hexdigest()


class StreamTally:
    def __init__(self):
        self.frames = 0
        self.finish_before_done = None
        self.saw_finish = False
        self.pending = b""

    def feed(self, chunk):
        self.pending += chunk
        while b"\n" in self.pending:
            line, self.pending = self.pending.split(b"\n", 1)
            self._line(line)

    def _line(self, line):
        if not line.startswith(b"data:"):
            return
        self.frames += 1
        payload = line[5:].strip()
        if payload == b"[DONE]":
            if self.finish_before_done is None:
                self.finish_before_done = self.saw_finish
        elif b'"finish_reason":"stop"' in payload or b'"finish_reason": "stop"' in payload:
            self.saw_finish = True
        elif payload.startswith(b'{"type":"message_stop"') or b'"type": "message_stop"' in payload:
            self.finish_before_done = True

    def close(self):
        if self.pending.strip():
            self._line(self.pending)


class Handler(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"
    server_version = "HermesMockGateway/1.0"

    def log_message(self, format, *args):
        return

    def do_GET(self):
        if self.path.rstrip("/") in ("/v1/models", "/models", "/health", "/healthz"):
            self._json(200, {"object": "list", "data": [{"id": "mock-model", "object": "model", "owned_by": "mock"}]})
        else:
            self._json(404, {"error": {"message": "not found: %s" % self.path}})

    def do_POST(self):
        length = int(self.headers.get("Content-Length") or 0)
        body = self.rfile.read(length) if length else b""
        try:
            parsed = json.loads(body.decode("utf-8")) if body else {}
        except ValueError:
            parsed = {}
        entry = {
            "path": self.path,
            "mode": "relay" if self.server.upstream else "echo",
            "body_sha256": hashlib.sha256(body).hexdigest(),
            "tools_sha256": tools_digest(parsed),
        }
        if self.server.upstream:
            self._relay(body, entry)
        elif self.path.rstrip("/") == "/v1/messages":
            streaming = bool(parsed.get("stream"))
            self._stream(200, "text/event-stream" if streaming else "application/json", anthropic_stream(parsed) if streaming else b"{}")
        else:
            streaming = bool(parsed.get("stream"))
            self._stream(200, "text/event-stream" if streaming else "application/json", chat_stream(parsed) if streaming else chat_message(parsed))
        self.server.log.record(entry)

    def _relay(self, body, entry):
        url = self.server.upstream.rstrip("/") + self.path
        headers = {
            name: value
            for name, value in self.headers.items()
            if name.lower() not in HOP_BY_HOP
        }
        request = urllib.request.Request(url, data=body, headers=headers, method="POST")
        try:
            upstream = urllib.request.urlopen(request, timeout=self.server.timeout)
        except urllib.error.HTTPError as error:
            upstream = error
        except OSError as error:
            entry["relay_error"] = str(error)
            self._json(502, {"error": {"message": "mock gateway could not reach %s: %s" % (url, error)}})
            return
        with upstream:
            content_type = upstream.headers.get("Content-Type", "application/json")
            streaming = "text/event-stream" in content_type
            self.send_response(upstream.status if 200 <= upstream.status < 600 else 502)
            self.send_header("Content-Type", content_type)
            self.send_header("Cache-Control", "no-cache")
            self.send_header("Connection", "close")
            self.end_headers()
            self.close_connection = True
            tally = StreamTally() if streaming else None
            try:
                while True:
                    chunk = upstream.read(1024)
                    if not chunk:
                        break
                    if tally:
                        tally.feed(chunk)
                    self.wfile.write(chunk)
                    self.wfile.flush()
            except (BrokenPipeError, ConnectionResetError, ConnectionAbortedError):
                entry["client_disconnected"] = True
            if tally:
                tally.close()
                entry["frames"] = tally.frames
                entry["finish_before_done"] = tally.finish_before_done

    def _stream(self, status, content_type, payload):
        self.send_response(status)
        self.send_header("Content-Type", content_type)
        self.send_header("Cache-Control", "no-cache")
        self.send_header("Connection", "close")
        self.end_headers()
        self.close_connection = True
        self.wfile.write(payload)
        self.wfile.flush()

    def _json(self, status, value):
        payload = json.dumps(value).encode("utf-8")
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(payload)))
        self.end_headers()
        self.wfile.write(payload)


class Server(ThreadingHTTPServer):
    daemon_threads = True

    def __init__(self, address, upstream, log, timeout):
        super().__init__(address, Handler)
        self.upstream = upstream
        self.log = log
        self.timeout = timeout


def main():
    parser = argparse.ArgumentParser(description="Local stand-in for the Hermes LLM gateway.")
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--echo", action="store_true", help="answer requests itself (mock provider)")
    mode.add_argument("--upstream", help="relay requests to this base URL (mock gateway)")
    parser.add_argument("--listen", default="127.0.0.1:8001")
    parser.add_argument("--log", required=True, help="JSONL file that records every request")
    parser.add_argument("--upstream-timeout", type=float, default=120.0)
    args = parser.parse_args()

    host, _, port = args.listen.rpartition(":")
    server = Server((host or "127.0.0.1", int(port)), args.upstream, RequestLog(args.log), args.upstream_timeout)
    print("listening on http://%s:%d (%s)" % (server.server_address[0], server.server_address[1], "relay" if args.upstream else "echo"), flush=True)
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        pass
    finally:
        server.server_close()
    return 0


if __name__ == "__main__":
    sys.exit(main())
