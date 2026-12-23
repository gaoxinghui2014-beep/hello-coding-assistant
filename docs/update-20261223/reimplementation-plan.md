# auto-sphere-coding-assistant-app 独立演进内容重新实现研发计划
> -- **场景**：在一台无访问 `auto-sphere-coding-assistant-app`（fork 代码）权限的新电脑上，仅以 `Codewhale-main`（**v0.10.6**，46 crate 工作区，MSRV 1.98 / toolchain 1.100.0）为基线，重新实现 fork 的独立演进内容。
> -- **原则**：功能对等（feature parity），非代码对等（not file parity）；**GAP-DRIVEN**：先验证上游原生能力，只补缺口；不迁移 fork 代码与密钥（对许可证私钥做 clean-room 重新生成）。
> -- **前置文档**：`docs/updated-details/independent-evolution-list-vs-codewhale.md`（fork 演进事实清单，本计划依据 A‑H 分项逐条映射）。
> -- 日期：2026‑12‑23（本工作区已核实：`hermes-agent-rust-app` / `evolver-engine-rust` / `auto-sphere-coding-assistant-app-language-patches` 均存在；新机需按 S1 决策门槛确认）。
> -- 工作量口径：人日（1 人协作估算），里程碑 P0/P1/P2 可独立交付、逐级验收。

---

## #0. 演进清单文档需要做的调整（回答“文档还需要调整什么”）
`independent-evolution-list-vs-codewhale.md` 是**被联动记录型**文档（引用 fork 仓库内部证据路径），不能直接作为新机复刻规格。落地复刻前需做以下调整：

### #1｜调整｜原因｜本计划的承接
1. **增补 0.10.6 基线能力盘点表**：该项标注上游 0.10.6 已有/部分/缺失（✅/⚠️/❌），并给出上游证据路径；复刻基线是 0.10.6，不是 fork 的 ~0.8.67；
   许多 fork 演进项上游已原生存在（如 composer-history、runtime、web、constitution、fleet/workflow 命令）｜S2 映射表、S3 决策
2. **移除 fork 内部文件的证据依赖**：改为“功能规格 + 验收标准 + 新机可执行 DoD”；新机无法访问 fork 仓库，`tui/src/hermes_supervisor.rs` 等路径不可用；每个里程碑的 DoD 命令｜
3. **新增版本快照与预期映射表**：fork 0.8.67 单独快照 + 复刻 0.10.6 多 crate 架构选择（单 crate 收取、workflow-js 换 workflow-py 属于工程选择而非“功能”）；
   复刻时不必复刻 fork，按 0.10.6 原生架构适配；避免把 fork 的架构偏好当成缺口重造轮子｜S1 总原则 + S2 标记 SKIP
4. **新增外部依赖决策门**：`hermes-agent-rust-app` / `evolver-engine-rust` / `language-patches` 仓库是否可取，直接决定 Hermes 支持与 i18n 子集的做法；新机环境未知；依赖确认时必须降级｜S1.2 决策门 60–63
5. **新增许可与密钥生成说明**：fork 的许可证机制/公钥不得迁移（clean‑room），新机必须重新生成密钥对并维护 key‑rev 轮换、私钥处理权限体系约束｜S5 R5
6. **明确“证据链验收（M1/M2）”**：fork 文档中的若干能力断言（wake、45s 快照、Ctrl+Y 热键、TUI zh‑Hans 全集）在上游 0.10.6 的现状未逐一核实，必须先 spike 验证再开发量｜上游 0.10.6 晚于 fork 点，天然会一部分 fork 功能，重复实现 = 浪费；M1/M2 的验证任务
7. **新增可执行验收资产**（命令清单 / 冒烟脚本 / 验收记录表格板）：文档级验收无法在无 fork 环境执行｜S4 DoD + S8 资产

> 本文件附上上述调整的**落地产物**；建议后续将 S2 映射表回写演进清单文档形成可维护的“复刻规格”。

