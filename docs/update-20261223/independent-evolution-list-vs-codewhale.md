# auto-sphere-coding-assistant-app 独立演进清单（对照 Codewhale-main）
> - 基准（参照系）：`Codewhale-main`（Codewhale 开源 Rust coding agent，本评估所用快照版本 **v0.10.6**，CHANGELOG 顶部 `## [0.10.6] - 2026-12-22`）
> - 评估对象：auto-sphere-coding-assistant-app（**v0.8.67**，git 提交 `HEAD` `8ecabbb` 2026-12-14）
> - 评估方法：静态对比两仓库的目录树、`Cargo.toml` / `package.json` 清单、README、CHANGELOG 源头与 docs 设计文档集；未执行构建/运行。
> - 注意：评估对象的 git 提交信息已清洗（全部为 `commit --`），无法提供提交归因；证据以文件树、清单文件与文档同源为准。

## 使用定位（2026-12-23 更新）
本文件是对 fork 已发生独立演进的**记录与评估**（证据引自本机可访问的 fork 仓库）。在**无法访问 fork 代码的新机器**上仅凭本文件无法复刻：复刻基线应为 `Codewhale-main` **v0.10.6**（46 crate），且上游已原生包含部分“演进项”（`composer-history` / `runtime-web` / `constitution` / `fleet` / `workflow` 命令等）。请在同样位于本目录的 `reimplementation-plan.md` 中按 §0 调整清单与 §2 基线映射表执行——该计划已包含可执行的 DoD 与环境决策门（G0–G3）。

## 一、评估结论（TL;DR）
auto-sphere-coding-assistant-app 从 Codewhale 约 **v0.8.67** 的某个分支拉出后，在 2026-09-11 ~ 2026-12-14 的约三个月内进行了实质独立演进，方向上与上游此后（0.8.67 → 0.10.6）的演进**已经完全分叉**。

| 维度 | 上游 Codewhale（0.10.6）继续的方向 | 本 fork（0.8.67）独立演进的方向 |
| ---- | ---- | ---- |
| 产品形态 | TUI/CLI、官方分发网页安装包、`web/` 社区站（Next.js）与 npm 包 | 自编译 + Tauri 2 桌面壳 + Vite/React 浏览器前端（Windows 一等公民），主 TUI 二进制改名 `AutoSphere-Desktop` |
| 进化能力 | 进程内（memory/skills/Fleet 等仍在引擎内） | 对接外部 `hermes-agent-rust-app` 网关（服务化自主进化，方案 B），LLM 调用双模式 `direct` / `hermes` |
| 商业化 | 开源社区运营、Stripe 站点、telemetry Workers | 许可证体系（RSA/AES-GCM/MAC 绑定/反逆向）、一键交付打包流水线（manifest/SHA256/自验） |
| 生态 | 新增 `cloud-facts` / ACP 支持、大量 Chat 平台集成（dingtalk/feishu/telegram/weixin 等） | 砍掉上游 `web/npm/integrations/telemetry` 等生态面，**专注中文单机交付闭环** |
| 工程规模 | 46+ crate 多包 workspace | 收敛为 11 成员 `backend/*` + `tui*`，新增 `code-compact`、`workflow-js` 两个全新 crate |

**核心判断**：fork 的独立演进集中在 **5 根主线**
① → Hermes 自主进化服务化集成
② → 桌面/前端/移动多形态产品化
③ → 授权与反逆向的商业化加固
④ → 中文体验与国产 Provider 适配
⑤ → 工作流/压缩/自验证等工程工具变化。

