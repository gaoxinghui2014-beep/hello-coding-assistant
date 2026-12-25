const assert = require("node:assert/strict");
const crypto = require("node:crypto");
const { EventEmitter } = require("node:events");
const fs = require("node:fs");
const http = require("node:http");
const https = require("node:https");
const net = require("node:net");
const os = require("node:os");
const path = require("node:path");
const { Readable } = require("node:stream");
const test = require("node:test");
const tls = require("node:tls");

const {
  CHECKSUM_MANIFEST,
  cnbReleaseBaseUrl,
  explicitReleaseBase,
  firstPartyReleaseSources,
  githubReleaseBaseUrl,
  hasExplicitReleaseBase,
  shouldRaceFirstPartyMirrors,
  transportOptions,
} = require("../scripts/artifacts");
const { getBinaryPath, run, _internal } = require("../scripts/install");

const VERSION = "0.9.10";
const REPO = "coding-assistant-hq/CodingAssistant";
const CODING_ASSISTANT_ASSET = "coding-assistant-linux-x64";
const CA__ASSET = "ca-linux-x64";
const REQUIRED_ASSETS = [CODING_ASSISTANT_ASSET, CA__ASSET];

function sha256(content) {
  return crypto.createHash("sha256").update(content).digest("hex");
}

function hasExactHostname(value, expectedHostname) {
  return new URL(value).hostname === expectedHostname;
}

function manifestFor(files) {
  return Object.entries(files)
    .map(([name, body]) => `${sha256(body)}  ${name}`)
    .join("\n");
}

function abortError() {
  const err = new Error("The operation was aborted");
  err.name = "AbortError";
  err.code = "ABORT_ERR";
  err.nonRetryable = true;
  return err;
}

function hangUntilAbort(signal) {
  return new Promise((_, reject) => {
    const fail = () => reject(abortError());
    if (!signal) {
      return;
    }
    if (signal.aborted) {
      fail();
      return;
    }
    signal.addEventListener("abort", fail, { once: true });
  });
}

function deferred() {
  let resolve;
  let reject;
  const promise = new Promise((resolvePromise, rejectPromise) => {
    resolve = resolvePromise;
    reject = rejectPromise;
  });
  return { promise, reject, resolve };
}

async function makeTempDir(t) {
  const dir = await fs.promises.mkdtemp(path.join(os.tmpdir(), "coding-assistant-source-"));
  t.after(() => fs.promises.rm(dir, { force: true, recursive: true }));
  return dir;
}

function linuxSelectOptions(overrides = {}) {
  return {
    version: VERSION,
    repo: REPO,
    requiredAssets: REQUIRED_ASSETS,
    context: "runtime",
    env: {},
    platform: "linux",
    arch: "x64",
    ...overrides,
  };
}

async function withoutForcedDownload(callback) {
  const previousCodingAssistant = process.env.CODING_ASSISTANT_FORCE_DOWNLOAD;
  const previousTui = process.env.DEEPSEEK_TUI_FORCE_DOWNLOAD;
  const previousLegacy = process.env.DEEPSEEK_FORCE_DOWNLOAD;
  delete process.env.CODING_ASSISTANT_FORCE_DOWNLOAD;
  delete process.env.DEEPSEEK_TUI_FORCE_DOWNLOAD;
  delete process.env.DEEPSEEK_FORCE_DOWNLOAD;
  try {
    return await callback();
  } finally {
    if (previousCodingAssistant === undefined) {
      delete process.env.CODING_ASSISTANT_FORCE_DOWNLOAD;
    } else {
      process.env.CODING_ASSISTANT_FORCE_DOWNLOAD = previousCodingAssistant;
    }
    if (previousTui === undefined) {
      delete process.env.DEEPSEEK_TUI_FORCE_DOWNLOAD;
    } else {
      process.env.DEEPSEEK_TUI_FORCE_DOWNLOAD = previousTui;
    }
    if (previousLegacy === undefined) {
      delete process.env.DEEPSEEK_FORCE_DOWNLOAD;
    } else {
      process.env.DEEPSEEK_FORCE_DOWNLOAD = previousLegacy;
    }
  }
}

test("Linux x64 races first-party sources unless an explicit override is set", () => {
  assert.equal(shouldRaceFirstPartyMirrors({}, "linux", "x64"), true);
  // The CNB mirror publishes Linux assets only, and native HarmonyOS resolves to
  // its own asset family; it must not be handed a Linux x64 URL.
  assert.equal(shouldRaceFirstPartyMirrors({}, "openharmony", "x64"), false);
  assert.equal(shouldRaceFirstPartyMirrors({}, "linux", "arm64"), false);
  assert.equal(shouldRaceFirstPartyMirrors({}, "darwin", "arm64"), false);
  assert.equal(
    shouldRaceFirstPartyMirrors({ CODING_ASSISTANT_USE_CNB_MIRROR: "1" }, "linux", "x64"),
    false,
  );
  assert.equal(
    shouldRaceFirstPartyMirrors({ CODING_ASSISTANT_USE_CNB_MIRROR: "0" }, "linux", "x64"),
    true,
  );
  assert.equal(
    shouldRaceFirstPartyMirrors(
      { CODING_ASSISTANT_RELEASE_BASE_URL: "https://mirror.example/v0.9.10/" },
      "linux",
      "x64",
    ),
    false,
  );
  assert.equal(
    hasExplicitReleaseBase({ DEEPSEEK_TUI_RELEASE_BASE_URL: "https://legacy.example/" }),
    true,
  );
  assert.equal(
    hasExplicitReleaseBase({
      CODING_ASSISTANT_RELEASE_BASE_URL: "   ",
      DEEPSEEK_TUI_RELEASE_BASE_URL: "https://legacy.example/",
    }),
    true,
  );
  assert.equal(
    explicitReleaseBase({
      CODING_ASSISTANT_RELEASE_BASE_URL: "   ",
      DEEPSEEK_TUI_RELEASE_BASE_URL: "https://legacy.example/releases",
    }),
    "https://legacy.example/releases/",
  );
});

