---
section: Added
---
`hermes` LLM mode sends model traffic through an OpenAI- and Anthropic-compatible gateway: turn it on with `--llm-mode hermes`, `CODING_ASSISTANT_LLM_MODE=hermes` or `[hermes] mode = "hermes"`. A gateway that cannot be reached is bypassed for 60 seconds and the request goes to the provider directly. `/llm-mode` and `/hermes-url` show or switch the route for the session.
