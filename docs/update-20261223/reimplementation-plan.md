# auto-sphere-coding-assistant-app 独立演进内容重新实现研发计划
> - **场景**：在一台无访问 `auto-sphere-coding-assistant-app`（fork 代码）权限的新电脑上，仅以 `Codewhale-main`（**v0.10.6**，46 crate 工作区，MSRV 1.98 / toolchain 1.100.0；即本仓库 `hello-coding-assistant` 所含快照，其中已移除 `web/`）为基线，重新实现 fork 的独立演进内容。
> - **原则**：功能对等（feature parity），非代码对等（not file parity）；**GAP-DRIVEN**：先验证上游原生能力，只补缺口；不迁移 fork 代码与密钥（对许可证私钥做 clean-room 重新生成）。
> - **前置文档**：`docs/update-20261223/independent-evolution-list-vs-codewhale.md`（fork 演进事实清单，本计划依据 A‑N 分项逐条映射）。
> - 日期：2026‑12‑23（本工作区已核实：`hermes-agent-rust-app` / `evolver-engine-rust` / `auto-sphere-coding-assistant-app-language-patches` 均存在；新机需按 §1.2 环境决策门确认）。
> - 工作量口径：人日（1 人协作估算），里程碑 P0/P1/P2 可独立交付、逐级验收。

---

## 0. 演进清单文档需要做的调整（回答“文档还需要调整什么”）
`independent-evolution-list-vs-codewhale.md` 是**事实记录型**文档（引用 fork 仓库内部证据路径），不能直接作为新机复刻规格。落地复刻前需做以下调整：

### 0.1 调整项｜原因｜本计划的承接
1. **增补 0.10.6 基线能力盘点表**：该项标注上游 0.10.6 已有/部分/缺失（✅/⚠️/❌），并给出上游证据路径；复刻基线是 0.10.6，不是 fork 的 ~0.8.67；
   许多 fork 演进项上游已原生存在（如 composer-history、runtime、web、constitution、fleet/workflow 命令）｜§2 映射表、§3 决策
2. **移除 fork 内部文件的证据依赖**：改为“功能规格 + 验收标准 + 新机可执行 DoD”；新机无法访问 fork 仓库，`tui/src/hermes_supervisor.rs` 等路径不可用；每个里程碑的 DoD 命令｜§4 各里程碑的 DoD
3. **新增版本快照与预期映射表**：fork 0.8.67 单独快照 + 复刻 0.10.6 多 crate 架构选择（单 crate 收取、workflow-js 换 workflow-py 属于工程选择而非“功能”）；
   复刻时不必复刻 fork，按 0.10.6 原生架构适配；避免把 fork 的架构偏好当成缺口重造轮子｜§1 总原则 + §2 标记 SKIP
4. **新增外部依赖决策门**：`hermes-agent-rust-app` / `evolver-engine-rust` / `language-patches` 仓库是否可取，直接决定 Hermes 支持与 i18n 子集的做法；新机环境未知；依赖未确认时必须降级｜§1.2 决策门 G0–G3
5. **新增许可与密钥生成说明**：fork 的许可证机制/公钥不得迁移（clean‑room），新机必须重新生成密钥对并维护 key‑rev 轮换、私钥处理权限体系约束｜§5 R4
6. **明确“证据链验收（M1/M2）”**：fork 文档中的若干能力断言（wake、45s 快照、Ctrl+Y 热键、TUI zh‑Hans 全集）在上游 0.10.6 的现状未逐一核实，必须先 spike 验证再评估开发量｜上游 0.10.6 晚于 fork 点，天然已包含一部分 fork 功能，重复实现 = 浪费；M1/M2 的验证任务
7. **新增可执行验收资产**（命令清单 / 冒烟脚本 / 验收记录表模板）：文档级验收无法在无 fork 环境执行｜§4 DoD + §6 交付物

> 本文件附上上述调整的**落地产物**；建议后续将 §2 映射表回写演进清单文档形成可维护的“复刻规格”。