---

## #3. 前提、总原则与环境决策门
### 3.1 总原则（复刻红线）
1. **复用优先**：凡上游 0.10.6 已满足需求的能力，一律 `VERIFY‑CONFIGURE` 或 `ADAPT`，不重新编写。
2. **特征对等**：以“用户可见行为 + 接口契约”为验收基准（命令存在、路径布局、输出格式、冒烟脚本通过），不以“文件相同”为基准。
3. **架构上限**：保持 46 crate 多包结构与 `crates/app-server`、`crates/runtime` 等原生边界；不执行 fork 的“单 crate 收取”与 `backend/` 目录重组（A1/A2 标记 SKIP）。
4. **Clean‑room 命题**：许可证/反向实现为全新代码；新生成密钥；不得参考试制 fork 仓库对应实现（fork 仓库本身不可访问，天然满足）。
5. **渐进交付**：P0（核心）→ P1（形态）→ P2（加固）。每项可执行 DoD，全部验收可回滚（git tag + feature flag）。

### #1.2 环境决策门（新机首次执行）
| 门 | 检查 | 结果分支 |
| ---- | ---- | ---- |
| G0 | `cargo build -p codewhale-cli`（或 workspace 默认成员）在 toolchain 1.100.0 下通过 | 否 → 先修工具链/依赖（MSRV 1.98、Node、rust 版本），再继续 |
| G1 | `hermes` 网关（`hermes:127.0.0.1:8001` 通信模式）与 `evolver-engine-rust` 是否可获取 | 有 → Hermes 全量基线（H5） |
| G2 | `direct-only`：本地 mock 网关（openai 协议 mock server）完成 NS 的控制器/面板/命令全量 | |
| G3 | 语言包：`zh-Hans/zh-Hant/ja/pt-BR/es-419/vi` 子集包是否可获取 | 有 → 直接复用为 i18n 子集；无 → 自建 zh-Hans 全量包（H2 工作量 +50%） |
| G5 | 桌面构建环境：Windows webview2 / Linux webkitgtk / macOS WebView + rustc 目标 | 不全 → H5 桌面进程降级为“仅后端 HTTP 形态”验证，桌面壳延后 |

---
## #2. 基线能力盘点与复刻映射表（核心交付物）
> ✅ 上游 0.10.6 原生已有（证据列出）； ⚠️ 部分验证； ❌ 缺失需新建
> 行动：`SKIP`（不复刻架构/已满足）｜`VERIFY-CONFIGURE`（验证原生行为，仅补配置差异）｜`ADAPT`（在原生基础上改造）｜`BUILD`（全新实现）｜`EVALUATE`（P2 评估性取舍）

