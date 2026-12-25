#!/usr/bin/env node

const assert = require("node:assert/strict");
const { execFileSync } = require("node:child_process");
const fsp = require("node:fs/promises");
const os = require("node:os");
const path = require("node:path");
const test = require("node:test");

const {
  CLEANUP_MAX_RETRIES,
  CLEANUP_RETRY_DELAY_MS,
  packPackage,
  parsePackJson,
  removeSmokeWorkspace,
  resolveWindowsNpmCli,
  verifyPackedTarball,
  installedBinCommand,
  installedBinTargetPath,
  verifyTarballArchive,
} = require("./npm-wrapper-smoke");

test("Windows npm smoke runs npm's own scripts from beside Node, then from PATH", () => {
  const nodePath = String.raw`C:\Program Files\nodejs\node.exe`;
  const userNpm = String.raw`C:\Users\A & B\AppData\Roaming\npm`;
  const searchPath = ["C:\\Windows", userNpm].join(";");
  for (const [command, script] of [["npm", "npm-cli.js"], ["npx", "npx-cli.js"]]) {
    const beside = String.raw`C:\Program Files\nodejs\node_modules\npm\bin` + `\\${script}`;
    const onPath = `${userNpm}\\node_modules\\npm\\bin\\${script}`;
    assert.equal(resolveWindowsNpmCli(command, nodePath, searchPath, () => true), beside);
    assert.equal(resolveWindowsNpmCli(command, nodePath, searchPath, (file) => file === onPath), onPath);
    assert.throws(
      () => resolveWindowsNpmCli(command, nodePath, searchPath, () => false),
      /beside Node or on PATH/,
    );
  }
});

test("Windows installed bins run their target through Node without a shell", () => {
  const installDir = path.join("C:", "Temp", "coding-assistant install");
  const targetPath = path.join(
    installDir,
    "node_modules",
    "coding-assistant",
    "bin",
    "coding-assistant.js",
  );
  assert.equal(installedBinTargetPath(installDir, "coding-assistant", "bin/coding-assistant.js"), targetPath);
  const spec = installedBinCommand(
    installDir,
    "coding-assistant",
    "coding-assistant",
    "bin/coding-assistant.js",
    ["--version"],
    { platform: "win32", nodePath: String.raw`C:\Program Files\nodejs\node.exe` },
  );
  assert.equal(spec.file, String.raw`C:\Program Files\nodejs\node.exe`);
  assert.deepEqual(spec.args, [targetPath, "--version"]);
  assert.doesNotMatch(spec.file, /cmd(?:\.exe)?$/i);
  assert.ok(!spec.args.some((arg) => /ComSpec|cmd\.exe/i.test(arg)));
});

test("POSIX installed bins run the package bin shim directly", () => {
  const installDir = path.join("/tmp", "coding-assistant install");
  const spec = installedBinCommand(
    installDir,
    "@scope/coding-assistant",
    "coding-assistant",
    "bin/coding-assistant.js",
    ["--version"],
    { platform: "linux", nodePath: "/usr/bin/node" },
  );
  assert.equal(spec.file, path.join(installDir, "node_modules", ".bin", "coding-assistant"));
  assert.deepEqual(spec.args, ["--version"]);
  assert.equal(
    installedBinTargetPath(installDir, "@scope/coding-assistant", "bin/coding-assistant.js"),
    path.join(installDir, "node_modules", "@scope", "coding-assistant", "bin", "coding-assistant.js"),
  );
});

test("npm wrapper cleanup bounds retries for transient Windows removal races", async () => {
  const calls = [];
  await removeSmokeWorkspace("C:\\Temp\\coding-assistant-smoke", async (...args) => {
    calls.push(args);
  });

  assert.deepEqual(calls, [
    [
      "C:\\Temp\\coding-assistant-smoke",
      {
        force: true,
        recursive: true,
        maxRetries: CLEANUP_MAX_RETRIES,
        retryDelay: CLEANUP_RETRY_DELAY_MS,
      },
    ],
  ]);
  assert.ok(Number.isInteger(CLEANUP_MAX_RETRIES));
  assert.ok(CLEANUP_MAX_RETRIES > 0);
  assert.ok(Number.isFinite(CLEANUP_RETRY_DELAY_MS));
  assert.ok(CLEANUP_RETRY_DELAY_MS > 0);
});

