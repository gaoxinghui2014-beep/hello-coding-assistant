# Hermes LLM gateway and self-evolution

> 阅读简体中文版：[zh_hans/LLM_GATEWAY.md](zh_hans/LLM_GATEWAY.md)。

By default Coding Assistant sends each model request straight to the configured
provider. In `hermes` mode the request goes through an OpenAI- and
Anthropic-compatible gateway instead: the Hermes agent server that ships with
this workspace (`hermes-agent-server`). The provider route — model, key and
endpoint identity — does not change, and Coding Assistant keeps running its own
tool loop; the gateway carries the traffic, watches what the sessions did and
slowly learns from it: memory notes, a user profile and reusable skills that
later sessions get to see.

## Turn it on

| Scope | How |
| --- | --- |
| One run | `coding-assistant --llm-mode hermes` |
| This session | `/llm-mode hermes` |
| Saved in `config.toml` | `/llm-mode hermes --save`, or `coding-assistant config set hermes.mode hermes` |
| Environment | `CODING_ASSISTANT_LLM_MODE=hermes` |

The first source that names a mode wins: the `--llm-mode` flag, then
`CODING_ASSISTANT_LLM_MODE`, then the `[hermes]` table. Anything else is
`direct`.

```toml
[hermes]
mode = "hermes"               # direct (the default) or hermes
url = "http://127.0.0.1:8001" # where the gateway listens
```

## The gateway address

`--hermes-url`, `CODING_ASSISTANT_HERMES_URL` and `[hermes] url` follow the same
precedence. The default is `http://127.0.0.1:8001`. Plain HTTP is accepted for
loopback hosts only; any other address has to use HTTPS, and Coding Assistant
refuses to start in `hermes` mode with one that does not.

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
args = ["serve", "--port", "8001"]

[hermes.env]
HERMES_DATA_DIR = "hermes/data"
```

A server that exits is restarted after one second, then two, four, and so on up
to a minute; one that stayed up for 30 seconds starts that ladder again. The
server's output is discarded, so point it at a log file of its own. Without
`bin` nothing is started and the gateway at `url` is used as it is.

## The Hermes agent server

`hermes-agent-server` is a small loopback service in two parts: a relay that
forwards model traffic untouched, and a background distiller that turns what the
relay saw into notes and skills.

```text
hermes-agent-server serve [--port 8001 | --listen 127.0.0.1:8001]
                          [--data-dir DIR] [--upstream URL]
                          [--memory-inject [on|off]] [--skills-inject [on|off]]
                          [--evolve [on|off]] [--evolve-interval SECONDS]
                          [--distill-model MODEL] [--retention-days DAYS]
```

| Option | Meaning |
| --- | --- |
| `--port`, `--listen` | Where to listen. Only loopback addresses are accepted, because the relay carries the caller's provider credentials. |
| `--data-dir` | Where memory, skills and observations live. Defaults to `HERMES_DATA_DIR`, then `hermes/data` under the Coding Assistant home. |
| `--upstream` | Base URL for requests that do not name an endpoint of their own. |
| `--memory-inject`, `--skills-inject`, `--evolve` | Switch the three behaviours below on or off; written to the settings file. |
| `--evolve-interval` | Seconds between two background distillations, at least 30 (default 600). |
| `--distill-model` | The model the distillation asks; by default the model the session used. |
| `--retention-days` | Days a session's observations are kept after its last request (default 14). |

### How a request is forwarded

Coding Assistant sends every hermes-mode request to the gateway URL with the
header `x-coding-assistant-upstream: <the provider endpoint it was meant for>`.
Other clients may omit the header and rely on `--upstream`. The relay then

- accepts HTTPS targets anywhere and plain HTTP targets on this machine only;
- refuses a target that would come back to the relay itself, and a request that
  arrives with `x-coding-assistant-relayed: 1` (status 508), so two relays do
  not loop;
- removes hop-by-hop headers and the upstream header, adds the relayed marker,
  and streams the reply back unchanged, SSE frames included.

A connection failure answers `502`. An HTTP error from the provider (a rejected
key, a rate limit, a model error) is passed through with its status and body.

### What is observed

For every POST to a `/chat/completions` or `/messages` path, the relay writes to
`observations/` under the data directory:

- `<session>.jsonl` — one line per request: time, model, wire, provider host,
  status, streamed or not, tool calls, finish reason, the start of the reply,
  the provider's usage object and, on failure, why;
- `<session>.conversation.txt` — the conversation of the newest request as
  plain text, tail-kept under a budget, with credentials removed.

The session key is the first 16 hex digits of a SHA-256 over the system prompt
and the tool catalog, so requests of one session land in one file and two
sessions never share one. Observations older than the retention are removed
after each successful distillation.

### Memory, skills and what a session sees

There are two memory files under `memory/`, each a list of notes separated by a
line holding `§` with a character budget:

- `MEMORY.md` (`memory`) — what the assistant learned about projects and
  workflows, at most 2200 characters;
- `USER.md` (`user`) — who the user is and how they like to work, at most 1375
  characters.

Skills live at `skills/<category>/<name>/SKILL.md`: YAML front matter with the
name, category, description and a SHA-256 content address, then the markdown
body. The distiller writes new skills to the `auto-generated` category. A skill
is only stored after a guard accepted it: path-safe lowercase names, no
credentials, and none of the destructive recipes it knows (recursive deletes of
root directories, piping downloads into a shell, reverse shells, disabling
endpoints protection, and similar). Usage is counted in `skills/.usage.json`.

Before a request leaves, and only for sessions the relay has not seen before,
the relay may append a block to the system prompt:

- with `memory_inject` on, the notes of `MEMORY.md` and `USER.md`;
- with `skills_inject` on (the default), up to two skills whose name or
  description shares words with the first user message of the session;
- the block stays frozen for the rest of the session, so the system prompt —
  and the provider's prompt cache — does not move on every turn. A new session
  picks up whatever was learned since.

The block is capped at 6000 characters and marked as context, not instructions.

### Distillation

Every `evolve_interval_s` seconds (and on `POST /hermes/evolve` or
`/hermes-evolve`), when `evolve_enabled` is on, the server reads the
conversations written since the last distillation (at most eight sessions,
90 000 characters), adds what the store already knows, and asks the model that
made the most recent request — or `distill_model` — for one JSON object with
`memory`, `user_profile`, `skills` and `feedback` entries. Items the guard or a
budget refuses are listed as rejected and everything else is applied: notes are
appended, new skills created, existing skills get the feedback appended under
`## Improvement Feedback`. The outcome, including what was refused and why, is
kept in `state/last_distillation.json` and shown by `/hermes-status`.

