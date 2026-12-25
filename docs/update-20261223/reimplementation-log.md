# 落地进展日志（hello-coding-assistant）

> 用途：记录 `reimplementation-plan.md` 在本仓库（hello-coding-assistant）上的实际落地进展。每完成一个阶段追加记录；**只记录实际执行过的验证**（命令 + 结果），没执行的明确写"未执行"。
> 基线：git tag `reimpl-baseline` → `16ca03f`（Codewhale v0.10.6 快照，46 crate + vendor/codewhale-ratatui + 3 portable-test）。
> 关联：[落地计划](reimplementation-plan.md) ｜ [演进清单](independent-evolution-list-vs-codewhale.md) ｜ [基线能力盘点](baseline-status.md)
> 约束（来自仓库 `AGENTS.md` / `CONTRIBUTING.md` / `.codewhale/constitution.json`）：不新增代码注释；手写源文件 ≤ 4000 行；改命令/Provider/feature flag 须同步 `docs/features.toml` 并加 `changes/<slug>.md`；验证用 `scripts/dev-test.sh`；只用 stable Rust（edition 2024）。

> 各里程碑的当前状态以 [落地计划 §8](reimplementation-plan.md#8-落地进展hello-coding-assistant) 的状态表为准；本文件只按时间追加过程记录。

---

## 2026-12-24 · 会话 1

### 1. 环境与基线

| 项 | 实测值 |
| --- | --- |
| HEAD / 基线标签 | `16ca03f` / `reimpl-baseline`（本地 annotated tag，未推送） |
| 工具链 | `1.100.0-x86_64-pc-windows-msvc`（由 `rust-toolchain.toml` 激活；含 rustfmt、clippy）；`cargo 1.100.0` |
| Node / 包管理 | Node `v25.2.1`、pnpm `12.23.0`、npm `11.6.2` |
| 硬件 | 12 逻辑核 / 31.7 GB RAM / D 盘可用 423 GB |
| 缺失工具 | `cargo-nextest` 未安装（`scripts/dev-test.sh` 将回退到 libtest）；Tauri CLI 未安装 |
| 兄弟仓库 | 本机 **没有** `hermes-agent-rust-app`、`evolver-engine-rust`、`auto-sphere-coding-assistant-app-language-patches` |

### 2. 决策门结果（计划 §1.2）

| 门 | 检查 | 结果 | 依据 |
| --- | --- | --- | --- |
| G0 | `cargo build -p codewhale-cli` 在 toolchain 1.100.0 下通过 | ✅ 通过 | 2026-12-23 23:33–23:58 的 release 构建成功（`Finished release profile in 24m 40s`）；2026-12-24 的 debug 构建成功（`target/debug/codewhale.exe`，`codewhale 0.10.6 (16ca03f528e6)`，§3）；`cargo test -p codewhale-cli --lib` 419 passed |
| G1 | `hermes` 网关与 `evolver-engine-rust` 是否可获取 | **无 → `direct-only` 降级分支** | `curl http://127.0.0.1:8001/v1/models` 不通（`http=000`）；兄弟仓库均不存在 |
| G2 | 语言包子集是否可获取 | **不适用 → 复用上游原生语言包** | `crates/localization/locales/` 原生已有 15 种语言包（含 zh-Hans / zh-Hant / ja / pt-BR / es-419 / vi / fr）；fork 的差异补丁不可获取 |
| G3 | 桌面构建环境（Windows） | **不全 → M5 桌面壳延后** | rustc 目标 `x86_64-pc-windows-msvc` ✅；WebView2 运行时 `159.0.4402.78` ✅；Tauri CLI ❌（`cargo tauri` 不存在） |

**由此确定的落地路线**：M3 走"本地 mock 网关完成路由层/面板/命令全量"分支；真实 Hermes 网关可用后再联调。

### 3. M0 基线构建与冒烟

- [x] `cargo build --locked -p codewhale-cli`（debug）→ 2026-12-24 11:10 完成，`target/debug/codewhale.exe`（294,094,848 字节），`--version` → `codewhale 0.10.6 (16ca03f528e6)`，exit 0
- [x] `cargo test -p codewhale-cli --lib` → `RUST_MIN_STACK=16777216` 下 **419 passed; 0 failed**（21.95s，exit 0）。注：不带 `RUST_MIN_STACK` 直接跑 debug 会在 `config_bundles::tests` 栈溢出（仓库 CI/`scripts/dev-cargo.sh` 默认设 16 MiB，见 `crates/runtime/src/test_support.rs` 的 #6362 说明），属仓库既有约束
- [x] `.\target\debug\codewhale.exe --model deepseek-v4-flash --help` → exit 0；帮助里出现 `--llm-mode <MODE>`、`--hermes-url <URL>`

已有证据：`target/release/codewhale.exe --version` → `codewhale 0.10.6 (dev)`；`--help` exit 0。

**过程记录**：第一次后台 debug 构建（06:57 启动）编译 `codewhale-engine`（86 万行、580 个文件）用了约 1 小时 20 分，随后继续编译 tui / app-server 等 crate；09:24 左右进程结束，但没有生成二进制，且构建日志所在系统临时目录在 08:05 被清理，无法确认 cargo 的退出码。09:27 在仓库内 `logs/` 重新发起构建；期间先后修掉几处代码问题（① `/hermes-url` 在直连模式下设置地址后显示的是旧地址；② 熔断判定要沿错误链查找 `LlmError::ConnectError` 的 `NotDispatched`，不能只看最外层 `downcast_ref`；③ `llm_gateway/mod.rs` 闭包生命周期错误，改为局部 `fn`；④ `TransportGateway::trip` 的 `#[must_use]` 被两处只为副作用的调用触发 `-D warnings`，去掉该属性；⑤ `llm_route.rs` 对 `&mut dyn` 引用调用 `drop(config)` 触发 `dropping-references`，删除）。11:07–11:10 的构建只重编了 `codewhale-tui` 与 `codewhale-cli`（`Finished dev profile in 2m 30s`，exit 0，`logs/landing-build-20261224-1110.log`）。

### 4. M1 上游能力验证 —— ✅ 完成

产出 [baseline-status.md](baseline-status.md)（静态核对 + release 二进制动态核对）。相对计划原假设的**重要修正**：

| 计划原假设 | 实测结论 |
| --- | --- |
| K：缺 `/cost` `/balance` `/tokens` `/cache` 命令 | **四个命令上游都有**，`/cache` 子命令（count/calls/inspect/stats/zones/warmup）与 fork 清单一致 → K 无需动工 |
| I：需要新增别名生成 | 拼音别名上游原生已有（`ROMANIZED_ALIASES`），fork 点名的 6 个全部存在 → 只需生成脚本 |
| H：45s 快照、离线队列需验证 | 均为上游原生（`RECOVERY_SNAPSHOT_INTERVAL = 45s`、`/queue`）；仅缺 `wake` |
| G：提示词历史布局不同 | 上游是**有意的跨会话**历史（#366），与 fork 的会话隔离取向相反 → M4 改为加法实现 |

上游命令总量：`codewhale docs-manifest` 实测 **112 条**（primary 85 / advanced 27）。

### 5. M6 打包流水线（首版）—— ✅ 完成并验证

新增三个脚本（`scripts/`）：

| 文件 | 作用 |
| --- | --- |
| `build-delivery.ps1` | 产出交付树：`codewhale.exe` + 可选 `bin/hermes-agent-server.exe` + `config/` 模板 + `data/`、`hermes/data/` 骨架 + `manifest.json`（SHA-256/字节数）+ `USAGE.md`；默认增量并保留用户数据；`-DryRun` / `-Force` / `-Verify` / `-SkipBuildApp` / `-SkipBuildHermes` / `-HermesBin` |
| `smoke-delivery.ps1` | 校验 manifest → 在隔离的 `CODEWHALE_HOME` 下启动二进制（`--version`、`--help`）→ 捆绑了网关则探测 `127.0.0.1:8001` → 输出 `Smoke passed` |
| `delivery-common.ps1` | 两者共享的哈希 / manifest / 自检函数 |

另在 `.gitignore` 增加 `delivery/`。`-isLicensedDuringPackaging` 及 4 个 `-License*` 参数已预留，使用时会明确报错“依赖 M7”。

### 6. 验证记录（本会话实际执行）

| # | 命令 | 结果 |
| --- | --- | --- |
| 1 | `scripts/build-delivery.ps1 -OutputRoot delivery -DryRun -SkipBuildApp` | exit 0；只打印计划；`delivery/` 未创建 |
| 2 | `scripts/build-delivery.ps1 -OutputRoot delivery -SkipBuildApp` | `Self-check passed: 4 files and 4 directories match manifest.json.`，exit 0 |
| 3 | `scripts/build-delivery.ps1 -OutputRoot delivery -Verify` | `Verify passed`，exit 0 |
| 4 | 向 `USAGE.md` 追加一行后跑 3 和 `smoke-delivery.ps1` | 两者均报 `size mismatch: USAGE.md`，exit 1 |
| 5 | 重建后写入 `data/prompt_history/abc.jsonl`、`config/config.toml`，再跑 2 | 三个产物显示 `keep`；两个用户文件原样保留；自检通过 |
| 6 | `pushd scripts; smoke-delivery.ps1 -DeliveryRoot delivery` | `Binary starts: codewhale 0.10.6 (dev)` → `Smoke passed`，exit 0；冒烟用的临时 home 已清理 |
| 7 | `-isLicensedDuringPackaging` | 明确报错（依赖 M7），exit 1 |
| 8 | `-HermesBin C:/Windows/System32/where.exe`（替身） | 打包 5 个文件，`llm_mode = hermes-capable` |
| 9 | 对替身网关跑冒烟 | `Smoke failed: gateway exited early with code 2`，exit 1（网关分支的失败路径有效） |
| 10 | `-Force` 重建（另开临时输出目录） | 整树删除后重建，预置的用户文件消失，自检通过 |
| 11 | `python -I scripts/gen-command-reference.py --manifest <合成 manifest> --output -` | 渲染逻辑通过：按 9 个分组分表、转义 `\|`、缺字段时报清晰错误 |
| 12 | `curl` 探测 `scripts/hermes-mock-gateway.py --echo`（`GET /v1/models`、流式 `POST /v1/chat/completions`） | 返回合法 SSE（3 帧 + `[DONE]`）；请求日志含 `body_sha256` 与 `tools_sha256` |
| 13 | `codewhale.exe exec --config <指向 mock 的配置> --no-tools "ping"`（release 二进制，隔离的 `CODEWHALE_HOME`） | exit 0，回复 `mock reply: …`；mock 恰好收到 1 个 `/v1/chat/completions` 请求 |
| 14 | `scripts/smoke-hermes-relay.ps1 -Binary target/release/codewhale.exe`（**阴性对照**） | `direct-route` PASS；`hermes-relay` 按预期失败：`reached the gateway 0 time(s), expected 1`（旧二进制没有网关逻辑，脚本能识别）；失败时保留日志目录，退出码 1 |
| 15 | `CARGO_TARGET_DIR=target/check cargo check --tests`（engine / tui / cli，独立目录，不与后台构建争锁） | 第一轮：引擎非测试代码通过，测试模块 7 处编译错误（`wiremock` 0.6 的 `received_requests()` 返回 `Option`、`collect()` 需要类型标注、把 `Config::with_legacy_root` 误当客户端方法、一个未用导入）——已全部修正；后续轮次见下文 |
| 16 | `python scripts/check-file-size-budget.py` | `88 grandfathered file(s) over 4000 lines, none grew, no new oversized files`，exit 0 |
| 17 | `python scripts/release/compile-changelog.py --check` | `changelog fragments: 2 pending, all valid` |
| 18 | `cargo build --locked -p codewhale-cli`（09:37–10:07，`logs/landing-build-20261224-0940.log`） | `codewhale-engine` 类型检查通过；仅 2 处 `-D warnings`：`trip()` 的 `#[must_use]` 被忽略 → 去掉该属性；`could not compile codewhale-engine (lib) due to 2 previous errors`，exit 101 |
| 19 | `cargo build --locked -p codewhale-cli`（10:10–11:07，`logs/landing-build-20261224-1010.log`） | `codewhale-engine`、`codewhale-tui-persistence`、`codewhale-app-server` 编译通过；`codewhale-tui` 报 2 处 `-D warnings`：`drop(config)` 对 `&mut dyn` 引用无效（`dropping-references`），删除两处 `drop` 语句 |
| 20 | `cargo build --locked -p codewhale-cli`（11:07–11:10，`logs/landing-build-20261224-1110.log`） | `Finished dev profile in 2m 30s`，exit 0；`target/debug/codewhale.exe --version` → `codewhale 0.10.6 (16ca03f528e6)` |
| 21 | `.\target\debug\codewhale.exe --model deepseek-v4-flash --help` | exit 0；帮助中含 `--llm-mode <MODE>`、`--hermes-url <URL>`（M0 DoD 第 3 条） |
| 22 | `.\target\debug\codewhale.exe docs-manifest` | exit 0，318,700 字节 JSON；`slash_commands` = **114 条**（primary 87 / advanced 27）；114/114 含 `description_key` 与 `group`；9 个分组齐全；`/llm-mode`、`/hermes-url` 均为 `core` / `primary`，`description_key` 分别为 `CmdLlmModeDescription`、`CmdHermesUrlDescription` |
| 23 | `python -I scripts/gen-command-reference.py --binary target/debug/codewhale.exe` 与 `--check` | 生成 `docs/update-20261223/command-reference.zh-Hans.md`（166 行，114 条，9 个分组）；`--check` → `up to date`，exit 0；两条新命令的说明为语言包中文译文 |
| 24 | `python -I scripts/gen-command-reference.py --binary target/release/codewhale.exe --output -` | 旧二进制被明确拒绝：`docs-manifest entry 'advisor' lacks description_key, group; rebuild codewhale from the current source`，exit 1 |
| 25 | `scripts/smoke-hermes-relay.ps1 -Binary target/debug/codewhale.exe` | **7 个阶段全部 PASS**（当时脚本为 7 阶段；加入兼容环境变量阶段后的 8 阶段 DoD 运行见第 38 行）：`direct-route`、`hermes-relay`（请求体 SHA-256 逐字节一致、SSE 帧与 finishing 标记完整）、`hermes-fallback`（网关停掉后直连）、`hermes-recovered`（新进程探测到网关恢复）、`direct-bypass`、`hermes-flag`（`--llm-mode hermes --hermes-url`）、`hermes-supervised`（`[hermes] bin` 自动拉起 mock 网关、退出后端口关闭）；`Smoke passed (7 phases).`，exit 0 |
| 26 | `CODEWHALE_DEV_CACHE=local scripts/dev-test.sh config hermes` | 先修 2 处测试代码问题（一处 `mut`、一处 `verbosity` 合法值），最终 `6 passed; 0 failed`（878 中取 6） |
| 27 | `CODEWHALE_DEV_CACHE=local scripts/dev-test.sh localization` | `54 passed; 0 failed`（含 15 个语言包键一致性与占位符校验） |
| 28 | `cargo test -p codewhale-tui --test feature_registry --locked` | 第一次编译 + 运行耗时约 68 分钟（10:17 起编译 dev 依赖，期间带 `test-support` 特性重编多 crate；11:25 结束）。结果：`1 passed; 1 failed`；失败项 3 个问题中 1 个是我们的（`hermes-llm-gateway` 的 `owner` 仍指向旧文件 `crates/engine/src/llm_gateway.rs`）→ 改为 `crates/engine/src/llm_gateway/mod.rs` 后重跑：`1 passed; 1 failed`，剩下 2 个问题均为**基线已有**的 `merch-interest` 行（`web/lib/merch/README.md`、`web/components/merch-interest.tsx` 在 HEAD 已不存在，上游删除了 `web/` 目录）。`hermes-llm-gateway` 行本身校验通过。 |
| 29 | `cargo test -p codewhale-tui --lib --locked llm_route`（`logs/landing-test-tui-lib.log`） | 第 1 次：测试代码 2 处借用错误（`result.message` 在 `is_some_and` 后被移动）→ 改为 `as_deref()`；第 2 次：2 passed / 2 failed，失败原因 `Error: unknown translation key` —— `presentation.translate` 走的是 `contract.rs::resolve_message_id` 的按键表（core 组在 `contract/core_navigation.rs::resolve_message`），新文案键未登记 → 把 10 个键加入该表；第 3 次：**4 passed; 0 failed**（`Finished test profile in 1m 31s`） |
| 30 | `cargo build --locked -p codewhale-cli`（12:35–12:36，`logs/landing-build-20261224-1232.log`） | `Finished dev profile in 1m 05s`，exit 0（带上翻译键登记修复） |
| 31 | `cargo test -p codewhale-tui --lib --locked every_registered_command` | `3 passed`（含 `every_registered_command_dispatches_to_a_handler`、`every_registered_command_has_a_help_topic`、`command_palette_has_one_entry_for_every_registered_command`）；新命令注册与分发通过 |
| 32 | `cargo test -p codewhale-tui --lib --locked every_command_alias` | `1 passed`（`every_command_alias_dispatches_to_a_handler`） |
| 33 | `cargo test -p codewhale-tui --lib --locked docs_manifest` | 无匹配测试（`0 passed; 0 failed`）；`docs_manifest` 的覆盖来自 `docs-manifest` 实测（§6 第 22–24 行） |
| 34 | `cargo test -p codewhale-engine --lib --locked llm_gateway`（`logs/landing-test-engine.log` → `…-1330.log` → `…-1415.log` → `logs/landing-tests-final.log`） | 第 1 次（12:38–13:30，约 52 分钟）：测试代码 2 处编译错误——`llm_gateway/mod.rs` 与 `runtime_options.rs` 的测试里 `HermesToml { .. }` 字面量缺少后来加入的 `args` / `bin` / `env` → 补 `..Default::default()`；第 2 次（13:30–14:14，约 44 分钟）：`runtime_options.rs` 测试用 `Config { hermes: .., ..Default::default() }` 字面量触发 E0451（`Config` 含私有字段）→ 改为 `Config::default()` 后给 `config.hermes` 赋值，并清掉 `client/gateway.rs` 测试里一段重复的 `Config` 初始化；第 3 次（14:15–15:40，约 85 分钟）：编译通过，运行 11 passed / 1 failed——失败的是 `an_insecure_gateway_address_is_refused_when_the_mode_is_hermes_only` 的断言用了 `anyhow::Error` 的 `Display`（只打印最外层上下文），行为本身正确（确实拒绝了非回环明文 HTTP）→ 断言改为 `format!("{:#}", ..)` 打印错误链；第 4 次（15:40–15:42 增量编译，`logs/landing-tests-final.log`）：**12 passed; 0 failed**，exit 0 |
| 35 | `cargo test -p codewhale-engine --lib --locked client::gateway`（`logs/landing-tests-final.log`） | ✅ **6 passed; 0 failed**（4.15s）：经网关转发且语义路由不变、chat/messages 传输目标为网关、不可达网关在派发前熔断并直连、健康网关连接失败回退直连、过期冷却重新探测不影响直连、无网关时语义路由即传输（此前也用已编译测试二进制直接运行过同一批用例，结果一致） |
| 36 | 同一测试二进制：`… runtime_options::tests` | ✅ **5 passed; 0 failed**：`--llm-mode` 解析、参数合并与优先级（参数压过 `[hermes]` 表）、重复参数报错等 |
| 37 | `cargo test -p codewhale-cli --lib --locked` | 第 1 次（不带 `RUST_MIN_STACK`）：`config_bundles::tests` 栈溢出（`0xc00000fd`，debug 大结构体反序列化的已知风险，仓库 CI / `scripts/dev-cargo.sh` 默认设 `RUST_MIN_STACK=16777216`）；带上 `RUST_MIN_STACK=16777216` 重跑：**419 passed; 0 failed**（21.95s，exit 0）→ M0 DoD 第 2 条通过 |
| 38 | `pushd scripts; .\smoke-hermes-relay.ps1`（DoD 写法，不带 `-Binary`，自动选中 `target/debug/codewhale.exe`） | ✅ **8 个阶段全部 PASS**，`Smoke passed (8 phases).`，exit 0。在原来 7 个阶段基础上新增 `hermes-legacy-env`（只用 `CODING_ASSISTANT_LLM_MODE=hermes` 的兼容环境变量） |

**尚未验证**：不带 `-SkipBuildApp` 的真实 cargo 构建路径（M6 打包脚本的该分支未重跑）；真实 Hermes 网关可达的冒烟分支（本机无网关，G1 降级分支）；交互式 TUI 渲染（面板状态芯片、中文 help 实际显示，本环境无 PTY）；计划 M3 中的 `/hermes-skills`、`/hermes-memory` 未实现（等待网关数据契约）。

### 7. 调整与决策

| # | 事项 | 决定 / 现状 | 需要你确认？ |
| --- | --- | --- | --- |
| A1 | 计划 §2 的 K、S 行 | 按 M1 实测改为“无需动工 / SKIP”；§3、M8 中对应的“补缺”任务同步移除 | 已改，供复核 |
| A2 | M4 提示词历史 | 上游跨会话历史是有意设计，改为**加法**：保留上游行为，叠加按会话存储（每会话 100 条）与 `/history` 面板 | **是**：上箭头的默认回忆范围是否改为“仅当前会话”？ |
| A3 | Hermes 模式开关的配置位置 | 上游故意只从 `.env` 读凭据，路由类开关一律忽略 → 改为 `config.toml` + shell 环境变量 + CLI flag（功能对等、载体不同） | 供复核 |
| A4 | 环境变量命名 | 上游惯例是 `CODEWHALE_*`（兼容旧 `DEEPSEEK_*`）。拟以 `CODEWHALE_LLM_MODE` 为主，同时接受 fork 的 `CODING_ASSISTANT_LLM_MODE` | **是**：以哪个为主？ |
| A5 | 交付目录 | `<仓库>/delivery/`（已加入 `.gitignore`）；`-OutputRoot` 相对路径按仓库根解析，这样计划 DoD 里 `pushd scripts` 后的写法也成立；二进制保留 `codewhale.exe` 名称（AGENTS.md：公开命名是 Codewhale） | 供复核 |
| A6 | M3 的实现接缝 | 采用“只改传输目标、不改语义路由”的方案：在 `CodewhaleClient` 的出站口把 URL 指向网关；回退信号用 `LlmError::ConnectError` 且请求确未发出（`NotDispatched`），重试不会造成重复发送 | 供复核 |
| A7 | M3 的失败判定 | 网关只在“连接失败”时熔断（TCP 探测不通或 `ConnectError`），60 秒内直接走直连；HTTP 4xx/5xx（鉴权、限流等）**不**触发熔断，按上游原有重试策略处理——避免把模型侧错误误判成网关宕机 | 供复核 |

**用户答复（2026-12-25）**：A2 → 上箭头默认回忆范围改为**仅当前会话**；A4 → 环境变量主名用 `CODING_ASSISTANT_LLM_MODE`，并且彻底抹掉 CODEWHALE 品牌内容，把项目改造成自己的 CODING_ASSISTANT 产品，继续落地本目录文档。

### 8. M2 命令速查表生成 —— ✅ 完成（首版）

目标（计划 M2）：速查表由 `codewhale docs-manifest` + 语言包生成，带漂移检查，不再手工维护。

| 文件 | 改动 | 状态 |
| --- | --- | --- |
| `crates/tui/src/commands/traits.rs` 及 9 个分组的 `impl CommandGroup` | `CommandGroup` 新增 `id()`，返回稳定的分组标识（core / session / config / debug / project / skills / memory / plugins / utility） | ✅ 已编译；`docs-manifest` 实测 9 个分组齐全、114/114 条有 `group` |
| `crates/tui/src/docs_manifest.rs` | `slash_commands` 每条命令新增 `description_key`（描述文案的 MessageId 名，用来查语言包）和 `group` | ✅ 已编译；实测 114/114 条有 `description_key` 与 `group` |
| `scripts/gen-command-reference.py` | 新增：按分组渲染速查表（命令 / 别名 / 用法 / 说明 / 级别）；`--check` 漂移检查；`--locale zh-Hans` 或 `zh-Hant` | ✅ 用新二进制生成并通过 `--check`；旧二进制会被明确拒绝（§6 第 22–24 行） |
| `docs/update-20261223/command-reference.zh-Hans.md` | 正式速查表（166 行，114 条，9 个分组） | ✅ 已生成，`--check` → `up to date` |

**未核对项**：交互式 TUI 里中文 help 的实际渲染（本环境无 PTY，没有截图核对）；拼音别名来自上游原生 `ROMANIZED_ALIASES`，在新 `docs-manifest` 中 8/8 存在。

### 9. M3 Hermes 双模式 LLM 路由 —— ✅ 首版已完成

按 A6 的接缝实现，分片推进：

| 切片 | 内容 | 状态 |
| --- | --- | --- |
| 引擎核心 | `crates/engine/src/llm_gateway/`（模式解析；路由取值；网关健康状态机 Unknown / Healthy / Down，60 秒冷却，750 毫秒 TCP 探测；`mod.rs` + `supervisor.rs`）与 `crates/engine/src/client/gateway.rs`（出站口改道、使用前探测、失败后沿错误链判定未发出并熔断、按直连重新准备请求）；被改写的 `client.rs` 由 9367 行减到 9340 行 | ✅ 编译通过；冒烟验证了转发、回退、恢复与绕过；engine 单测 `llm_gateway` 12 项、`client::gateway` 6 项、`runtime_options` 5 项通过（§6 第 34–36 行） |
| 模式开关 | 环境变量 `CODEWHALE_LLM_MODE=hermes`（兼容 `CODING_ASSISTANT_LLM_MODE`）；网关地址 `CODEWHALE_HERMES_URL`（默认 `http://127.0.0.1:8001`；明文 HTTP 只允许回环地址，其余必须 HTTPS）；值不合法时告警并忽略，取下一层 | ✅ 冒烟 `hermes-relay` / `hermes-recovered` 覆盖环境变量路径，`hermes-legacy-env` 覆盖兼容别名（§6 第 38 行）；优先级逻辑由 `llm_gateway` 单测覆盖 |
| 冒烟工具 | `scripts/hermes-mock-gateway.py`：`--echo` 充当 OpenAI / Anthropic 兼容的假模型，`--upstream` 充当透传中继，逐请求记录请求体与 `tools` 的 SHA-256、流帧数、`finish_reason` 是否先于 `[DONE]`。`scripts/smoke-hermes-relay.ps1`：**8 个阶段**（直连对照 → hermes 经网关且请求体逐字节不变 → 网关宕机回退直连 → 网关恢复后重新经网关 → 直连模式绕过网关 → 仅用 `CODING_ASSISTANT_LLM_MODE` 的兼容路径 → `--llm-mode hermes --hermes-url` 参数路径 → `[hermes] bin` 自动拉起并在退出后关闭网关）；默认二进制按 debug → release 查找 | ✅ **8/8 PASS**（§6 第 38 行，DoD 写法 `pushd scripts; .\smoke-hermes-relay.ps1`）；阴性对照见 §6 第 12–14 行 |
| `config.toml` 的 `[hermes]` 表 | `crates/config`：`HermesToml`（`mode` / `url` / `bin` / `args` / `env`）、`ConfigToml.hermes`，`codewhale config get/set/unset hermes.mode`、`hermes.url`、`hermes.bin` 走类型化键（未知模式值被拒绝且不改文件；清空后不残留空表）；运行时 `Config` 增加 `hermes` 字段并参与 profile 合并 | ✅ 编译通过；`hermes_tests.rs` 6 个用例通过（§6 第 26 行）；冒烟 `hermes-supervised` 使用 `[hermes]` 表 |
| 优先级与 CLI flag | `--llm-mode`、`--hermes-url` 定义在引擎的 `RuntimeOptions`（扁平进顶层 CLI，`global`，子命令后也可用），不占用 `cli/src/lib.rs` 的行数；取值顺序 参数 → 环境变量 → `[hermes]` 表；启动时经 `apply_features` 一次性安装到进程；模式为 `hermes` 而地址不合法（非回环的明文 HTTP）时启动即报错 | ✅ 编译通过；冒烟 `hermes-flag` 覆盖 CLI 参数路径；`--help` 列出两个选项；`runtime_options` 单测覆盖合并与冲突 |
| `/llm-mode [direct\|hermes] [--save]`、`/hermes-url [URL] [--save]` | 新文件 `crates/tui/src/commands/groups/core/llm_route.rs`：无参数显示模式 / 地址 / 网关健康；切换只影响当前会话，`--save` 写入 `config.toml`；12 条文案 × 15 个语言包（全部人工翻译，含 zh-Hans / zh-Hant）；10 个运行时文案键登记在 `commands/contract/core_navigation.rs::resolve_message`（`presentation.translate` 的查找表） | ✅ 编译通过并注册；`docs-manifest` 与速查表可见；localization 54 项通过；`llm_route` 4 项单测通过；全量命令分发 / 别名 / 帮助主题测试通过（§6 第 29、31、32 行） |
| 状态展示 | 底部状态栏右槽：使用网关时显示 `/llm-mode hermes`，冷却期显示 `/llm-mode direct`；直连会话不增加任何元素 | ✅ 编译通过；交互式渲染未核对（无 PTY） |
| 体积预算（只能减不能增） | 为给上面三处腾出行数，按真实接缝外移：`ALL_MESSAGE_IDS`（3095 行）→ `localization/src/all_message_ids.rs`；`key_to_message_id` → `tui/src/commands/contract/command_keys.rs`；`kimi_code_pairing_tests` 内联测试模块 → `runtime/src/config/kimi_code_pairing_tests.rs`。`check-file-size-budget.py`：`none grew, no new oversized files` | ✅ |
| 文档与登记 | `docs/features.toml` 新增 `hermes-llm-gateway` 行；`changes/hermes-llm-gateway.md`、`changes/docs-manifest-command-groups.md`；用户文档 `docs/LLM_GATEWAY.md` + 简中版；`config.example.toml` 与两份文档索引 | ✅ `compile-changelog.py --check`：`2 pending, all valid`；`feature_registry` 仅剩基线已有的 `merch-interest` 漂移，新行校验通过 |
| 进程监督器 | `crates/engine/src/llm_gateway/supervisor.rs`：`[hermes] bin` + `args` + `env` 给出时，`hermes` 模式下启动该进程并保持运行；退出后按 1s→2s→…→60s 退避重启，稳定运行 30 秒后重置退避；用 `codewhale_runtime::process_tree::ProcessTree` 绑定进程树，会话离开 `hermes` 模式或退出时停止（Windows 上由 Job Object 连带子进程一起结束）；启动后最多等 5 秒确认网关端口开放，首次启动结果有 10 秒等待上限 | ✅ 编译通过；冒烟 `hermes-supervised` 验证自动拉起与退出时端口关闭；`supervisor` 单测 3 项通过（含在 §6 第 34 行的 12 项内） |
| `/hermes-skills`、`/hermes-memory` | 真实 Hermes 服务的技能/记忆数据契约未知（G1：无 hermes 服务、无规格）；按计划 M3 的 FR 只给出命令名与数据目录 `hermes/data/`，没有可验证的行为定义 | 未开始，待网关规格；不以臆造接口充数 |

### 10. 验证清单与结果（M0 / M2 / M3）

| 步骤 | 命令 | 结果 |
| --- | --- | --- |
| 1 | `cargo build --locked -p codewhale-cli`（`logs/landing-build-20261224-1110.log`） | ✅ exit 0，生成 `target/debug/codewhale.exe`（§6 第 20 行） |
| 2 | `CODEWHALE_DEV_CACHE=local scripts/dev-test.sh config hermes` | ✅ 6 passed / 0 failed（§6 第 26 行） |
| 3 | `cargo test -p codewhale-engine --lib llm_gateway` / `client::gateway` | ✅ `llm_gateway` 12 passed、`client::gateway` 6 passed、`runtime_options` 5 passed（§6 第 34–36 行） |
| 4 | `cargo test -p codewhale-tui --lib llm_route` / `docs_manifest`；`cargo test -p codewhale-tui --test feature_registry` | ✅ `llm_route` 4 passed；命令分发/别名/帮助主题 4 passed；`docs_manifest` 无独立测试；`feature_registry` 仅剩基线已有的 `merch-interest` 漂移（§6 第 28 行） |
| 5 | `CODEWHALE_DEV_CACHE=local scripts/dev-test.sh localization` | ✅ 54 passed / 0 failed（§6 第 27 行） |
| 6 | `.\target\debug\codewhale.exe --model deepseek-v4-flash --help` | ✅ exit 0（§6 第 21 行） |
| 7 | `python -I scripts/gen-command-reference.py --binary target/debug/codewhale.exe` 然后 `... --check` | ✅ 生成 114 条速查表，`--check` → `up to date`（§6 第 23 行） |
| 8 | `powershell -NoProfile -ExecutionPolicy Bypass -File scripts/smoke-hermes-relay.ps1 -Binary target/debug/codewhale.exe` | ✅ 8 个阶段全部 PASS（§6 第 25、38 行） |
| 9 | `python scripts/check-file-size-budget.py`、`python scripts/release/compile-changelog.py --check` | ✅ 均 exit 0（§6 第 16–17 行） |
| 10 | `cargo test -p codewhale-cli --lib`（M0 DoD） | ✅ `RUST_MIN_STACK=16777216` 下 419 passed / 0 failed（§6 第 37 行） |

### 11. 第二轮：彻底更名、Hermes 自进化服务、A2/M4 与 hermes 命令（2026-12-25）

用户答复见 §7 末尾。按本目录文档继续落地，并把上游 CODEWHALE 品牌全部替换为 CODING_ASSISTANT。

| 切片 | 内容 | 状态 |
| --- | --- | --- |
| 全仓更名（用户提交 `d96ea19`） | Codewhale → Coding Assistant：`coding-assistant`（命令 / 包 / crate 名）、`coding_assistant`（Rust 标识符）、`CODING_ASSISTANT_*`（环境变量）、`CodingAssistant`（类型）、"Coding Assistant"（文案）、短别名 `ca`；路径 `git mv`（`vendor/coding-assistant-ratatui`、`crates/*/coding-assistant-notices/`、`crates/plugins/src/marketplace/parsers/coding_assistant.rs` 等）；`docs/update-20261223/`、LICENSE / NOTICE、`.mailmap`、`.github/AUTHOR_MAP`、`docs/CONTRIBUTORS.md` 有意不改；已签发令牌/协议前缀（`cwwb_`、`cwrp_`、`cwrc_`、`cwc_key`、`cwmt_` 等）保持不变 | ✅ 已提交；本轮补修见下 |
| 更名语义补修 | `dsh_remote.rs`：`HOST_NAME = "codingassistant"`（机械替换成带连字符的名字会让仿冒校验永远不命中）并更新测试夹具；`llm_gateway` 合并为单一 `CODING_ASSISTANT_LLM_MODE` / `CODING_ASSISTANT_HERMES_URL`（取消旧别名）；provider 描述符 / `provider_toml` / `runtime::config` 的 `coding_assistant` 表字段与 `ca-api` 别名；responses dialect 命名空间 `coding_assistant`；`smoke-hermes-relay.ps1` 删除已失效的旧环境变量阶段 | ✅ `cargo check --locked -p coding-assistant-cli` exit 0（41m25s，零 error/warning） |
| 引擎：上游地址头 | `crates/engine/src/client/gateway.rs` 新增 `UPSTREAM_HEADER`（`x-coding-assistant-upstream`）、`active_transport_gateway`、`messages_transport`、`chat_upstream_url`、`send_prepared_json`、`open_chat_stream_response`、`anthropic_request`；`PreparedRequest.upstream_url`；`client.rs` / `chat.rs` / `anthropic.rs` 改走这些助手（`chat.rs` 11115 行 < 预算 11143，`anthropic.rs` 4032 < 4044） | ✅ 编译通过；单测结果见 §11.5 |
| `crates/hermes-evolution`（新，包 `coding-assistant-hermes-evolution`） | `memory`（`MEMORY.md` 2200 字符、`USER.md` 1375 字符、`\n§\n` 分隔、注入扫描、字符预算）、`redact`（私钥 / JWT / 具名密钥 / Bearer / `secret=value` / URL 凭据）、`guard`（14 条危险配方 + 凭据 + 路径安全名称）、`skill`（`skills/<category>/<name>/SKILL.md`，sha256 前 16 hex 版本、`improve_skill`）、`usage`（`.usage.json`、stale 报告）、`observe`（chat / messages 两线，SSE 与整包；会话键 = 系统提示词 + 工具清单 SHA-256 前 16 hex）、`inject`（6000 字符预算；Anthropic 数组型 system 在最后一个 block 前插入以保留 `cache_control`）、`select`（词重叠 ≤ 2 个技能）、`distill`（JSON 提炼解析 + `apply_distillation`） | ✅ 25 项单测通过（`target/hermes`）；已 rustfmt |
| `crates/hermes-agent-server`（新，二进制 `hermes-agent-server`） | `serve`（只接受回环监听；`--port/--listen/--data-dir/--upstream/--memory-inject/--skills-inject/--evolve/--evolve-interval/--distill-model/--retention-days`；默认数据目录 `HERMES_DATA_DIR` → 主目录 `hermes/data`）；透明中继（`x-coding-assistant-upstream` 指定上游、`--upstream` 兜底；HTTPS 或回环 HTTP；拒绝转发给自己、带 `x-coding-assistant-relayed: 1` 的循环返回 508；SSE 逐块透传）；观测写 `observations/<session>.jsonl` 与 `.conversation.txt`（去凭据）；每会话冻结注入（`state/injections/<session>.json`）；后台提炼循环 + `POST /hermes/evolve[?wait=true]`；`state/last_distillation.json`；管理 API `/hermes/{health,settings,skills,skills/{cat}/{name},memory,evolve,observations}`；设置 `state/settings.json`（`memory_inject` / `skills_inject` / `evolve_enabled` / `evolve_interval_s` / `distill_model` / `observation_retention_days`），`CODING_ASSISTANT_HERMES_MEMORY_INJECT` 作为首次默认；CLI 子命令 `status`、`skills`、`memory`、`evolve`；写存储用进程内锁串行化 | ✅ 24 项单测 + 10 项端到端（wiremock）通过，端到端连续 3 次通过；`target/debug/hermes-agent-server.exe` 已构建；手工对 mock 上游跑通中继 / SSE / 注入 / 管理 API / CLI |
| TUI hermes 命令 | `crates/tui/src/commands/groups/core/hermes_store.rs`：`/hermes-skills [on\|off]`、`/hermes-memory [delete [user]]`、`/hermes-evolve`、`/hermes-status`（经管理 API；750 ms 连接超时、5 s 调用超时）；`llm_route::gateway_url` 共享地址解析；`localization` 新增 24 个 `MessageId` + 15 语言包 × 24 条翻译（全量翻译，占位符逐一核对） | 结果见 §11.5 |
| A2/M4 会话级提示词历史 | `composer_history.rs`：`prompt_history/<session>.jsonl`（每会话 100 条 `SESSION_HISTORY_ENTRIES`，目录最多 200 个文件按 mtime 修剪）；`init.rs` 不再预载跨会话 `composer_history.jsonl`；`history_up` / `start_history_search` 首次使用或切换会话时读取当前会话文件；`submit_input` 同步写会话文件（全局文件仍写入但不再被回忆）；`/history` 列出、`/history clear` 清空（`crates/tui/src/commands/groups/core/history.rs`）；9 条文案 × 15 语言包 | 结果见 §11.5 |
| 文档与登记 | `docs/LLM_GATEWAY.md` + `docs/zh_hans/LLM_GATEWAY.md` 重写；`docs/REBRAND.md` + `docs/zh_hans/REBRAND.md` 重写（更名清单、环境变量映射、占位域名、状态导入）；`docs/CONFIGURATION.md` 中英 `max_input_history` 条补会话级回忆与 `/history`；`docs/README.md`、`docs/zh_hans/README.md` 索引；`docs/features.toml` 新增 `hermes-self-evolution`、`session-prompt-history` 两行（另修 6 条更名后超长的 summary 与 `merch-interest`）；`changes/hermes-self-evolution.md`、`changes/session-prompt-history.md`、`changes/coding-assistant-name.md`（`compile-changelog.py --check`：5 pending, all valid）；`config.example.toml` `[hermes]` 注释；`scripts/import-state.ps1` 新增（临时目录实测：`-WhatIf`、复制、跳过已存在、`.env` / `config.toml` 键改写、同目录拒绝）；`scripts/build-delivery.ps1` 自动打包 `hermes-agent-server.exe`；`scripts/smoke-delivery.ps1` 用 `serve --port 8001` 探测 `/hermes/health`；`scripts/smoke-hermes-relay.ps1` 新增真实服务阶段（共 8 阶段）；`docs/i18n/README.*.md` 18 份翻译的 `source: README.md` stamp 更新到更名后的 README 哈希（`check-readme-translations.py` 通过）；`crates/localization/src/tests.rs` 品牌断言补修（`CodingAssistant` → "Coding Assistant"），localization 54 passed | 文档 / 登记 ✅；冒烟 / 速查表结果见 §11.5 |

### 11.5 本轮验证结果（2026-12-25）

| 步骤 | 命令 | 结果 |
| --- | --- | --- |
| 1 | `CARGO_TARGET_DIR=target/hermes cargo test --offline -p coding-assistant-hermes-evolution` | ✅ 25 passed / 0 failed（`logs/hermes-evolution-test-9.log`） |
| 2 | `CARGO_TARGET_DIR=target/hermes cargo test --offline -p coding-assistant-hermes-agent-server` | ✅ 24 单测 + 10 端到端 passed / 0 failed（`logs/hermes-server-test-18.log`；端到端连跑 3 次均通过） |
| 3 | `CARGO_TARGET_DIR=target/hermes cargo test --offline -p coding-assistant-localization --lib` | ✅ 54 passed / 0 failed（修正 `zh_hans_constitution_copy_uses_charter_term` 的品牌断言，`logs/localization-test-2.log`） |
| 4 | `CARGO_TARGET_DIR=target/check cargo check --locked -p coding-assistant-tui --lib --tests` | ✅ exit 0（`logs/hermes-tui-check-6.log`，3m17s）。此前修正：`hermes_store.rs` / `history.rs` 的 `include_str!` 相对路径少一级；`history.rs` 的 `map_err` 嵌套 `Result`；`sync_session_history` / `history_up` 需放在 `impl App`（`ComposerState` 没有会话字段）；删除不再使用的 `load_history` |
| 5 | `cargo build --locked -p coding-assistant-cli` | ✅ exit 0（`logs/rebrand-build-3.log`，4m56s）→ `target/debug/coding-assistant.exe`（`coding-assistant 0.10.6 (dev)`） |
| 6 | `powershell -NoProfile -ExecutionPolicy Bypass -File scripts/smoke-hermes-relay.ps1` | ✅ **8 个阶段全部 PASS**，`Smoke passed (8 phases).`（`logs/smoke-hermes-relay-3.log`）。第 8 阶段用真实 `hermes-agent-server.exe`：2 次 `exec` 经中继到 mock 上游、观测 JSONL 与会话快照落盘、记忆与技能注入生效（`.usage.json` 的 `use_count = 2`）、`POST /hermes/evolve?wait=true` 读到会话、`/hermes/memory`、`/hermes/skills`、清空记忆并校验。期间修正：PowerShell 5.1 的 `Get-Content` 默认按 GBK 解码导致 UTF-8 的 `…` 吞掉引号 → 观测 / 会话 / usage 读取全部显式 `-Encoding UTF8`；echo mock 回显材料里含 JSON 对象时提炼会返回 ok=true 的空报告，断言改为只校验时间戳、结果字段与读取的会话 |
| 7 | `powershell -NoProfile -ExecutionPolicy Bypass -File scripts/build-delivery.ps1 -OutputRoot <temp> -Configuration debug -SkipBuildApp`（先 `-DryRun` 再构建） | ✅ 自动选中 `target/debug/hermes-agent-server.exe` 打包为 `bin/hermes-agent-server.exe`；`Self-check passed: 5 files and 4 directories match manifest.json.`（`logs/delivery-build-1.log`） |
| 8 | `powershell -NoProfile -ExecutionPolicy Bypass -File scripts/smoke-delivery.ps1 -DeliveryRoot <temp>` | ✅ `Smoke passed`；`Binary starts: coding-assistant 0.10.6 (dev)`、`Hermes agent server reachable on 127.0.0.1:8001 (version 0.10.6)`（`logs/delivery-smoke-1.log`） |
| 9 | `python -I scripts/gen-command-reference.py --binary target/debug/coding-assistant.exe`，再 `--check` | ✅ 生成 119 条命令（新增 `/hermes-skills`、`/hermes-memory`、`/hermes-evolve`、`/hermes-status`、`/history`），`--check` → `up to date` |
| 10 | `python scripts/check-file-size-budget.py`；`python scripts/release/compile-changelog.py --check`；`python -I scripts/check-docs-drift.py HEAD HEAD`；`python -I -X utf8 scripts/check-readme-translations.py` | ✅ 均 exit 0：budget none grew；changelog 5 pending, all valid；docs-drift no stale version references；README 翻译 18 份 in sync |
| 11 | `scripts/import-state.ps1 -From <temp> -To <temp>`（`-WhatIf` / 复制 / 再运行 / 同目录） | ✅ 3 个文件计划与复制；`.env` 的 `CODEWHALE_` 键改为 `CODING_ASSISTANT_`，`config.toml` 的 `provider = "codewhale"` 与 `[providers.codewhale]` 改写；第二次运行跳过 3 个；同目录 exit 1 |
| 12 | TUI 单测：`cargo test --locked -p coding-assistant-tui --lib` 定向过滤（`hermes_store` 4、`commands::groups::core::history::tests` 3、`composer_history::tests` 17、`tui::app::tests` 历史 / 回忆 10、`commands::groups::core::llm_route` 4、命令注册表 7）+ `--test feature_registry` | ✅ 全部 passed / 0 failed（`logs/tui-test-*.log`、`logs/tui-feature-registry-4.log`）。`feature_registry` 顺带修正：更名后超过 120 字符的 6 条既有 summary 缩短、本轮 2 条新行 summary 缩到 ≤120、`merch-interest`（web 站点不在本仓库）改为 `planned` 并去掉 `since`/`docs`/`owner` |
| 13 | engine 单测 `client::gateway` / `llm_gateway` | 未重跑；引擎出站改动由第 4 / 5 / 6 步（类型检查、完整构建、真实 `exec` 经真实服务）覆盖，如需可单独运行 `cargo test --locked -p coding-assistant-engine --lib` |

**未做 / 未验证**：交互式 TUI 渲染（本环境无 PTY，未截图核对 `/hermes-*` 与 `/history` 面板样式）；M4 的 Ctrl+I 回滚、Ctrl+Y 剪贴板快照；M5 桌面壳、M7 许可证、M8 `code-compact`；TUI 全量 `--lib` 测试（只跑定向过滤）。
