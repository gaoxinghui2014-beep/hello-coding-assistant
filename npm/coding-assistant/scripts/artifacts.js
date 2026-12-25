const path = require("path");
const os = require("os");
const compiledHosts = require("./compiled-hosts");

const CHECKSUM_MANIFEST = "coding-assistant-artifacts-sha256.txt";
const CHECKSUM_SIGNATURE = `${CHECKSUM_MANIFEST}.sig`;
const BUNDLE_CHECKSUM_MANIFEST = "coding-assistant-bundles-sha256.txt";
const WINDOWS_INSTALLER_ASSET = "CodingAssistantSetup.exe";
const RELEASE_GITHUB_HOSTS = new Set([
  "github.com",
  "api.github.com",
  "objects.githubusercontent.com",
  "release-assets.githubusercontent.com",
  "github-releases.githubusercontent.com",
]);
const RELEASE_CNB_HOST = "cnb.cool";
const UPDATE_ALLOWED_HOSTS_ENV = "CODING_ASSISTANT_UPDATE_ALLOWED_HOSTS";
const transportOptions = {
  allowLoopbackHttp: false,
};

// Compatibility bridge introduced in v0.9.5: already-shipped v0.9.4 clients
// require these names before
// they will advertise or install a newer release. They contain byte-identical
// copies of the consolidated `coding-assistant` runtime; current installers do not
// expose them as a third command.
const LEGACY_TUI_BRIDGE_ASSET_NAMES = [
  "coding-assistant-tui-linux-x64",
  "coding-assistant-tui-linux-arm64",
  "coding-assistant-tui-android-arm64",
  // Published for symmetry with every other platform: the name exists so
  // release completeness stays one rule, not a case analysis. No shipped client
  // requests it; nothing else references it.
  "coding-assistant-tui-ohos-arm64",
  "coding-assistant-tui-macos-x64",
  "coding-assistant-tui-macos-arm64",
  "coding-assistant-tui-windows-x64.exe",
  "coding-assistant-tui-windows-arm64.exe",
];

const CNB_BINARY_ASSET_NAMES = [
  "coding-assistant-linux-x64",
  "ca-linux-x64",
  "coding-assistant-tui-linux-x64",
];
const CNB_RELEASE_ASSET_NAMES = [
  ...CNB_BINARY_ASSET_NAMES,
  CHECKSUM_MANIFEST,
];

const BUNDLE_ASSET_NAMES = [
  "coding-assistant-linux-x64.tar.gz",
  "coding-assistant-linux-arm64.tar.gz",
  "coding-assistant-android-arm64.tar.gz",
  "coding-assistant-ohos-arm64.tar.gz",
  "coding-assistant-macos-x64.tar.gz",
  "coding-assistant-macos-arm64.tar.gz",
  "coding-assistant-windows-x64.zip",
  "coding-assistant-windows-x64-portable.zip",
  "coding-assistant-windows-arm64.zip",
  "coding-assistant-windows-arm64-portable.zip",
];

const ASSET_MATRIX = {
  linux: {
    x64: ["coding-assistant-linux-x64", "ca-linux-x64"],
    arm64: ["coding-assistant-linux-arm64", "ca-linux-arm64"],
  },
  android: {
    arm64: ["coding-assistant-android-arm64", "ca-android-arm64"],
  },
  // Native HarmonyOS/OpenHarmony (aarch64-unknown-linux-ohos). These binaries
  // only run on a device when they are code-signed, so the release build
  // self-signs them; see docs/HarmonyOS.md.
  openharmony: {
    arm64: ["coding-assistant-ohos-arm64", "ca-ohos-arm64"],
  },
  darwin: {
    x64: ["coding-assistant-macos-x64", "ca-macos-x64"],
    arm64: ["coding-assistant-macos-arm64", "ca-macos-arm64"],
  },
  win32: {
    x64: ["coding-assistant-windows-x64.exe", "ca-windows-x64.exe", "coding-assistant.bat"],
    arm64: ["coding-assistant-windows-arm64.exe", "ca-windows-arm64.exe"],
  },
};

