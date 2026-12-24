# 基线能力盘点（M1 输出）

> 对象：hello-coding-assistant @ `16ca03f`（= Codewhale v0.10.6 快照，基线标签 `reimpl-baseline`）。
> 用途：逐项回答"fork 的演进项，上游 0.10.6 已经有多少"，作为计划 §2 映射表"是否动工"的证据。**不动工（SKIP）的行以本表为据。**
> 方法：静态核对（`git ls-files` / `git grep` / 读源码与配置）+ 动态核对（用 release 二进制实测，见文末）。
> 状态：✅ 上游原生已有 ｜ ⚠️ 部分具备 ｜ ❌ 缺失需新建。
> 更新：2026-12-24（静态 + release 二进制动态核对完成；debug 二进制侧随 M0 补入，见文末）。

## 盘点表

| ID | fork 演进项 | 上游现状 | 证据 | 与 fork 的差距（只补这一部分） | 动工结论 |
| --- | --- | --- | --- | --- | --- |
| A1/A2 | workspace 单 crate 收取、TUI 改名 | ✅ 维持多 crate | 根 `Cargo.toml` members = 46 个 `crates/*` + `vendor/codewhale-ratatui` + 3 个 `tests/portable-*`；`crates/tui`、`crates/engine`、`crates/runtime` 均在 | 架构选择，不属功能 | **SKIP** |
| A3 | backend 10 crate 拆分 | ✅ 对应 crate 均在 | `crates/{build-support,config,execpolicy,protocol,release,secrets,tools,workflow,workflow-py}` | 仅 `code-compact` 无（见 M 行） | **VERIFY-CONFIGURE** |
| A4 | toolchain / MSRV | ✅ 已固定 | `rust-toolchain.toml`：`1.100.0` + rustfmt/clippy；`Cargo.toml`：`rust-version = "1.98"` | 无 | **跟随上游** |
| B | Hermes 网关、双模式 LLM 路由、supervisor、记忆 | ❌ 无 | `git grep -il hermes` 仅 6 个文件：2 个是本文档集，`.github/AUTHOR_MAP` 是作者别名，其余 3 处（`app-server/src/daemon_socket.rs`、`engine/src/image_attach.rs`、`docs/rfcs/REMOTE_SETUP_DESIGN.md`）是注释/RFC 里的"参考"；命令清单无 `/llm-mode` | 全部 | **BUILD**（M3，G1 降级分支） |
| C | 桌面壳 Tauri 2 | ❌ 无源码 | `Cargo.lock` 无 `tauri`/`tao`/`wry`；无 desktop crate（Codewhale Desktop 在独立仓库 `codewhale-app`，见 CONTRIBUTING"Desktop, shared web UI"节） | 全部 | **BUILD**（M5，G3 不全 → 延后） |
| D | 前端 web | ✅ 有 runtime web | `crates/app-server/src/runtime_api.rs`、`runtime_api/web.rs`、`runtime_web/index.html`；Codewhale-main 的 `web/`（Next.js 社区站）在本仓库已移除（提交 `cdfdc0e`，删 1103 个文件） | fork 的 Vite/React + xterm 前端属另一套实现 | **ADAPT**（M5） |
| E | 许可证体系 / 反逆向 | ❌ 无 | 全 workspace 无 `rsa` / `aes-gcm` 依赖，无许可证签发/校验代码 | 全部 | **BUILD**（M7，clean-room） |
| F | 一键交付流水线 | ❌ 上游无 → **本次已 BUILD** | 上游 `scripts/`：67 py / 65 sh / 8 ps1 / 7 bat，无一键交付/manifest/自检脚本。本次新增 `scripts/build-delivery.ps1`、`scripts/smoke-delivery.ps1`、`scripts/delivery-common.ps1`（见落地日志 M6） | — | **已完成**（M6 首版） |
| G | 提示词历史 | ⚠️ 有，但取向相反 | `crates/tui/src/composer_history.rs`：**单个全局文件** `~/.codewhale/composer_history.jsonl`，上限 `MAX_HISTORY_ENTRIES = 1000`；模块文档写明这是**有意的跨会话回忆**（#366：上箭头可回忆之前会话的提交）；`composer_stash.rs` + `/stash`（`Ctrl-G`/`Ctrl-S`）；`Alt-R` 历史搜索（`docs/KEYBINDINGS.md:71-75`） | fork 规格是**按会话隔离**、每会话 100 条、目录修剪、`/history` 面板与清空 | **加法实现**（M4）：保留上游跨会话历史不动，叠加"按会话存储 + `/history` 面板"；是否替换上箭头的默认回忆范围待确认 |
| H | 运行时自愈 | ⚠️ 大部分原生已有 | 45 秒恢复快照：`crates/tui/src/tui/ui.rs:332` `RECOVERY_SNAPSHOT_INTERVAL = Duration::from_secs(45)`；离线队列：`/queue` + `checkpoints/offline_queue.json`；`launch_resume.rs`、`session_control_acceptance.rs`、`session_export_host.rs` 均在 | 无 `wake` 命令（`docs-manifest` 实测确认）；`Ctrl+I` 回滚 / `Ctrl+Y` 剪贴板热键需对照（上游 `Ctrl-Y` = 空输入时拷贝焦点单元格，`docs/KEYBINDINGS.md:185`） | **VERIFY-CONFIGURE**，仅补 `wake` 与热键差异 |
| I | 命令体系 / 拼音别名 | ✅ 结构与别名均原生已有 | `codewhale docs-manifest` 实测 **112 条命令**（primary 85 / advanced 27），分 9 个组（core / session / config / debug / project / skills / memory / plugins / utility）；`crates/tui/src/tui/views/help.rs` 的 `ROMANIZED_ALIASES`；`/agent`=`daili`、`/compact`=`yasuo`、`/jobs`=`job`/`zuoye`、`/system`=`xitong`、`/skills`=`jinengliebiao`、`/attach`=`fujian`、`/models`=`moxingliebiao` 均已存在 | fork 清单中上游确实没有的：`/rl`（上游为 `/rlm`）、`/wake`、`/history`、`/language`、`/debt`、`/hotan`、`/desktop`；中文命令速查表生成脚本无 | **VERIFY-CONFIGURE** + 生成脚本 **BUILD**（M2） |
| J | i18n / `/translate` / `/language` | ⚠️ 语言包与 `/translate` 已有 | `crates/localization/locales/` 15 种语言包（含 zh-Hans / zh-Hant / ja / pt-BR / es-419 / vi / fr）；`scripts/check-tui-locale-parity.py`；`/translate`：`commands/groups/core/translate.rs` | `/language` 命令无（语言由配置项 `locale` 设定，`config.example.toml:1272`） | **VERIFY-CONFIGURE**；`/language` 按需 `ADAPT` |
| K | 国产 Provider / 成本缓存命令 | ✅ Provider 与命令均已有 | `config.example.toml`：`modelstudio-token-plan` / `modelstudio-coding-plan`（即百炼 Bailian）、`deepseek-v4-flash-0731`（第 941 行）、GLM-5.3/5.4、`zai`、stepfun、moonshot；`crates/engine/src/route_budget.rs`、`crates/core/src/prefix_cache.rs`、`crates/config/src/pricing.rs`；命令 `/cost [details]`、`/balance`、`/tokens`、`/cache [count|calls|inspect|stats|zones|warmup]`（`crates/commands/src/debug/{balance,cache,tokens}.rs`，子命令与 fork 清单一致） | 仅 provider 名不同：fork 的 `zhiru` 在上游叫 `zai` / `modelstudio-*` | **VERIFY-CONFIGURE**，无需动工 |
| L | 工作流 workflow-js | ✅ workflow-py 原生已有 | `crates/workflow-py`（"pure-Rust sandboxed Monty Python scripts that dispatch Codewhale subagents"）；workspace 已依赖 `rquickjs` | JS 脚本属工程选择 | **SKIP** |
| M | 上下文压缩 / code-compact | ⚠️ 压缩已有，提示词注入 crate 无 | `crates/engine/src/compaction.rs`（+ `compaction/`）、`crates/runtime/src/context_budget.rs`、`/compact`（`commands/groups/session/compact.rs`，别名 `yasuo`） | 仅"决策阶梯/强度/护栏"提示词注入（`code-compact` crate）无 | **BUILD** 小 crate（M8） |
| N | 多智能体 / 自动化 | ✅ 原生已有 | `crates/tui/src/agent_profiles.rs`；`commands/groups/core/{subagents,fleet}.rs`、`project/goal.rs`、`task`、`network`、`automation`；`automation_manager`（28 个文件引用）、`goal_loop`（10）、`workspace_trust`（61）、`task_manager`（51）；`slop_ledger` / `scorecard` 在 `crates/cli/src/lib.rs`、`crates/tui/src/lib.rs`、`crates/config/src/tests.rs` 有引用 | 子代理上限 / plan / takeover 面板需对照确认 | **VERIFY-CONFIGURE** |
| O | 移动端页面 / 远程配置 | ✅ 原生已有 | `crates/app-server/src/runtime_mobile.html`、`crates/app-server/src/remote_setup/{mod,bundle,registry}.rs`；`qrcode`（app-server）、`oauth2`（engine）依赖均在 | 无 | **SKIP** |
| P | ConPTY / E2E 验收脚本 | ⚠️ 交付冒烟已 BUILD，ConPTY 键入验证未做 | 本次新增 `scripts/smoke-delivery.ps1`（校验 manifest + 启动二进制 + 网关探测）；上游无 ConPTY 键入式提示词历史 E2E | ConPTY 键入验证脚本（依赖 M4 的 `/history`） | **部分完成**（随 M4 补） |
| R | admin / 管理面板占位 | — | 上游无对应物，fork 侧也仅为占位 | — | **SKIP** |
| S | `/cost` `/balance` `/tokens` `/cache` | ✅ 命令均已有 | `codewhale docs-manifest` 实测：`/cost [details]`（会话成本）、`/balance`（账户余额）、`/tokens`（token 用量）、`/cache [count|calls|inspect|stats|zones|warmup]`（缓存命中/未命中统计） | 无 | **SKIP** |

