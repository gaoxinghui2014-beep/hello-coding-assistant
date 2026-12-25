#!/usr/bin/env bash
# Update the Homebrew tap after a release.
#
# The tap GitHub repo is still Hmbown/homebrew-deepseek-tui until Hunter
# renames it. The formula users type is `coding-assistant`. The legacy
# `deepseek-tui` formula stays as a deprecated alias for one overlap release.
#
# Expected environment:
#   TAG       – git tag, e.g. "v0.8.31"
#   MANIFEST  – path to coding-assistant-artifacts-sha256.txt
#   TAP_REPO  – owner/repo of the Homebrew tap
#   TOKEN     – PAT with contents:write on TAP_REPO (required unless
#               FORMULA_OUTPUT renders locally for contract tests)
#   FORMULA_OUTPUT – optional local render path used by contract tests
#   FORMULA_LEGACY_OUTPUT – optional local render path for the alias formula

set -euo pipefail

: "${TAG:?}"
: "${MANIFEST:?}"
: "${TAP_REPO:?}"

if [ -z "${TOKEN:-}" ] && [ -z "${FORMULA_OUTPUT:-}" ]; then
  echo "::error::No Homebrew tap token (TOKEN) configured; refusing to skip the tap update." >&2
  exit 1
fi

VERSION="${TAG#v}"

die() { echo "::error::${1}" >&2; exit 1; }

sha() {
  local file="${1:?}"
  local val
  val="$(awk -v f="${file}" '$2 == f {print $1; exit}' "${MANIFEST}")"
  if [ -z "${val}" ]; then
    die "Missing binary in checksum manifest: ${file}"
  fi
  echo "${val}"
}

# --- read checksums ---------------------------------------------------

# One compiled runtime exposed under the two supported command names.
SHA_COD_MACOS_ARM="$(sha coding-assistant-macos-arm64)"
SHA_CA__MACOS_ARM="$(sha ca-macos-arm64)"
SHA_COD_MACOS_X64="$(sha coding-assistant-macos-x64)"
SHA_CA__MACOS_X64="$(sha ca-macos-x64)"
SHA_COD_LINUX_ARM="$(sha coding-assistant-linux-arm64)"
SHA_CA__LINUX_ARM="$(sha ca-linux-arm64)"
SHA_COD_LINUX_X64="$(sha coding-assistant-linux-x64)"
SHA_CA__LINUX_X64="$(sha ca-linux-x64)"
readonly SHA_COD_MACOS_ARM SHA_CA__MACOS_ARM
readonly SHA_COD_MACOS_X64 SHA_CA__MACOS_X64
readonly SHA_COD_LINUX_ARM SHA_CA__LINUX_ARM
readonly SHA_COD_LINUX_X64 SHA_CA__LINUX_X64

# --- temp dirs --------------------------------------------------------

FORMULA_FILE="$(mktemp)"
LEGACY_FILE="$(mktemp)"
TAP_DIR="$(mktemp -d)"
trap 'rm -rf "${TAP_DIR}" "${FORMULA_FILE}" "${LEGACY_FILE}"' EXIT

readonly BASE_URL="https://github.com/coding-assistant-hq/CodingAssistant/releases/download/${TAG}"

render_formula() {
  local class_name="${1:?}"
  local extra_header="${2:-}"
  cat << EOF
class ${class_name} < Formula
  desc "Agentic terminal for open-source and open-weight coding models"
  homepage "https://github.com/coding-assistant-hq/CodingAssistant"
  version "${VERSION}"
  license "MIT"
  depends_on "node"
${extra_header}
  on_macos do
    if Hardware::CPU.arm?
      url "${BASE_URL}/coding-assistant-macos-arm64", using: :nounzip
      sha256 "${SHA_COD_MACOS_ARM}"
      resource "ca" do
        url "${BASE_URL}/ca-macos-arm64", using: :nounzip
        sha256 "${SHA_CA__MACOS_ARM}"
      end
    else
      url "${BASE_URL}/coding-assistant-macos-x64", using: :nounzip
      sha256 "${SHA_COD_MACOS_X64}"
      resource "ca" do
        url "${BASE_URL}/ca-macos-x64", using: :nounzip
        sha256 "${SHA_CA__MACOS_X64}"
      end
    end
  end

  on_linux do
    if Hardware::CPU.arm?
      url "${BASE_URL}/coding-assistant-linux-arm64", using: :nounzip
      sha256 "${SHA_COD_LINUX_ARM}"
      resource "ca" do
        url "${BASE_URL}/ca-linux-arm64", using: :nounzip
        sha256 "${SHA_CA__LINUX_ARM}"
      end
    else
      url "${BASE_URL}/coding-assistant-linux-x64", using: :nounzip
      sha256 "${SHA_COD_LINUX_X64}"
      resource "ca" do
        url "${BASE_URL}/ca-linux-x64", using: :nounzip
        sha256 "${SHA_CA__LINUX_X64}"
      end
    end
  end

  def install
    bin.install Dir["*"].first => "coding-assistant"
    resource("ca").stage { bin.install Dir["*"].first => "ca" }
  end

  test do
    system "#{bin}/coding-assistant", "--version"
    system "#{bin}/ca", "--version"
  end
end
EOF
}

render_formula "CodingAssistant" "" > "${FORMULA_FILE}"
render_formula "DeepseekTui" "  deprecate! date: \"2026-08-14\", because: \"renamed to coding-assistant\"
" > "${LEGACY_FILE}"

if [ -n "${FORMULA_OUTPUT:-}" ]; then
  cp "${FORMULA_FILE}" "${FORMULA_OUTPUT}"
  echo "Rendered Homebrew formula to ${FORMULA_OUTPUT}"
  if [ -n "${FORMULA_LEGACY_OUTPUT:-}" ]; then
    cp "${LEGACY_FILE}" "${FORMULA_LEGACY_OUTPUT}"
    echo "Rendered legacy Homebrew formula to ${FORMULA_LEGACY_OUTPUT}"
  fi
  exit 0
fi

# --- push to tap repo --------------------------------------------------

ENCODED_TOKEN="$(printf '%s' "${TOKEN}" | python3 -c 'import sys,urllib.parse;print(urllib.parse.quote(sys.stdin.read(),safe=""))')"
TAP_URL="https://x-access-token:${ENCODED_TOKEN}@github.com/${TAP_REPO}.git"

git clone --depth 1 "${TAP_URL}" "${TAP_DIR}"

mkdir -p "${TAP_DIR}/Formula"
cp "${FORMULA_FILE}" "${TAP_DIR}/Formula/coding-assistant.rb"
cp "${LEGACY_FILE}" "${TAP_DIR}/Formula/deepseek-tui.rb"

cd "${TAP_DIR}"
git config user.name  "github-actions[bot]"
git config user.email "github-actions[bot]@users.noreply.github.com"

git add Formula/coding-assistant.rb Formula/deepseek-tui.rb

if git diff --cached --quiet; then
  echo "Formula unchanged (already at ${VERSION}); nothing to push."
  exit 0
fi

git commit -m "chore: bump formula to ${VERSION}

Automated update from the release workflow."

git push origin HEAD:main
echo "Pushed formula update to ${TAP_REPO} (v${VERSION})"