function detectBinaryNames() {
  const platform = os.platform();
  const arch = os.arch();
  const defaults = ASSET_MATRIX[platform];
  if (!defaults) {
    const supported = Object.keys(ASSET_MATRIX).map(p => `'${p}'`).join(', ');
    throw new Error(
      `Unsupported platform: ${platform}. Supported platforms: ${supported}.\n\n` +
      unsupportedBuildHint(),
    );
  }
  const pair = defaults[arch];
  if (!pair) {
    const supported = Object.keys(defaults).map(a => `'${a}'`).join(', ');
    const hint = platform === "linux" && arch === "riscv64" ? unsupportedRiscvHint() : unsupportedBuildHint();
    throw new Error(
      `Unsupported architecture: ${arch} on platform ${platform}. ` +
      `Supported architectures: ${supported}.\n\n` +
      hint,
    );
  }
  return {
    platform,
    arch,
    coding_assistant: pair[0],
    ca: pair[1],
  };
}

function unsupportedBuildHint() {
  return [
    "No prebuilt binary is available for this platform/architecture combo.",
    "You can still run coding-assistant by building from source with Cargo (single binary):",
    "",
    "  # Requires Rust 1.89+ (https://rustup.rs)",
    "  cargo install coding-assistant-cli --locked   # provides `coding-assistant`",
    "",
    "Or build from a checkout:",
    "",
    "  git clone https://github.com/coding-assistant-hq/CodingAssistant.git",
    "  cd Coding Assistant",
    "  cargo install --path crates/cli --locked   # single binary",
    "",
    "See https://github.com/coding-assistant-hq/CodingAssistant/blob/main/docs/INSTALL.md",
    "for cross-compilation, mirror, Linux ARM64, FreeBSD, and winget specifics.",
  ].join("\n");
}

function openHarmonyDirections() {
  return [
    "On a HarmonyOS PC, install Coding Assistant inside the Linux subsystem (融合开发引擎, openEuler):",
    "",
    "  curl -fsSL https://coding-assistant.net/install.sh | sh",
    "",
    "Or build the native aarch64-unknown-linux-ohos binary from source by following",
    "\"Cross-Compiling To OpenHarmony\" in docs/HarmonyOS.md of coding-assistant-hq/CodingAssistant.",
  ].join("\n");
}

function unsupportedRiscvHint() {
  return [
    "Linux riscv64 prebuilt binaries are temporarily unavailable.",
    "Coding Assistant currently depends on rquickjs-sys, which does not ship",
    "riscv64gc-unknown-linux-gnu bindings in the locked dependency set.",
    "",
    "Track the release notes and docs/INSTALL.md for the next RISC-V support update.",
  ].join("\n");
}

function executableName(base, platform) {
  return platform === "win32" ? `${base}.exe` : base;
}

function ensureTrailingSlash(baseUrl) {
  const trimmed = String(baseUrl).trim();
  return trimmed.endsWith("/") ? trimmed : `${trimmed}/`;
}

function githubReleaseBaseUrl(version, repo = "coding-assistant-hq/CodingAssistant") {
  return `https://github.com/${repo}/releases/download/v${version}/`;
}

function cnbReleaseBaseUrl(version) {
  return `https://cnb.cool/coding-assistant.net/coding-assistant/-/releases/download/v${version}/`;
}

function releaseAssetUrlFromBase(baseName, baseUrl) {
  return new URL(baseName, ensureTrailingSlash(baseUrl)).toString();
}

function explicitReleaseBase(env = process.env) {
  const candidates = [
    env.CODING_ASSISTANT_RELEASE_BASE_URL,
    env.DEEPSEEK_TUI_RELEASE_BASE_URL,
    env.DEEPSEEK_RELEASE_BASE_URL,
  ];
  for (const candidate of candidates) {
    const override = String(candidate || "").trim();
    if (override) {
      return ensureTrailingSlash(override);
    }
  }
  return "";
}

