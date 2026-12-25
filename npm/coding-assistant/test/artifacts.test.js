const assert = require("node:assert/strict");
const path = require("node:path");
const test = require("node:test");
const os = require("os");
const fs = require("node:fs");

const ARTIFACTS_PATH = path.join(__dirname, "..", "scripts", "artifacts.js");

function withMockedOs(platform, arch, fn) {
  const origPlatform = os.platform;
  const origArch = os.arch;
  os.platform = () => platform;
  os.arch = () => arch;
  delete require.cache[ARTIFACTS_PATH];
  try {
    return fn();
  } finally {
    os.platform = origPlatform;
    os.arch = origArch;
    delete require.cache[ARTIFACTS_PATH];
  }
}

// Native HarmonyOS used to receive the static Linux build as a best effort.
// It has its own target now, so the Linux names must not come back: shipping a
// glibc-less musl Linux binary to `openharmony` was the behaviour that made
// `coding-assistant` fail to start with no explanation on the device.
test("openharmony arm64 resolves to the native HarmonyOS assets", () => {
  withMockedOs("openharmony", "arm64", () => {
    const { detectBinaryNames } = require(ARTIFACTS_PATH);
    const result = detectBinaryNames();
    assert.equal(result.coding_assistant, "coding-assistant-ohos-arm64");
    assert.equal(result.ca, "ca-ohos-arm64");
  });
});

test("openharmony x64 has no asset and is pointed at a source build", () => {
  withMockedOs("openharmony", "x64", () => {
    const { detectBinaryNames } = require(ARTIFACTS_PATH);
    assert.throws(
      () => detectBinaryNames(),
      /Unsupported architecture: x64 on platform openharmony/,
      "only ARM64 is published for native HarmonyOS",
    );
  });
});

test("android arm64 resolves to Termux-native Android assets", () => {
  withMockedOs("android", "arm64", () => {
    const { detectBinaryNames } = require(ARTIFACTS_PATH);
    const result = detectBinaryNames();
    assert.equal(result.coding_assistant, "coding-assistant-android-arm64");
    assert.equal(result.ca, "ca-android-arm64");
  });
});

test("genuinely unsupported platform throws with raw platform name", () => {
  withMockedOs("freebsd", "x64", () => {
    const { detectBinaryNames } = require(ARTIFACTS_PATH);
    assert.throws(
      () => detectBinaryNames(),
      (err) => {
        assert.match(err.message, /Unsupported platform: freebsd/);
        return true;
      },
    );
  });
});

test("known platforms are unaffected by alias map", () => {
  for (const [platform, arch, expectedCodingAssistant] of [
    ["linux", "x64", "coding-assistant-linux-x64"],
    ["linux", "arm64", "coding-assistant-linux-arm64"],
    ["darwin", "arm64", "coding-assistant-macos-arm64"],
    ["win32", "x64", "coding-assistant-windows-x64.exe"],
    ["win32", "arm64", "coding-assistant-windows-arm64.exe"],
  ]) {
    withMockedOs(platform, arch, () => {
      const { detectBinaryNames } = require(ARTIFACTS_PATH);
      const result = detectBinaryNames();
      assert.equal(result.coding_assistant, expectedCodingAssistant);
    });
  }
});

test("Windows arm64 resolves the complete native binary family", () => {
  withMockedOs("win32", "arm64", () => {
    const { detectBinaryNames } = require(ARTIFACTS_PATH);
    assert.deepEqual(detectBinaryNames(), {
      platform: "win32",
      arch: "arm64",
      coding_assistant: "coding-assistant-windows-arm64.exe",
      ca: "ca-windows-arm64.exe",
    });
  });
});

test("linux riscv64 reports the temporary upstream binding blocker", () => {
  withMockedOs("linux", "riscv64", () => {
    const { detectBinaryNames } = require(ARTIFACTS_PATH);
    assert.throws(
      () => detectBinaryNames(),
      (err) => {
        assert.match(err.message, /Unsupported architecture: riscv64 on platform linux/);
        assert.match(err.message, /rquickjs-sys/);
        assert.match(err.message, /riscv64gc-unknown-linux-gnu/);
        return true;
      },
    );
  });
});