---

## 1. 前提、总原则与环境决策门
### 1.1 总原则（复刻红线）
1. **复用优先**：凡上游 0.10.6 已满足需求的能力，一律 `VERIFY‑CONFIGURE` 或 `ADAPT`，不重新编写。
2. **特征对等**：以“用户可见行为 + 接口契约”为验收基准（命令存在、路径布局、输出格式、冒烟脚本通过），不以“文件相同”为基准。
3. **架构上限**：保持 46 crate 多包结构与 `crates/app-server`、`crates/runtime` 等原生边界；不执行 fork 的“单 crate 收取”与 `backend/` 目录重组（A1/A2 标记 SKIP）。
4. **Clean‑room 命题**：许可证/反逆向实现为全新代码；新生成密钥；不得参考 fork 仓库对应实现（fork 仓库本身不可访问，天然满足）。
5. **渐进交付**：P0（核心）→ P1（形态）→ P2（加固）。每项可执行 DoD，全部验收可回滚（git tag + feature flag）。

### 1.2 环境决策门（新机首次执行）
| 门 | 检查 | 结果分支 |
| ---- | ---- | ---- |
| G0 | `cargo build -p codewhale-cli`（或 workspace 默认成员）在 toolchain 1.100.0 下通过 | 否 → 先修工具链/依赖（MSRV 1.98、Node、rust 版本），再继续 |
| G1 | `hermes` 网关（本地 `127.0.0.1:8001` OpenAI/Anthropic 兼容网关）与 `evolver-engine-rust` 是否可获取 | 有 → Hermes 全量基线（M3）；无 → `direct-only`：用本地 mock 网关（OpenAI 协议 mock server）完成 M3 的路由层/面板/命令全量 |
| G2 | 语言包：`zh-Hans/zh-Hant/ja/pt-BR/es-419/vi` 子集包是否可获取（上游 `crates/localization/locales/` 已原生含这 6 种语言，此处指 fork 的差异补丁） | 有 → 直接复用为 i18n 子集；无 → 以上游语言包为底自建 zh-Hans 差异补齐（M2 工作量 +50%） |
| G3 | 桌面构建环境：Windows WebView2 / Linux WebKitGTK / macOS WebView + rustc 目标 | 不全 → M5 桌面壳降级为“仅后端 HTTP 形态”验证，桌面壳延后 |

**决策门结果**（2026-12-24，本机 hello-coding-assistant；依据见 [落地日志](reimplementation-log.md)）

| 门 | 结果 | 采取的分支 |
| --- | --- | --- |
| G0 | ✅ 通过：release（2026-12-23）与 debug（2026-12-24）构建均成功，`cargo test -p codewhale-cli --lib` 419 passed | — |
| G1 | **无**：`http://127.0.0.1:8001` 不通；本机无 `hermes-agent-rust-app` / `evolver-engine-rust` | `direct-only`：M3 用本地 mock 网关完成路由层/面板/命令全量 |
| G2 | **不适用**：上游 `crates/localization/locales/` 原生含 15 种语言包 | 复用上游语言包，只补差异 |
| G3 | **不全**：rustc 目标与 WebView2 运行时 ✅，Tauri CLI ❌ | M5 桌面壳延后，先做“仅后端 HTTP 形态” |

---
## 2. 基线能力盘点与复刻映射表（核心交付物）
> ✅ 上游 0.10.6 原生已有（证据列出）； ⚠️ 部分验证； ❌ 缺失需新建
> 行动：`SKIP`（不复刻架构/已满足）｜`VERIFY-CONFIGURE`（验证原生行为，仅补配置差异）｜`ADAPT`（在原生基础上改造）｜`BUILD`（全新实现）｜`EVALUATE`（P2 评估性取舍）