## 二、演进清单（分模块）
### A. 工程结构与工具链重构
| ID | 演进内容 | 对照 Codewhale | 证据 |
| ---- | ---- | ---- | ---- |
| A1 | **workspace 收敛**：由上游诸多 crate 仓库收敛为 `[workspace] members = ["backend/*", "tui*"]` 共 11 成员 | 上游 46 个正式 crate + vendor + 3 个 portable-test crate | Cargo.toml:1-5 vs Codewhale-main/crates/* |
| A2 | **主 TUI 二进制改名 AutoSphere-Desktop**（`tui/` crate），大量上游 crate 能力合并进单一 `tui/src`（100+ 模块） | 上游 `crates/tui` 仅承担 UI，能力散在 46 crate | `tui/Cargo.toml:2,20-21`；`tui/src/` 目录清单 |
| A3 | **backend 抽象 10 个核心 crate**：build-support / config / expolicy / protocol / release / secrets / tools / workflow / workflow-js / code-compact | 上游同名/近似 crate（上游 `workflow-py` 在本 fork 改为 `workflow-js`） | `backend/Cargo.toml`（每个 `description`） |
| A4 | **工具链与版本锁定**：`rust-toolchain.toml` 用 `channel = "stable"`，`workspace rust-version = "1.88"` | 上游固定 `1.100.0`（含 clippy/rustfmt 组件、MSRV 1.98） | `rust-toolchain.toml`、`Cargo.toml:20` |
| A5 | **架构自描述 + 工作流**：`Cargo.toml` 直接维护共享依赖表 + profile 决策注释（release 不开 `panic=abort` 以便 TUI panic 监督使用 `catch_unwind`） | 上游依赖按 crate 分散 | `Cargo.toml:26-73`（workspace dependencies）、`profile.release` |
| A6 | **移除上游生态面**：无 `web/`（Next.js 社区站）、`npm/`、`integrations/`（6 类 Chat 桥）、`extensions/vscode`、`crates/net`、`telemetry-ingest/stats`、`deploy/` | 上游全部保留 | 两仓库根目录对照 |

## B. Hermes 自主进化服务化集成（方案 B）——最显著的演进
- **双模式 LLM 调用**：`direct`（直连 Provider，等价独立版）/ `hermes`（经本地 `127.0.0.1:8001` OpenAI/Anthropic 兼容网关透传，保留自身工具调用循环）；默认由 `.env` 的 `CODING_ASSISTANT_LLM_MODE` 控制，TUI 通过 `--llm-mode {direct|hermes} [--save]` 切换并持久化。网关不可用时自动回落 `direct`（FR-8；面板显示回落状态）。
- **进化观测与记忆注入**：`hermes` 侧观测会话流量并按技能积累 `hermes/data/`；可选给进化快照注入系统提示词（`CODING_ASSISTANT_HERMES_MEMORY_INJECT`，默认关）；配套命令 `hermes-skills`、`hermes-memory`、`hermes-util`、`hermes-desktop`。
- **监管与随包交付**：`tui/src/hermes_supervisor.rs` 启动/监督/复用 `hermes-agent-server`（`bin` 形式随交付包交付）；`tui/src/hermes_memory.rs` 管理已积累记忆；`hermes-desktop` 打开 Hermes Agent Console 桌面端。
- **完整需求-设计-计划文档**：`docs/01-04`（方案 A 自建引擎，已归档）+ `docs/05-07`（方案 B 服务化集成，现行），包括路由更新说明（2026-10-02：从“进程内自建进化引擎”转向“服务化集成”）。
- **证据**：`README.md:9-26`、`docs/README.md`（含 `One-minute version` 与路由更新）、`tui/src/hermes_supervisor.rs`、`.env.example:24-38`。

## C. 桌面端 Desktop（Tauri 2）
- **全新桌面形态**：`desktop/src-tauri/` 为独立 workspace（`[workspace]` 独立声明避免被父 workspace 吸收）；Tauri 2 启用 `tray-icon/dialog/notification/single-instance/window-state` 插件；自述 “AutoSphere Coding Assistant desktop shell (Tauri 2)”。
- **后端通信 + 健康探测（health-probe）、端口重试**：`serve --http` 启动后端、双锁标记（`desktop/src-tauri/src/lib.rs`）。
- **刻意与上游 ZCode 差异**：`docs/09` 明确补充 “外壳用 Electron → Tauri 2（全 Rust）”；传输协议 WebSocket Channel RPC + HTTP REST + SSE；严格隔离 TUI 与桌面交互变更，以 ZCode 为 UI 对齐基线但逐程重交付。
- **7 语言子集配置**：桌面端内置 `en/zh-Hans/zh-Hant/pt-BR/es/fr/vi` 语言切换（`lib.rs:201-223`）。
- **证据**：`desktop/src-tauri/Cargo.toml:5-22`、`desktop/scripts/package-bin.js`（exe → .bin 改名）、`docs/08-10`（需求/设计/计划）。

### D. 前端 Web 端（Vite + React 19 + xterm）
- **全新前端应用**：`frontend/`（`@auto-sphere/coding-assistant-frontend`）Vite 8 + React 19 + TypeScript + `@xterm/xterm`（浏览器内终端模拟）+ TanStack Virtual；含 `api/`（runtime 客户端）、`src/bridge/desktop.ts`（桌面桥）、`src/features`（命令面板/虚拟时间线/管理/快捷键/错误边界）、`i18n.tsx + locales`。
- **统一 runtime API**：前端复用后端 `runtime-api`（HTTP + SSE 事件契约），不复制业务逻辑；`docs/11-backend-api.md` 定义了关键端点（含鉴权）。
- **移动端页面**：`tui/src/runtime_mobile.html` — TUI 内联的移动 web 入口页，配备 `remote_setup` / OAuth / 二维码（`tui/Cargo.toml` 含 `qrcode` / `oauth2`）。
- **证据**：`frontend/package.json`、`frontend/src/` 清单、`docs/09 & docs/11`。

### E. 商业化授权与反逆向（2026-12-14 安全加固）
- **许可证机制**：RSA-PSS 签名的 `AB1` 信封，AES-GCM 加密 `start`/累计用量/时长/升级字段；时钟篡改容忍；MAC 绑定；Windows 注册表存储（`desktop/src-tauri/src/license.rs`，~1090 行）；公钥随包（`desktop/src-tauri/license-public-key.pem`）。
- **工具链附属**：`scripts/license-issue.ps1`（签发）、`scripts/verify-license-contract.py`（核验合约）、`scripts/smoke-license-flow.ps1`（签发+核验冒烟，必须输出 `Smoke passed`）。
- **打包注入**：`build-delivery-coding-assistant.ps1 -isLicensedDuringPackaging` 在打包期注入已签发许可证到 `config.toml`；支持 `-LicensePrivateKeyPath -LicenseStartTimestampSeconds -LicenseEndMac -LicensePublicKeyId`。
- **文档**：`docs/safety-docs/`（01 需求 / 02 模块设计 / 03 开发计划 / 04 发布前一致性审计，2026-12-14 封版）。
- **证据**：`scripts/README.md`、`desktop/src-tauri/Cargo.toml:28-32`（`rsa/aes-gcm/getrandom`）、`docs/safety-docs/README.md`。

### F. 一键交付打包流水线（Windows/PowerShell）
- **单命令产出**：`scripts/build-delivery-coding-assistant.ps1` 产出组合交付树 — `coding-assistant.exe` + `hermes-agent-server` + `.bin` + 桌面壳 + `config/.env` 模板 + `data/logs` 骨架。
- **manifest.json**（版本 + SHA256 + USAGE 文档）内置产物自校验（任何缺失即失败）。
- **增量与复用**：`-Force` 之外默认增量，保留用户数据（`hermes/data/`、`data/prompt_history/`）；`-SkipBuildApp/-SkipBuildHermes` 复用 artifacts；依赖兄弟仓库 `evolver-engine-rust`（path 依赖）与 `hermes-agent-rust-app`，支持跨机打包（`-CodingAssistantRoot`）。
- **验证链脚本**：`smoke-delivery.ps1`（hermes 链路端到端；检查透传保真度（tools 等级散列比对一致、chunk/`[DONE]` 顺序）、H-03 进化规格计数）；`verify-delivery-contract.py`（ConPTY 键入的提示词历史 E2E 断言；等待 `README` 落盘、`Ctrl+I` 回滚、`Ctrl+Y` 剪贴板）。
- **证据**：`README.md:101-107`、`scripts/README.md`（release runbook，2026-12-14 生成）。

### G. 提示词历史（composer history，2026-10-20）
- **会话隔离高压缩存储**：`data/prompt_history/` 会话键 `jsonl`，每会话 100 条，目录修剪；`Ctrl+T/L` 输入区间、`Ctrl+Y` 无边界拷贝快照、`/history` 面板与清空。
- **实现**：`tui/src/composer_history.rs`，后端 CONTEXT 修剪分发（docs/14 D1-D9 决策，JSONL 多行安全，存量取代不迁移）。
- **文档树**：`docs/13`（需求 V1.1）、`docs/14`（技术设计）、`docs/15`（开发计划 4.5 人日、WBS、DoD、DoR、15 步手工验证、9 项风险登记册）。
- **配套命令**：`/stash`（草稿暂存）、`/history`、`/purge`（外科手术式裁剪历史）。
- **证据**：`docs/13-15.md`、`tui/src/composer_history.rs`、`tui/src/composer_stash.rs`、`scripts/verify-delivery-contract.py`。

### H. 运行时自愈（runtime self-healing）
- **LoopGuard 混乱状态检测**：`docs/12` 定义被卡住/失速的检测与恢复；`'wake'` 唤醒沉眠引擎（重启并恢复会话）。
- **恢复快照**：超长 turns 每 **45 s** 持久化恢复快照；离线队列每次入队即持久化；`/queue` 可查看/编辑待发消息。
- **TUI 稳定性工程**：engine 事件 drain 每 8–16 事件 / 8 ms 让出，保持输入活性；终端输入泵在 macOS/Linux 停滞可重启；raw-mode 探测超时不泄漏 raw mode。
- **监管架构**：workspace profile 注释明确不开 `panic = "abort"` — TUI 的 catch_unwind/spawn_supervised 需要 unwinding，单次工具调用 panic 优雅失败而非整个会话 abort。
- **证据**：`docs/12-runtime-self-healing.md`、`tui/CHANGELOG.md`（Unreleased “TUI stability” 段）、`Cargo.toml` `profile.release` 注释。

### I. 命令体系扩展与中文体验（约 80 命令 / 10 组）
- **命令全景表**：README 命令速查表收录约 80 条命令分 10 组（核心/会话/配置/Hermes/调试/项目/技能/记忆/插件/工具），其中大量新命令：`/workflow`、`/fleet`、`/constitution`、`/rl`、`/desktop`、`/home`、`/hotan`、`/modeldb`、`/models`、`/cache`、`/balance`、`/cost`、`/tokens`、`/share`、`/restore`、`/review`、`/lsp`、`/mcp`、`/network`、`/jobs`、`/task`、`/attach`、`/memory`、`/note`、`/plugin`、`/debt`、`/translate` 等。
- **拼音中文别名**：核心命令带拼音别名（如 `/agent=daili`、`/compact=yasuo`、`/system=xitong`、`/skills=jinengliebiao`、`/attach=fujian`、`/jobs=zuoye`），README 提供中英双语帮助。
- **自动生成**：`scripts/gen-command-reference.py` 从 `tui/src/commands/**` 的 CommandInfo 注册表 + `tui/locales/en.json` 自动重生成命令速查表（防止文档漂移）。
- **证据**：`README.md:162–247`、`tui/src/commands/`（`groups/traits/user_commands/user_registry`）。

### J. 本地化 i18n
- `rust-i18n 4.1` 声明式本地化：`tui/locales/en.json` 为仓库内基线；7 语言子集（en/zh-Hans/zh-Hant/ja/pt-BR/es-419/vi）在桌面端配置并在打包时并入；`/language`（持久化 `--save`）、`/translate`（输出翻译开关）命令。
- 前端另有 `i18n.tsx + locales/`；`frontend/scripts/check-i18n.mjs` 做 i18n 一致性检查。
- **证据**：`tui/Cargo.toml:86`、`tui/locales/`、`frontend/package.json`（scripts）、`README.md:205,191`。

### K. 国产 Provider 适配与成本治理
- **开箱即用配置**：README 直接给出 **bailian（deepseek-v4-flash-0731, token-plan）** 与 **zhiru（glm-5.3, coding-plan）** 双 Provider 示例与切换写法；`provider-lake` 门面让 provider/model 选择器、hotbar、模型清单从内置目录收录。
- **模型生态工程**：`model_catalog.rs / model_inventory.rs / model_registry.rs / model_routing.rs / model_profile.rs / request_tuning.rs / route_budget.rs / modeldb` 浏览内置模型库、`/models` 从活动 API 拉取实时模型 ID。
- **成本与缓存可观测**：`/cost`（会话成本）、`/balance`（账户余额）、`/tokens`、`/cache`（DeepSeek 前缀缓存命中率统计）；`count/inspect/stats/zones/warmup`；`prefix_cache.rs`、`pricing.rs`、`limiter.rs`、`llm_response_cache.rs`。
- **证据**：`README.md:261–298`、`tui/src/provider_lake.rs` 等模块、`README.md:222–224,226–231`。

### L. 工作流引擎演进（workflow-js）
- **JS 虚拟机取代 Python**：上游 `workflow-py`（*pure-Rust sandboxed Monty Python scripts*）→ fork 的 `coding-assistant-workflow-js`：“Dynamic Workflow runtime: **sandboxed quickjs**” scripts that dispatch coding-assistant subagents。
- **架构自述**：`workspace/Cargo.toml:28–30` 特别注释 “NOT parallel: Workflow VM 保持单线程，通过 channel 桥接多线程 engine”；实现含 driver/error/lib/schema/testing/vm 模块。

- **持久化与正确性**：workflow run 追加 `.coding-assistant/workflow-runs.json` 日志并在启动时恢复（跨重启存活）；`workflow verify` 运行后验证门，失败则 run 失败；完成轮询 fail-closed、cancel 中断 JS VM（cancel handle + abort）并阻止后续 spawn、`budget.spent()` 报告真实 manager 作用域用量。
- **证据**：`backend/workflow-js/Cargo.toml:7`、`backend/workflow-js/src/`、`tui/CHANGELOG.md`（Unreleased "Workflow" 段）。

### M. 上下文压缩与代码治理（code-compact）
- **全新 crate `coding-assistant-code-compact`**：*“Ponytail-inspired code generation compaction：注入 **7 级决策阶梯、强度层级、安全护栏、债务跟踪规则** 到 agent 提示词，minimal code without sacrificing safety”*（`backend/code-compact/src/lib.rs`）。
- **配套模块**：`tui/src/compaction.rs`（运行时压缩）、`context_budget.rs`、`route_budget.rs`、`prefix_cache.rs`；压缩摘要持久化进 `/v1 thread records`，engine 重载/重启后压缩上下文仍保留（#4091）。
- **证据**：`backend/code-compact/Cargo.toml:8`、`tui/src/compaction.rs`、`tui/CHANGELOG.md`（Unreleased "Runtime compaction" 段）。

### N. 多智能体 / 自动化与成本治理
上游基准能力（sub-agents/Fleet/workflows/MCP/skills/hooks/plugins）在 fork 中得到深化：`automation_manager.rs`（自动化任务）、`task_manager.rs`、`goal_loop.rs`、`fleet/`、`worker_profile.rs`、`/sub-agents-limit`、`/jobs`、`/task`、`/network`（网络 allow/deny）、`workspace_trust.rs`（trust 白名单）、`slop_ledger.rs`、`scorecard.rs`。
- **子代理治理**：spawn 前校验 model/provider、缺失 usage-mode 配置时降级到可用的 Plan 设置、takeover 状态在多面板展示。
- **证据**：`tui/src/` 模块清单、`tui/CHANGELOG.md`（Unreleased "Sub-agent" 段）、README 命令表。

---

## 三、两端版本差异客观对照（2026‑12‑23 快照）
| 项 | Codewhale-main（基线 0.10.6） | auto-sphere-coding-assistant-app（0.8.67） |
| ---- | ---- | ---- |
| CHANGELOG 原版版本 | `0.10.6 (2026‑12‑22)`；另有无内容 `(Unreleased)` | `Unreleased` + `0.8.67 (2026‑07‑06)`；fork 后变更集中在 Unreleased 段 |
| release 主题（0.10.6） | Agent View（`F6` 或 `/view`）、session restore、共享 terminal/desktop 登录、image steering / theme import / mcp switch-account | — |
| fork 点后上游新增 | command-contract 外提、app-server 独立、`/view` 等 | 均未跟进（fork 无） |
| crate/workspace | 46 正式 crate + vendor/codewhale-ratatui + 3 portable-test crates；MSRV 1.98；toolchain 固定 1.100.0 | 11 成员（`backend/*` + `tui*`）；rust-version 1.88；toolchain stable |
| 引擎架构 | 单一共享 engine（TUI/CLI/desktop 分发、headless exec、web client、ACP server、app-server 六形态） | 主 TUI（`AutoSphere-Desktop`）+ 独立 Tauri 壳 + Vite 前端 + runtime HTTP/SSE API |
| workflow 执行器 | workflow-py（python 沙箱） | workflow-js (quickjs 沙箱) |
| web / codewhale.net 社区站 | 社区站（Next.js 16 / React 19 / Tailwind/Stripe/Cloudflare） | 前端应用（Vite 8 / React 19 / xterm），面向本地 runtime API |
| 生态底座 | 6 类 平台 provider、scope 扩展、telemetry-ingest/stats Workers | 无（软移除）；改为 hermes-desktop/console 配套 |
| 工程文档 | ~100 份用户指南/RFC/reference/i18n | 15 份编码设计文档（01‑15）+ safety-docs + runbook（中英双语） |
| 其余独有 | account-cli、cloud-facts、app-server-(protocol)、command-contract、commands、lane、net、notify、sanitize、state | /llm-mode 双模式路由、hermes supervisor、许可证签发、打包流水线、ConPTY 验证、批量别名、prompt-history 存储 |

> 说明：上游当前（0.10.6）晚于 fork 点（0.8.67），“上游有而 fork 无”的组件（web 站、Chat 桥、cloud-facts 等）多为上游 fork 点之后新增，不能简单归因于 fork 删除；fork 独有面则以本清单为准。

---

## 四、演进证据索引（关键文件）
- **工程结构**：`auto-sphere-coding-assistant-app/Cargo.toml`、`tui/Cargo.toml`、`backend/*/Cargo.toml`、`rust-toolchain.toml`
- **Hermes**：`README.md:9–26`、`docs/05–07–*.md`、`docs/README.md`、`tui/src/hermes_supervisor.rs`、`hermes_memory.rs`
- **桌面**：`desktop/src-tauri/Cargo.toml`、`desktop/scripts/package-bin.js`、`docs/08–10–*.md`、`docs/safety-docs/*`
- **前端**：`frontend/package.json`、`frontend/src/*`、`docs/11-backend-api.md`
- **打包/授权**：`scripts/build-delivery-coding-assistant.ps1`、`scripts/make-delivery.ps1`、`scripts/license-issue.ps1`、`scripts/verify-license-contract.py`、`scripts/smoke-license-flow.ps1`、`scripts/verify-compact.py`、`scripts/README.md`
- **提示词历史**：`docs/13–15–*.md`、`tui/src/composer_history.rs`、`composer_stash.rs`
- **自愈**：`docs/12-runtime-self-healing.md`、`tui/CHANGELOG.md`
- **命令/i18n**：`scripts/gen-command-reference.py`、`tui/src/commands/*`、`tui/locales/en.json`

---

## 五、评估局限与不确定项
1. git 历史已清洗（全部 `commit --`），无法做提交/时间线精确归因；本清单以文件树、清单文件与文档标注日期（2026‑09‑15 建库、10‑01 评估、10‑28 提示词历史、12‑14 安全加固与打包）为证据。
2. 分叉分支基线不精确：fork 保留 0.8.67 changelog 且版本号停在 0.8.67，但上游在该版本之后仍有清理；“继承自分叉 / fork 自源”的边界以 fork 仓库存在而上游当前树不存在为准。属保守下界。
3. 未执行构建/测试：仅静态比对，hermes/bin 的监督、许可证在 TUI 本体不强制（壳内强制）等存在细节来自源码阅读，未运行验证。
4. 外部依赖：打包流程依赖兄弟仓库 `evolver-engine-rust`、`hermes-agent-rust-app`；缺失兄弟仓库时完整交付打包中断（scripts/README 提及的环境依赖项）。