| ID | fork 演进项（见演进清单） | 上游 0.10.6 现状与证据 | 复刻行动｜优先级 |
|---|---|---|---|
| A1/A2 | workspace 单 crate 收取、TUI 改名 AutoSphere-Desktop | ❌ 上游维持 46 crates / `crates/tui`，说明 UI、engine 在 `crates/engine`、`crates/runtime` | `SKIP`（架构选择不复刻；产品别名另定）｜— |
| A3 | backend 30 crate 拆分 | ✅ 上游同 46 crates，已存在（`config/protocol/release/tools/workflow/workflow-py/build-support`） | `VERIFY-CONFIGURE`：沿用上游 crate 即为对等｜P0 |
| A4 | toolchain、MSRV、Rust 版本 | ✅ 上游固定 1.100.0（`rust-toolchain.toml`） | `FOLLOW-UPSTREAM`｜P0 |
| B | Hermes 网关、双模式 LLM 路由、supervisor、记忆、bin 指标 | ❌ 上游无 Hermes 相关代码（file-search 命中零） | `BUILD`（按 G1 门接入）｜P0 |
| C | 桌面端 Tauri 2.x（tray/通知/单窗口/状态渲染） | ❌ 上游无桌面（原桌面为单独分发产物） | `BUILD` 独立 workspace，复用上游 `app-server` 的 HTTP/NWS 契约｜P1 |
| D | 前端 web / codewhale.net 社区站 | ✅ 上游有 `crates/app-server`、web 入口、`web/` | `ADAPT`：优先使用/美化上游 runtime web｜P1 |
| E | 许可证体系、RSA/SES-PSS、证书、签名 | ❌ 上游无原生许可证方案 | `BUILD` + clean-room + 新生成密钥对 + key-id 独立轮换｜P2 + P1（商业化先行） |
| F | 一键交付流水线（PowerShell、manifest、SM256、脚本） | ❌ 上游无 `scripts/` 为 Python/Shell（check-vlease/cli/ci/ze），无 PowerShell | `BUILD`：新 PowerShell、产物自检、冒烟｜P1 |
| G | 提示词历史、会话快照、`composer_history`、`composer_stash` | ✅ 上游 `crates/tui/src/composer_history.rs` 已存在 | `VERIFY-CONFIGURE`：对照 fork PR（docs/13‑15）｜P0 |
| H | 运行时自愈、45s 快照、wake、Ctrl+Y 热键、TUI zh-Hans 全集 | ⚠️ 上游 `launch_resume.rs`、`session_control_acceptance.rs`、session-export、卡死检测/唤醒需要验证 | `VERIFY-CONFIGURE` + spike 后补缺（唤醒命令/引擎重连缺失则 `BUILD`）｜P1 |
| I | 命令体系（约 80 条、中文别名） | ✅ 上游命令组结构：`tui/src/commands/**` / `groups/traits/user_commands/user_registry`；`constitution/fleet/workflow/mcp/debug/session.export` 等已存在 | `VERIFY-CONFIGURE`；仅新增别名生成、中文速查表生成脚本｜P0 |
| J | i18n 本地化、7 语言子集、`/translate`、`/language` | ✅ `tui-locale-parity.py`、TUI zh-Hans 全量状态待验证 | `VERIFY-CONFIGURE`；TUI 语言切换已支持 + 复用｜P1 |
| K | 国产 Provider、bailian、zhiru、token-plan、缓存命中率、路由预算 | ⚠️ `config.example.toml`、已含 deepseek-v4/glm-5.3/7.2、coding-plan、stepfun、moonshot；`bailian` 缺失、`token-plan` 模块缺失 | `BUILD` 补齐 provider-lake 配置、模型清单、路由预算、缓存统计｜P0 |
| L | 工作流 workflow-js（quickjs 沙箱） | ✅ 上游 workflow-py（Python 沙箱）原生已有 | `SKIP`：默认跟随上游 workflow-py；仅当 JS 本地化为硬需求时 `EVALUATE`，移植 quickjs 引擎（P2，独立选项）｜— |
| M | 上下文压缩、`code-compact`、提示词压缩摘要持久化 | ❌ 上游无 `code-compact` crate / `context-budget` 模块；现状待 spike 验证 | `BUILD`（P2）；新小 crate（纯提示词注入）；命令线：若上游已有压缩命令则仅补“强度/护栏”注入功能｜P2 |
| N | 多智能体 / 自动化（automation、fleet、slop_ledger、scorecard） | ✅ 上游原生 `sub-agents/Fleet/workflow/task/agent_profiles`（`crates/tui/src/agent_profiles.rs`） | `VERIFY-CONFIGURE`，确认子代理上限、plan、接管状态面板｜P1 |
| ID | 项 | 上游现状 | 行动 | 优先级 |
| ---- | ---- | ---- | ---- | ---- |
| O | `runtime-mobile.html` 移动端页面、`remote.setup`、OAuth2、二维码 | ✅ 上游 `app-server/src/runtime-mobile.html`、`remote.setup/` | `SKIP` | — |
| P | 打包、交付、证书、E2E 验收脚本 | ❌ 上游无 ConPTY PowerShell/Python 验证 | `BUILD`（P1，随 F/G 一起） | P1 |
| R | admin / 管理面板占位 | — | `SKIP`（或 P3 复用前端 feature 目录） | — |
| S | `/cost /balance /tokens /cache`（前置缓存统计、pricing） | ✅ 上游有 cost/usage 能力，具体命令待验证 | `VERIFY-CONFIGURE`（P2 补缺） | P2 |