| ID | fork 演进项（见演进清单） | 上游 0.10.6 现状与证据 | 复刻行动｜优先级 |
|---|---|---|---|
| A1/A2 | workspace 单 crate 收取、TUI 改名 AutoSphere-Desktop | ❌ 上游维持 46 crates：`crates/tui` 仅承担 UI，engine 在 `crates/engine`、`crates/runtime` | `SKIP`（架构选择不复刻；产品别名另定）｜— |
| A3 | backend 10 crate 拆分 | ✅ 上游维持 46 crates，对应 crate 均已存在（`crates/` 下的 `build-support`、`config`、`execpolicy`、`protocol`、`release`、`secrets`、`tools`、`workflow`、`workflow-py`；仅 `code-compact` 缺） | `VERIFY-CONFIGURE`：沿用上游 crate 即为对等｜P0 |
| A4 | toolchain、MSRV、Rust 版本 | ✅ 上游固定 1.100.0（`rust-toolchain.toml`，含 rustfmt/clippy；MSRV 1.98） | `VERIFY-CONFIGURE`（跟随上游，不另定 toolchain/MSRV）｜P0 |
| B | Hermes 网关、双模式 LLM 路由、supervisor、记忆、bin 随包交付 | ❌ 上游无 Hermes 网关/双模式路由代码（仅 3 处源码注释/RFC 提及 Hermes Agent 作参考） | `BUILD`（按 G1 门接入）｜P0 |
| C | 桌面端 Tauri 2.x（tray/通知/单窗口/状态渲染） | ❌ 上游仓库无桌面壳源码（Codewhale Desktop 为单独分发产物）；有 `crates/app-server` 的 HTTP/WS 契约可复用 | `BUILD` 独立 workspace，复用上游 `app-server` 的 HTTP/WS 契约｜P1 |
| D | 前端 web / codewhale.net 社区站 | ✅ 上游有 `crates/app-server`（`src/runtime_api/` + `src/runtime_web/` 浏览器端入口）；注：Codewhale-main 的 `web/`（Next.js 社区站）在本仓库已移除 | `ADAPT`：优先使用/美化上游 runtime web｜P1 |
| E | 许可证体系、RSA-PSS、证书、签名 | ❌ 上游无原生许可证方案 | `BUILD` + clean-room + 新生成密钥对 + key-id 独立轮换｜P2 + P1（商业化先行） |
| F | 一键交付流水线（PowerShell、manifest、SHA256、脚本） | ❌ 上游 `scripts/` 以 Python/Shell 为主（67 py / 65 sh，另有 8 个安装/发布用 `.ps1`），无一键交付流水线 | `BUILD`：新 PowerShell、产物自检、冒烟｜P1 |
| G | 提示词历史、会话快照、`composer_history`、`composer_stash` | ✅ 上游 `crates/tui/src/composer_history.rs` 已存在 | `VERIFY-CONFIGURE`：对照 fork FR（docs/13‑15）｜P0 |
| H | 运行时自愈、45s 快照、wake、Ctrl+I 回滚 / Ctrl+Y 剪贴板热键、TUI zh-Hans 全集 | ⚠️ 上游 `launch_resume.rs`、`session_control_acceptance.rs`、session-export、卡死检测/唤醒需要验证 | `VERIFY-CONFIGURE` + spike 后补缺（唤醒命令/引擎重连缺失则 `BUILD`）｜P1 |
| I | 命令体系（约 80 条、中文别名） | ✅ 上游命令组结构：`crates/tui/src/commands/` 下的 `groups/`、`traits.rs`、`user_commands.rs`、`user_registry.rs`；`constitution/fleet/workflow/mcp/debug/session_export` 等已存在；拼音别名上游已原生具备（`crates/tui/src/tui/views/help.rs` 的 `ROMANIZED_ALIASES`，如 `/agent`=`daili`、`/compact`=`yasuo`、`/jobs`=`zuoye`） | `VERIFY-CONFIGURE`：对照 fork 命令表只补缺失别名；新增中文速查表生成脚本｜P0 |
| J | i18n 本地化、7 语言子集、`/translate`、`/language` | ⚠️ 上游 `crates/localization/locales/` 已含 15 种语言包（含 zh-Hans/zh-Hant/ja/pt-BR/es-419/vi/fr）及 `scripts/check-tui-locale-parity.py`；`/translate` 已有（`commands/groups/core/translate.rs`）；`/language` 命令上游无（语言经配置项 `locale` 设定） | `VERIFY-CONFIGURE`：复用上游语言包与 `/translate`，核对 zh-Hans 覆盖；`/language` 命令态切换按需 `ADAPT`｜P1 |
| K | 国产 Provider、bailian、zhiru、token-plan、缓存命中率、路由预算 | ✅ `config.example.toml` 已含 deepseek-v4-flash（含 `deepseek-v4-flash-0731`）、GLM-5.3/5.4、`modelstudio-token-plan` / `modelstudio-coding-plan`（即百炼 Bailian / Model Studio）、`zai`（Z.ai / BigModel Coding Plan，可对应 fork 的 `zhiru`）、stepfun、moonshot；`route_budget.rs`、`prefix_cache.rs` 已有；`/cost` `/balance` `/tokens` `/cache` 命令上游均已有（`crates/commands/src/debug/`） | `VERIFY-CONFIGURE`：无需动工（M1 实测确认，见 [baseline-status.md](baseline-status.md)）｜P0 |
| L | 工作流 workflow-js（quickjs 沙箱） | ✅ 上游 workflow-py（Python 沙箱）原生已有 | `SKIP`：默认跟随上游 workflow-py；仅当 JS 脚本工作流为硬需求时 `EVALUATE`，移植 quickjs 引擎（P2，独立选项；上游 workspace 已依赖 `rquickjs`）｜— |
| M | 上下文压缩、`code-compact`、提示词压缩摘要持久化 | ⚠️ 上游无 `code-compact` crate（提示词注入部分缺失）；已有 `crates/engine/src/compaction.rs`、`crates/runtime/src/context_budget.rs` 与 `/compact` 命令（`commands/groups/session/compact.rs`） | `BUILD`（P2）：新小 crate（纯提示词注入）；上游已有 `/compact`，仅补“强度/护栏”注入功能｜P2 |
| N | 多智能体 / 自动化（automation、fleet、slop_ledger、scorecard） | ✅ 上游原生 `sub-agents/Fleet/workflow/task/agent_profiles`（`crates/tui/src/agent_profiles.rs`） | `VERIFY-CONFIGURE`，确认子代理上限、plan、接管状态面板｜P1 |
| O（清单 D·移动端） | `runtime_mobile.html` 移动端页面、`remote_setup`、OAuth2、二维码 | ✅ 上游 `crates/app-server/src/runtime_mobile.html`、`crates/app-server/src/remote_setup/`，`qrcode`（app-server）/`oauth2`（engine）依赖均在 | `SKIP`｜— |
| P（清单 E/F 的验收脚本） | 打包、交付、许可证、E2E 验收脚本 | ❌ 上游无 ConPTY PowerShell/Python 验证脚本 | `BUILD`（P1，随 E/F/G 一起）｜P1 |
| R（清单 D·管理面板占位） | admin / 管理面板占位 | — | `SKIP`（或 P3 复用前端 feature 目录）｜— |
| S（清单 K 的成本命令） | `/cost` `/balance` `/tokens` `/cache`（前缀缓存统计、pricing） | ✅ 四个命令均已有：`/cost [details]`、`/balance`、`/tokens`、`/cache [count|calls|inspect|stats|zones|warmup]`（`codewhale docs-manifest` 实测） | `SKIP`｜— |

