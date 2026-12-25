#!/usr/bin/env bash
set -euo pipefail

if [[ "${EUID}" -ne 0 ]]; then
  echo "Run as root: sudo bash scripts/tencent-lighthouse/bootstrap-ubuntu.sh" >&2
  exit 1
fi

CODING_ASSISTANT_USER="${CODING_ASSISTANT_USER:-${DEEPSEEK_USER:-coding-assistant}}"
CODING_ASSISTANT_ROOT="${CODING_ASSISTANT_ROOT:-${DEEPSEEK_ROOT:-/opt/coding-assistant}}"
WHALEBRO_ROOT="${WHALEBRO_ROOT:-/opt/whalebro}"
REPO_URL="${CODING_ASSISTANT_REPO_URL:-${DEEPSEEK_REPO_URL:-https://github.com/coding-assistant-hq/CodingAssistant.git}}"
WHALEBRO_EXTRA_REPOS="${WHALEBRO_EXTRA_REPOS:-}"
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
SOURCE_ROOT="$(cd "${SCRIPT_DIR}/../.." && pwd)"
SOURCE_BRANCH="$(git -C "${SOURCE_ROOT}" branch --show-current 2>/dev/null || true)"
REPO_BRANCH="${CODING_ASSISTANT_REPO_BRANCH:-${DEEPSEEK_REPO_BRANCH:-${SOURCE_BRANCH:-main}}}"

# SSH_ALLOWED_CIDRS accepts comma/space separated IPv4 /8-/32 or IPv6
# /16-/128 CIDRs. Validate the whole list before any host changes. For a
# deliberately public SSH endpoint, explicitly set SSH_ALLOW_ANY_SOURCE=1.
ssh_cidrs="${SSH_ALLOWED_CIDRS:-}"
ssh_cidrs="${ssh_cidrs//,/ }"
if [[ -z "${ssh_cidrs//[[:space:]]/}" ]]; then
  if [[ "${SSH_ALLOW_ANY_SOURCE:-0}" != "1" ]]; then
    echo "Set SSH_ALLOWED_CIDRS to trusted source CIDRs, or explicitly set SSH_ALLOW_ANY_SOURCE=1. No host changes were made." >&2
    exit 1
  fi
else
  command -v python3 >/dev/null || { echo "Python 3 is required to validate SSH source CIDRs. No host changes were made." >&2; exit 1; }
  for cidr in ${ssh_cidrs}; do
    if ! python3 -c 'import ipaddress, sys
value = sys.argv[1]
if "/" not in value or "%" in value:
    sys.exit(1)
try:
    network = ipaddress.ip_network(value, strict=False)
except ValueError:
    sys.exit(1)
sys.exit(0 if (8 if network.version == 4 else 16) <= network.prefixlen else 1)' "${cidr}"; then
      echo "SSH_ALLOWED_CIDRS entry '${cidr}' is not an IPv4 /8-/32 or IPv6 /16-/128 CIDR. No host changes were made." >&2
      exit 1
    fi
  done
fi

apt-get update
apt-get install -y \
  ca-certificates \
  curl \
  git \
  iproute2 \
  openssh-client \
  build-essential \
  pkg-config \
  libdbus-1-dev \
  libssl-dev \
  nodejs \
  npm \
  rsync \
  tmux \
  fail2ban \
  ufw

node_major="$(node -p "Number(process.versions.node.split('.')[0])")"
if (( node_major < 18 )); then
  echo "Node.js 18+ is required for the phone bridges; install a newer Node.js before running install-services.sh." >&2
fi

if ! id -u "${CODING_ASSISTANT_USER}" >/dev/null 2>&1; then
  useradd --create-home --shell /bin/bash "${CODING_ASSISTANT_USER}"
fi

install -d -o "${CODING_ASSISTANT_USER}" -g "${CODING_ASSISTANT_USER}" "${CODING_ASSISTANT_ROOT}"
install -d -o "${CODING_ASSISTANT_USER}" -g "${CODING_ASSISTANT_USER}" "${CODING_ASSISTANT_ROOT}/bridge"
install -d -o "${CODING_ASSISTANT_USER}" -g "${CODING_ASSISTANT_USER}" "${CODING_ASSISTANT_ROOT}/telegram-bridge"
install -d -o "${CODING_ASSISTANT_USER}" -g "${CODING_ASSISTANT_USER}" "${WHALEBRO_ROOT}"
install -d -o "${CODING_ASSISTANT_USER}" -g "${CODING_ASSISTANT_USER}" "${WHALEBRO_ROOT}/worktrees"
install -d -m 0750 -o root -g "${CODING_ASSISTANT_USER}" /etc/coding-assistant
install -d -m 0700 -o "${CODING_ASSISTANT_USER}" -g "${CODING_ASSISTANT_USER}" /var/lib/coding-assistant-feishu-bridge
install -d -m 0700 -o "${CODING_ASSISTANT_USER}" -g "${CODING_ASSISTANT_USER}" /var/lib/coding-assistant-telegram-bridge