## 结论摘要

- **直接判 SKIP、不投入工作量**：A1/A2（架构）、A4（工具链）、K、S（Provider 与成本/缓存命令）、L（workflow-js）、O（移动端）、R（管理面板占位）。
- **上游已覆盖、只需核对配置**：A3、D、I 的别名层、J、N，以及 H 的大部分（45 秒快照、离线队列原生已有）。
- **真实缺口（要写代码的）**：
  1. **B** Hermes 双模式路由 + supervisor + 记忆（M3）——最大的一块。
  2. **F + P** 一键交付流水线与验收脚本（M6）——首版已落地，待补 ConPTY 键入验证。
  3. **E** 许可证体系（M7，clean-room）。
  4. **G** 提示词历史的会话隔离布局（每会话 100 条）+ `/history` 面板（M4）。
  5. **C** 桌面壳（M5，受 G3 约束延后）。
  6. **I / H / J 的零散项**：中文命令速查表生成脚本（M2）、`/rl` 别名、`wake`、`/language`（按需）。
  7. **M** `code-compact` 提示词注入 crate（M8）。

> 修正记录：初版曾把 `/modeldb`、`/models`、`/cost`、`/balance`、`/tokens`、`/cache` 记为"上游没有"，原因是只在 `crates/tui/src/commands` 下按文件名查找；这些命令实际定义在 `crates/commands` crate，已由 `codewhale docs-manifest` 实测纠正。