---

## 3. 复刻范围与优先级决策表
| 优先级 | 范围 | 预估工作量 | 交付含义 |
| ---- | ---- | ---- | ---- |
| **P0 核心能力** | M0 基线构建 + M1 上游能力验证 + M2 中文体验（别名/i18n 子集/命令表） + M3 Hermes 双模式（受 G1） | 约 3–4 周（15–20 人日；K 经 M1 核实无需动工、别名上游已有，实际工作量低于此数） | 可日常使用的“直连模式”版本 + Hermes 路由骨架 |
| **P1 产品形态** | M4 提示词历史补齐 + M5 桌面壳（G3 门控）、前端适配（D） + M6 打包流水线（F）+ ConPTY/冒烟 | 约 4–5 周（20–25 人日） | 可打包交付的 TUI+桌面+网页形态 |
| **P2 加固深化** | M7 许可证体系（E，clean-room 授权）+ M8 code-compact + workflow-js 评估 | 约 2–3 周（10–15 人日） | 商业化加固与工程深化 |

> 决策规则：P1 桌面壳若 G3 阻断，P1 余项（打包/冒烟/提示词历史）不阻塞；P2 的 workflow-js 移植默认不做（L 行 SKIP），除非商业需求明确“JS 脚本”工作流。

## 4. 里程碑 WBS 与 DoD（新机可执行验收）
### M0：基线构建与冒烟（0.5 周）
**任务**：`rustup toolchain install 1.100.0`（或读上游 `rust-toolchain.toml`） + `cargo build` + `cargo test -p codewhale-cli --lib`（取上游最小子集）；确认 CLI 可启动、`/model` 可列模型。
**DoD**（PowerShell）：
```powershell
cargo build 2>&1 | Select-Object -Last 3 # 无 error
cargo test --workspace --no-fail-fast 2>&1 | Select-String "test result: FAILED" # 0 失败（或记录基线失败集）
.\target\debug\codewhale.exe --model deepseek-v4-flash --help # 可执行（包名 codewhale-cli，二进制名 codewhale）
```

