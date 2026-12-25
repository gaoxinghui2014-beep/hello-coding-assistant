#!/bin/sh
# Map a workspace area or source path to the fastest cargo/nextest
# invocation for that area, and apply the portable cache topology so a
# new worktree actually gets isolated build-dir (+ sccache only when
# incremental is already off). Tests run under the shared temporary HOME
# boundary; compiler caches and toolchain homes remain persistent.
# A libtest run with an explicit filter refuses green when the filter
# matches zero tests (nextest already fails loud on empty selections).
#
# Usage:
#   scripts/dev-test.sh <area|path> [filter...]
#   scripts/dev-test.sh --list
#   scripts/dev-test.sh --status
#
# Examples:
#   scripts/dev-test.sh config
#   scripts/dev-test.sh command-contract elapsed::
#   scripts/dev-test.sh crates/command-contract/src/elapsed.rs
#
# Environment:
#   CODING_ASSISTANT_DEV_NEXTEST  auto|1|0  (default auto: use cargo-nextest when
#                          it is on PATH; 0 forces cargo test)
#   Cache knobs are documented in scripts/dev-cache.sh.
set -eu

repo_root=$(CDPATH='' cd -- "$(dirname -- "$0")/.." && pwd)
cd "$repo_root"

# shellcheck source=scripts/dev-cache.sh
. "$repo_root/scripts/dev-cache.sh"

usage() {
  printf '%s\n' "usage: scripts/dev-test.sh <area|path> [filter...]" >&2
  printf '%s\n' "       scripts/dev-test.sh --list|--status|--self-check" >&2
  exit 2
}

list_areas() {
  cat <<'EOF'
area              command
----              -------
account-cli       cargo test -p coding-assistant-account-cli --lib --locked
agent-contract    cargo test -p coding-assistant-agent-contract --lib --locked
app-server        cargo test -p coding-assistant-app-server --lib --locked
build-support     cargo test -p coding-assistant-build-support --lib --locked
cli               cargo test -p coding-assistant-cli --lib --locked
command-contract  cargo test -p coding-assistant-command-contract --lib --locked
commands          cargo test -p coding-assistant-commands --lib --locked
config            cargo test -p coding-assistant-config --lib --locked
core              cargo test -p coding-assistant-core --lib --locked
engine            cargo test -p coding-assistant-engine --lib --locked
error-taxonomy    cargo test -p coding-assistant-error-taxonomy --lib --locked
execpolicy        cargo test -p coding-assistant-execpolicy --lib --locked
hooks             cargo test -p coding-assistant-hooks --lib --locked
lane              cargo test -p coding-assistant-lane --lib --locked
mcp               cargo test -p coding-assistant-mcp --lib --locked
models            cargo test -p coding-assistant-models --lib --locked
net               cargo test -p coding-assistant-net --lib --locked
notify            cargo test -p coding-assistant-notify --lib --locked
paths             cargo test -p coding-assistant-paths --lib --locked
portable-config cargo test -p coding-assistant-portable-config --lib --locked
portable-core-navigation cargo test -p coding-assistant-portable-core-navigation --lib --locked
protocol          cargo test -p coding-assistant-protocol --lib --locked
release           cargo test -p coding-assistant-release --lib --locked
runtime           cargo test -p coding-assistant-runtime --lib --locked
sanitize          cargo test -p coding-assistant-sanitize --lib --locked
secrets           cargo test -p coding-assistant-secrets --lib --locked
state             cargo test -p coding-assistant-state --lib --locked
telemetry         cargo test -p coding-assistant-telemetry --lib --locked
tools             cargo test -p coding-assistant-tools --lib --locked
tui               cargo test -p coding-assistant-tui --lib --locked
tui-kit           cargo test -p coding-assistant-tui-kit --lib --locked
tui-persistence   cargo test -p coding-assistant-tui-persistence --lib --locked
skill-install     cargo test -p coding-assistant-skill-install --lib --locked
sandbox           cargo test -p coding-assistant-sandbox --lib --locked
palette           cargo test -p coding-assistant-palette --lib --locked
localization      cargo test -p coding-assistant-localization --lib --locked
memory            cargo test -p coding-assistant-memory --lib --locked
cloud-facts       cargo test -p coding-assistant-cloud-facts --lib --locked
app-server-protocolcargo test -p coding-assistant-app-server-protocol --lib --locked
skills            cargo test -p coding-assistant-skills --lib --locked
plugins           cargo test -p coding-assistant-plugins --lib --locked
util              cargo test -p coding-assistant-util --lib --locked
dependencies      cargo test -p coding-assistant-dependencies --lib --locked
snapshot          cargo test -p coding-assistant-snapshot --lib --locked
lsp               cargo test -p coding-assistant-lsp --lib --locked
repl              cargo test -p coding-assistant-repl --lib --locked
tui-integration   cargo test -p coding-assistant-tui --test integration --locked
tui-cucumber      cargo test -p coding-assistant-tui --test cucumber --locked
tui-config-stay   cargo test -p coding-assistant-tui --test config_stay --locked
workflow          cargo test -p coding-assistant-workflow --lib --locked
workflow-py       cargo test -p coding-assistant-workflow-py --lib --locked

path prefix                         area / extra filter
-----------                         -------------------
crates/<crate>/                     <crate>
crates/tui/src/tui/                 tui  tui::
crates/engine/src/tools/           engine  tools::
crates/engine/src/core/            engine  core::
crates/tui/src/commands/            tui  commands::
crates/tui/src/<file>.rs            tui  <file>::
crates/runtime/src/<file>.rs        runtime  <file>::
crates/tui/tests/integration/       tui-integration  <stem>
crates/tui/tests/cucumber/          tui-cucumber  <stem>
crates/tui/tests/config_stay/       tui-config-stay  <stem>
crates/tui/tests/                  tui-integration

When cargo-nextest is on PATH, the run stage is `cargo nextest run`
instead of `cargo test` (same binaries; process per test). Set
CODING_ASSISTANT_DEV_NEXTEST=0 to force libtest. New worktrees get an isolated
Cargo build-dir via scripts/dev-cache.sh; sccache wraps rustc only when
incremental is already off. Test HOME and config paths are isolated by
scripts/with-hermetic-test-home.sh. Do not use cargo test --workspace for a
single-area edit. --lib and --tests are disjoint; a green --lib run does
not cover crates/tui/tests/.
EOF
}