function hasExplicitReleaseBase(env = process.env) {
  return Boolean(explicitReleaseBase(env));
}

function isCnbSupportedTarget(
  platform = os.platform(),
  arch = os.arch(),
) {
  return platform === "linux" && arch === "x64";
}

function releaseBaseUrl(version, repo = "coding-assistant-hq/CodingAssistant") {
  // CODING_ASSISTANT_RELEASE_BASE_URL is the canonical override.
  // DEEPSEEK_TUI_RELEASE_BASE_URL / DEEPSEEK_RELEASE_BASE_URL are legacy aliases.
  const override = explicitReleaseBase();
  if (override) {
    return override;
  }
  // When CODING_ASSISTANT_USE_CNB_MIRROR is set, use the CNB (China-friendly)
  // mirror that already builds and publishes binary release assets.
  if (usesCnbMirror()) {
    assertCnbMirrorSupportedPlatform();
    return cnbReleaseBaseUrl(version);
  }
  return githubReleaseBaseUrl(version, repo);
}

function usesCnbMirror(env = process.env) {
  return !hasExplicitReleaseBase(env) && env.CODING_ASSISTANT_USE_CNB_MIRROR === "1";
}

function shouldRaceFirstPartyMirrors(
  env = process.env,
  platform = os.platform(),
  arch = os.arch(),
) {
  return (
    isCnbSupportedTarget(platform, arch) &&
    !hasExplicitReleaseBase(env) &&
    env.CODING_ASSISTANT_USE_CNB_MIRROR !== "1"
  );
}

function firstPartyReleaseSources(version, repo = "coding-assistant-hq/CodingAssistant") {
  return [
    {
      id: "github",
      label: "GitHub Releases",
      baseUrl: githubReleaseBaseUrl(version, repo),
    },
    {
      id: "cnb",
      label: "CNB first-party mirror",
      baseUrl: cnbReleaseBaseUrl(version),
    },
  ];
}

function assertCnbMirrorSupportedPlatform(
  platform = os.platform(),
  arch = os.arch(),
) {
  if (isCnbSupportedTarget(platform, arch)) {
    return;
  }
  throw new Error(
    "CODING_ASSISTANT_USE_CNB_MIRROR=1 currently supports only Linux x64; " +
      `detected ${platform} ${arch}. Native HarmonyOS has its own asset and ` +
      "no CNB mirror. " +
      "Use the GitHub Release or set CODING_ASSISTANT_RELEASE_BASE_URL to a " +
      "complete mirror for this platform.",
  );
}

function releaseAssetUrl(baseName, version, repo = "coding-assistant-hq/CodingAssistant") {
  return releaseAssetUrlFromBase(baseName, releaseBaseUrl(version, repo));
}

function checksumManifestUrl(version, repo = "coding-assistant-hq/CodingAssistant") {
  return releaseAssetUrl(CHECKSUM_MANIFEST, version, repo);
}

function redactUrl(rawUrl) {
  const input = String(rawUrl || "");
  try {
    const parsed = new URL(input);
    if (parsed.username || parsed.password) {
      parsed.username = "";
      parsed.password = "";
      return parsed.toString();
    }
    return input;
  } catch {
    return input.replace(/^([a-z][a-z0-9+\-.]*:\/\/)[^/@\s]+@/i, "$1");
  }
}

function extraAllowedReleaseHosts(env = process.env) {
  const extra = new Set();
  const override = explicitReleaseBase(env);
  if (override) {
    try {
      const parsed = new URL(override);
      if (parsed.hostname) {
        extra.add(parsed.hostname.toLowerCase());
      }
    } catch {
    }
  }
  const configured = env && env[UPDATE_ALLOWED_HOSTS_ENV];
  if (configured) {
    for (const part of String(configured).split(",")) {
      const host = part.trim().toLowerCase();
      if (host) {
        extra.add(host);
      }
    }
  }
  return extra;
}

