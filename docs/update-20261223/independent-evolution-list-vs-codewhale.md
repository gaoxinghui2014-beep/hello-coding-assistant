# auto-sphere-coding-assistant-app 独立演进清单（对照 Codewhale-main）
-> 基准（参照系）：`Codewhale-main`（Codewhale 开源 Rust coding agent，本评估所用快照版本 **v0.10.6**，CHANGELOG 顶部 `# [0.10.6] - 2026-12-22`）
-> 评估对象：auto-sphere-coding-assistant-app（**v0.8.67**，git 提交 `HEAD` `8ecabbb` 2026-12-14）
-> 评估方法：静态对比两仓库的目录树、`Cargo.toml` / `package.json` 清单、README、CHANGELOG 源头与 docs 设计文档集；未执行构建/运行。
-> 注意：eval 对象的 git 提交信息已清洗（全部为 `commit --`），无法提供提交归因；证据以文件树、清单文件与文档同源为准。

## 【*】使用定位（2026-12-23 更新）
本文件是 fork 已发生独立演进的**被记录与评估**（证据引自本机可访问的 fork 仓库）。在**无法访问 fork 代码的新机器**上仅凭本文件无法复刻：复刻基线应为 `Codewhale-main` **v0.10.6**（46 crate），且上游已原生包含部分“演进项”（`composer-history` / `runtime-web` / `constitution` / `fleet` / `workflow` 命令等）。请在同样位于本目录的 `reimplementation-plan.md` 中按 50 调整清单与 52 基线映射表执行——该计划已包含新可执行的 D0 与决策门（60–63）。

## 一、评估结论（TL;DR）
auto-sphere-coding-assistant-app 从 Codewhale 约 **v0.8.67** 的某个分支拉出后，在 2026-09-11 ~ 2026-12-14 的约三个月内进行了实质独立演进，方向上与上游此后（0.8.67 → 0.10.6）的演进**已经完全分叉**。

| 维度 | 上游 Codewhale（0.10.6）继续的方向 | 本 fork（0.8.67）独立演进的方向 |
| ---- | ---- | ---- |
| 产品形态 | TUI/CLI、官方分发网页安装包 | 社区网站 `web/`（Next.js）、npm 包、自编译 + Tauri 2 桌面壳 + Vite/React 浏览器前端（Windows 一等公民），主 TUI 二进制改名 `AutoSphere-Desktop` |
| 进化能力 | 进程内（memory/skills/Fleet 等仍在引擎内） | 对接外部 `hermes-agent-rust-app` 网关（服务化自主进化，方案 B），LLM 调用双模式 `direct` / `hermes` |
| 商业化 | 开源社区运营、Stripe 站点、telemetry Workers | 许可证体系（RSA/AES-GCM/MAC 绑定/反逆向）、一键交付打包流水线（manifest/SHA256/自验） |
| 生态 | 新增 `support-cloud-facts`/ACP、大量 Chat 平台集成（dingtalk/feishu/telegram/weixin 等） | 砍掉上游 `web/npm/integrations/telemetry` 等生态面，**专注中文单机交付闭环** |
| 工程规模 | 46+ crate 多包 workspace | 收敛为 11 成员 `backend/*` + `tui*`，新增 `code-compact`、`workflow-18` 两个全新 crate |

**核心判断**：fork 的独立演进集中在 **5 根主线**
① → Hermes 自主进化服务化集成
② → 桌面/前端/移动多形态产品化
③ → 授权与反逆向的商业化加固
④ → 中文体验与国产 Provider 适配
⑤ → 工作流/压缩/自验证等工程工具变化。

