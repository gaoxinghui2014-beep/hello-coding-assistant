#!/usr/bin/env node

const assert = require("node:assert/strict");
const { execFileSync, spawnSync } = require("node:child_process");
const crypto = require("node:crypto");
const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");
const test = require("node:test");
const { parsePackJson } = require("./npm-wrapper-smoke");

const {
  allReleaseAssetNames,
  BUNDLE_ASSET_NAMES,
  BUNDLE_CHECKSUM_MANIFEST,
  CHECKSUM_MANIFEST,
  checksummedReleaseAssetNames,
} = require("../../npm/coding-assistant/scripts/artifacts");
const {
  assemble,
  parseChecksumManifest,
  verifyAssetDirectory,
  windowsLauncherContents,
} = require("./assemble-release-assets");

const repoRoot = path.resolve(__dirname, "..", "..");

function toCrlf(text) {
  return text.replace(/\r\n/g, "\n").replace(/\n/g, "\r\n");
}

function sha256(filePath) {
  return crypto.createHash("sha256").update(fs.readFileSync(filePath)).digest("hex");
}

function createBundleInputs(input) {
  fs.mkdirSync(input, { recursive: true });
  for (const name of allReleaseAssetNames().filter((asset) =>
    /^(coding-assistant|ca)-(linux|android|ohos|macos|windows)-/.test(asset) &&
    !asset.endsWith(".tar.gz") &&
    !asset.endsWith(".zip"),
  )) {
    const artifactDirectory = path.join(input, name);
    fs.mkdirSync(artifactDirectory, { recursive: true });
    // GitHub's artifact transport normalizes regular files to 0644. The
    // bundler must restore executable modes for non-Windows archives.
    fs.writeFileSync(path.join(artifactDirectory, name), `fixture:${name}\n`, { mode: 0o644 });
  }
}

function runBundle(input, output, sourceDateEpoch, restrictive = false) {
  const env = { ...process.env };
  if (sourceDateEpoch === undefined) {
    delete env.SOURCE_DATE_EPOCH;
  } else {
    env.SOURCE_DATE_EPOCH = sourceDateEpoch;
  }
  const args = [path.join(repoRoot, "scripts/release/create-release-bundles.sh"), input, output];
  if (restrictive) args.unshift("-c", 'umask 077; exec bash "$@"', "bundle");
  return spawnSync("bash", args, { cwd: repoRoot, encoding: "utf8", env });
}

function makeIntermediateArtifacts(root) {
  const generated = new Set(["coding-assistant.bat", CHECKSUM_MANIFEST]);
  const copied = allReleaseAssetNames().filter((name) => !generated.has(name));
  for (const name of copied) {
    if (name === BUNDLE_CHECKSUM_MANIFEST) {
      continue;
    }
    const artifactDirectory = BUNDLE_ASSET_NAMES.includes(name)
      ? path.join(root, "coding-assistant-bundles")
      : path.join(root, name);
    fs.mkdirSync(artifactDirectory, { recursive: true });
    fs.writeFileSync(path.join(artifactDirectory, name), `fixture:${name}\n`);
  }

  const bundleManifestDirectory = path.join(root, "coding-assistant-bundles");
  fs.mkdirSync(bundleManifestDirectory, { recursive: true });
  const rows = BUNDLE_ASSET_NAMES.map((name) => {
    const matches = fs
      .readdirSync(root, { recursive: true })
      .map((entry) => path.join(root, entry))
      .filter((entry) => path.basename(entry) === name && fs.statSync(entry).isFile());
    assert.equal(matches.length, 1, `fixture should contain one ${name}`);
    return `${sha256(matches[0])}  ${name}`;
  }).sort();
  fs.writeFileSync(
    path.join(bundleManifestDirectory, BUNDLE_CHECKSUM_MANIFEST),
    `${rows.join("\n")}\n`,
  );
}