### M1：上游能力验证（spike，1 周）
**任务**：按 §2 表格逐项运行“验证脚本”，输出 `baseline-status.xlsx/md`（每项 ✅/⚠️/❌ + 证据 + 是否需要动工）：
- G：`composer_history` 的存储布局/快照链
- 对照 fork FR 差异清单
- H：wake、45s 快照、离线队列现状
- I：现有命令清单 vs fork 命令清单（别名层、缺失命令）
- J：`check-tui-locale-parity.py` 跑一遍，确认 TUI 语言切换与 zh-Hans 覆盖
- K：模型注册表里面 bailian 是否可挂、确认 OpenAI-compatible provider 直接配置
- L/N：workflow/Fleet/mobile 链路确认

**DoD**：`docs/update-20261223/baseline-status.md` 产出，且每项注明“是否动工”；不动工项被 P0-P2 计划引用为 SKIP 证据。

### M2：中文体验与命令体系（1–1.5 周）

任务：核对并补齐拼音别名（上游 `crates/tui/src/commands/user_registry.rs`、`traits.rs` 已有别名机制，对照 fork 命令表只补缺失项）；中文命令表生成脚本（对照 fork `gen-command-reference.py` 的功能规格重写）；zh-Hans 语言包（门 G2）；`/translate` 上游已有（`commands/groups/core/translate.rs`），仅核对行为差异。
DoD：`/agent`（别名 `/daili`）、`/compact`（别名 `/yasuo`）、`/stats` 等别名可用；`help` 中文说明可见；`scripts/gen-command-reference.py` 生成的中文表与命令注册表一致（diff 为空）。

### M3：Hermes 双模式 LLM 路由（1–2 周，受 G1）

任务（feature flag `llm.mode`，默认 `direct`）：

1. 网关 client：OpenAI 协议透传（请求/流式 SSE、chunk 转发、`[DONE]` 顺序保持） + Anthropic 协议（复用上游 conformance SSE fixtures 做兼容校验测试）；
2. 路由层：`direct/hermes` 开关、URL 可配置（默认 `http://127.0.0.1:8001`）、失败自动切回 `direct`（FR-8）、状态在 header/footer 展示；
3. 监督器：进程启停（`bin` / `env`）、重启/退出兜底（基于 `tokio::process` 自建 watchdog：异常退出按指数退避重启）；
4. 命令与持久化：`/llm-mode [direct|hermes] [--save]`、`env CODING_ASSISTANT_LLM_MODE`、`/hermes-url`、`/hermes-skills [on|off]`、`/hermes-memory [delete]`（数据目录 `hermes/data/`）；
5. 记忆注入插件：可选注入本链路到系统提示词（`env CODING_ASSISTANT_HERMES_MEMORY_INJECT`，默认关）。