test("first-party source URLs stay pinned to the exact package version", () => {
  assert.deepEqual(firstPartyReleaseSources(VERSION, REPO), [
    {
      id: "github",
      label: "GitHub Releases",
      baseUrl: githubReleaseBaseUrl(VERSION, REPO),
    },
    {
      id: "cnb",
      label: "CNB first-party mirror",
      baseUrl: cnbReleaseBaseUrl(VERSION),
    },
  ]);
  assert.equal(
    githubReleaseBaseUrl(VERSION, REPO),
    `https://github.com/${REPO}/releases/download/v${VERSION}/`,
  );
  assert.equal(
    cnbReleaseBaseUrl(VERSION),
    `https://cnb.cool/coding-assistant.net/coding-assistant/-/releases/download/v${VERSION}/`,
  );
});

test("CNB wins when its checksum manifest validates first", async () => {
  const githubBody = Buffer.from("github-coding-assistant");
  const cnbBody = Buffer.from("cnb-coding-assistant");
  const fetched = [];
  let githubSignal;

  const source = await _internal.selectReleaseSource(
    linuxSelectOptions({
      fetchText: async (url, opts) => {
        fetched.push(url);
        if (hasExactHostname(url, "github.com")) {
          githubSignal = opts && opts.signal;
          return hangUntilAbort(opts && opts.signal);
        }
        return manifestFor({
          [CODING_ASSISTANT_ASSET]: cnbBody,
          [CA__ASSET]: Buffer.from("cnb-ca"),
        });
      },
    }),
  );

  assert.equal(source.id, "cnb");
  assert.match(source.label, /CNB first-party mirror/);
  assert.equal(source.baseUrl, cnbReleaseBaseUrl(VERSION));
  assert.equal(source.checksums.get(CODING_ASSISTANT_ASSET), sha256(cnbBody));
  assert.notEqual(source.checksums.get(CODING_ASSISTANT_ASSET), sha256(githubBody));
  assert.equal(githubSignal && githubSignal.aborted, true);
  assert.ok(fetched.some((url) => hasExactHostname(url, "cnb.cool")));
  assert.ok(fetched.some((url) => hasExactHostname(url, "github.com")));
  assert.ok(fetched.every((url) => url.endsWith(CHECKSUM_MANIFEST)));
});

test("GitHub wins when its checksum manifest validates first", async () => {
  const githubBody = Buffer.from("github-coding-assistant");
  let cnbSignal;

  const source = await _internal.selectReleaseSource(
    linuxSelectOptions({
      fetchText: async (url, opts) => {
        if (hasExactHostname(url, "cnb.cool")) {
          cnbSignal = opts && opts.signal;
          return hangUntilAbort(opts && opts.signal);
        }
        return manifestFor({
          [CODING_ASSISTANT_ASSET]: githubBody,
          [CA__ASSET]: Buffer.from("github-ca"),
        });
      },
    }),
  );

  assert.equal(source.id, "github");
  assert.equal(source.baseUrl, githubReleaseBaseUrl(VERSION, REPO));
  assert.equal(source.checksums.get(CODING_ASSISTANT_ASSET), sha256(githubBody));
  assert.equal(cnbSignal && cnbSignal.aborted, true);
});

test("one unavailable first-party source does not block the valid source", async () => {
  const githubBody = Buffer.from("github-only");
  const fetched = [];

  const source = await _internal.selectReleaseSource(
    linuxSelectOptions({
      fetchText: async (url) => {
        fetched.push(url);
        if (hasExactHostname(url, "cnb.cool")) {
          const err = new Error("Request failed with status 404: " + url);
          err.name = "HttpStatusError";
          err.status = 404;
          err.nonRetryable = true;
          throw err;
        }
        return manifestFor({
          [CODING_ASSISTANT_ASSET]: githubBody,
          [CA__ASSET]: Buffer.from("github-ca"),
        });
      },
    }),
  );

  assert.equal(source.id, "github");
  assert.equal(source.checksums.get(CODING_ASSISTANT_ASSET), sha256(githubBody));
  assert.equal(fetched.length, 2);
});

test("both invalid manifests fail closed", async () => {
  await assert.rejects(
    () =>
      _internal.selectReleaseSource(
        linuxSelectOptions({
          fetchText: async () => "not-a-checksum-manifest",
        }),
      ),
    (err) => {
      assert.match(String(err.message), /No usable first-party release source/);
      assert.match(String(err.message), /GitHub Releases/);
      assert.match(String(err.message), /CNB first-party mirror/);
      assert.equal(err.nonRetryable, true);
      return true;
    },
  );
});