The distillation uses the same provider endpoint and credentials as the latest
relayed request. It is stored in memory only and never written to disk.

### Settings

`state/settings.json` holds what the server does with what it observes:

```json
{
  "memory_inject": false,
  "skills_inject": true,
  "evolve_enabled": true,
  "evolve_interval_s": 600,
  "distill_model": null,
  "observation_retention_days": 14
}
```

Before the file exists, `CODING_ASSISTANT_HERMES_MEMORY_INJECT` decides
`memory_inject` (`on`/`off`, default off). The file is read again whenever it
changes, and `POST /hermes/settings` patches it.

### Management API

Everything under `/hermes` answers JSON, on the same loopback port as the relay:

| Route | What it does |
| --- | --- |
| `GET /hermes/health` | Version, uptime, data directory, relayed request count, settings, memory, skill and session counts, the last distillation, whether one is running. |
| `GET /hermes/settings`, `POST /hermes/settings` | Read or patch the settings; unknown fields are ignored, out-of-range values are clamped. |
| `GET /hermes/skills` | Every skill with its version, use count, state and flags. |
| `GET /hermes/skills/{category}/{name}` | One skill: front matter, body and the file text. |
| `DELETE /hermes/skills/{category}/{name}` | Remove a skill and its usage row. |
| `GET /hermes/memory` | Both memory files: entries, characters in use and limit. |
| `POST /hermes/memory` | `{ "target": "memory" | "user", "action": "add" | "remove" | "replace", "text": "…", "new": "…" }`. |
| `DELETE /hermes/memory?target=memory|user` | Empty one of the two files. |
| `POST /hermes/evolve` | Start a distillation in the background (`202`, or `409` when one is running). `POST /hermes/evolve?wait=true` waits and answers the record. |
| `GET /hermes/observations` | The observed sessions, newest first. |
| `DELETE /hermes/observations` | Forget every observed session. |

The same store is reachable without the server:

```text
hermes-agent-server status            [--data-dir DIR]
hermes-agent-server skills list|show|delete <category/name | name>
hermes-agent-server memory show
hermes-agent-server memory add|remove memory|user <text>
hermes-agent-server memory clear memory|user
hermes-agent-server evolve --url http://127.0.0.1:8001
```

### Commands

| Command | What it does |
| --- | --- |
| `/llm-mode [direct\|hermes] [--save]` | Show or switch the route. |
| `/hermes-url [URL] [--save]` | Show or set the gateway address. |
| `/hermes-skills [on\|off]` | List the learned skills and their use counts, or switch skill injection. |
| `/hermes-memory [delete [user]]` | Show the memory notes and the user profile, or empty them. |
| `/hermes-evolve` | Ask the server to distil what it observed now. |
| `/hermes-status` | Sessions observed, requests relayed and the last distillation. |

The four Hermes commands talk to the management API at the gateway address in
use; they need a running server and do not fall back to the provider.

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

## Try it

`scripts/smoke-hermes-relay.ps1` runs `coding-assistant exec` against a local
stand-in and against the real `hermes-agent-server`: it checks that requests are
relayed byte for byte while the gateway is up, that a stopped gateway is
bypassed, that `direct` mode never touches it, and that the real server observes
the session and answers its management API:

```powershell
powershell -NoProfile -File scripts\smoke-hermes-relay.ps1
```