DoD（无 hermes 时 mock 网关可跑）

```
# mock openai 兼容 server（可写 echo server）
pushd ./scripts; .\smoke-hermes-relay.ps1
$env:CODING_ASSISTANT_LLM_MODE="hermes"; .\target\debug\codewhale.exe --llm-mode hermes
# 面板显示 hermes 模式
```

### M4：提示词历史类补齐（0.5–1 周）

任务：基于 M1 验证结果，仅实现 fork FR 中上游缺失部分（会话隔离 `jsonl` 布局、每会话 100 条修剪、Ctrl+I 回滚、Ctrl+Y 剪贴板、`/history` 面板与清空）；配套 `verify-delivery-contract.py`（按功能规格重写）。
DoD：提交一条消息后 `data/prompt_history/*.jsonl` 落盘；可回滚；Ctrl+Y 剪贴板内容正确；`python scripts/verify-delivery-contract.py <delivery>` 通过。

### M5：桌面壳 + 前端适配（1.5–2 周，受 G3）

任务：Tauri 2 独立 workspace（single-instance/window-state）；shell 内监管后端进程（health-probe/端口重试/`serve --http` 自动/双锁）；端口优先复用 `runtime-api`，功能仅依赖 `runtime-api` / `runtime-chat-relay` 契约。
DoD：桌面启动 → 自动拉起后端 → 网页/桌面内会话可完成一轮问答；关闭壳 → 后端进程回收；窗口位置/尺寸恢复（window-state）。

### M6：打包流水线 + 冒烟（1–1.5 周）

任务：`build-delivery.ps1`（交付规格：exe + `hermes-agent-server`（`.bin`）+ config/env 模板 + data/logs 骨架 + `manifest.json` / SHA256 + USAGE + 产物自检 + 增量保留用户数据）；支持 `-DryRun` 演练（只打印计划、不产出产物）；若 M5 落地则包含 `desktop`；打包期间可选 `-isLicensedDuringPackaging`（依赖 M7）。

DoD：

```
pushd ./scripts; .\build-delivery.ps1 -OutputRoot delivery -DryRun
# exit 0，且自检通过
pushd ./scripts; .\smoke-delivery.ps1 -DeliveryRoot delivery
# Smoke passed
```

### M7：许可证与反逆向（1–1.5 周，可与 M6 并行）

任务（clean‑room：全新密钥对/签名逻辑）：RSA‑PSS 信封 + AES‑GCM 字段加密（start/累计用量/时长/升级）、时钟偏移容忍、MAC 绑定、Windows 注册表存储；签发/校验工具（`license-issue.ps1` 等价物、`verify-license-contract.py` 等价物、`smoke-license-flow.ps1` 等价物）；打包期 `-isLicensedDuringPackaging` + `-LicensePrivateKeyPath` / `-LicenseStartTimestampSeconds` / `-LicenseEndMac` / `-LicensePublicKeyId` 等参数。

DoD：`smoke-license-flow.ps1` 输出 `Smoke passed`；签发‑替换‑校验三角可用（替换密钥必须报错）；`desktop` 壳无合法许可时拒绝自动启动（授权为硬门）。

### M8：工程深化（P2，可并行）
任务：`code-compact` crate（压缩阶梯/强度/安全护栏/提示词注入，按功能规格重写） + `/compact` 路线（纯提示词注入）；workflow-js 移植评估（输出评估报告，默认不实施）。
DoD：`/compact` 会话内可用且上下文压缩后 token 变化可见。（原“`/cache` 展示前缀缓存命中率”已由上游原生满足，见 S 行。）