test("aggregate source failure preserves retryable optional-install behavior", async () => {
  let failure;
  try {
    await _internal.selectReleaseSource(
      linuxSelectOptions({
        fetchText: async (url) => {
          const error = new Error(`getaddrinfo ENOTFOUND ${new URL(url).hostname}`);
          error.code = "ENOTFOUND";
          throw error;
        },
      }),
    );
  } catch (error) {
    failure = error;
  }

  assert.ok(failure);
  assert.equal(failure.retryable, true);
  assert.equal(failure.nonRetryable, undefined);
  assert.equal(
    _internal.shouldIgnoreInstallFailure(
      "install",
      failure,
      ["--optional"],
      {},
    ),
    true,
  );
});

test("explicit release base and CNB override take precedence over the race", async () => {
  const overrideBase = "https://mirror.example/v0.9.10/";
  const overrideBody = Buffer.from("override-binary");
  const fetched = [];

  const overrideSource = await _internal.selectReleaseSource(
    linuxSelectOptions({
      env: {
        CODING_ASSISTANT_RELEASE_BASE_URL: overrideBase,
        CODING_ASSISTANT_USE_CNB_MIRROR: "1",
      },
      fetchText: async (url) => {
        fetched.push(url);
        if (!url.startsWith(overrideBase)) {
          throw new Error(`unexpected fetch ${url}`);
        }
        return manifestFor({
          [CODING_ASSISTANT_ASSET]: overrideBody,
          [CA__ASSET]: Buffer.from("override-ca"),
        });
      },
    }),
  );

  assert.equal(overrideSource.id, "override");
  assert.equal(overrideSource.baseUrl, overrideBase);
  assert.deepEqual(fetched, [`${overrideBase}${CHECKSUM_MANIFEST}`]);

  fetched.length = 0;
  const cnbSource = await _internal.selectReleaseSource(
    linuxSelectOptions({
      env: { CODING_ASSISTANT_USE_CNB_MIRROR: "1" },
      fetchText: async (url) => {
        fetched.push(url);
        if (!url.startsWith(cnbReleaseBaseUrl(VERSION))) {
          throw new Error(`unexpected fetch ${url}`);
        }
        return manifestFor({
          [CODING_ASSISTANT_ASSET]: Buffer.from("cnb-forced"),
          [CA__ASSET]: Buffer.from("cnb-forced-ca"),
        });
      },
    }),
  );

  assert.equal(cnbSource.id, "cnb");
  assert.deepEqual(fetched, [`${cnbReleaseBaseUrl(VERSION)}${CHECKSUM_MANIFEST}`]);
});

test("explicit IPv6 HTTPS mirror uses bare socket hosts and bracketed authorities", async (t) => {
  const baseUrl = "https://[::1]:8443/assets/";
  const files = { [CODING_ASSISTANT_ASSET]: "ipv6-coding-assistant", [CA__ASSET]: "ipv6-ca" };
  const manifest = manifestFor(files);
  const select = () => _internal.selectReleaseSource(linuxSelectOptions({
    env: { CODING_ASSISTANT_RELEASE_BASE_URL: baseUrl },
  }));

  for (const [name, value] of Object.entries({
    HTTPS_PROXY: "http://[::2]:8080",
    NO_PROXY: "[::1]:8443",
  })) {
    const previous = process.env[name];
    process.env[name] = value;
    t.after(() => {
      if (previous === undefined) delete process.env[name];
      else process.env[name] = previous;
    });
  }

  let connectRequest;
  const proxySocket = new EventEmitter();
  proxySocket.write = (data) => {
    connectRequest = data;
    proxySocket.emit("data", Buffer.from("HTTP/1.1 200 Connection Established\r\n\r\n"));
  };
  const connectProxy = t.mock.method(net, "connect", () => {
    process.nextTick(() => proxySocket.emit("connect"));
    return proxySocket;
  });
  const tlsSocket = new EventEmitter();
  const connectTls = t.mock.method(tls, "connect", () => {
    process.nextTick(() => tlsSocket.emit("secureConnect"));
    return tlsSocket;
  });
  const request = t.mock.method(https, "request", (options, respond) => {
    assert.equal(options.headers.Host, "[::1]:8443");
    assert.equal(options.path, `/assets/${CHECKSUM_MANIFEST}`);
    return Object.assign(new EventEmitter(), {
      end: () => respond(Object.assign(Readable.from([manifest]), { statusCode: 200, headers: {} })),
    });
  });

  const directSource = await select();
  assert.equal(directSource.id, "override");
  assert.equal(directSource.baseUrl, baseUrl);
  assert.deepEqual(directSource.checksums, new Map(
    Object.entries(files).map(([asset, body]) => [asset, sha256(body)]),
  ));
  assert.equal(request.mock.calls[0].arguments[0].host, "::1");
  for (const entry of ["::1", "0:0:0:0:0:0:0:1", "[0:0:0:0:0:0:0:1]:8443"]) {
    process.env.NO_PROXY = entry;
    assert.deepEqual(await select(), directSource);
  }
  assert.equal(connectProxy.mock.callCount(), 0);

  process.env.NO_PROXY = "localhost";
  assert.deepEqual(await select(), directSource);
  assert.equal(connectProxy.mock.callCount(), 1);
  assert.deepEqual(connectProxy.mock.calls[0].arguments[0], { host: "::2", port: 8080 });
  assert.deepEqual(connectRequest.split("\r\n").slice(0, 2), [
    "CONNECT [::1]:8443 HTTP/1.1",
    "Host: [::1]:8443",
  ]);
  const [tlsOptions] = connectTls.mock.calls[0].arguments;
  assert.equal(tlsOptions.host, "::1");
  assert.equal(tlsOptions.servername, undefined);
});