if [[ ! -d "${WHALEBRO_ROOT}/coding-assistant/.git" ]]; then
  sudo -u "${CODING_ASSISTANT_USER}" git clone --branch "${REPO_BRANCH}" "${REPO_URL}" "${WHALEBRO_ROOT}/coding-assistant"
fi

for repo_spec in ${WHALEBRO_EXTRA_REPOS}; do
  repo_name="${repo_spec%%=*}"
  repo_url="${repo_spec#*=}"
  if [[ -z "${repo_name}" || -z "${repo_url}" || "${repo_name}" == "${repo_url}" ]]; then
    echo "Skipping malformed WHALEBRO_EXTRA_REPOS entry: ${repo_spec}" >&2
    continue
  fi
  if [[ ! -d "${WHALEBRO_ROOT}/${repo_name}/.git" ]]; then
    sudo -u "${CODING_ASSISTANT_USER}" git clone "${repo_url}" "${WHALEBRO_ROOT}/${repo_name}" || {
      echo "Warning: failed to clone optional repo ${repo_name} from ${repo_url}" >&2
    }
  fi
done

if [[ ! -f /etc/coding-assistant/runtime.env ]]; then
  cat >/etc/coding-assistant/runtime.env <<'EOF'
CODING_ASSISTANT_RUNTIME_TOKEN=replace-with-long-random-token
CODING_ASSISTANT_RUNTIME_PORT=7878
CODING_ASSISTANT_RUNTIME_WORKERS=2
CODING_ASSISTANT_PROVIDER=deepseek
DEEPSEEK_API_KEY=replace-with-provider-key
RUST_LOG=info
EOF
  chown root:"${CODING_ASSISTANT_USER}" /etc/coding-assistant/runtime.env
  chmod 0640 /etc/coding-assistant/runtime.env
fi

if [[ ! -f /etc/coding-assistant/feishu-bridge.env ]]; then
  cat >/etc/coding-assistant/feishu-bridge.env <<'EOF'
FEISHU_APP_ID=cli_xxxxxxxxxxxxxxxx
FEISHU_APP_SECRET=replace-with-app-secret
FEISHU_DOMAIN=feishu
CODING_ASSISTANT_RUNTIME_URL=http://127.0.0.1:7878
CODING_ASSISTANT_RUNTIME_TOKEN=replace-with-same-token-as-runtime-env
CODING_ASSISTANT_WORKSPACE=/opt/whalebro
CODING_ASSISTANT_MODEL=auto
CODING_ASSISTANT_MODE=agent
CODING_ASSISTANT_ALLOW_SHELL=true
CODING_ASSISTANT_TRUST_MODE=false
CODING_ASSISTANT_AUTO_APPROVE=false
CODING_ASSISTANT_CHAT_ALLOWLIST=
CODING_ASSISTANT_ALLOW_UNLISTED=false
FEISHU_THREAD_MAP_PATH=/var/lib/coding-assistant-feishu-bridge/thread-map.json
FEISHU_ALLOW_GROUPS=false
FEISHU_REQUIRE_PREFIX_IN_GROUP=true
FEISHU_GROUP_PREFIX=/cw
FEISHU_MAX_REPLY_CHARS=3500
CODING_ASSISTANT_TURN_TIMEOUT_MS=900000
EOF
  chown root:"${CODING_ASSISTANT_USER}" /etc/coding-assistant/feishu-bridge.env
  chmod 0640 /etc/coding-assistant/feishu-bridge.env
fi

# Apply the already validated narrow rules before deleting the broad one.
# SSH_ALLOW_ANY_SOURCE=1 is an explicit operator choice, never the default.
if [[ -n "${ssh_cidrs//[[:space:]]/}" ]]; then
  for cidr in ${ssh_cidrs}; do
    ufw allow from "${cidr}" to any app OpenSSH
  done
  ufw delete allow OpenSSH >/dev/null 2>&1 || true
else
  echo "WARNING: SSH is reachable from every source. SSH_ALLOW_ANY_SOURCE=1 explicitly allows this. Set SSH_ALLOWED_CIDRS (e.g. 203.0.113.4/32) and rerun to restrict it." >&2
  ufw allow OpenSSH
fi
ufw --force enable

cat <<EOF

Base server setup complete.

Next:
1. Install Rust 1.89+ for ${CODING_ASSISTANT_USER}; rustup is the usual path.
2. Build/install the unified binary:
   sudo -iu ${CODING_ASSISTANT_USER}
   cd ${WHALEBRO_ROOT}/coding-assistant
   cargo install --path crates/cli --locked --force
3. Copy integrations/feishu-bridge or integrations/telegram-bridge to ${CODING_ASSISTANT_ROOT} and run npm install.
4. Edit /etc/coding-assistant/runtime.env and the selected bridge env file.
5. Install systemd units with scripts/tencent-lighthouse/install-services.sh.
6. After the env files are edited and services are started, run:
   sudo bash scripts/tencent-lighthouse/doctor.sh

EOF