## 二、演进清单（分模块）
### A. 工程结构与工具链重构
# | 演进内容 | 对照 Codewhale | 证据 |
| ---- | ---- | ---- |
| A1 | **workspace 收敛**：由上游诸多 crate 仓库收敛为 `[workspace members = ["backend/*", "tui*"]` 共 11 成员；上游 46 个正式 crate + vendor + 3 个 portable-test crate | Cargo.toml:1-5 vs Codewhale-main/crates/* |
| A2 | **主 TUI 二进制改名 AutoSphere-Desktop**（`tui/` crate），大量上游 crate 能力合并进单一 `tui/src`（100+ 模块；上游 `crates/tui` 仅承担 UI，能力散在 46 crate） | `tui/Cargo.toml:2,20-21`；`tui/src/` 目录清单 |
| A3 | **backend 抽象 10 个核心 crate**：build-support / config / expolicy / protocol / release / secrets / tools / workflow / workflow-js / code-compact；上游同名/近似 crate（workflow-js 本 fork 改为 workflow-js） | `backend/Cargo.toml`（每个 `description`） |
| A4 | **工具链与版本锁定**：`rust-toolchain.toml` 用 `channel = "stable"`，`workspace rust-version = "1.88"`；上游固定 `1.100.0`（含 clippy/rustfmt 组件、MSRV 1.98） | `rust-toolchain.toml`、`Cargo.toml:20` |
| A5 | **架构自描述 + 工作流**：`Cargo.toml` 直接维护共享依赖表 + profile 决策注释（release 不开 `panic=abort` 以便 TUI panic 监督 `catch_unwind`）；上游依赖按 crate 分散 | `Cargo.toml:26-73`（workspace dependencies）、`profile.release` |
| A6 | **移除上游生态面**：无 `web/`（Next.js 社区站）、`npm/`、`integrations/`（6 类 Chat 桥）、`extensions/vscode`、`net/`、`telemetry-ingest/stats`、`deploy/`；上游全部保留；两仓库根目录对照 |

## B. Hermes 自主进化服务化集成（方案 B）——最显著的演进
- **双模式 LLM 调用**：`direct`（直连 Provider，等价独立版）/ `hermes`（经本地 `127.0.0.1:8001` OpenAI/Anthropic 兼容网关透传，保留自身工具调用循环）；默认由 `.env` 的 `CODING_ASSISTANT_LLM_MODE` 控制，TUI 通过 `--llm-mode {direct|hermes} [--save]` 切换并持久化。网关不可用时自动回落 `direct`（FR-8；面板显示回落状态）。
- **进化观测与记忆注入**：`hermes` 侧观测会话流量并按技能积累 `hermes/data/`；可选给进化快照注入系统提示词（`CODING_ASSISTANT_HERMES_MEMORY_INJECT`，默认关）；配套命令 `hermes-skills`、`hermes-memory`、`hermes-util`、`hermes-desktop`。
- **监管与随包交付**：`tui/src/hermes-supervisor.rs` 启动/监督/复用 `hermes-agent-server`（`bin` 形式随交付包交付）；`tui/src/hermes-memory.rs` 管理已积累记忆；`hermes-desktop` 打开 Hermes Agent Console 桌面端。
- **完整需求-设计-计划文档**：`docs/01-04`（方案 A 自建引擎，已归档）+ `docs/05-07`（方案 B 服务化集成，现行），包括路由更新说明（2026-10-02：从“进程内自建进化引擎”转向“服务化集成”）。
- **证据**：`README.md:9-26`、`docs/README.md`（含 `One-minute version` 与路由更新）、`tui/src/hermes-supervisor.rs`、`.env.example:24-38`。

## C. 桌面端 Desktop（Tauri 2）
- **全新桌面形态**：`desktop/src-tauri/` 为独立 workspace（`[workspace]` 独立声明避免被父 workspace 吸收）；Tauri 2 亮 `tray-icon/dialog/notification/single-instance/window-state` 插件；自述 “AutoSphere Coding Assistant desktop shell (Tauri 2)”。
- **后端通信 + 健康探测（health-probe）、端口重试**：`cargo serve --http` 启动后端、双锁标记（`desktop/src-tauri/src/lib.rs`）。
- **刻意与上游 ZCode 差异**：`docs/09` 明确补充 “外壳用 Electron → Tauri 2（全 Rust）”；传输协议 WebSocket Channel RPC + HTTP REST + SSE；严格隔离 TUI 与桌面交互变更，以 ZCode 为 UI 对齐基线但逐程重交付。
- **7 语言子集配置**：桌面端内置 `en/zh-Hans/zh-Hant/pt-BR/es/fr/vi` 语言切换（`lib.rs:201-223`）。
- **证据**：`desktop/src-tauri/Cargo.toml:5-22`、`desktop/scripts/package-bin.js`（exe → .bin 改名）、`docs/08-10`（需求/设计/计划）。

### D. 前端 Web 端（Vite + React 19 + xterm）
- **全新前端应用**：`frontend/`（`@auto-sphere/coding-assistant-frontend`）Vite 8 + React 19 + TypeScript + `@xterm/xterm`（浏览器内终端模拟）+ TanStack Virtual；含 `api/`（runtime 客户端）、`src/bridge/desktop.ts`（桌面桥）、`src/features`（命令面板/虚拟时间线/管理/快捷键/错误边界）、`i18n.tsx + locales`。
- **统一 runtime API**：前端复用后端 `runtime-api`（HTTP + SSE 事件契约），不复制业务逻辑；`docs/11 backend-api.md` 定义了关键端点（含鉴权）。
- **移动端页面**：`tui/src/runtime_mobile.html` — TUI 内联的移动 web 入口页，配备 `remote_setup` / OAuth / 二维码（`tui/Cargo.toml` 含 `qrcode` / `oauth2`）。
- **证据**：`frontend/package.json`、`frontend/src/` 清单、`docs/09 & docs/11`。

### E. 商业化授权与反逆向（2020-12-14 安全加固）
- **许可证机制**：RSA-PSS 签名的 `AB1` 信封，AES-GCM 加密 `start`/累计用量/时长/升级字段；时钟篡改容忍；MAC 绑定；Windows 注册表存储（`desktop/src-tauri/src/license.rs`，~1090 行）；公钥随包（`desktop/src-tauri/license-public-key.pem`）。
- **工具链附属**：`scripts/license-issue.ps1`（签发）、`scripts/verify-license-contract.py`（核验合约）、`scripts/smoke-license-flow.ps1`（签发+核验冒烟，必须输出 `Smoke passed`）。
- **打包注入**：`build-delivery-coding-assistant.ps1 -isLicensedDuringPackaging` 在打包期注入已签发许可证到 `config.toml`；支持 `-LicensePrivateKeyPath-LicenseStartTimestampSeconds-LicenseEndMac-LicensePublicKeyId`。
- **文档**：`docs/safety-docs/`（01 需求 / 02 模块设计 / 03 开发计划 / 04 发布前一致性审计，2026-12-14 封版）。
- **证据**：`scripts/README.md`、`desktop/src-tauri/Cargo.toml:28-32`（`rsa/aes-gcm/getrandom`）、`docs/safety-docs/README.md`。

### F. 一键交付打包流水线（Windows/PowerShell）
- **单命令产出**：`scripts/build-delivery-coding-assistant.ps1` 产出组合交付树 — `coding-assistant.exe` + `hermes-agent-server` + `.bin` + 桌面壳 + `config/.env` 模板 + `data/logs` 骨架。
- **manifest.json**（版本 + SHA256 + USAGE 文档）内置产物自校验（任何缺失即失败）。
- **增量与复用**：`-Force` 之外默认增量，保留用户数据（`hermes/data/`、`data/prompt_history/`）；`-SkipBuildApp/-SkipBuildHermes` 复用 artifacts；依赖兄弟仓库 `evolver-engine-rust`（path 依赖）与 `hermes-agent-rust-app`，支持跨机打包（`-CodingAssistantRoot`）。
- **验证链脚本**：`smoke-delivery.ps1`（hermes 链路端到端；检查保真度一致-散列 tools 等级、源码或 chunk/[DONE] 顺序、H-03 进化规格计数）；`verify-delivery-contract.py`（ConPTY 键的演示历史 E2E 断言；等待 `README` 落盘、`Ctrl+I` 回滚、`Ctrl+Y` 剪贴板）。
- **证据**：`README.md:101-107`、`scripts/README.md`（release runbook，2026-12-14 生成）。

### G. 提示词历史（composer history，2026-10-20）
- **会话隔离高压缩存储**：`data/prompt_history/` 会话键 `jsonl`，每会话 100 条，目录修剪；`Ctrl+T/L` 输入区间、`Ctrl+Y` 无边界拷贝快照、`/history` 面板与清空。
- **实现**：`tui/src/composer_history.rs`，后端 CONTEXT 修剪分发（docs/14 D1-D9 决策，JSONL 多行安全，存量取代不迁移）。
- **文档树**：`docs/13`（需求 V1.1）、`docs/14`（技术设计）、`docs/15`（开发计划 4.5 人日、WBS、DoD、DoR、15 步手工验证、9 项风险登记册）。
- **配套命令**：`/stash`（草稿暂存）、`/history`、`/purge`（外科手术式裁剪历史）。
- **证据**：`docs/13-15.md`、`tui/src/composer_history.rs`、`tui/src/composer_stash.rs`、`scripts/verify-delivery-contract.py`。

### H. 运行时自愈（runtime self-healing）
- **LoopGuard 混乱状态检测**：`docs/12` 定义卡壳/失速的检测与恢复；`wake` 唤醒沉睡引擎（重启并恢复会话）。
- **恢复快照**：超长 turns 每 45 步持久化快照；离线队列对每次入队持久化；`/queue` 可查看/编辑待发消息。