test("locked source downloads each required binary once from the winner", async (t) => {
  const dir = await makeTempDir(t);
  const cnbWhale = Buffer.from("cnb-coding-assistant-bytes");
  const cnbCodew = Buffer.from("cnb-ca-bytes");
  const githubWhale = Buffer.from("github-coding-assistant-bytes");
  const githubCodew = Buffer.from("github-ca-bytes");
  const binaryDownloads = [];
  const manifestFetches = [];

  const source = await _internal.selectReleaseSource(
    linuxSelectOptions({
      fetchText: async (url, opts) => {
        manifestFetches.push(url);
        if (hasExactHostname(url, "github.com")) {
          return hangUntilAbort(opts && opts.signal);
        }
        return manifestFor({
          [CODING_ASSISTANT_ASSET]: cnbWhale,
          [CA__ASSET]: cnbCodew,
        });
      },
    }),
  );

  assert.equal(source.id, "cnb");

  const fakeDownload = async (url, destination) => {
    binaryDownloads.push(url);
    const body = url.endsWith(CA__ASSET) ? cnbCodew : cnbWhale;
    await fs.promises.mkdir(path.dirname(destination), { recursive: true });
    await fs.promises.writeFile(destination, body);
  };

  await withoutForcedDownload(async () => {
    await _internal.ensureBinary(
      path.join(dir, "coding-assistant"),
      CODING_ASSISTANT_ASSET,
      VERSION,
      REPO,
      async () => source.checksums,
      {
        baseUrl: source.baseUrl,
        sourceId: source.id,
        sourceLabel: source.label,
        download: fakeDownload,
      },
    );
    await _internal.ensureBinary(
      path.join(dir, "ca"),
      CA__ASSET,
      VERSION,
      REPO,
      async () => source.checksums,
      {
        baseUrl: source.baseUrl,
        sourceId: source.id,
        sourceLabel: source.label,
        download: fakeDownload,
      },
    );
  });

  assert.deepEqual(binaryDownloads, [
    `${cnbReleaseBaseUrl(VERSION)}${CODING_ASSISTANT_ASSET}`,
    `${cnbReleaseBaseUrl(VERSION)}${CA__ASSET}`,
  ]);
  assert.ok(manifestFetches.every((url) => url.endsWith(CHECKSUM_MANIFEST)));
  assert.ok(!binaryDownloads.some((url) => hasExactHostname(url, "github.com")));
  assert.equal(await fs.promises.readFile(path.join(dir, "coding-assistant"), "utf8"), cnbWhale.toString());
  assert.equal(
    await fs.promises.readFile(path.join(dir, "coding-assistant.source"), "utf8"),
    [
      `source=${source.id}`,
      `label=${source.label}`,
      `base=${source.baseUrl}`,
      `version=${VERSION}`,
      "",
    ].join("\n"),
  );
});

async function verifiedPair(t) {
  const dir = await makeTempDir(t);
  const content = Buffer.from("verified CLI");
  const paths = {
    coding_assistant: { asset: CODING_ASSISTANT_ASSET, target: path.join(dir, "coding-assistant") },
    ca: { asset: CA__ASSET, target: path.join(dir, "ca") },
  };
  const options = {
    env: { CODING_ASSISTANT_VERSION: VERSION, CODING_ASSISTANT_RELEASE_BASE_URL: "https://fixture.invalid/" },
    releaseDir: dir,
    paths,
    fetchText: async () => manifestFor({ [CODING_ASSISTANT_ASSET]: content, [CA__ASSET]: content }),
    download: async (url, destination) => fs.promises.writeFile(destination, content),
  };
  await run({ ...options, context: "install" });
  const offline = {
    ...options,
    fetchText: async () => { throw new Error("offline"); },
    download: async () => assert.fail("unexpected binary download"),
  };
  return { options, offline, paths };
}

for (const [name, peer] of [["coding-assistant", "ca"], ["ca", "coding-assistant"]]) {
  test(`${name} runs offline without ${peer} and never substitutes for it`, async (t) => {
    const { offline, paths } = await verifiedPair(t);
    await fs.promises.unlink(paths[peer].target);
    assert.equal(await getBinaryPath(name, offline), paths[name].target);
    assert.equal(fs.existsSync(paths[peer].target), false);
    await assert.rejects(getBinaryPath(peer, offline), /offline/);
    offline.env.CODING_ASSISTANT_DISABLE_INSTALL = "1";
    assert.equal(await getBinaryPath(name, offline), paths[name].target);
    await assert.rejects(getBinaryPath(peer, offline), /installation disabled/);
  });
}

test("the legacy tui alias selects coding-assistant and unknown names fail before repair", async (t) => {
  const { offline, paths } = await verifiedPair(t);
  await fs.promises.unlink(paths.ca.target);
  assert.equal(await getBinaryPath("coding-assistant-tui", offline), paths.coding_assistant.target);
  await assert.rejects(getBinaryPath("unknown", offline), /Unknown binary/);
});