## 动态核对

二进制：`target/release/codewhale.exe`（2026-12-23 构建，对应当前源码）。

| 检查 | 结果 |
| --- | --- |
| `codewhale --version` | `codewhale 0.10.6 (dev)`，exit 0 |
| `codewhale --help` | exit 0；子命令含 `doctor / models / sessions / receipts / resume / init / plugins / exec / agents / review / mcp / web / login / auth / config / update / uninstall`；选项含 `--provider`、`--model`、`--enable/--disable <FEATURE>` |
| `codewhale docs-manifest` | exit 0，309,009 字节 JSON；`slash_commands` = 112 条（primary 85 / advanced 27） |
| fork 提到的 8 个拼音别名 | 8/8 存在：`daili`、`yasuo`、`xitong`、`jinengliebiao`、`fujian`、`zuoye`、`bangzhu`、`jihua` |
| fork 清单里的命令 | 有：`model`、`models`、`modeldb`、`provider`、`router`、`rlm`、`cost`、`balance`、`tokens`、`cache`、`translate`；**无**：`rl`、`wake`、`history`、`language`、`debt`、`hotan`、`desktop` |

debug 二进制（M0 + M2 + M3 改动，2026-12-24 11:10 构建，`16ca03f528e6`）：`target/debug/codewhale.exe`。

