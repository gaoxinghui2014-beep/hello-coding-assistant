# Hermes LLM gateway

> 阅读简体中文版：[zh_hans/LLM_GATEWAY.md](zh_hans/LLM_GATEWAY.md)。

By default Coding Assistant sends each model request straight to the configured
provider. In `hermes` mode the request goes through an OpenAI- and
Anthropic-compatible gateway instead, usually a Hermes agent server on the same
machine. The provider route — model, key and endpoint identity — does not
change, and Coding Assistant keeps running its own tool loop; the gateway only carries
the traffic.

## Turn it on

| Scope | How |
| --- | --- |
| One run | `coding-assistant --llm-mode hermes` |
| This session | `/llm-mode hermes` |
| Saved in `config.toml` | `/llm-mode hermes --save`, or `coding-assistant config set hermes.mode hermes` |
| Environment | `CODING_ASSISTANT_LLM_MODE=hermes` |

The first source that names a mode wins: the `--llm-mode` flag, then
`CODING_ASSISTANT_LLM_MODE`, then the `[hermes]`
table. Anything else is `direct`.

```toml
[hermes]
mode = "hermes"               # direct (the default) or hermes
url = "http://127.0.0.1:8001" # where the gateway listens
```

## The gateway address

`--hermes-url`, `CODING_ASSISTANT_HERMES_URL` and `[hermes] url` follow the same
precedence. The default is `http://127.0.0.1:8001`. Plain HTTP is accepted for
loopback hosts only; any other address has to use HTTPS, and Coding Assistant refuses
to start in `hermes` mode with one that does not.

`/hermes-url` prints the address in use. `/hermes-url <URL>` switches to another
one for the session; add `--save` to write it to `config.toml`.

## Keep the server running

When `[hermes] bin` names a program, `hermes` mode starts it and keeps it
running; Coding Assistant stops it again when the session leaves `hermes` mode or
exits.

```toml
[hermes]
mode = "hermes"
url = "http://127.0.0.1:8001"
bin = "bin/hermes-agent-server" # a relative path is taken from the start directory
args = ["serve"]

[hermes.env]
HERMES_DATA_DIR = "hermes/data"
```

A server that exits is restarted after one second, then two, four, and so on up
to a minute; one that stayed up for 30 seconds starts that ladder again. The
server's output is discarded, so point it at a log file of its own. Without
`bin` nothing is started and the gateway at `url` is used as it is.

## When the gateway is down

Before the first request through a gateway, and again after each cooldown,
Coding Assistant checks that the address accepts a TCP connection (750 ms budget). If
it does not, the request goes to the provider directly and the gateway is left
alone for 60 seconds. A connection that fails on the way to a gateway that was
healthy is handled the same way: that request is re-sent to the provider
directly — it never left the machine — and the cooldown starts.

Only connection failures trigger the fallback. An HTTP error from behind the
gateway, such as a rejected key, a rate limit or a model error, is reported and
retried exactly as it would be on the direct route.

While a gateway is in use the posture bar shows `/llm-mode hermes`; during a
cooldown it shows `/llm-mode direct`. `/llm-mode` on its own prints the mode,
the address and the gateway's state.

## Try it without a gateway

`scripts/smoke-hermes-relay.ps1` runs `coding-assistant exec` against a local
stand-in. It starts a mock model server and a mock gateway, then checks that
requests are relayed byte for byte while the gateway is up, that a stopped
gateway is bypassed, and that `direct` mode never touches it:

```powershell
powershell -NoProfile -File scripts\smoke-hermes-relay.ps1
```