test("a partial upgrade, wrong asset or changed bytes require verification", async (t) => {
  const { offline, paths } = await verifiedPair(t);
  const target = paths.ca.target;
  const receipt = `${target}.verified.json`;
  const original = await fs.promises.readFile(receipt);
  await fs.promises.writeFile(`${target}.version`, "0.8.0");
  await assert.rejects(getBinaryPath("ca", offline), /offline/);
  await fs.promises.writeFile(`${target}.version`, VERSION);
  await fs.promises.copyFile(`${paths.coding-assistant.target}.verified.json`, receipt);
  await assert.rejects(getBinaryPath("ca", offline), /offline/);
  await fs.promises.writeFile(receipt, "{");
  await assert.rejects(getBinaryPath("ca", offline), /offline/);
  await fs.promises.writeFile(receipt, original);
  await fs.promises.writeFile(target, "changed bytes");
  await assert.rejects(getBinaryPath("ca", offline), /offline/);
  offline.env.CODING_ASSISTANT_DISABLE_INSTALL = "1";
  await assert.rejects(getBinaryPath("ca", offline), /installation disabled/);
  assert.equal(await getBinaryPath("coding-assistant", offline), paths.coding_assistant.target);
});

test("a legacy version marker needs a manifest check before offline reuse", async (t) => {
  const { options, offline, paths } = await verifiedPair(t);
  const target = paths.coding_assistant.target;
  await fs.promises.unlink(`${target}.verified.json`);
  await assert.rejects(getBinaryPath("coding-assistant", offline), /offline/);
  options.download = offline.download;
  assert.equal(await getBinaryPath("coding-assistant", options), target);
  await fs.promises.unlink(paths.ca.target);
  assert.equal(await getBinaryPath("coding-assistant", offline), target);
});

test("cached binaries cannot bypass a version override, forced refresh or host request", async (t) => {
  const { offline } = await verifiedPair(t);
  for (const override of [
    { CODING_ASSISTANT_VERSION: "0.9.11" },
    { CODING_ASSISTANT_FORCE_DOWNLOAD: "1" },
    { CODING_ASSISTANT_INSTALL_COMPILED_HOST: "1" },
  ]) {
    const env = { ...offline.env, ...override };
    await assert.rejects(getBinaryPath("coding-assistant", { ...offline, env }), /offline/);
  }
});

function interruptedTransfer() {
  return Object.assign(new Error("transfer reset"), { code: "ECONNRESET" });
}

for (const interrupted of [CODING_ASSISTANT_ASSET, CA__ASSET]) {
  test(`a reset on ${interrupted} cannot mask a later checksum failure`, async (t) => {
    const { options, paths } = await verifiedPair(t);
    const failed = deferred();
    const before = await fs.promises.readdir(options.releaseDir);
    options.env.CODING_ASSISTANT_FORCE_DOWNLOAD = "1";
    options.download = async (url, destination) => {
      await fs.promises.writeFile(destination, "incomplete");
      if (url.endsWith(interrupted)) {
        failed.resolve();
        throw interruptedTransfer();
      }
      await failed.promise;
    };
    await assert.rejects(run({ ...options, context: "install" }), (error) => {
      assert.match(error.message, /Checksum mismatch/);
      assert.equal(_internal.shouldIgnoreInstallFailure("install", error, ["--optional"], {}), false);
      return true;
    });
    assert.deepEqual(await fs.promises.readdir(options.releaseDir), before);
    for (const { target } of Object.values(paths)) {
      assert.equal(await fs.promises.readFile(target, "utf8"), "verified CLI");
    }
  });
}

test("two interrupted downloads remove only their own partials", async (t) => {
  const { options } = await verifiedPair(t);
  const other = path.join(options.releaseDir, "ca.other.download");
  const backup = path.join(options.releaseDir, "coding-assistant.previous");
  await fs.promises.writeFile(other, "in progress");
  await fs.promises.writeFile(backup, "backup");
  const before = await fs.promises.readdir(options.releaseDir);
  const first = deferred();
  options.env.CODING_ASSISTANT_FORCE_DOWNLOAD = "1";
  options.download = async (url, destination) => {
    await fs.promises.writeFile(destination, "partial");
    if (url.endsWith(CA__ASSET)) first.resolve();
    else await first.promise;
    throw interruptedTransfer();
  };
  await assert.rejects(run({ ...options, context: "install" }), (error) => {
    assert.equal(_internal.shouldIgnoreInstallFailure("install", error, ["--optional"], {}), true);
    assert.equal(_internal.shouldIgnoreInstallFailure("runtime", error, ["--optional"], {}), false);
    return true;
  });
  assert.deepEqual(await fs.promises.readdir(options.releaseDir), before);
  assert.equal(await fs.promises.readFile(other, "utf8"), "in progress");
  assert.equal(await fs.promises.readFile(backup, "utf8"), "backup");
});