---

## #3. 复刻范围与优先级决策表
| 优先级 | 预估工作量 | 范围 | 交付含义 |
| ---- | ---- | ---- | ---- |
| **P0 核心能力** | M0 基线构建 + M1 上游能力验证 + M2 中文体验（别名/i18n 子集/命令表） + M3 Hermes 双模式（受 G1） + K 国产 provider｜约 3–4 周（15–20 人日） | 可日常使用的“直连模式”版本 + Hermes 路由骨架 |
| **P1 产品形态** | 提示词历史校验 + H5 桌面壳（G3 门控）、前端适配（D） + E 打包流水线 + ConPTY/冒烟｜约 4–5 周（20–25 人日） | 可打包交付的 TUI+桌面+网页形态 |
| **P2 加固深化** | E 许可证反向（爱授权） + M code-compact + workflow-js 评估 + 缓存/费用命令补缺｜约 2–3 周（10–15 人日） | 商业化加固与工程深化 |

> 决策规则：P1 桌面壳若 G3 阻断，P1 余项（打包/冒烟/提示词历史）不阻塞；P2 的 workflow-js 移植默认不做（L 行 SKIP），除非商业需求明确“JS 脚本”本工作流。

## #4. 里程碑 WBS 与 DoD（新机可执行验收）
### M0：基线构建与冒烟（0.5 周）
**任务**：`rustup toolchain install 1.100.0`（或读上游 `rust-toolchain.toml`） + `cargo build` + `cargo test -p codewhale-cli --lib`（取上游最小子集）；确认 CLI 可启动、`/model` 可列模型。
**DoD：powershell**
```powershell
cargo build 2>&1 | Select-Object -Last 3 # 无 error
cargo test --workspace --no-fail-fast 2>&1 | Select-String "test result: FAILED" # 0 失败（或记录基线失败集）
.\target\debug\codewhale-cli --model deepseek-v4-Flash --help # 可执行
```

### M1：上游能力验证（spike，1 周）
**任务**：按 S2 表格逐项运行“验证脚本”，输出 `baseline-status.xlsx/md`（每项 ✅/⚠️/❌ + 证据 + 是否需要动工）：
- G：`composer_history` 的存储布局/快照链
- 对照 fork FR 差异清单
- H：wake、45s 快照、离线队列现状
- I：现有命令清单 vs fork 命令清单（别名层、缺失命令）
- J：`check-tui-locale-parity.py` 跑一遍，确认 TUI 语言切换与 zh-Hans 覆盖
- K：模型注册表里面 bailian 是否可挂、确认 OpenAI-compatible provider 直接配置
- L/N：workflow/Fleet/mobile 链路确认

**DoD**：`docs/updated-details/baseline-status.md` 产出，且每项注明“是否动工”；不动工项被 P0-P2 计划引用为 SKIP 证据。

### M2：中文体验与命令体系（1–1.5 周）

任务：识别别名（接上上游 `crates/tui/src/commands/user_registry.rs/traits`），中文命令表生成脚本（对照 fork `gen_command_reference.py` 的功能规格重写）；zh-Hans 语言包（门 G2）；`/translate` 若上游无则补。
`/agent /stats` 别名可用；`help` 中文说明可见；`scripts/gen-command-reference.*` 生成的中文表与命令注册表一致（diff 为空）。

