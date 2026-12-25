#!/usr/bin/env bash
set -euo pipefail

if [[ "${EUID}" -ne 0 ]]; then
  echo "Run as root: sudo bash scripts/tencent-lighthouse/install-services.sh" >&2
  exit 1
fi

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
CODING_ASSISTANT_USER="${CODING_ASSISTANT_USER:-${DEEPSEEK_USER:-coding-assistant}}"
CODING_ASSISTANT_ROOT="${CODING_ASSISTANT_ROOT:-${DEEPSEEK_ROOT:-/opt/coding-assistant}}"
BRIDGE_KIND="${CODING_ASSISTANT_BRIDGE:-${DEEPSEEK_BRIDGE:-feishu}}"

case "${BRIDGE_KIND}" in
  feishu|lark)
    BRIDGE_SRC="integrations/feishu-bridge"
    BRIDGE_DST="${CODING_ASSISTANT_ROOT}/bridge"
    BRIDGE_UNIT="coding-assistant-feishu-bridge.service"
    BRIDGE_ENV="/etc/coding-assistant/feishu-bridge.env"
    BRIDGE_ENV_EXAMPLE="deploy/tencent-lighthouse/examples/feishu-bridge.env.example"
    BRIDGE_STATE_DIR="/var/lib/coding-assistant-feishu-bridge"
    VALIDATOR="integrations/feishu-bridge/scripts/validate-config.mjs"
    ;;
  telegram)
    BRIDGE_SRC="integrations/telegram-bridge"
    BRIDGE_DST="${CODING_ASSISTANT_ROOT}/telegram-bridge"
    BRIDGE_UNIT="coding-assistant-telegram-bridge.service"
    BRIDGE_ENV="/etc/coding-assistant/telegram-bridge.env"
    BRIDGE_ENV_EXAMPLE="deploy/tencent-lighthouse/examples/telegram-bridge.env.example"
    BRIDGE_STATE_DIR="/var/lib/coding-assistant-telegram-bridge"
    VALIDATOR="integrations/telegram-bridge/scripts/validate-config.mjs"
    ;;
  *)
    echo "Unknown bridge '${BRIDGE_KIND}'. Use CODING_ASSISTANT_BRIDGE=feishu or CODING_ASSISTANT_BRIDGE=telegram." >&2
    exit 1
    ;;
esac

install -d -m 0750 -o root -g "${CODING_ASSISTANT_USER}" /etc/coding-assistant
install -d -m 0700 -o "${CODING_ASSISTANT_USER}" -g "${CODING_ASSISTANT_USER}" "${BRIDGE_STATE_DIR}"
mkdir -p "$(dirname "${BRIDGE_DST}")"

if [[ ! -f /etc/coding-assistant/runtime.env && -f "${REPO_ROOT}/deploy/tencent-lighthouse/examples/runtime.env.example" ]]; then
  install -m 0640 -o root -g "${CODING_ASSISTANT_USER}" \
    "${REPO_ROOT}/deploy/tencent-lighthouse/examples/runtime.env.example" \
    /etc/coding-assistant/runtime.env
fi

if [[ ! -f "${BRIDGE_ENV}" && -f "${REPO_ROOT}/${BRIDGE_ENV_EXAMPLE}" ]]; then
  install -m 0640 -o root -g "${CODING_ASSISTANT_USER}" \
    "${REPO_ROOT}/${BRIDGE_ENV_EXAMPLE}" \
    "${BRIDGE_ENV}"
fi
# Build the new bridge tree beside the live one and swap it in only once its
# dependencies installed. A failed copy or `npm ci` (which empties
# node_modules first) leaves the running bridge's tree exactly as it was.
stage="$(mktemp -d "${BRIDGE_DST}.stage.XXXXXX")"
previous=""
trap 'if [[ -n "${stage}" ]]; then rm -rf "${stage}"; fi' EXIT
chmod 0755 "${stage}"
package="${BRIDGE_SRC##*/}"
rsync -a \
  --exclude node_modules \
  "${REPO_ROOT}/${BRIDGE_SRC}" \
  "${REPO_ROOT}/integrations/bridge-core" \
  "${stage}/"
chown -R "${CODING_ASSISTANT_USER}:${CODING_ASSISTANT_USER}" "${stage}"

if [[ -f "${stage}/${package}/package-lock.json" ]]; then
  sudo -u "${CODING_ASSISTANT_USER}" npm --prefix "${stage}/${package}" ci --omit=dev
else
  sudo -u "${CODING_ASSISTANT_USER}" npm --prefix "${stage}/${package}" install --omit=dev
fi
(
  cd "${stage}"
  shopt -s dotglob
  for entry in "${package}"/*; do ln -s "${entry}" .; done
)
sudo -u "${CODING_ASSISTANT_USER}" node "${stage}/src/lib.mjs"

if [[ -e "${BRIDGE_DST}" ]]; then
  previous="${BRIDGE_DST}.previous.$$"
  mv "${BRIDGE_DST}" "${previous}"
fi
if ! mv "${stage}" "${BRIDGE_DST}"; then
  # Put the old tree back rather than leave the service without one.
  if [[ -n "${previous}" ]]; then mv "${previous}" "${BRIDGE_DST}"; fi
  echo "Could not move the new bridge into ${BRIDGE_DST}; the previous tree was restored." >&2
  exit 1
fi
stage=""
if [[ -n "${previous}" ]]; then rm -rf "${previous}"; fi

install -m 0644 "${REPO_ROOT}/deploy/tencent-lighthouse/systemd/coding-assistant-runtime.service" /etc/systemd/system/coding-assistant-runtime.service
install -m 0644 "${REPO_ROOT}/deploy/tencent-lighthouse/systemd/${BRIDGE_UNIT}" "/etc/systemd/system/${BRIDGE_UNIT}"

systemctl daemon-reload
systemctl enable coding-assistant-runtime "${BRIDGE_UNIT}"

cat <<'EOF'
Services installed but not started.

Before starting, verify:
  /etc/coding-assistant/runtime.env
EOF
cat <<EOF
  ${BRIDGE_ENV}
  sudo -u ${CODING_ASSISTANT_USER} node ${REPO_ROOT}/${VALIDATOR} --env ${BRIDGE_ENV} --runtime-env /etc/coding-assistant/runtime.env --workspace-root /opt/whalebro --check-filesystem
Then run:
  sudo systemctl start coding-assistant-runtime
  sudo systemctl start ${BRIDGE_UNIT}
  sudo CODING_ASSISTANT_BRIDGE=${BRIDGE_KIND} bash /opt/whalebro/coding-assistant/scripts/tencent-lighthouse/doctor.sh
  sudo journalctl -u ${BRIDGE_UNIT} -f
EOF