test("two attempts for one target never share a partial or delete each other's bytes", async (t) => {
  const dir = await makeTempDir(t);
  const target = path.join(dir, "ca");
  const ready = deferred();
  const release = deferred();
  t.mock.method(Date, "now", () => 12345);
  const install = (download) => _internal.ensureBinary(
    target, CA__ASSET, VERSION, REPO,
    async () => new Map([[CA__ASSET, sha256("verified CLI")]]),
    { download, env: { CODING_ASSISTANT_FORCE_DOWNLOAD: "1" } },
  );
  const first = install(async (url, file) => {
    await fs.promises.writeFile(file, "verified CLI");
    ready.resolve(file);
    await release.promise;
  });
  const held = await ready.promise;
  try {
    await assert.rejects(install(async (url, file) => {
      assert.notEqual(file, held);
      await fs.promises.writeFile(file, "partial");
      throw interruptedTransfer();
    }), /transfer reset/);
    assert.equal(await fs.promises.readFile(held, "utf8"), "verified CLI");
  } finally {
    release.resolve();
    await first;
  }
  assert.equal(await fs.promises.readFile(target, "utf8"), "verified CLI");
  assert.deepEqual((await fs.promises.readdir(dir)).filter(name => name.endsWith(".download")), []);
});

test("a sibling can finish verification after an earlier network error", async (t) => {
  const { options, offline, paths } = await verifiedPair(t);
  for (const { target } of Object.values(paths)) await fs.promises.unlink(target);
  const first = deferred();
  const download = options.download;
  options.download = async (url, destination) => {
    if (url.endsWith(CODING_ASSISTANT_ASSET)) {
      first.resolve();
      throw interruptedTransfer();
    }
    await first.promise;
    await download(url, destination);
  };
  await assert.rejects(run({ ...options, context: "install" }), /transfer reset/);
  assert.equal(await getBinaryPath("ca", offline), paths.ca.target);
  await assert.rejects(getBinaryPath("coding-assistant", offline), /offline/);
});

test("pnpm optional postinstall still defers a missing binary to runtime", async (t) => {
  const { offline, paths } = await verifiedPair(t);
  await fs.promises.unlink(paths.coding_assistant.target);
  offline.env.CODING_ASSISTANT_OPTIONAL_INSTALL = "1";
  offline.env.npm_config_user_agent = "pnpm/10.11.0";
  await run({ ...offline, context: "install" });
  assert.equal(fs.existsSync(paths.coding_assistant.target), false);
  await assert.rejects(getBinaryPath("coding-assistant", offline), /offline/);
});

test("run locks both binaries to the first valid manifest source", async (t) => {
  const dir = await makeTempDir(t);
  const cnbWhale = Buffer.from("run-cnb-coding-assistant");
  const cnbCodew = Buffer.from("run-cnb-ca");
  const bothStarted = deferred();
  const releaseCnbManifest = deferred();
  const binaryDownloads = [];
  let manifestStarts = 0;
  let githubSignal;

  const sources = [
    {
      id: "github",
      label: "GitHub Releases",
      baseUrl: "https://github.invalid/releases/download/v0.9.10/",
    },
    {
      id: "cnb",
      label: "CNB first-party mirror",
      baseUrl: "https://cnb.invalid/releases/download/v0.9.10/",
    },
  ];
  const paths = {
    coding_assistant: {
      asset: CODING_ASSISTANT_ASSET,
      target: path.join(dir, "coding-assistant"),
    },
    ca: {
      asset: CA__ASSET,
      target: path.join(dir, "ca"),
    },
  };

  const install = run({
    context: "runtime",
    env: {
      CODING_ASSISTANT_FORCE_DOWNLOAD: "1",
      CODING_ASSISTANT_QUIET_INSTALL: "1",
      CODING_ASSISTANT_VERSION: VERSION,
    },
    platform: "linux",
    arch: "x64",
    paths,
    releaseDir: dir,
    sources,
    fetchText: (url, options) => {
      manifestStarts += 1;
      if (manifestStarts === sources.length) {
        bothStarted.resolve();
      }
      if (url.startsWith(sources[0].baseUrl)) {
        githubSignal = options.signal;
        return hangUntilAbort(options.signal);
      }
      return releaseCnbManifest.promise;
    },
    download: async (url, destination) => {
      binaryDownloads.push(url);
      const body = url.endsWith(CA__ASSET) ? cnbCodew : cnbWhale;
      await fs.promises.writeFile(destination, body);
    },
  });

  await bothStarted.promise;
  releaseCnbManifest.resolve(
    manifestFor({
      [CODING_ASSISTANT_ASSET]: cnbWhale,
      [CA__ASSET]: cnbCodew,
    }),
  );
  await install;

  assert.equal(githubSignal.aborted, true);
  assert.deepEqual(binaryDownloads.sort(), [
    `${sources[1].baseUrl}${CA__ASSET}`,
    `${sources[1].baseUrl}${CODING_ASSISTANT_ASSET}`,
  ]);
  assert.equal(
    await fs.promises.readFile(`${paths.coding-assistant.target}.source`, "utf8"),
    [
      "source=cnb",
      "label=CNB first-party mirror",
      `base=${sources[1].baseUrl}`,
      `version=${VERSION}`,
      "",
    ].join("\n"),
  );
  assert.equal(
    await fs.promises.readFile(`${paths.ca.target}.source`, "utf8"),
    await fs.promises.readFile(`${paths.coding-assistant.target}.source`, "utf8"),
  );
});