test("authoritative release inventory contains eight targets and 38 bridge assets", () => {
  const assets = allReleaseAssetNames();
  assert.equal(assets.length, 38);
  assert.equal(checksummedReleaseAssetNames().length, 37);
  for (const required of [
    "coding-assistant-android-arm64",
    "ca-android-arm64",
    "coding-assistant-ohos-arm64",
    "ca-ohos-arm64",
    "coding-assistant-ohos-arm64.tar.gz",
    "coding-assistant-tui-ohos-arm64",
    "coding-assistant-windows-arm64.exe",
    "ca-windows-arm64.exe",
    "coding-assistant-windows-arm64.zip",
    "coding-assistant-tui-android-arm64",
    "coding-assistant-tui-windows-arm64.exe",
    "CodingAssistantSetup.exe",
  ]) {
    assert.ok(assets.includes(required), `missing ${required}`);
  }
});

test("NSIS installer ships the Windows Terminal launcher and Start Menu shortcut", () => {
  const nsi = fs.readFileSync(path.join(repoRoot, "scripts/installer/coding-assistant.nsi"), "utf8");
  const bat = fs.readFileSync(path.join(repoRoot, "scripts/installer/coding-assistant.bat"), "utf8");

  assert.match(nsi, /^\s*File "coding-assistant\.bat"\s*$/m);
  assert.match(
    nsi,
    /CreateShortCut "\$SMPROGRAMS\\\$\{PRODUCT_NAME\}\\\$\{PRODUCT_NAME\}\.lnk" "\$INSTDIR\\bin\\coding-assistant\.bat"/,
  );
  assert.match(
    nsi,
    /^\s*!insertmacro RemoveOwnedFile "\$INSTDIR\\bin\\coding-assistant\.bat"\s*$/m,
  );
  assert.match(
    nsi,
    /^\s*!insertmacro RemoveOwnedFile "\$SMPROGRAMS\\\$\{PRODUCT_NAME\}\\\$\{PRODUCT_NAME\}\.lnk"\s*$/m,
  );
  assert.match(
    nsi,
    /^\s*!insertmacro RemoveOwnedDir "\$SMPROGRAMS\\\$\{PRODUCT_NAME\}"\s*$/m,
  );

  const batNormalized = bat.replace(/\r\n/g, "\n");
  assert.match(batNormalized, /where wt >nul 2>nul/);
  assert.match(batNormalized, /wt --title CodingAssistant cmd \/k "%~dp0coding-assistant\.exe"/);
  assert.match(batNormalized, /"%~dp0coding-assistant\.exe"/);
  assert.doesNotMatch(batNormalized, /coding-assistant-windows-x64\.exe/);
  assert.ok(
    batNormalized.startsWith("@echo off\n"),
    "installer launcher must start with @echo off",
  );
  assert.match(
    windowsLauncherContents(),
    /\r\n/,
    "the GitHub/npm coding-assistant.bat asset must be generated with CRLF",
  );
});

test("assembly creates and verifies the exact release asset directory", async () => {
  const tempRoot = fs.mkdtempSync(path.join(os.tmpdir(), "coding-assistant-asset-assembly-"));
  const input = path.join(tempRoot, "input");
  const output = path.join(tempRoot, "output");
  try {
    fs.mkdirSync(input, { recursive: true });
    makeIntermediateArtifacts(input);
    await assemble(input, output);
    await assert.doesNotReject(() => verifyAssetDirectory(output));

    assert.deepEqual(
      fs.readdirSync(output).sort(),
      [...allReleaseAssetNames()].sort(),
    );
    assert.equal(
      fs.readFileSync(path.join(output, "coding-assistant.bat"), "utf8"),
      windowsLauncherContents(),
    );

    const checksums = parseChecksumManifest(
      fs.readFileSync(path.join(output, CHECKSUM_MANIFEST), "utf8"),
      CHECKSUM_MANIFEST,
    );
    assert.deepEqual([...checksums.keys()].sort(), [...checksummedReleaseAssetNames()].sort());
  } finally {
    fs.rmSync(tempRoot, { force: true, recursive: true });
  }
});

