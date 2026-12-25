---
section: Changed
---
The product now ships as Coding Assistant everywhere: commands `coding-assistant` and `ca`, crates `coding-assistant-*`, environment variables `CODING_ASSISTANT_*` (previously `CODEWHALE_*`), state under `~/.coding-assistant/`, and the sidecar `hermes-agent-server`. Cloud endpoints default to placeholder hosts under `coding-assistant.net` and need your own backend. `scripts/import-state.ps1` copies state and renames `.env` keys from the previous name; see `docs/REBRAND.md`.