test("run fails before binary download when neither manifest validates", async (t) => {
  const dir = await makeTempDir(t);
  const binaryDownloads = [];

  await assert.rejects(
    () =>
      run({
        context: "runtime",
        env: {
          CODING_ASSISTANT_FORCE_DOWNLOAD: "1",
          CODING_ASSISTANT_QUIET_INSTALL: "1",
          CODING_ASSISTANT_VERSION: VERSION,
        },
        platform: "linux",
        arch: "x64",
        releaseDir: dir,
        paths: {
          coding_assistant: {
            asset: CODING_ASSISTANT_ASSET,
            target: path.join(dir, "coding-assistant"),
          },
          ca: {
            asset: CA__ASSET,
            target: path.join(dir, "ca"),
          },
        },
        fetchText: async () => "invalid manifest",
        download: async (url) => {
          binaryDownloads.push(url);
        },
      }),
    /No usable first-party release source/,
  );

  assert.deepEqual(binaryDownloads, []);
  assert.equal(
    await fs.promises.access(path.join(dir, "coding-assistant")).then(() => true, () => false),
    false,
  );
  assert.equal(
    await fs.promises.access(path.join(dir, "ca")).then(() => true, () => false),
    false,
  );
});

test("run sends manifest and binaries only to an explicit release base", async (t) => {
  const dir = await makeTempDir(t);
  const baseUrl = "https://mirror.invalid/releases/download/v0.9.10/";
  const CodingAssistantBody = Buffer.from("override-coding-assistant");
  const codewBody = Buffer.from("override-ca");
  const manifestFetches = [];
  const binaryDownloads = [];

  await run({
    context: "runtime",
    env: {
      CODING_ASSISTANT_FORCE_DOWNLOAD: "1",
      CODING_ASSISTANT_QUIET_INSTALL: "1",
      CODING_ASSISTANT_RELEASE_BASE_URL: baseUrl,
      CODING_ASSISTANT_USE_CNB_MIRROR: "1",
      CODING_ASSISTANT_VERSION: VERSION,
    },
    platform: "linux",
    arch: "x64",
    releaseDir: dir,
    paths: {
      coding_assistant: {
        asset: CODING_ASSISTANT_ASSET,
        target: path.join(dir, "coding-assistant"),
      },
      ca: {
        asset: CA__ASSET,
        target: path.join(dir, "ca"),
      },
    },
    fetchText: async (url) => {
      manifestFetches.push(url);
      return manifestFor({
        [CODING_ASSISTANT_ASSET]: CodingAssistantBody,
        [CA__ASSET]: codewBody,
      });
    },
    download: async (url, destination) => {
      binaryDownloads.push(url);
      await fs.promises.writeFile(
        destination,
        url.endsWith(CA__ASSET) ? codewBody : CodingAssistantBody,
      );
    },
  });

  assert.deepEqual(manifestFetches, [`${baseUrl}${CHECKSUM_MANIFEST}`]);
  assert.deepEqual(binaryDownloads.sort(), [
    `${baseUrl}${CA__ASSET}`,
    `${baseUrl}${CODING_ASSISTANT_ASSET}`,
  ]);
});

test("checksum mismatch against the locked source fails closed", async (t) => {
  const dir = await makeTempDir(t);
  const expected = Buffer.from("expected-cnb-bytes");
  const actual = Buffer.from("tampered-cnb-bytes");
  const downloads = [];
  const source = {
    id: "cnb",
    label: "CNB first-party mirror",
    baseUrl: cnbReleaseBaseUrl(VERSION),
    checksums: new Map([[CODING_ASSISTANT_ASSET, sha256(expected)]]),
  };

  await assert.rejects(
    () =>
      _internal.ensureBinary(
        path.join(dir, "coding-assistant"),
        CODING_ASSISTANT_ASSET,
        VERSION,
        REPO,
        async () => source.checksums,
        {
          baseUrl: source.baseUrl,
          sourceId: source.id,
          sourceLabel: source.label,
          download: async (url, destination) => {
            downloads.push(url);
            await fs.promises.mkdir(path.dirname(destination), { recursive: true });
            await fs.promises.writeFile(destination, actual);
          },
        },
      ),
    /Checksum mismatch for coding-assistant-linux-x64 from CNB first-party mirror/,
  );
  assert.deepEqual(downloads, [`${cnbReleaseBaseUrl(VERSION)}${CODING_ASSISTANT_ASSET}`]);
  assert.equal(await fs.promises.access(path.join(dir, "coding-assistant")).then(() => true, () => false), false);
});

test("source selection is visible in progress output", async () => {
  const previousWrite = process.stderr.write;
  const previousQuiet = process.env.DEEPSEEK_TUI_QUIET_INSTALL;
  let stderr = "";
  process.stderr.write = (chunk) => {
    stderr += String(chunk);
    return true;
  };
  delete process.env.DEEPSEEK_TUI_QUIET_INSTALL;

  try {
    await _internal.selectReleaseSource(
      linuxSelectOptions({
        fetchText: async (url, opts) => {
          if (hasExactHostname(url, "github.com")) {
            return hangUntilAbort(opts && opts.signal);
          }
          return manifestFor({
            [CODING_ASSISTANT_ASSET]: Buffer.from("cnb"),
            [CA__ASSET]: Buffer.from("cnb-ca"),
          });
        },
      }),
    );
    assert.match(stderr, /probing GitHub Releases and CNB first-party mirror/);
    assert.match(stderr, /selected CNB first-party mirror/);
  } finally {
    process.stderr.write = previousWrite;
    if (previousQuiet === undefined) {
      delete process.env.DEEPSEEK_TUI_QUIET_INSTALL;
    } else {
      process.env.DEEPSEEK_TUI_QUIET_INSTALL = previousQuiet;
    }
  }
});

