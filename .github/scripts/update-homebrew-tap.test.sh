#!/usr/bin/env bash
set -euo pipefail

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
tmp_dir="$(mktemp -d)"
trap 'rm -rf "${tmp_dir}"' EXIT

manifest="${tmp_dir}/coding-assistant-artifacts-sha256.txt"
formula="${tmp_dir}/coding-assistant.rb"
legacy="${tmp_dir}/deepseek-tui.rb"

assets=(
  coding-assistant-macos-arm64
  ca-macos-arm64
  coding-assistant-macos-x64
  ca-macos-x64
  coding-assistant-linux-arm64
  ca-linux-arm64
  coding-assistant-linux-x64
  ca-linux-x64
)

for asset in "${assets[@]}"; do
  printf '%064d  %s\n' 0 "${asset}" >> "${manifest}"
done

TAG=v1.2.3 \
MANIFEST="${manifest}" \
TAP_REPO=Hmbown/homebrew-deepseek-tui \
FORMULA_OUTPUT="${formula}" \
FORMULA_LEGACY_OUTPUT="${legacy}" \
  bash "${repo_root}/.github/scripts/update-homebrew-tap.sh"

ruby -c "${formula}" >/dev/null
ruby -c "${legacy}" >/dev/null
grep -Fq 'class Coding Assistant < Formula' "${formula}"
grep -Fq 'class DeepseekTui < Formula' "${legacy}"
grep -Fq 'deprecate! date: "2026-08-14", because: "renamed to coding-assistant"' "${legacy}"
grep -Fq 'desc "Agentic terminal for open-source and open-weight coding models"' "${formula}"
grep -Fq 'depends_on "node"' "${formula}"
test "$(grep -Fc 'resource "ca" do' "${formula}")" -eq 4
grep -Fq 'bin.install Dir["*"].first => "ca"' "${formula}"
grep -Fq 'system "#{bin}/ca", "--version"' "${formula}"
if grep -Fq 'coding-assistant-tui' "${formula}"; then
  echo "Homebrew formula must not install the legacy TUI compatibility asset" >&2
  exit 1
fi
if grep -Fq 'class DeepseekTui' "${formula}"; then
  echo "Primary Homebrew formula must be Coding Assistant, not DeepseekTui" >&2
  exit 1
fi

# Without a token and without a local render target the script must fail,
# never report a skipped tap update as success.
if TAG=v1.2.3 MANIFEST="${manifest}" TAP_REPO=Hmbown/homebrew-deepseek-tui TOKEN= \
  bash "${repo_root}/.github/scripts/update-homebrew-tap.sh" >"${tmp_dir}/no-token.log" 2>&1; then
  echo "update-homebrew-tap.sh must fail when no tap token is configured" >&2
  exit 1
fi
grep -Fq 'No Homebrew tap token' "${tmp_dir}/no-token.log"

echo "update-homebrew-tap tests passed"