test("bundle helper creates reproducible archives from paths with spaces under a restrictive umask", () => {
  const tempRoot = fs.mkdtempSync(path.join(os.tmpdir(), "coding-assistant-bundle-assembly-"));
  const input = path.join(tempRoot, "input artifacts with spaces");
  const output = path.join(tempRoot, "output bundles with spaces");
  const repeatedOutput = path.join(tempRoot, "output bundles repeated with spaces");
  const sourceDateEpoch = "1700000000";
  try {
    createBundleInputs(input);
    assert.equal(runBundle(input, output, sourceDateEpoch, true).status, 0);
    assert.equal(runBundle(input, repeatedOutput, sourceDateEpoch, true).status, 0);
    assert.deepEqual(
      fs.readdirSync(output).sort(),
      [...BUNDLE_ASSET_NAMES, BUNDLE_CHECKSUM_MANIFEST].sort(),
    );
    const checksums = parseChecksumManifest(
      fs.readFileSync(path.join(output, BUNDLE_CHECKSUM_MANIFEST), "utf8"),
      BUNDLE_CHECKSUM_MANIFEST,
    );
    for (const name of BUNDLE_ASSET_NAMES) {
      assert.equal(checksums.get(name), sha256(path.join(output, name)));
      assert.deepEqual(
        fs.readFileSync(path.join(output, name)),
        fs.readFileSync(path.join(repeatedOutput, name)),
        `${name} should be byte-reproducible for identical inputs`,
      );
    }
    assert.deepEqual(
      fs.readFileSync(path.join(output, BUNDLE_CHECKSUM_MANIFEST)),
      fs.readFileSync(path.join(repeatedOutput, BUNDLE_CHECKSUM_MANIFEST)),
      "bundle checksum manifest should be reproducible",
    );

    const noticeFiles = ["LICENSE", "THIRD_PARTY_NOTICES.md", "docs/THIRD_PARTY_NOTICES.md"];
    const noticeEntries = (stem) => ["", "docs/", ...noticeFiles].map((entry) => stem + "/coding-assistant-notices/" + entry);
    const linuxEntries = execFileSync(
      "tar",
      ["-tzf", path.join(output, "coding-assistant-linux-x64.tar.gz")],
      { encoding: "utf8" },
    ).trim().split("\n").sort();
    assert.deepEqual(linuxEntries, [
      "coding-assistant-linux-x64/",
      ...noticeEntries("coding-assistant-linux-x64"),
      "coding-assistant-linux-x64/ca",
      "coding-assistant-linux-x64/coding-assistant",
      "coding-assistant-linux-x64/install.sh",
    ].sort());
    const extracted = path.join(tempRoot, "tar extracted");
    fs.mkdirSync(extracted);
    execFileSync(
      "tar",
      ["-xzpf", path.join(output, "coding-assistant-linux-x64.tar.gz"), "-C", extracted],
      { stdio: "pipe" },
    );
    for (const entry of ["coding-assistant", "ca", "install.sh"]) {
      const mode = fs.statSync(path.join(extracted, "coding-assistant-linux-x64", entry)).mode & 0o777;
      assert.equal(mode, 0o755, `${entry} should remain executable after artifact transport`);
      assert.equal(
        Math.trunc(fs.statSync(path.join(extracted, "coding-assistant-linux-x64", entry)).mtimeMs / 1000),
        Number(sourceDateEpoch),
        `${entry} should retain the source commit timestamp`,
      );
    }
    for (const file of noticeFiles) {
      assert.deepEqual(fs.readFileSync(path.join(extracted, "coding-assistant-linux-x64/coding-assistant-notices", file)), fs.readFileSync(path.join(repoRoot, file)));
    }
    const expectedLauncher = toCrlf(
      fs.readFileSync(path.join(repoRoot, "scripts/installer/coding-assistant.bat"), "utf8"),
    );
    const expectedInstallBat = toCrlf(
      fs.readFileSync(path.join(repoRoot, "scripts/release/install.bat"), "utf8"),
    );
    const zipListing = (name) =>
      execFileSync("unzip", ["-Z1", path.join(output, name)], { encoding: "utf8" })
        .trim()
        .split("\n")
        .sort();
    const zipFile = (archive, inner) =>
      execFileSync("unzip", ["-p", path.join(output, archive), inner]);

    assert.deepEqual(zipListing("coding-assistant-windows-x64.zip"), [
      "coding-assistant-windows-x64/",
      ...noticeEntries("coding-assistant-windows-x64"),
      "coding-assistant-windows-x64/ca.exe",
      "coding-assistant-windows-x64/coding-assistant.bat",
      "coding-assistant-windows-x64/coding-assistant.exe",
      "coding-assistant-windows-x64/install.bat",
      "coding-assistant-windows-x64/install.ps1",
    ].sort());
    assert.deepEqual(zipListing("coding-assistant-windows-arm64.zip"), [
      "coding-assistant-windows-arm64/",
      ...noticeEntries("coding-assistant-windows-arm64"),
      "coding-assistant-windows-arm64/ca.exe",
      "coding-assistant-windows-arm64/coding-assistant.bat",
      "coding-assistant-windows-arm64/coding-assistant.exe",
      "coding-assistant-windows-arm64/install.bat",
      "coding-assistant-windows-arm64/install.ps1",
    ].sort());
    const portableEntries = zipListing("coding-assistant-windows-arm64-portable.zip");
    assert.deepEqual(portableEntries, [
      "coding-assistant-windows-arm64-portable/",
      ...noticeEntries("coding-assistant-windows-arm64-portable"),
      "coding-assistant-windows-arm64-portable/ca.exe",
      "coding-assistant-windows-arm64-portable/coding-assistant.bat",
      "coding-assistant-windows-arm64-portable/coding-assistant.exe",
    ].sort());
    assert.deepEqual(zipListing("coding-assistant-windows-x64-portable.zip"), [
      "coding-assistant-windows-x64-portable/",
      ...noticeEntries("coding-assistant-windows-x64-portable"),
      "coding-assistant-windows-x64-portable/ca.exe",
      "coding-assistant-windows-x64-portable/coding-assistant.bat",
      "coding-assistant-windows-x64-portable/coding-assistant.exe",
    ].sort());

    for (const [archive, prefix, includeInstall] of [
      ["coding-assistant-windows-x64.zip", "coding-assistant-windows-x64", true],
      ["coding-assistant-windows-arm64.zip", "coding-assistant-windows-arm64", true],
      ["coding-assistant-windows-x64-portable.zip", "coding-assistant-windows-x64-portable", false],
      ["coding-assistant-windows-arm64-portable.zip", "coding-assistant-windows-arm64-portable", false],
    ]) {
      for (const file of noticeFiles) {
        assert.deepEqual(zipFile(archive, prefix + "/coding-assistant-notices/" + file), fs.readFileSync(path.join(repoRoot, file)));
      }
      const launcher = zipFile(archive, `${prefix}/coding-assistant.bat`);
      assert.deepEqual(
        launcher,
        Buffer.from(expectedLauncher, "utf8"),
        `${archive} must ship the NSIS launcher with CRLF`,
      );
      assert.match(launcher.toString("utf8"), /where wt >nul 2>nul/);
      assert.match(launcher.toString("utf8"), /coding-assistant\.exe/);
      assert.doesNotMatch(launcher.toString("utf8"), /coding-assistant-windows-x64\.exe/);
      if (includeInstall) {
        const installBat = zipFile(archive, `${prefix}/install.bat`);
        assert.deepEqual(
          installBat,
          Buffer.from(expectedInstallBat, "utf8"),
          `${archive} install.bat must be staged with CRLF`,
        );
        assert.match(installBat.toString("utf8"), /powershell\.exe -NoProfile.*install\.ps1/);
        const installPs = zipFile(archive, `${prefix}/install.ps1`);
        assert.deepEqual(installPs, Buffer.from(toCrlf(fs.readFileSync(path.join(repoRoot, "scripts/release/install.ps1"), "utf8"))));
        assert.match(installPs.toString("utf8"), /coding-assistant\.bat/);
        assert.match(installPs.toString("utf8"), /Rollback incomplete; recovery files retained/);
      }
    }

    const zipExtracted = path.join(tempRoot, "zip extracted");
    fs.mkdirSync(zipExtracted);
    execFileSync(
      "unzip",
      ["-qq", path.join(output, "coding-assistant-windows-arm64-portable.zip"), "-d", zipExtracted],
      { env: { ...process.env, TZ: "UTC" }, stdio: "pipe" },
    );
    for (const entry of ["coding-assistant.exe", "ca.exe", "coding-assistant.bat"]) {
      assert.equal(
        Math.trunc(
          fs.statSync(path.join(zipExtracted, "coding-assistant-windows-arm64-portable", entry)).mtimeMs / 1000,
        ),
        Number(sourceDateEpoch),
        `${entry} should retain the source commit timestamp`,
      );
    }
  } finally {
    fs.rmSync(tempRoot, { force: true, recursive: true });
  }
});