function allowLoopbackHttp(t) {
  const previous = transportOptions.allowLoopbackHttp;
  transportOptions.allowLoopbackHttp = true;
  t.after(() => {
    transportOptions.allowLoopbackHttp = previous;
  });
}

test("aborting a losing manifest probe closes a body already in progress", async (t) => {
  allowLoopbackHttp(t);
  const responseStarted = deferred();
  const responseClosed = deferred();
  const server = http.createServer((_req, res) => {
    res.on("close", () => responseClosed.resolve());
    res.writeHead(200, { "Content-Type": "text/plain" });
    res.write(`${"a".repeat(64)}  ${CODING_ASSISTANT_ASSET}\n`);
    responseStarted.resolve();
  });
  await new Promise((resolve, reject) => {
    server.listen(0, "127.0.0.1", resolve);
    server.once("error", reject);
  });
  t.after(
    () =>
      new Promise((resolve) => {
        server.close(() => resolve());
      }),
  );

  const address = server.address();
  const controller = new AbortController();
  const fetching = _internal.downloadText(
    `http://127.0.0.1:${address.port}/${CHECKSUM_MANIFEST}`,
    {
      signal: controller.signal,
      stallMs: 10_000,
      totalTimeoutMs: 10_000,
    },
  );
  await responseStarted.promise;
  controller.abort();

  await assert.rejects(fetching, (error) => {
    assert.equal(error.name, "AbortError");
    assert.equal(error.code, "ABORT_ERR");
    return true;
  });
  await responseClosed.promise;
});

test("HTTP fixture never starts the losing source's full binary download", async (t) => {
  allowLoopbackHttp(t);
  const dir = await makeTempDir(t);
  const cnbWhale = Buffer.from("fixture-cnb-whale");
  const cnbCodew = Buffer.from("fixture-cnb-ca");
  const githubWhale = Buffer.from("fixture-github-whale");
  const githubCodew = Buffer.from("fixture-github-ca");
  const hits = { githubManifest: 0, githubBinary: 0, cnbManifest: 0, cnbBinary: 0 };

  const github = await listenFixture({
    manifest: manifestFor({
      [CODING_ASSISTANT_ASSET]: githubWhale,
      [CA__ASSET]: githubCodew,
    }),
    files: {
      [CODING_ASSISTANT_ASSET]: githubWhale,
      [CA__ASSET]: githubCodew,
    },
    onManifest: () => {
      hits.githubManifest += 1;
    },
    onBinary: () => {
      hits.githubBinary += 1;
    },
  });
  const cnb = await listenFixture({
    manifest: manifestFor({
      [CODING_ASSISTANT_ASSET]: cnbWhale,
      [CA__ASSET]: cnbCodew,
    }),
    files: {
      [CODING_ASSISTANT_ASSET]: cnbWhale,
      [CA__ASSET]: cnbCodew,
    },
    onManifest: () => {
      hits.cnbManifest += 1;
    },
    onBinary: () => {
      hits.cnbBinary += 1;
    },
  });
  t.after(() => github.close());
  t.after(() => cnb.close());

  const source = await _internal.selectReleaseSource(
    linuxSelectOptions({
      sources: [
        {
          id: "github",
          label: "GitHub Releases",
          baseUrl: github.baseUrl,
        },
        {
          id: "cnb",
          label: "CNB first-party mirror",
          baseUrl: cnb.baseUrl,
        },
      ],
      fetchText: (url, opts) =>
        url.startsWith(github.baseUrl)
          ? hangUntilAbort(opts && opts.signal)
          : _internal.downloadText(url, opts),
    }),
  );

  assert.equal(source.id, "cnb");
  await withoutForcedDownload(() =>
    _internal.ensureBinary(
      path.join(dir, "coding-assistant"),
      CODING_ASSISTANT_ASSET,
      VERSION,
      REPO,
      async () => source.checksums,
      { baseUrl: source.baseUrl, sourceId: source.id, sourceLabel: source.label },
    ),
  );

  assert.equal(hits.githubBinary, 0);
  assert.equal(hits.cnbBinary, 1);
  assert.equal(hits.cnbManifest, 1);
  assert.equal(await fs.promises.readFile(path.join(dir, "coding-assistant"), "utf8"), cnbWhale.toString());
});

function listenFixture(spec) {
  return new Promise((resolve, reject) => {
    const server = http.createServer((req, res) => {
      const urlPath = String(req.url || "").split("?")[0];
      const name = path.posix.basename(urlPath);
      if (name === CHECKSUM_MANIFEST) {
        if (spec.onManifest) spec.onManifest();
        res.writeHead(200, { "Content-Type": "text/plain" });
        res.end(spec.manifest);
        return;
      }
      if (spec.files[name]) {
        if (spec.onBinary) spec.onBinary();
        res.writeHead(200, { "Content-Type": "application/octet-stream" });
        res.end(spec.files[name]);
        return;
      }
      res.writeHead(404);
      res.end("missing");
    });
    server.listen(0, "127.0.0.1", () => {
      const address = server.address();
      resolve({
        baseUrl: `http://127.0.0.1:${address.port}/releases/download/v${VERSION}/`,
        close: () =>
          new Promise((done) => {
            server.close(() => done());
          }),
      });
    });
    server.once("error", reject);
  });
}