test("npm wrapper cleanup surfaces persistent removal failures", async () => {
  const failure = Object.assign(new Error("directory remains non-empty"), {
    code: "ENOTEMPTY",
  });

  await assert.rejects(
    removeSmokeWorkspace("C:\\Temp\\coding-assistant-smoke", async () => {
      throw failure;
    }),
    (error) => error === failure,
  );
});

test("parsePackJson accepts array, flat-object, and npm 12 named-object output", () => {
  assert.equal(
    parsePackJson(JSON.stringify([{ filename: "coding-assistant-0.10.6.tgz" }])),
    "coding-assistant-0.10.6.tgz",
  );
  assert.equal(
    parsePackJson(JSON.stringify({ filename: "coding-assistant-0.10.6.tgz" })),
    "coding-assistant-0.10.6.tgz",
  );
  assert.equal(
    parsePackJson(
      JSON.stringify({
        coding_assistant: {
          id: "coding-assistant@0.10.6",
          filename: "coding-assistant-0.10.6.tgz",
        },
      }),
    ),
    "coding-assistant-0.10.6.tgz",
  );
});

test("parsePackJson rejects unsafe filenames and ambiguous multi-package metadata", () => {
  for (const payload of [
    "",
    "[]",
    JSON.stringify([
      { filename: "coding-assistant-0.10.6.tgz" },
      { filename: "other-0.10.6.tgz" },
    ]),
    JSON.stringify({
      coding_assistant: { filename: "coding-assistant-0.10.6.tgz" },
      other: { filename: "other-0.10.6.tgz" },
    }),
    JSON.stringify({ coding_assistant: { filename: "../escape.tgz" } }),
    JSON.stringify({ coding_assistant: { filename: "nested/coding-assistant-0.10.6.tgz" } }),
    JSON.stringify({ coding_assistant: { filename: "nested\\coding-assistant-0.10.6.tgz" } }),
    JSON.stringify({ coding_assistant: { filename: "coding-assistant-0.10.6.zip" } }),
    JSON.stringify({ coding_assistant: { filename: " coding-assistant-0.10.6.tgz " } }),
    JSON.stringify({ coding_assistant: { filename: "" } }),
    JSON.stringify({ coding_assistant: {} }),
  ]) {
    assert.throws(() => parsePackJson(payload));
  }
});

test("verifyPackedTarball installs the exact packed tarball and runs every declared bin", async () => {
  const tempRoot = await fsp.mkdtemp(path.join(os.tmpdir(), "coding-assistant-npm-valid-fixture-"));
  try {
    const pkgDir = path.join(tempRoot, "pkg");
    const packDir = path.join(tempRoot, "pack");
    const outPath = path.join(tempRoot, "tarball.txt");
    await fsp.mkdir(path.join(pkgDir, "bin"), { recursive: true });
    await fsp.writeFile(
      path.join(pkgDir, "package.json"),
      JSON.stringify(
        {
          name: "coding-assistant-pack-fixture",
          version: "0.10.6",
          bin: {
            coding_assistant: "bin/coding-assistant.js",
            ca: "./bin/ca.js",
          },
          files: ["bin/*.js", "package.json"],
        },
        null,
        2,
      ),
      "utf8",
    );
    await fsp.writeFile(
      path.join(pkgDir, "bin", "coding-assistant.js"),
      '#!/usr/bin/env node\nif (process.argv.includes("--version")) console.log("coding-assistant 0.10.6");\n',
      { mode: 0o755 },
    );
    await fsp.writeFile(
      path.join(pkgDir, "bin", "ca.js"),
      '#!/usr/bin/env node\nif (process.argv.includes("--version")) console.log("ca 0.10.6");\n',
      { mode: 0o755 },
    );

    const stdout = execFileSync(
      process.execPath,
      [
        path.join(__dirname, "npm-wrapper-smoke.js"),
        "--pack-and-verify",
        "--package-dir",
        pkgDir,
        "--pack-dir",
        packDir,
        "--write-tarball-path",
        outPath,
      ],
      { encoding: "utf8" },
    );
    assert.match(stdout, /Verified exact npm tarball coding-assistant-pack-fixture-0\.10\.6\.tgz/);
    assert.match(stdout, /coding-assistant --version => coding-assistant 0\.10\.6/);
    assert.match(stdout, /ca --version => ca 0\.10\.6/);
    const writtenTarball = (await fsp.readFile(outPath, "utf8")).trim();
    assert.equal(writtenTarball, path.join(packDir, "coding-assistant-pack-fixture-0.10.6.tgz"));
    const stat = await fsp.stat(writtenTarball);
    assert.ok(stat.isFile());
  } finally {
    await removeSmokeWorkspace(tempRoot);
  }
});

