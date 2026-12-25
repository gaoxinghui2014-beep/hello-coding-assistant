# Rebrand: moving to Coding Assistant

> 阅读简体中文版：[zh_hans/REBRAND.md](zh_hans/REBRAND.md).

Starting with **v0.10.6**, this project ships under its own name: **Coding
Assistant**. Every surface a person types, scripts or reads — commands, crates,
environment variables, paths, messages and documentation — uses that name now.
This document lists what changed, what did not, how existing state is imported,
and which endpoints are placeholders that need your own backend.

## TL;DR

```bash
# 1. Replace the previous binaries with the Coding Assistant ones.
cargo install --path crates/cli --locked --force   # or the release archive / npm package

# 2. Import state written by the previous name (optional; the old directory is kept).
powershell -NoProfile -File scripts/import-state.ps1 -From "$HOME/.codewhale"

# 3. Rename environment variables in your shell profile, then check the install.
coding-assistant doctor
coding-assistant
```

## What got renamed

| Surface | Before | After |
|---|---|---|
| Installed commands | the previous product name, and the `codew` short alias | `coding-assistant`, short alias `ca` |
| npm package | previous name | `coding-assistant` |
| Crates and binaries | `*-codewhale*` | `coding-assistant-cli`, `coding-assistant-tui`, `coding-assistant-*`, and the sidecar `hermes-agent-server` |
| Environment variables | `CODEWHALE_*` | `CODING_ASSISTANT_*` |
| Home directory | `~/.codewhale/` | `~/.coding-assistant/` |
| Workspace directory | `.codewhale/` | `.coding-assistant/` |
| Release assets | previous names | `coding-assistant-<platform>`, `ca-<platform>` |
| Checksum manifest | previous name | `coding-assistant-artifacts-sha256.txt` |
| First-party provider | previous id and aliases | id `coding-assistant`, table key `coding-assistant`, aliases `ca-api`, `coding-assistant-api`, `coding-assistant-cloud` |
| Repository | previous URL | `https://github.com/coding-assistant-hq/CodingAssistant` |

Rust identifiers follow the same scheme: `coding_assistant_*` modules and
crates, `CodingAssistant*` types, `CODING_ASSISTANT_*` environment variables.

## What did NOT change

- **Model providers**: `DEEPSEEK_API_KEY`, `DEEPSEEK_BASE_URL`, `DEEPSEEK_MODEL`,
  `DEEPSEEK_PROVIDER`, `DEEPSEEK_PROFILE`, the DeepSeek model IDs, and every
  other provider integration keep their names and behaviour.
- **Protocols**: the OpenAI- and Anthropic-compatible wire formats, the
  `config.toml` layout (apart from the first-party provider name above), session
  files and skill directories are the same.
- **Legacy `.deepseek` state fallback**: the `~/.coding-assistant/` tree is
  preferred, and `~/.deepseek/` is still read as a legacy fallback.

## Placeholder cloud endpoints

Cloud features used to share infrastructure with the previous name. In this
build their addresses are placeholders under `coding-assistant.net`:

| Feature | Placeholder host |
|---|---|
| Account sign-in and session sync | `app.coding-assistant.net` |
| Coding Assistant cloud API | `api.coding-assistant.net` |
| Telemetry upload | `telemetry.coding-assistant.net` |
| Website, marketplace, update checks | `coding-assistant.net` |

No service listens there. Account login, cloud sync, telemetry upload, update
checks and the remote plugin marketplace therefore fail or stay idle until you
point them at your own backend (configuration keys and environment variables
are unchanged, only their default hosts moved). Every local feature — providers,
tools, sessions, skills, memory, MCP, the Hermes gateway — works without them;
leave telemetry off if you do not run a collector.

## Migrating in practice

### Environment variables

Only the product prefix changed; the suffix is the same.