test("release asset inventory includes binaries, archives, installer, and manifests", () => {
  const {
    allAssetNames,
    allReleaseAssetNames,
    BUNDLE_ASSET_NAMES,
    BUNDLE_CHECKSUM_MANIFEST,
    CHECKSUM_MANIFEST,
    checksummedReleaseAssetNames,
    LEGACY_TUI_BRIDGE_ASSET_NAMES,
    WINDOWS_INSTALLER_ASSET,
  } = require(ARTIFACTS_PATH);
  const assetNames = allAssetNames();
  const releaseAssetNames = allReleaseAssetNames();
  assert.ok(assetNames.includes("coding-assistant-windows-x64.exe"));
  assert.ok(assetNames.includes("ca-windows-x64.exe"));
  assert.ok(assetNames.includes("coding-assistant.bat"));
  assert.ok(assetNames.includes("coding-assistant-windows-arm64.exe"));
  assert.ok(assetNames.includes("ca-windows-arm64.exe"));
  assert.ok(assetNames.includes("coding-assistant-android-arm64"));
  assert.ok(assetNames.includes("ca-android-arm64"));
  assert.ok(!assetNames.includes("coding-assistant-tui-windows-x64.exe"));
  assert.ok(!assetNames.includes("coding-assistant-tui-windows-arm64.exe"));
  assert.ok(!assetNames.includes("coding-assistant-tui-android-arm64"));
  assert.ok(!assetNames.includes("coding-assistant-linux-riscv64"));
  assert.ok(releaseAssetNames.includes("ca-windows-x64.exe"));
  assert.ok(releaseAssetNames.includes("coding-assistant.bat"));
  assert.ok(releaseAssetNames.includes("ca-windows-arm64.exe"));
  assert.ok(releaseAssetNames.includes("ca-android-arm64"));
  for (const bridgeAsset of LEGACY_TUI_BRIDGE_ASSET_NAMES) {
    assert.ok(releaseAssetNames.includes(bridgeAsset));
    assert.ok(!assetNames.includes(bridgeAsset));
  }
  for (const bundle of BUNDLE_ASSET_NAMES) {
    assert.ok(releaseAssetNames.includes(bundle));
  }
  assert.ok(releaseAssetNames.includes(WINDOWS_INSTALLER_ASSET));
  assert.ok(releaseAssetNames.includes(BUNDLE_CHECKSUM_MANIFEST));
  assert.ok(releaseAssetNames.includes(CHECKSUM_MANIFEST));
  assert.ok(checksummedReleaseAssetNames().includes(BUNDLE_CHECKSUM_MANIFEST));
  assert.ok(!checksummedReleaseAssetNames().includes(CHECKSUM_MANIFEST));
});

test("CNB mirror URLs use the repository that publishes release assets", () => {
  withMockedOs("linux", "x64", () => {
    const keys = [
      "CODING_ASSISTANT_RELEASE_BASE_URL",
      "DEEPSEEK_TUI_RELEASE_BASE_URL",
      "DEEPSEEK_RELEASE_BASE_URL",
      "CODING_ASSISTANT_USE_CNB_MIRROR",
    ];
    const previous = Object.fromEntries(keys.map((key) => [key, process.env[key]]));
    try {
      for (const key of keys) delete process.env[key];
      process.env.CODING_ASSISTANT_USE_CNB_MIRROR = "1";
      const {
        checksumManifestUrl,
        CNB_RELEASE_ASSET_NAMES,
        releaseAssetUrl,
        releaseBaseUrl,
      } = require(ARTIFACTS_PATH);

      assert.deepEqual(CNB_RELEASE_ASSET_NAMES, [
        "coding-assistant-linux-x64",
        "ca-linux-x64",
        "coding-assistant-tui-linux-x64",
        "coding-assistant-artifacts-sha256.txt",
      ]);
      assert.equal(
        releaseBaseUrl("0.8.68"),
        "https://cnb.cool/coding-assistant.net/coding-assistant/-/releases/download/v0.8.68/",
      );
      assert.equal(
        releaseAssetUrl("coding-assistant-linux-x64", "0.8.68"),
        "https://cnb.cool/coding-assistant.net/coding-assistant/-/releases/download/v0.8.68/coding-assistant-linux-x64",
      );
      assert.equal(
        checksumManifestUrl("0.8.68"),
        "https://cnb.cool/coding-assistant.net/coding-assistant/-/releases/download/v0.8.68/coding-assistant-artifacts-sha256.txt",
      );
    } finally {
      for (const key of keys) {
        if (previous[key] === undefined) delete process.env[key];
        else process.env[key] = previous[key];
      }
    }
  });
});