test("verifyPackedTarball rejects a packed tarball with a missing declared launcher", async () => {
  const tempRoot = await fsp.mkdtemp(path.join(os.tmpdir(), "coding-assistant-npm-missing-bin-"));
  try {
    const pkgDir = path.join(tempRoot, "pkg");
    const packDir = path.join(tempRoot, "pack");
    await fsp.mkdir(path.join(pkgDir, "bin"), { recursive: true });
    await fsp.writeFile(
      path.join(pkgDir, "package.json"),
      JSON.stringify(
        {
          name: "coding-assistant-missing-bin-fixture",
          version: "0.10.6",
          bin: {
            coding_assistant: "bin/coding-assistant.js",
            ca: "bin/ca.js",
          },
          files: ["bin/coding-assistant.js", "package.json"],
        },
        null,
        2,
      ),
      "utf8",
    );
    await fsp.writeFile(
      path.join(pkgDir, "bin", "coding-assistant.js"),
      '#!/usr/bin/env node\nconsole.log("coding-assistant 0.10.6");\n',
      { mode: 0o755 },
    );

    const tarball = await packPackage(pkgDir, packDir);
    await assert.rejects(
      verifyPackedTarball(tarball),
      /Declared bin 'ca' target 'bin\/ca\.js' is missing from packed tarball/,
    );
  } finally {
    await removeSmokeWorkspace(tempRoot);
  }
});

test("verifyPackedTarball compares the complete native version reported by an alias", async (t) => {
  const root = await fsp.mkdtemp(path.join(os.tmpdir(), "coding-assistant-npm-version-"));
  t.after(() => removeSmokeWorkspace(root));
  const pkgDir = path.join(root, "pkg");
  await fsp.mkdir(pkgDir);
  await fsp.writeFile(
    path.join(pkgDir, "package.json"),
    JSON.stringify({
      name: "coding-assistant-version-fixture",
      version: "1.0.0",
      CodingAssistantBinaryVersion: "0.10.5",
      bin: { ca: "cli.js" },
    }),
  );
  await fsp.writeFile(
    path.join(pkgDir, "cli.js"),
    '#!/usr/bin/env node\nconsole.log("coding-assistant " + process.env.FIXTURE_NATIVE_VERSION);\n',
    { mode: 0o755 },
  );
  const tarball = await packPackage(pkgDir, path.join(root, "pack"));
  const verify = (version) =>
    verifyPackedTarball(tarball, { env: { FIXTURE_NATIVE_VERSION: version } });

  const receipt = await verify("0.10.5 (fbfb04730783)");
  assert.equal(receipt.versions.ca, "coding-assistant 0.10.5 (fbfb04730783)");
  for (const wrongVersion of ["0.10.50", "0.10.5-rc.1", "0.10.5+local"]) {
    await assert.rejects(
      verify(wrongVersion),
      /'ca --version'.*did not match expected version 0\.10\.5/,
    );
  }
});

