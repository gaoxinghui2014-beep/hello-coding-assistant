---
section: Changed
---
Up-arrow and history search now recall prompts from the current session only. Each session keeps at most 100 prompts in `prompt_history/<session>.jsonl` under the Coding Assistant home, and `/history` lists them or clears them with `/history clear`. The older cross-session `composer_history.jsonl` is still written but no longer recalled.