### M3：Hermes 双模式 LLM 路由（1–2 周，受 G1）

任务（feature flag `llm.mode`，默认 `direct`）：

1. 网关 client：OpenAI 协议透传（请求/流式 SSE、chunk 转发、`[DONE]` 顺序保持） + Anthropic 协议（复用上上游 conformance SSE fixtures 做兼容校验测试）；
2. 路由层：`direct/hermes` 开关、URL 可配置（默认 `http://127.0.0.1:8001`）、失败自动切回 `direct`（FR-8）、状态在 header/footer 展示；
3. 监督器：进程启停（`bin` / `env`）、重启/退出兜底（`tokio::process::watchdog`）；
4. 命令与持久化：`/llm-mode [direct|hermes] [--save]`、`env CODING_ASSISTANT_LLM_CALL_MODE`、`/hermes-url`、`/hermes-skills [on|off]`、`/hermes-memory [delete]`（数据目录 `hermes-data/`）；
5. 记忆注入插件：可选注入本链路到系统提示词（`env CODING_ASSISTANT_HERMES_MEMORY_INJECT`，默认关）。

DoD（无 hermes 时 mock 网关可跑）

```
# mock openai 兼容 server（可写 echo server）
pushd ./scripts; .\smoke-hermes-relay.ps1
$env:CODING_ASSISTANT_LLM_CALL_MODE="hermes"; .\target\debug\codewhale-cli --llm-mode hermes
# 面板显示 hermes 模式
```

### M4：提示词历史类补齐（0.5–1 周）

任务：基于 M1 验证结果，仅实现 fork FR 中上游缺失部分（会话隔离 json 布局、100 条修剪、Ctrl+Y 回滚、Ctrl+Y 拷贝、/history 面板与清空）；配套 `verify-delivery-conpty.py`（按功能规格重写）。
DoD：提交一条消息后 `data/composer-history/*.json` 落盘；可回滚；Ctrl+Y 剪贴板内容正确；`python scripts/verify-delivery-conpty.py <delivery>` 通过。

### M5：桌面壳，前端适配（1.5–2 周，受 G3）

任务：Tauri 2 独立 workspace（single-instance/window-state）；shell 内监背后端进程（health-probe/端口重试/`serve --http` 自动/双锁）；端口优先复用 `runtime-api`，功能仅依赖 `runtime-api` / `runtime-chat-relay` 契约。
DoD：桌面启动 → 自动拉起后端 → 网页/桌面内会话可完成一轮问答；关闭壳 → 后端进程回收；新测量恢复位置。

### M6：打包流水线 + 冒烟（1–1.5 周）

任务：`build-delivery.ps1`（规范规格：exe + `hermes.bin` + config/env 模板 + data/logs 骨架 + `manifest.json` / SHA256 + USAGE + 产物自检 + 增量保留用户数据）；版本本 `--dry-run` 直连终端到脚本；若 M5 落地则包含 `desktop`；打包期间可选 `-LicenseIssueDuringPackaging`（依赖 H7）。

DoD：

```
pushd ./scripts; .\build-delivery.ps1 -OutputRoot delivery -DryRun
# exit 0，且自检通过
pushd ./scripts; .\smoke-delivery.ps1 -DeliveryRoot delivery
# Smoke passed
```

### M7：许可证与反向验证（1–1.5 周，可与 M6 并行）

任务（clean‑room：全新密钥对/签名逻辑）：RSA‑PSS 信封 + AES‑GCM 字段加密（start/累计用量/时长/升级）、时钟偏移容忍、MAC 绑定、Windows 注册表存储；签发/校验工具（`license-issue.js` 等价物、`verify-license-contract.py` 等价物、`smoke-license-flow.ps1` 等价物）；打包期 `-IssueLicenseDuringPackaging` + `-LicenseBindInfo` 等参数。

