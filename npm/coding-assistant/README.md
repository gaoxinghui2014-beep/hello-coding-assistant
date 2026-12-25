# coding-assistant

> The terminal coding agent for supported hosted and local models — open models first.

Coding Assistant is a Rust TUI and CLI for many model providers — DeepSeek,
OpenRouter, Hugging Face, and local vLLM/SGLang/Ollama are supported routes,
and it speaks natively to Anthropic Claude and OpenAI when that's what you have
— with approval-gated tools, OS sandboxing, side-git snapshots, and `/restore`
rollback.

This npm package is a small launcher: it downloads the matching native
Coding Assistant binaries for your platform, verifies them against the release
SHA-256 manifest, and installs `coding-assistant` plus the `ca` convenience name.
Both names run the same compiled runtime. The application state and credentials
still live in Coding Assistant's normal config files, not inside `node_modules`.

> Previously published as `deepseek-tui`. See
> [docs/REBRAND.md](https://github.com/coding-assistant-hq/CodingAssistant/blob/main/docs/REBRAND.md)
> for the migration notes; the legacy `deepseek-tui` npm package is deprecated
> and receives no further releases.

## Install

```bash
npm install -g coding-assistant
# or
pnpm add -g coding-assistant
```

On Windows, the Node launcher stays alive while the native program runs.
Killing Node by process name can also interrupt other Coding Assistant npm sessions
and prevent normal terminal cleanup. Stop dev servers by their owned PID or
port, or use Coding Assistant's task cancellation. The Windows native archive or
installer avoids this launcher dependency. See the [Windows npm note](https://github.com/coding-assistant-hq/CodingAssistant/blob/main/docs/INSTALL.md#4-npm).

For project-local usage:

```bash
npm install coding-assistant
npx coding-assistant --help
```

`postinstall` tries to download platform binaries into `bin/downloads/`. On
Linux x64 it concurrently probes the GitHub Releases and CNB first-party
checksum manifests for this package version, locks the first source that
validates, and downloads binaries only from that source. If GitHub release
assets are temporarily unreachable, install continues and the wrapper retries
missing downloads on first use. A checksum failure still fails installation
even if the other download hit a temporary network error. With pnpm the
optional postinstall defers both downloads to first use.

Before going offline after an upgrade, check that `coding-assistant --version` and
`ca --version` both print the native version. A successful npm install
can leave only the wrapper. Once the assets are accessible again, run
`npm rebuild coding-assistant` in the project to retry a local installation.

Each command checks its own cached binary against the version, platform asset
and SHA-256 recorded at installation. A verified `coding-assistant` or `ca` can
start offline even if the other binary is missing. Older caches with only a
version marker need a manifest check once. If the requested binary cannot
start, `--version` and `-V` print wrapper diagnostics and exit nonzero.

## First run

```bash
coding-assistant auth set --provider deepseek
coding-assistant auth status
coding-assistant doctor
coding-assistant
```

Every provider is the same one-line shape — `--provider openrouter`,
`--provider huggingface`, `--provider ollama`, or `--provider anthropic` for a
Claude key; the full registry lives in
[docs/PROVIDERS.md](https://github.com/coding-assistant-hq/CodingAssistant/blob/main/docs/PROVIDERS.md).

The single runtime reads `~/.coding-assistant/config.toml` for auth and default model
settings. Legacy `~/.deepseek/config.toml` installs are still read as a
compatibility fallback. Common commands are available directly, including
`coding-assistant doctor`, `coding-assistant models`, `coding-assistant sessions`, and
`coding-assistant resume --last`.

## Supported platforms

Prebuilt binaries for the GitHub release are downloaded automatically:

- Linux x64
- Linux arm64
- macOS x64 / arm64
- Windows x64 / arm64
- Android arm64 / Termux (preview; requires matching Android assets in the
  selected GitHub Release)

The wrapper recognizes Android arm64 and resolves the
Termux-native `coding-assistant` and `ca` assets. That path works only for package
versions whose matching GitHub Release publishes both assets, and remains
preview support pending real-device QA. See the support table in
[docs/INSTALL.md](https://github.com/coding-assistant-hq/CodingAssistant/blob/main/docs/INSTALL.md).

On a HarmonyOS PC, install inside the Linux subsystem (融合开发引擎, openEuler),
where the wrapper sees `linux` and installs the Linux arm64 binaries. In a native
HarmonyOS or OpenHarmony terminal (`openharmony`), the wrapper still installs the
static Linux build matching your CPU architecture (x64 or arm64) as a best
effort. That build is untested on native HarmonyOS. If the binary cannot start,
`coding-assistant` prints directions to use the Linux subsystem or build
`aarch64-unknown-linux-ohos` from source. The install script also prints a
warning, which npm 7 and later show only with `--foreground-scripts`. See
[docs/HarmonyOS.md](https://github.com/coding-assistant-hq/CodingAssistant/blob/main/docs/HarmonyOS.md).

Linux riscv64 prebuilts are temporarily paused while the locked `rquickjs-sys`
dependency lacks `riscv64gc-unknown-linux-gnu` bindings. Other
platform/architecture combinations (FreeBSD, Linux riscv64, …) aren't shipped
as prebuilts. Unsupported platforms, checksum failures, and glibc compatibility
problems still fail with a clear error pointing you at the full
[docs/INSTALL.md](https://github.com/coding-assistant-hq/CodingAssistant/blob/main/docs/INSTALL.md)
guide.

## Wrapper configuration

| Setting | What it does |
| --- | --- |
| `CodingAssistantBinaryVersion` in `package.json` | Default native binary version. `deepseekBinaryVersion` is still read as a backward-compat fallback. |
| `CODING_ASSISTANT_RELEASE_BASE_URL` | Canonical override: use an internal or mirrored release-asset directory and skip the Linux x64 GitHub/CNB race. The directory must contain `coding-assistant-artifacts-sha256.txt` and the platform binaries. `DEEPSEEK_TUI_RELEASE_BASE_URL` and `DEEPSEEK_RELEASE_BASE_URL` are the implemented legacy fallbacks. |
| `CODING_ASSISTANT_USE_CNB_MIRROR=1` | Force the CNB (China-friendly) first-party mirror on Linux x64, skipping the automatic race. Other targets, native HarmonyOS included, fail with a clear unsupported-mirror error; use GitHub or a complete `CODING_ASSISTANT_RELEASE_BASE_URL` mirror there. Without this variable, Linux x64 still probes CNB and GitHub together and uses the first valid checksum manifest. |
| `CODING_ASSISTANT_VERSION` | Override the release version to download. |
| `CODING_ASSISTANT_GITHUB_REPO` | Override the source repo. Defaults to `coding-assistant-hq/CodingAssistant`. |
| `CODING_ASSISTANT_FORCE_DOWNLOAD=1` | Force download even when the cached binary is already present. |
| `CODING_ASSISTANT_DISABLE_INSTALL=1` | Skip downloads. At runtime the requested binary must already be verified. |
| `CODING_ASSISTANT_OPTIONAL_INSTALL=1` | Make install-time retryable download failures warn and exit `0` instead of failing `npm install`. |
| `CODING_ASSISTANT_QUIET_INSTALL=1` | Suppress installer progress messages. |
| `CODING_ASSISTANT_DOWNLOAD_TIMEOUT_MS` | Override the total download budget. |
| `CODING_ASSISTANT_DOWNLOAD_STALL_MS` | Override the no-progress stall budget. |
| `CODING_ASSISTANT_SKIP_GLIBC_CHECK=1` | Bypass the Linux glibc preflight check at your own risk. |

The corresponding `DEEPSEEK_TUI_*` and `DEEPSEEK_*` names remain accepted as
legacy aliases, after the canonical Coding Assistant names.

### Proxies

Downloads respect `HTTPS_PROXY` / `HTTP_PROXY` (CONNECT tunneling included)
and `NO_PROXY`, so the wrapper works behind corporate proxies. On a fresh
install, `CODING_ASSISTANT_DISABLE_INSTALL=1` leaves only the wrapper. To prepare
for offline use, allow the installer to verify the binaries first. You can
point `CODING_ASSISTANT_RELEASE_BASE_URL` at a local mirror for this step.

## Release integrity

- `npm publish` runs a release-asset check to ensure the required binaries,
  archives, Windows installer, and checksum manifests exist for the target
  GitHub release before publishing.
- For the default GitHub Release source, `npm run release:check` also verifies
  that those release assets were updated by a successful `release.yml` run for
  the tag commit. When `CODING_ASSISTANT_RELEASE_BASE_URL` or a legacy mirror override
  is set, it checks the mirror asset URLs and checksum manifests instead.
- Install-time downloads are verified against the release checksum manifest before
  the wrapper marks them executable.

## Links

- Repository: <https://github.com/coding-assistant-hq/CodingAssistant>
- Website: <https://coding-assistant.net/>
- Provider registry: [docs/PROVIDERS.md](https://github.com/coding-assistant-hq/CodingAssistant/blob/main/docs/PROVIDERS.md)
- Changelog: [CHANGELOG.md](https://github.com/coding-assistant-hq/CodingAssistant/blob/main/CHANGELOG.md)
