#!/usr/bin/env bash

# Crates published for each coding-assistant release, in dependency order.
release_crates=(
  coding-assistant-build-support
  coding-assistant-mcp
  coding-assistant-paths
  coding-assistant-app-server-protocol
  coding-assistant-protocol
  coding-assistant-ratatui
  coding-assistant-sanitize
  coding-assistant-release
  coding-assistant-secrets
  coding-assistant-state
  coding-assistant-workflow
  coding-assistant-workflow-py
  coding-assistant-execpolicy
  coding-assistant-tools
  coding-assistant-error-taxonomy
  coding-assistant-config
  coding-assistant-agent-contract
  coding-assistant-cloud-facts
  # Path+version dependency of cli/tui — must publish before those crates.
  coding-assistant-telemetry
  coding-assistant-lane
  coding-assistant-core
  # Shared command shapes depend on protocol, never on core/runtime services.
  coding-assistant-command-contract
  coding-assistant-commands
  # TUI support crates added in 0.9.13: localization (i18n), models (catalog
  # facade), palette (design tokens). Their Engine, host and TUI consumers
  # publish after core/config/build-support and these prerequisites.
  coding-assistant-localization
  coding-assistant-models
  coding-assistant-palette
  # Scoped memory store; tui's native memory backend. No workspace deps.
  coding-assistant-memory
  # Shared helpers used by runtime, snapshot, plugins, skills, lsp, tui and
  # dependencies, so it must publish before all of them.
  coding-assistant-util
  coding-assistant-hooks
  # Headless runtime split out of the TUI (docs/design/TUI_DECONSTRUCTION.md).
  # Depends on config, core, memory, models and util; the published tui depends
  # on it, so it publishes after those and before tui.
  coding-assistant-runtime
  coding-assistant-net
  coding-assistant-notify
  coding-assistant-dependencies
  coding-assistant-account-cli
  coding-assistant-sandbox
  coding-assistant-snapshot
  coding-assistant-lsp
  coding-assistant-repl
  coding-assistant-skill-install
  coding-assistant-plugins
  coding-assistant-skills
  coding-assistant-tui-kit
  coding-assistant-engine
  coding-assistant-tui-persistence
  coding-assistant-app-server
  coding-assistant-tui
  coding-assistant-cli
)

crate_index_path() {
  local name="$1"
  case ${#name} in
    1) echo "1/${name}" ;;
    2) echo "2/${name}" ;;
    3) echo "3/${name:0:1}/${name}" ;;
    *) echo "${name:0:2}/${name:2:2}/${name}" ;;
  esac
}

crate_index_has() {
  local body
  body="$(curl -fsSL -A "CodingAssistant release (https://github.com/coding-assistant-hq/CodingAssistant)" \
    "https://index.crates.io/$(crate_index_path "$1")" 2>/dev/null)" || return 1
  grep -qF "\"vers\":\"$2\"" <<<"${body}"
}

crates_io_retry_after() {
  python3 -c '
import email.utils, re, sys
match = re.search(r"try again after (\w{3}, \d{1,2} \w{3} \d{4} \d{2}:\d{2}:\d{2} GMT)", sys.stdin.read())
if not match:
    sys.exit(1)
try:
    print(int(email.utils.parsedate_to_datetime(match.group(1)).timestamp()))
except (TypeError, ValueError):
    sys.exit(1)
'
}