| 检查 | 结果 |
| --- | --- |
| `codewhale --version` | `codewhale 0.10.6 (16ca03f528e6)`，exit 0 |
| `codewhale --model deepseek-v4-flash --help` | exit 0；新增 `--llm-mode <MODE>`、`--hermes-url <URL>` |
| `codewhale docs-manifest` | exit 0，318,700 字节；`slash_commands` = **114 条**（在原 112 条基础上新增 `/llm-mode`、`/hermes-url`，均为 `core` / `primary`）；每条都带 `description_key` 与 `group`；9 个分组齐全 |
| 8 个拼音别名 | 在 `docs-manifest` / 速查表中仍为 8/8（`daili`、`yasuo`、`xitong`、`jinengliebiao`、`fujian`、`zuoye`、`bangzhu`、`jihua`） |
| 中文命令速查表 | `docs/update-20261223/command-reference.zh-Hans.md` 由 `scripts/gen-command-reference.py` 从该 manifest + `zh-Hans.json` 生成，114 条，`--check` 为 `up to date` |
| Hermes 模式 | `scripts/smoke-hermes-relay.ps1` **8 个阶段全部 PASS**（直连、经网关转发、网关宕机回退、恢复、直连绕过、`CODING_ASSISTANT_LLM_MODE` 兼容、`--llm-mode` 参数、`[hermes] bin` 进程监督）；可从 `scripts/` 目录直接运行（自动选 debug 二进制） |
| CLI lib 单测（M0 DoD） | `RUST_MIN_STACK=16777216 cargo test -p codewhale-cli --lib` → 419 passed / 0 failed（不带该变量 debug 会栈溢出，仓库 CI/`scripts/dev-cargo.sh` 默认设置） |
| 本次新增模块单测 | engine：`llm_gateway` 12、`client::gateway` 6、`runtime_options` 5；tui：`llm_route` 4、命令分发/别名/帮助主题 4；config：`hermes_tests` 6；localization：54 |
| feature 注册表测试 | `cargo test -p codewhale-tui --test feature_registry`：本次新增的 `hermes-llm-gateway` 行校验通过；测试仍报 2 个问题，均为**基线已有**的 `merch-interest` 行（其 `docs`/`owner` 路径 `web/...` 在 HEAD 已不存在，上游删除了 `web/` 目录）→ 记入基线失败集，未改动该行 |

> 说明：表格上方"无：`rl`、`wake`、`history`、`language`、`debt`、`hotan`、`desktop`"仍是 fork 需求清单视角的差异；本次新增的 `/llm-mode`、`/hermes-url` 是计划 M3 的产物，不在 fork 原清单中。