function isAllowedReleaseHost(hostname, env = process.env) {
  const host = String(hostname || "").toLowerCase();
  if (!host) {
    return false;
  }
  if (
    RELEASE_GITHUB_HOSTS.has(host) ||
    host === RELEASE_CNB_HOST ||
    host.endsWith(`.${RELEASE_CNB_HOST}`)
  ) {
    return true;
  }
  return extraAllowedReleaseHosts(env).has(host);
}

function isLoopbackHost(hostname) {
  const host = String(hostname || "").toLowerCase();
  return host === "127.0.0.1" || host === "localhost" || host === "::1" || host === "[::1]";
}

function validateReleaseUrl(rawUrl, options = {}) {
  const env = options.env || process.env;
  const allowLoopbackHttp =
    options.allowLoopbackHttp === undefined
      ? transportOptions.allowLoopbackHttp
      : Boolean(options.allowLoopbackHttp);
  const safeUrl = redactUrl(rawUrl);
  let parsed;
  try {
    parsed = new URL(rawUrl);
  } catch (err) {
    throw new Error(`Invalid release URL: ${safeUrl} (${err.message})`);
  }
  if (allowLoopbackHttp && parsed.protocol === "http:" && isLoopbackHost(parsed.hostname)) {
    return parsed;
  }
  if (parsed.protocol !== "https:") {
    throw new Error(`Release download requires HTTPS, not ${parsed.protocol}: ${safeUrl}`);
  }
  if (!isAllowedReleaseHost(parsed.hostname, env)) {
    throw new Error(
      `Release host "${parsed.hostname}" is not an allowed release host. ` +
        "A private mirror's host is allowed when it is the CODING_ASSISTANT_RELEASE_BASE_URL HTTPS base URL; " +
        `any other host can be added with ${UPDATE_ALLOWED_HOSTS_ENV}=host1,host2`,
    );
  }
  return parsed;
}

function releaseBinaryDirectory() {
  return path.join(__dirname, "..", "bin", "downloads");
}

function allAssetNames() {
  const names = [];
  for (const platformAssets of Object.values(ASSET_MATRIX)) {
    for (const assets of Object.values(platformAssets)) {
      names.push(...assets);
    }
  }
  return Array.from(new Set(names));
}

function allReleaseAssetNames(catalog) {
  return [
    ...allAssetNames(),
    ...LEGACY_TUI_BRIDGE_ASSET_NAMES,
    ...BUNDLE_ASSET_NAMES,
    WINDOWS_INSTALLER_ASSET,
    BUNDLE_CHECKSUM_MANIFEST,
    CHECKSUM_MANIFEST,
    ...compiledHosts.assets(catalog),
  ];
}

function checksummedReleaseAssetNames(catalog) {
  return allReleaseAssetNames(catalog).filter((name) => name !== CHECKSUM_MANIFEST);
}

module.exports = {
  allAssetNames,
  allReleaseAssetNames,
  assertCnbMirrorSupportedPlatform,
  BUNDLE_ASSET_NAMES,
  BUNDLE_CHECKSUM_MANIFEST,
  CHECKSUM_MANIFEST,
  CHECKSUM_SIGNATURE,
  checksummedReleaseAssetNames,
  CNB_BINARY_ASSET_NAMES,
  CNB_RELEASE_ASSET_NAMES,
  checksumManifestUrl,
  cnbReleaseBaseUrl,
  detectBinaryNames,
  executableName,
  explicitReleaseBase,
  firstPartyReleaseSources,
  githubReleaseBaseUrl,
  hasExplicitReleaseBase,
  isAllowedReleaseHost,
  isCnbSupportedTarget,
  LEGACY_TUI_BRIDGE_ASSET_NAMES,
  openHarmonyDirections,
  redactUrl,
  releaseAssetUrl,
  releaseAssetUrlFromBase,
  releaseBaseUrl,
  releaseBinaryDirectory,
  shouldRaceFirstPartyMirrors,
  transportOptions,
  UPDATE_ALLOWED_HOSTS_ENV,
  usesCnbMirror,
  validateReleaseUrl,
  WINDOWS_INSTALLER_ASSET,
};