test("bundle helper rejects missing, malformed, and ZIP-unrepresentable release epochs", () => {
  const tempRoot = fs.mkdtempSync(path.join(os.tmpdir(), "coding-assistant-bundle-input-validation-"));
  const input = path.join(tempRoot, "input");
  try {
    createBundleInputs(input);

    const missingEpoch = runBundle(input, path.join(tempRoot, "missing-epoch"));
    assert.notEqual(missingEpoch.status, 0);
    assert.match(missingEpoch.stderr, /SOURCE_DATE_EPOCH is required/);

    const malformedEpoch = runBundle(input, path.join(tempRoot, "malformed-epoch"), "not-an-epoch");
    assert.notEqual(malformedEpoch.status, 0);
    assert.match(malformedEpoch.stderr, /SOURCE_DATE_EPOCH must be an integer Unix timestamp/);

    const preZipEpoch = runBundle(input, path.join(tempRoot, "pre-zip-epoch"), "0");
    assert.notEqual(preZipEpoch.status, 0);
    assert.match(preZipEpoch.stderr, /SOURCE_DATE_EPOCH must be between 315532800/);
  } finally {
    fs.rmSync(tempRoot, { force: true, recursive: true });
  }
});

test("bundle helper names a missing required release artifact", () => {
  const tempRoot = fs.mkdtempSync(path.join(os.tmpdir(), "coding-assistant-bundle-missing-artifact-"));
  const input = path.join(tempRoot, "input");
  try {
    createBundleInputs(input);
    fs.rmSync(path.join(input, "ca-linux-x64", "ca-linux-x64"));
    const result = runBundle(input, path.join(tempRoot, "output"), "1700000000");
    assert.notEqual(result.status, 0);
    assert.match(result.stderr, /missing required release artifact for linux-x64: .*ca-linux-x64/);
  } finally {
    fs.rmSync(tempRoot, { force: true, recursive: true });
  }
});