---
## 5. 风险登记册
| ID | 风险 | 影响 | 缓解 |
| ---- | ---- | ---- | ---- |
| R1 | 上游 0.10.6 与 fork 基线（0.8.67）行为差异导致 FR 解读偏差 | 范围膨胀/返工 | M1 验证先行；以 0.10.6 实际行为为准修订 FR |
| R2 | `hermes-agent-rust-app` / `evolver-engine-rust` 仓库不可获取 | Hermes 支柱无法填满 | 降级 direct + mock 网关完成骨架；文档注明“网关可用后启用 passthrough” |
| R3 | `zh-Hans/zh-Hant` 全量包与 `language-patches` 不可获取 | 中文不完整 | 以上游 `crates/localization/locales/` 语言包为底自建差异包（P0 核心命令 → P1 全量；`scripts/check-tui-locale-parity.py` 兜底） |
| R4 | 许可证体系（私钥管理、clean‑room 边界） | 授权体系失效/法务风险 | 私钥不进入仓库与构建镜像；key‑id 轮换策略；评审 §0 调整项 5（许可与密钥生成说明） |
| R5 | 桌面环境（WebView2 / WebKitGTK） | 交付“后端 HTTP 形态” | `runtime-web` 桌面壳后置 |
| R6 | workflow-js 需求谈判 | 自研/取舍 | 默认 SKIP（跟随 workflow-py）；仅需求稳定时 EVALUATE |
| R7 | ConPTY 平台限制（2026 WIN 工具差异） | 验证脚本不稳定 | 脚本按平台分支 + 超时保护（fork `docs/15` 风险登记册已做的边界） |
| R8 | 工作量膨胀（跨 P0–P2 三级 + 外部依赖） | 延期 | 按依赖链拆分为可独立交付的里程碑；P0 完成即有价值 |
| R9 | 上游持续演进导致基线漂移、复刻目标漂移 | 频繁基线同步 | 锁定基线 `commit`（git tag `reimpl-baseline`）后再开发 |
| R10 | 前端 Xterm 与 agent 协议字段耦合 | 前端返工 | 前端仅依赖 `runtime-api` 契约；契约变更尽量本地化 schema |

---
## 6. 交付物与溯源
- 交付物：`baseline-status.md`（M1） + P0–P2 各里程碑 DoD 记录 + `docs/update-20261223/reimplementation-log.md`（每周更新：已完成/验收结果/调整）；打包产物 + `manifest` + USAGE + 验收记录表（§2 映射表 + PASS/FAIL 列）。
- 溯源：每里程碑输出对应 feature flag（`llm.mode`、`license.enabled`、`compact.mode`、`frontend.web`）；M4 数据目录可整体删除重建（无迁移）。

## 7. 开始执行（第一天 Checklist）
1. 复查本计划 + G0–G3 环境决策门结果（填表）
2. 拉取 `Codewhale-main` 并 `git tag reimpl-baseline`
3. `rustup` 对齐 1.100.0，执行 M0 DoD
4. 建 `docs/update-20261223/reimplementation-log.md`，按周记录
5. 启动 M1 spike，产出 `baseline-status.md`（只输出验证结论与“是否动工”；不动工项直接引用为 SKIP 证据）

> 关联文档：`independent-evolution-list-vs-codewhale.md`（演进事实）、`docs/README.md` 与 `docs/05-15-*.md`（fork 方需求/设计参考、按功能规格引用）、上游 `scripts/`（已存在同类脚本则优先复用）。

---

## 8. 落地进展（hello-coding-assistant）

本表是**唯一权威的进度状态**；带日期的过程、验证证据与调整决策记在 [reimplementation-log.md](reimplementation-log.md)，M1 逐项验证结论在 [baseline-status.md](baseline-status.md)。
基线：git tag `reimpl-baseline` → `16ca03f`。