| Previous | Now |
|---|---|
| `CODEWHALE_LLM_MODE`, `CODEWHALE_HERMES_URL` | `CODING_ASSISTANT_LLM_MODE`, `CODING_ASSISTANT_HERMES_URL` |
| `CODEWHALE_HOME` | `CODING_ASSISTANT_HOME` |
| `CODEWHALE_CONFIG_PATH` | `CODING_ASSISTANT_CONFIG_PATH` |
| `CODEWHALE_*` (any other) | `CODING_ASSISTANT_*` |

The old names are not read any more: rename them in your shell profile, CI and
scripts. `DEEPSEEK_*` variables are a different family (provider credentials and
route overrides) and are unaffected.

The same applies to short prefixes inside values: for example the short alias
`codew` is `ca` now, and token prefixes such as `cwwb_`, `cwrp_` and `cwc_key`
(issued credentials, protocol ids) were **left as they are** so existing
tokens and clients keep working.

### State written by the previous name

Coding Assistant keeps its state under `~/.coding-assistant/` (or
`$CODING_ASSISTANT_HOME`). It does not read the previous home directory on its
own. `scripts/import-state.ps1` copies it over and leaves the source untouched:

```powershell
# Copy ~/.codewhale into ~/.coding-assistant, renaming keys in .env files.
powershell -NoProfile -File scripts\import-state.ps1 -From "$HOME\.codewhale"

# Only list what would be copied.
powershell -NoProfile -File scripts\import-state.ps1 -From "$HOME\.codewhale" -WhatIf

# A workspace-scoped directory.
powershell -NoProfile -File scripts\import-state.ps1 -From "D:\work\project\.codewhale" -To "D:\work\project\.coding-assistant"
```

The script copies `config.toml`, `.env`, `sessions/`, `skills/`, `tasks/`,
`memory/`, `mcp.json`, `prompt_history/` and other files, skips existing
destinations unless `-Force` is given, and rewrites `CODEWHALE_*` keys in copied
`.env` files to `CODING_ASSISTANT_*`.

After importing, confirm the state with `coding-assistant doctor`,
`coding-assistant sessions` and `coding-assistant skills`. Keep the old
directory until you are satisfied; delete it yourself when you no longer need
it. The import script never deletes anything.

### Configuration keys

`config.toml` tables that belonged to the product itself changed with the
product:

| Before | Now |
|---|---|
| `[providers.codewhale]` (and aliases `cw-api`, `cw_api`, `codewhale-api`) | `[providers.coding-assistant]` (aliases `ca-api`, `coding-assistant-api`, `coding-assistant-cloud`) |
| `provider = "codewhale"` | `provider = "coding-assistant"` |
| `hermes.mode`, `hermes.url`, `hermes.bin` | unchanged |

### Rebuilding developer checkouts

Path renames moved a few checked-in directories (`vendor/coding-assistant-ratatui`,
`crates/*/coding-assistant-notices/`, `crates/engine/extension-host/dist/`).
After pulling, run `cargo clean` if a stale artifact keeps the old crate name,
and rebuild the extension host bundle with `npm run build` in
`crates/engine/extension-host` when its digests drift.

## Why the name change

Coding Assistant is the product's own name: an agentic terminal and engine for
open-source and open-weight coding models, with DeepSeek — the provider the
project started with — remaining first-class alongside every other provider,
and with a local Hermes agent server that lets sessions learn from each other
(see [LLM_GATEWAY.md](LLM_GATEWAY.md)).

## Reporting issues with the rename

If your install broke during the migration, open an issue at
<https://github.com/coding-assistant-hq/CodingAssistant/issues> and include:

- the output of `coding-assistant --version`;
- which install path you used (release archive, npm, cargo, manual);
- the exact command you ran and the full error output.

## Attribution

License files, `NOTICE` files, `.mailmap`, `.github/AUTHOR_MAP` and
`docs/CONTRIBUTORS.md` keep the upstream project's names and copyright lines on
purpose; they record who wrote the code this product is built on.