test("CNB mirror fails clearly outside its Linux x64 build matrix", () => {
  withMockedOs("darwin", "arm64", () => {
    const previous = process.env.CODING_ASSISTANT_USE_CNB_MIRROR;
    process.env.CODING_ASSISTANT_USE_CNB_MIRROR = "1";
    try {
      const { releaseBaseUrl } = require(ARTIFACTS_PATH);
      assert.throws(
        () => releaseBaseUrl("0.8.68"),
        /currently supports only Linux x64.*detected darwin arm64/,
      );
    } finally {
      if (previous === undefined) delete process.env.CODING_ASSISTANT_USE_CNB_MIRROR;
      else process.env.CODING_ASSISTANT_USE_CNB_MIRROR = previous;
    }
  });
});

test("an explicit release base takes precedence over the CNB shortcut", () => {
  withMockedOs("darwin", "arm64", () => {
    const previousBase = process.env.CODING_ASSISTANT_RELEASE_BASE_URL;
    const previousCnb = process.env.CODING_ASSISTANT_USE_CNB_MIRROR;
    process.env.CODING_ASSISTANT_RELEASE_BASE_URL = "https://mirror.example/v0.8.68";
    process.env.CODING_ASSISTANT_USE_CNB_MIRROR = "1";
    try {
      const { releaseBaseUrl, usesCnbMirror } = require(ARTIFACTS_PATH);
      assert.equal(usesCnbMirror(), false);
      assert.equal(releaseBaseUrl("0.8.68"), "https://mirror.example/v0.8.68/");
    } finally {
      if (previousBase === undefined) delete process.env.CODING_ASSISTANT_RELEASE_BASE_URL;
      else process.env.CODING_ASSISTANT_RELEASE_BASE_URL = previousBase;
      if (previousCnb === undefined) delete process.env.CODING_ASSISTANT_USE_CNB_MIRROR;
      else process.env.CODING_ASSISTANT_USE_CNB_MIRROR = previousCnb;
    }
  });
});

test("validateReleaseUrl enforces HTTPS and allowlisted release hosts", () => {
  const { redactUrl, validateReleaseUrl } = require(ARTIFACTS_PATH);

  assert.equal(
    validateReleaseUrl("https://github.com/coding-assistant-hq/CodingAssistant/releases/download/v1.0.0/asset").hostname,
    "github.com",
  );
  assert.equal(
    validateReleaseUrl("https://sub.cnb.cool/path").hostname,
    "sub.cnb.cool",
  );
  assert.equal(
    validateReleaseUrl("https://mirror.example/v1/asset", {
      env: { CODING_ASSISTANT_RELEASE_BASE_URL: "https://mirror.example/v1" },
    }).hostname,
    "mirror.example",
  );
  assert.equal(
    validateReleaseUrl("https://cdn.example.net/asset", {
      env: { CODING_ASSISTANT_UPDATE_ALLOWED_HOSTS: "other.example, cdn.example.net" },
    }).hostname,
    "cdn.example.net",
  );

  assert.throws(
    () => validateReleaseUrl("http://github.com/asset"),
    /requires HTTPS/,
  );
  assert.throws(
    () =>
      validateReleaseUrl("http://mirror.example/asset", {
        env: { CODING_ASSISTANT_RELEASE_BASE_URL: "http://mirror.example" },
      }),
    /requires HTTPS/,
  );
  assert.throws(
    () => validateReleaseUrl("http://127.0.0.1:8080/asset"),
    /requires HTTPS/,
  );
  assert.equal(
    validateReleaseUrl("http://127.0.0.1:8080/asset", { allowLoopbackHttp: true }).hostname,
    "127.0.0.1",
  );
  assert.throws(
    () => validateReleaseUrl("https://unlisted.example.test/asset", { env: {} }),
    /not an allowed release host/,
  );

  assert.equal(
    redactUrl("https://user:secret@github.com/path?q=1"),
    "https://github.com/path?q=1",
  );
  assert.equal(
    redactUrl("http://user:secret@not a valid host/path"),
    "http://not a valid host/path",
  );
});

test("source build hints enter the directory their clone creates", () => {
  for (const file of ["artifacts.js", "preflight-glibc.js"]) {
    const source = fs.readFileSync(path.join(__dirname, "..", "scripts", file), "utf8");
    const [, cloned, entered] = source.match(
      /git clone https:\/\/github\.com\/coding-assistant-hq\/([\w-]+)\.git",\s*" *cd ([\w-]+)"/,
    );
    assert.equal(entered, cloned, file);
  }
});