| 里程碑 | 状态 | 说明 |
| --- | --- | --- |
| 决策门 G0–G3 | ✅ 已判定 | 见 §1.2 “决策门结果”；G0 的 debug 构建并入 M0 |
| M0 基线构建与冒烟 | ✅ 已完成 | debug 构建 ✅（2026-12-24 11:10，`codewhale 0.10.6 (16ca03f528e6)`）；`--model deepseek-v4-flash --help` exit 0 ✅；`cargo test -p codewhale-cli --lib` → `RUST_MIN_STACK=16777216` 下 419 passed / 0 failed ✅（不带该变量 debug 会栈溢出，属仓库既有约束） |
| M1 上游能力验证 | ✅ 已完成 | [baseline-status.md](baseline-status.md)：静态核对 + release / debug 二进制动态核对（release 112 条命令；debug 现为 114 条）；据此修正了 K、S、I、H、G 五行的动工结论 |
| M2 中文体验与命令体系 | ✅ 首版已完成 | 拼音别名上游已有并实测 8/8；`CommandGroup::id()` 与 `docs-manifest` 新字段已编译并通过实测（114 条命令，均含 `description_key` 与 `group`）；`scripts/gen-command-reference.py` 生成 `command-reference.zh-Hans.md` 且 `--check` 通过。交互式 TUI 里中文 help 的渲染未截图核对（无 PTY 环境），见[日志](reimplementation-log.md)第 8 节 |
| M3 Hermes 双模式 LLM 路由 | ✅ 首版已完成（mock 网关 + 真实服务） | G1 降级分支：`direct` + mock 网关。引擎、TUI 命令、15 语言包、文档与登记均已编译；**8 阶段冒烟全部 PASS**（DoD 写法 `pushd scripts; .\smoke-hermes-relay.ps1`：直连 / 经网关逐字节转发 / 宕机回退 / 恢复 / 直连绕过 / `CODING_ASSISTANT_LLM_MODE` 兼容 / `--llm-mode` 参数 / `[hermes] bin` 进程监督）；单测：config 6、localization 54、tui `llm_route` 4 + 命令分发/别名/帮助主题 4、engine `llm_gateway` 12 + `client::gateway` 6 + `runtime_options` 5，全部通过；feature registry 仅余基线已有的 `merch-interest` 漂移。**第二轮（2026-12-25）**：真实自进化服务 `hermes-agent-server`（透传中继 + 观测 + 记忆/技能注入 + 后台提炼 + 管理 API）与 `/hermes-skills`、`/hermes-memory`、`/hermes-evolve`、`/hermes-status` 已实现；冒烟扩为 8 阶段并覆盖真实服务；详见[日志](reimplementation-log.md) §11；交互式面板渲染仍未核对（无 PTY） |
| M4 提示词历史补齐 | 🔄 首版已完成（A2：仅当前会话） | 会话隔离布局 `prompt_history/<session>.jsonl`（`SESSION_HISTORY_ENTRIES = 100`、目录最多 200 个文件按 mtime 修剪）；上箭头与历史搜索默认只回忆当前会话（A2 答复）；`/history` 列出、`/history clear` 清空；15 语言包；全局 `composer_history.jsonl` 仍写入但不再被回忆。未做：Ctrl+I 回滚与 Ctrl+Y 剪贴板快照（上游键位不同，待核对）；证据见[日志](reimplementation-log.md) §11 |
| M5 桌面壳 + 前端适配 | ⏳ 未开始 | G3 不全：先做“仅后端 HTTP 形态” |
| M6 打包流水线 + 冒烟 | ✅ 首版已完成 | `scripts/build-delivery.ps1`、`scripts/smoke-delivery.ps1`、`scripts/delivery-common.ps1`；DoD 两条命令均通过，各分支验证见 [日志](reimplementation-log.md) 第 5–6 节；许可证打包参数已预留，待 M7 |
| M7 许可证与反逆向 | ⏳ 未开始 | clean-room |
| M8 工程深化 | ⏳ 未开始 | `code-compact` 提示词注入 crate |

状态图例：⏳ 未开始 ｜ 🔄 进行中 ｜ ✅ 已完成并验证 ｜ ⛔ 阻塞