[ $# -ge 1 ] || usage

if [ "$1" = "--list" ] || [ "$1" = "-h" ] || [ "$1" = "--help" ]; then
  list_areas
  exit 0
fi

if [ "$1" = "--status" ] || [ "$1" = "--self-check" ]; then
  exec "$repo_root/scripts/dev-cache.sh" "$1"
fi

area=$1
shift

# Path form: map a source path onto an area, and invent a filter only when
# the caller did not already pass one.
if [ "$area" != plugins ] && [ -e "$area" ] || printf '%s' "$area" | grep -q /; then
  rel=${area#"$repo_root"/}
  rel=${rel#./}
  extra=
  case $rel in
    tests/portable-config/*|tests/portable-config)
      area=portable-config
      ;;
    tests/portable-core-navigation/*|tests/portable-core-navigation)
      area=portable-core-navigation
      ;;
    crates/command-contract/src/navigation.rs)
      area=command-contract
      ;;
    crates/tui/tests/cucumber|crates/tui/tests/cucumber/)
      area=tui-cucumber
      ;;
    crates/tui/tests/cucumber/*)
      area=tui-cucumber
      extra=$(basename "$rel" .rs)
      ;;
    crates/tui/tests/config_stay|crates/tui/tests/config_stay/)
      area=tui-config-stay
      ;;
    crates/tui/tests/config_stay/config_stay_tests/*)
      area=tui-config-stay
      extra="config_stay_tests::$(basename "$rel" .rs)::"
      ;;
    crates/tui/tests/config_stay/*)
      area=tui-config-stay
      extra=$(basename "$rel" .rs)
      ;;
    crates/tui/tests|crates/tui/tests/|crates/tui/tests/integration|crates/tui/tests/integration/)
      area=tui-integration
      ;;
    crates/tui/tests/*)
      area=tui-integration
      extra=$(basename "$rel" .rs)
      ;;
    crates/tui/src/tui/*)
      area=tui
      extra=tui::
      ;;
    crates/engine/src/tools/*)
      area=engine
      extra=tools::
      ;;
    crates/engine/src/core/*)
      area=engine
      extra=core::
      ;;
    crates/tui/src/commands/*)
      area=tui
      extra=commands::
      ;;
    crates/tui/src/*)
      area=tui
      extra=$(basename "$rel" .rs)::
      ;;
    crates/tui/*|crates/tui)
      area=tui
      ;;
    crates/engine/src/*|crates/runtime/src/*|crates/commands/src/*|crates/command-contract/src/*)
      area=$(printf '%s' "$rel" | awk -F/ '{print $2}')
      extra=$(printf '%s' "${rel#crates/*/src/}" | awk -F/ '{print $1}')
      extra=${extra%.rs}::
      ;;
    crates/*)
      crate=$(printf '%s' "$rel" | awk -F/ '{print $2}')
      area=$crate
      ;;
    *)
      printf '%s\n' "dev-test: no area mapping for path: $area" >&2
      exit 2
      ;;
  esac
  case $extra in
    ''|main|main::|lib::|mod|mod::) extra= ;;
  esac
  if [ $# -eq 0 ] && [ -n "${extra:-}" ]; then
    set -- "$extra"
  fi
fi

pkg=
target=--lib
build_canonical_cli=1
case $area in
  account-cli) pkg=coding-assistant-account-cli ;;
  agent-contract) pkg=coding-assistant-agent-contract ;;
  app-server) pkg=coding-assistant-app-server ;;
  build-support) pkg=coding-assistant-build-support ;;
  cli) pkg=coding-assistant-cli ;;
  command-contract) pkg=coding-assistant-command-contract ;;
  commands) pkg=coding-assistant-commands ;;
  config) pkg=coding-assistant-config ;;
  core) pkg=coding-assistant-core ;;
  engine) pkg=coding-assistant-engine ;;
  error-taxonomy) pkg=coding-assistant-error-taxonomy ;;
  execpolicy) pkg=coding-assistant-execpolicy ;;
  hooks) pkg=coding-assistant-hooks ;;
  lane) pkg=coding-assistant-lane ;;
  mcp) pkg=coding-assistant-mcp ;;
  models) pkg=coding-assistant-models ;;
  net) pkg=coding-assistant-net ;;
  notify) pkg=coding-assistant-notify ;;
  paths) pkg=coding-assistant-paths ;;
  portable-config) pkg=coding-assistant-portable-config ;;
  portable-core-navigation) pkg=coding-assistant-portable-core-navigation ;;
  protocol) pkg=coding-assistant-protocol ;;
  release) pkg=coding-assistant-release ;;
  runtime) pkg=coding-assistant-runtime ;;
  sanitize) pkg=coding-assistant-sanitize ;;
  secrets) pkg=coding-assistant-secrets ;;
  state) pkg=coding-assistant-state ;;
  telemetry) pkg=coding-assistant-telemetry ;;
  tools) pkg=coding-assistant-tools ;;
  tui) pkg=coding-assistant-tui ;;
  tui-kit) pkg=coding-assistant-tui-kit ;;
  tui-persistence) pkg=coding-assistant-tui-persistence ;;
  skill-install) pkg=coding-assistant-skill-install ;;
  sandbox) pkg=coding-assistant-sandbox ;;
  palette) pkg=coding-assistant-palette ;;
  localization) pkg=coding-assistant-localization ;;
  memory) pkg=coding-assistant-memory ;;
  cloud-facts) pkg=coding-assistant-cloud-facts ;;
  app-server-protocol) pkg=coding-assistant-app-server-protocol ;;
  skills) pkg=coding-assistant-skills ;;
  plugins) pkg=coding-assistant-plugins ;;
  util) pkg=coding-assistant-util ;;
  dependencies) pkg=coding-assistant-dependencies ;;
  snapshot) pkg=coding-assistant-snapshot ;;
  lsp) pkg=coding-assistant-lsp ;;
  repl) pkg=coding-assistant-repl ;;
  workflow) pkg=coding-assistant-workflow ;;
  workflow-py) pkg=coding-assistant-workflow-py ;;
  tui-integration)
    pkg=coding-assistant-tui
    target=--test
    harness=integration
    ;;
  tui-cucumber)
    pkg=coding-assistant-tui
    target=--test
    harness=cucumber
    ;;
  tui-config-stay)
    pkg=coding-assistant-tui
    target=--test
    harness=config_stay
    build_canonical_cli=0
    ;;
  *)
    printf '%s\n' "dev-test: unknown area: $area (try --list)" >&2
    exit 2
    ;;
esac

use_nextest=0
_cw_nextest=${CODING_ASSISTANT_DEV_NEXTEST:-auto}
if coding_assistant_dev_cache_falsey "$_cw_nextest"; then
  use_nextest=0
elif command -v cargo-nextest >/dev/null 2>&1; then
  use_nextest=1
elif coding_assistant_dev_cache_truthy "$_cw_nextest"; then
  printf '%s\n' "dev-test: CODING_ASSISTANT_DEV_NEXTEST=${_cw_nextest} but cargo-nextest is not on PATH" >&2
  exit 2
fi

if [ "$target" = "--test" ]; then
  if [ "$use_nextest" -eq 1 ]; then
    set -- nextest run -p "$pkg" --test "$harness" --locked "$@"
  else
    set -- test -p "$pkg" --test "$harness" --locked "$@"
  fi
else
  if [ "$use_nextest" -eq 1 ]; then
    set -- nextest run -p "$pkg" --lib --locked "$@"
  else
    set -- test -p "$pkg" --lib --locked "$@"
  fi
fi

printf '+ cargo %s\n' "$*"
# Resolve the persistent cache before replacing HOME; dev-cargo applies the
# topology once, retaining Cargo's build-dir template and any caller overrides.
CODING_ASSISTANT_CACHE_ROOT=$(coding_assistant_dev_cache_root)
export CODING_ASSISTANT_CACHE_ROOT
# Engine acceptance launches the canonical CLI, which is not a binary target
# of the Engine library package. Build it with the same cache/lock topology.
if [ "$target" = "--test" ] && [ "$build_canonical_cli" = 1 ]; then
  "$repo_root/scripts/with-hermetic-test-home.sh" "$repo_root/scripts/dev-cargo.sh" \
    build -p coding-assistant-cli --bin coding-assistant --locked
fi
# libtest exits 0 when a filter matches nothing, which has been mistaken for
# a pass. With an explicit filter, refuse that green. (nextest already fails
# loud on an empty selection, so the guard only wraps libtest.)
#
# pipefail is not POSIX and probing it outside a subshell is fatal where it
# is unsupported: `set` is a special builtin, so an illegal option exits the
# shell outright with status 2 instead of returning a status a `&&` list can
# absorb. That killed this script on every filtered libtest run under dash
# (Ubuntu's /bin/sh, which is what CI and Debian users get) while passing on
# macOS. Probe in a subshell, and on shells without pipefail capture the run
# and replay it so the refusal below still applies; those shells lose live
# streaming for the duration of the filtered run, not the guard.
base_args=5
if [ "$target" = "--test" ]; then
  base_args=6
fi
if [ "$use_nextest" -eq 0 ] && [ "$#" -gt "$base_args" ]; then
  tmp_log=$(mktemp -t dev-test-log.XXXXXX)
  trap 'rm -f "$tmp_log"' EXIT INT TERM
  set +e
  if (set -o pipefail) 2>/dev/null; then
    set -o pipefail
    "$repo_root/scripts/with-hermetic-test-home.sh" "$repo_root/scripts/dev-cargo.sh" "$@" 2>&1 | tee "$tmp_log"
    test_status=$?
  else
    "$repo_root/scripts/with-hermetic-test-home.sh" "$repo_root/scripts/dev-cargo.sh" "$@" > "$tmp_log" 2>&1
    test_status=$?
    cat "$tmp_log"
  fi
  set -e
  if [ "$test_status" -eq 0 ]; then
    if grep -q 'test result:' "$tmp_log"; then
      if grep 'test result:' "$tmp_log" | grep -Eqv '(^|[^0-9])0 passed;'; then
        : # at least one binary ran tests
      else
        printf '%s\n' "dev-test: filter matched zero tests (every binary reports 0 passed); refusing green." >&2
        test_status=1
      fi
    else
      printf '%s\n' "dev-test: no 'test result:' lines in output; refusing green." >&2
      test_status=1
    fi
  fi
  rm -f "$tmp_log"
  trap - EXIT INT TERM
  exit "$test_status"
fi
exec "$repo_root/scripts/with-hermetic-test-home.sh" "$repo_root/scripts/dev-cargo.sh" "$@"