test("verification rejects modified and unexpected assets", async () => {
  const tempRoot = fs.mkdtempSync(path.join(os.tmpdir(), "coding-assistant-asset-tamper-"));
  const input = path.join(tempRoot, "input");
  const output = path.join(tempRoot, "output");
  try {
    fs.mkdirSync(input, { recursive: true });
    makeIntermediateArtifacts(input);
    await assemble(input, output);
    fs.appendFileSync(path.join(output, "coding-assistant-linux-x64"), "tampered\n");
    await assert.rejects(
      () => verifyAssetDirectory(output),
      /checksum mismatch for coding-assistant-linux-x64/,
    );

    fs.writeFileSync(path.join(output, "unexpected.txt"), "unexpected\n");
    await assert.rejects(
      () => verifyAssetDirectory(output),
      /unexpected: unexpected\.txt/,
    );
  } finally {
    fs.rmSync(tempRoot, { force: true, recursive: true });
  }
});

test("both npm packages ship the canonical release notices", () => {
  const destination = fs.mkdtempSync(path.join(os.tmpdir(), "coding-assistant-npm-notices-"));
  try {
    for (const packageName of ["coding-assistant", "runtime-sdk"]) {
      const result = execFileSync("npm", ["pack", "--offline", "--ignore-scripts", "--json", "--pack-destination", destination], {
        cwd: path.join(repoRoot, "npm", packageName), encoding: "utf8",
      });
      const archive = path.join(destination, parsePackJson(result));
      for (const document of ["LICENSE", "THIRD_PARTY_NOTICES.md", "docs/THIRD_PARTY_NOTICES.md"]) {
        const actual = execFileSync("tar", ["-xOzf", archive, "package/coding-assistant-notices/" + document]);
        assert.deepEqual(actual, fs.readFileSync(path.join(repoRoot, document)));
      }
    }
  } finally {
    fs.rmSync(destination, { recursive: true, force: true });
  }
});
