---
section: Added
---
Hermes mode now has its own self-evolution server, `hermes-agent-server`: it relays model traffic to the provider unchanged, observes what each session did, distils the observations in the background into memory notes, a user profile and guarded skills, and adds the notes and the matching skills to later sessions. `/hermes-skills`, `/hermes-memory`, `/hermes-evolve` and `/hermes-status` inspect and drive it; `CODING_ASSISTANT_HERMES_MEMORY_INJECT=on` turns memory injection on before a settings file exists. See `docs/LLM_GATEWAY.md`.
