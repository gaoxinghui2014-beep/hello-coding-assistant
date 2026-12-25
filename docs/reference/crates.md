# Workspace crates

Generated from each `crates/*/Cargo.toml` by
`python3 scripts/docs/check-crates-reference.py --write`. Do not edit the
table by hand; change the crate's `description` and regenerate. How the crates
fit together is in [Architecture](../ARCHITECTURE.md).

| Crate | Path | What it is |
| --- | --- | --- |
| `coding-assistant-account-cli` | `crates/account-cli` | Coding Assistant account, cloud computer and dispatch commands for the CLI |
| `coding-assistant-agent-contract` | `crates/agent-contract` | Fleet role, child authority and worker runtime profile contract shared by the engine and its clients |
| `coding-assistant-app-server` | `crates/app-server` | App-server transport for Coding Assistant runtime integrations |
| `coding-assistant-app-server-protocol` | `crates/app-server-protocol` | Client wire contracts and schema exports for Coding Assistant App Server |
| `coding-assistant-build-support` | `crates/build-support` | Shared build-script helpers for embedding Coding Assistant build metadata |
| `coding-assistant-cli` | `crates/cli` | Agentic terminal facade for open-source and open-weight coding models |
| `coding-assistant-cloud-facts` | `crates/cloud-facts` | Fetch + verified disk cache for the Coding Assistant cloud facts channel (facts/v1) |
| `coding-assistant-command-contract` | `crates/command-contract` | Prototype command capability and dispatch shapes for the staged TUI command extraction |
| `coding-assistant-commands` | `crates/commands` | Portable command handlers and diagnostic reports for Coding Assistant |
| `coding-assistant-config` | `crates/config` | Config schema and precedence model for Coding Assistant |
| `coding-assistant-core` | `crates/core` | Core runtime boundaries for Coding Assistant |
| `coding-assistant-dependencies` | `crates/dependencies` | Coding Assistant external tool resolution and bounded subprocess probes |
| `coding-assistant-engine` | `crates/engine` | Coding Assistant engine: turn loop, tools, agents, context, sessions and model clients |
| `coding-assistant-error-taxonomy` | `crates/error-taxonomy` | Shared error categories, severities, and envelopes for Coding Assistant |
| `coding-assistant-execpolicy` | `crates/execpolicy` | Execution policy and approval model for Coding Assistant |
| `coding-assistant-hooks` | `crates/hooks` | Webhook and notification delivery support for Coding Assistant |
| `coding-assistant-lane` | `crates/lane` | Lane registry and Runtime backends for Coding Assistant workflow instances |
| `coding-assistant-localization` | `crates/localization` | Localization registry for Coding Assistant's user-facing strings. |
| `coding-assistant-lsp` | `crates/lsp` | Coding Assistant language server client and diagnostics |
| `coding-assistant-mcp` | `crates/mcp` | Bounded MCP guidance normalization for Coding Assistant |
| `coding-assistant-memory` | `crates/memory` | Local, scoped, provenance-bearing memory and resumable state for Coding Assistant |
| `coding-assistant-models` | `crates/models` | Provider request/response models and intrinsic metadata projections for Coding Assistant. |
| `coding-assistant-net` | `crates/net` | Coding Assistant outbound network policy, guarded destinations and proxy resolution |
| `coding-assistant-notify` | `crates/notify` | Shared Coding Assistant notification policy and local audio dispatch |
| `coding-assistant-palette` | `crates/palette` | Colour tokens, themes, and contrast math for Coding Assistant's terminal UI. |
| `coding-assistant-paths` | `crates/paths` | User-scoped runtime path authority for Coding Assistant |
| `coding-assistant-plugins` | `crates/plugins` | Plugin manifests, discovery, review, install and marketplace for Coding Assistant |
| `coding-assistant-protocol` | `crates/protocol` | App-server protocol frames for Coding Assistant runtime integrations |
| `coding-assistant-release` | `crates/release` | Shared Coding Assistant release discovery and version comparison helpers |
| `coding-assistant-repl` | `crates/repl` | Coding Assistant Python REPL runtime; the caller supplies the sandboxed command |
| `coding-assistant-runtime` | `crates/runtime` | Headless Coding Assistant runtime, split out of the terminal UI one module at a time; no terminal UI dependency |
| `coding-assistant-sandbox` | `crates/sandbox` | Coding Assistant command sandbox preparation and platform enforcement |
| `coding-assistant-sanitize` | `crates/sanitize` | Pure redaction and output sanitization without credential storage |
| `coding-assistant-secrets` | `crates/secrets` | Secret storage backends for Coding Assistant, with OS keyring and file fallback, plus the shared pure secret-redaction and output-sanitization primitives |
| `coding-assistant-skill-install` | `crates/skill-install` | Coding Assistant community-skill installer, package digests and skill frontmatter |
| `coding-assistant-skills` | `crates/skills` | Skill discovery, registry, mutation and bundled skills for Coding Assistant |
| `coding-assistant-snapshot` | `crates/snapshot` | Coding Assistant pre/post-turn workspace snapshots in a side git repo |
| `coding-assistant-state` | `crates/state` | Session/thread persistence and recovery model for Coding Assistant |
| `coding-assistant-telemetry` | `crates/telemetry` | Anonymous, user-disableable product usage counting for Coding Assistant |
| `coding-assistant-tools` | `crates/tools` | Tool invocation lifecycle, schema validation, and scheduler parallelism for Coding Assistant |
| `coding-assistant-tui` | `crates/tui` | Terminal UI for open-source and open-weight coding models |
| `coding-assistant-tui-kit` | `crates/tui-kit` | Terminal rendering kit for Coding Assistant: markdown, diff, text, scrolling, paste and link helpers. |
| `coding-assistant-tui-persistence` | `crates/tui-persistence` | Dedicated persistence actor for session save and checkpoint I/O, split out of the Coding Assistant terminal UI |
| `coding-assistant-util` | `crates/util` | Coding Assistant shared utilities, confined workspace files, path identity and file locks |
| `coding-assistant-workflow` | `crates/workflow` | Typed Workflow IR and validation for Coding Assistant |
| `coding-assistant-workflow-py` | `crates/workflow-py` | Dynamic Workflow runtime: pure-Rust sandboxed Monty Python scripts that dispatch Coding Assistant subagents |