test("verifyTarballArchive rejects a non-executable launcher on POSIX", { skip: process.platform === "win32" }, async () => {
  const tempRoot = await fsp.mkdtemp(path.join(os.tmpdir(), "coding-assistant-npm-nonexec-bin-"));
  try {
    const pkgDir = path.join(tempRoot, "pkg");
    const packDir = path.join(tempRoot, "pack");
    await fsp.mkdir(path.join(pkgDir, "bin"), { recursive: true });
    await fsp.writeFile(
      path.join(pkgDir, "package.json"),
      JSON.stringify(
        {
          name: "coding-assistant-nonexec-bin-fixture",
          version: "0.10.6",
          bin: {
            coding_assistant: "bin/coding-assistant.js",
          },
          files: ["bin/coding-assistant.js", "package.json"],
        },
        null,
        2,
      ),
      "utf8",
    );
    const binFile = path.join(pkgDir, "bin", "coding-assistant.js");
    await fsp.writeFile(binFile, '#!/usr/bin/env node\nconsole.log("0.10.6");\n', "utf8");
    await fsp.chmod(binFile, 0o644);

    const tarball = await packPackage(pkgDir, packDir);
    await assert.rejects(
      verifyTarballArchive(tarball, { requirePosixExecutable: true }),
      /Declared bin 'coding-assistant' target 'package\/bin\/coding-assistant\.js' is not executable in packed tarball/,
    );
  } finally {
    await removeSmokeWorkspace(tempRoot);
  }
});

test("verifyPackedTarball rejects wrapper version fallback when native binary is unavailable", async () => {
  const tempRoot = await fsp.mkdtemp(path.join(os.tmpdir(), "coding-assistant-npm-fallback-bin-"));
  try {
    const pkgDir = path.join(tempRoot, "pkg");
    const packDir = path.join(tempRoot, "pack");
    await fsp.mkdir(path.join(pkgDir, "bin"), { recursive: true });
    await fsp.writeFile(
      path.join(pkgDir, "package.json"),
      JSON.stringify(
        {
          name: "coding-assistant-fallback-fixture",
          version: "0.10.6",
          bin: {
            coding_assistant: "bin/coding-assistant.js",
          },
          files: ["bin/coding-assistant.js", "package.json"],
        },
        null,
        2,
      ),
      "utf8",
    );
    for (const state of ["not installed", "unavailable"]) {
      await fsp.writeFile(
        path.join(pkgDir, "bin", "coding-assistant.js"),
        `#!/usr/bin/env node\nconsole.log("coding-assistant (npm wrapper) v0.10.6\\nbinary: ${state} (expected v0.10.6)");\n`,
        { mode: 0o755 },
      );
      const tarball = await packPackage(pkgDir, packDir);
      await assert.rejects(
        verifyPackedTarball(tarball),
        /fell back to missing-binary wrapper output/,
      );
    }
  } finally {
    await removeSmokeWorkspace(tempRoot);
  }
});

test("parsePaxPath measures PAX record lengths in UTF-8 bytes", () => {
  const { parsePaxPath } = require("./npm-wrapper-smoke");
  const makeRecord = (kv) => {
    const body = Buffer.from(` ${kv}\n`, "utf8");
    let total = body.length + 1;
    while (String(total).length + body.length !== total) {
      total = String(total).length + body.length;
    }
    return Buffer.concat([Buffer.from(String(total), "ascii"), body]);
  };
  const pax = Buffer.concat([
    makeRecord("uname=鲸鱼开发者"),
    makeRecord("path=package/bin/coding-assistant-鲸.js"),
    makeRecord("mtime=1700000000"),
  ]);
  assert.equal(parsePaxPath(pax), "package/bin/coding-assistant-鲸.js");
});

test("parsePackJson and normalizeBinMap reject shell metacharacters and leading dashes", () => {
  const { normalizeBinMap } = require("./npm-wrapper-smoke");
  for (const filename of [
    "-bad.tgz",
    "pkg&calc.tgz",
    "pkg|calc.tgz",
    "pkg name.tgz",
    "pkg%PATH%.tgz",
  ]) {
    assert.throws(() => parsePackJson(JSON.stringify({ coding_assistant: { filename } })));
  }
  for (const command of ["-bad", "cw&calc", "cw name", "cw|sh", "a..b"]) {
    assert.throws(() =>
      normalizeBinMap({
        name: "coding-assistant",
        version: "0.10.6",
        bin: { [command]: "bin/coding-assistant.js" },
      }),
    );
  }
});