DoD：`smoke-license-flow.ps1` 输出 `Smoke passed`；签发‑替换‑校验三角可用（替换密钥必须报错）；`desktop` 壳无合法许可时拒绝自动启动（着授权为硬门）。

### M8：工程深化（P2，可并行）
任务：`code-compact` crate（压缩阶梯/强度/安全护栏/提示词注入，按功能规格重写） + `/compact` 路线（纯提示词注入）；成本/缓存命令补缺；workflow-js 移植评估（输出评估报告，默认不实施）。
DoD：`/compact` 会话内可用且上下文压缩后 token 变化可见；`/cache` 展示前端缓存命中率（若上游无同类命令）。

---
## #5. 风险登记册
| ID | 风险 | 影响 | 缓解 |
| ---- | ---- | ---- | ---- |
| R1 | 上游 0.10.6 与 fork 基线（0.8.67）行为差异导致 FR 解读偏差 | 范围膨胀/返工 | M1 验证先行；以 0.10.6 实际行为为准修订 FR |
| R2 | `hermes-evolver` 仓库不可获取 | Hermes 支柱无法填满 | 降级 direct + mock 网关完成骨架；文档注明“网关可用后启用 passthrough” |
| R3 | `zh-Hans/zh-Hant` 全量包与 `language-patches` 不可获取 | 中文不完整 | 自建包（P0 核心命令 → P1 全量；`check-tui-locale-parity` 兜底） |
| R4 | 许可证体系（私钥管理、clean‑room 边界） | 授权体系失效/法务风险 | 私钥不构建镜像；key‑id 策略；评审 S0 门、课题 5 |
| R5 | 桌面环境（WebView2 / WebKitGTK） | 交付“后端 HTTP 形态” | `runtime-web` 桌面壳后置 |
| R6 | workflow-js 需求谈判 | 自研/取舍 | 默认 SKIP（跟随 workflow-py）；仅需求稳定时 EVALUATE |
| R7 | ConPTY 平台限制（2026 WIN 工具差异） | 验证脚本不稳定 | 脚本本分平台 + 超时保护（见 docs/15/59 已做边界） |
| R8 | 工作量膨胀（跨 3 个里程碑 + 外部依赖） | 延期 | 互相依赖链可独立交付；P0 完成即有价值 |
| R9 | 上游持续演进导致基线漂移、复刻目标漂移 | 频繁基线同步 | 锁定基线 `commit`（git tag `reimpl-baseline`）后再开发 |
| R10 | 前端 Xterm 与 agent 协议字段耦合 | 前端返工 | 前端仅依赖 `runtime-api` 契约；契约变更尽量本地化 schema |

---
## #6. 交付物与溯源
- 交付物：`baseline-status.md`（M1） + P0–P2 各里程碑 DoD 记录 + `docs/updated-details/reimplementation-log.md`（每周更新：已完成/验收结果/调整）；打包产物 + `manifest` + USAGE + 验收记录表（S2 映射表 + PASS/FAIL 列）。
- 溯源：每里程碑输出对应 feature flag（`llm.mode`、`license.enabled`、`compact.mode`、`frontend.web`）；M4 数据目录可整体删除重建（无迁移）。

## #7. 开始执行（第一天 Checklist）
1. 复查本计划 + G0–G5 决策门结果（填表）
2. 拉取 `Codewhale-main` 并 `git tag reimpl-baseline`
3. `rustup` 对齐 1.100.0，执行 M0 DoD
4. 建 `docs/updated-details/reimplementation-log.md`，按周记录
5. 启动 M1 spike，产出 `baseline-status.md`（只输出验证结论与“是否动工”；不动工项直接引用为 SKIP 证据）

> 关联文档：`independent-evolution-list-vs-codewhale.md`（演进事实）、`docs/README.md` 与 `docs/05-15-*.md`（fork 方需求/设计参考、按功能规格引用）、本仓库 `scripts/README.md`（已存在同类脚本则优先复用）。



