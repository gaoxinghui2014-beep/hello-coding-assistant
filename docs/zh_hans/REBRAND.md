# 更名：迁至 Coding Assistant

> 英文原文：[REBRAND.md](../REBRAND.md)。
> 最后与英文同步日期（last synced with English revision）：2026-12-25。

从 **v0.10.6** 起，本项目以自己的名字发布：**Coding Assistant**。人们输入、写进脚本或读到的
每个表面——命令、crate、环境变量、路径、提示文案与文档——现在都使用这个名字。本文列出改了
什么、没改什么、如何导入原有状态，以及哪些端点只是占位、需要接入你自己的后端。

## 速览（TL;DR）

```bash
# 1. 用 Coding Assistant 的二进制替换旧版。
cargo install --path crates/cli --locked --force   # 或使用发布包 / npm 包

# 2. 导入旧名称写入的状态（可选；旧目录会保留）。
powershell -NoProfile -File scripts/import-state.ps1 -From "$HOME/.codewhale"

# 3. 在 shell 配置中改掉环境变量名，然后检查安装。
coding-assistant doctor
coding-assistant
```

## 改了名字的部分

| 对象 | 之前 | 之后 |
|---|---|---|
| 安装后的命令 | 旧产品名，以及短别名 `codew` | `coding-assistant`，短别名 `ca` |
| npm 包 | 旧名称 | `coding-assistant` |
| crate 与二进制 | `*-codewhale*` | `coding-assistant-cli`、`coding-assistant-tui`、`coding-assistant-*`，以及随附服务 `hermes-agent-server` |
| 环境变量 | `CODEWHALE_*` | `CODING_ASSISTANT_*` |
| 主目录 | `~/.codewhale/` | `~/.coding-assistant/` |
| 工作区目录 | `.codewhale/` | `.coding-assistant/` |
| 发布产物 | 旧名称 | `coding-assistant-<platform>`、`ca-<platform>` |
| 校验清单 | 旧名称 | `coding-assistant-artifacts-sha256.txt` |
| 第一方提供商 | 旧 id 与别名 | id `coding-assistant`，表键 `coding-assistant`，别名 `ca-api`、`coding-assistant-api`、`coding-assistant-cloud` |
| 代码仓库 | 旧地址 | `https://github.com/coding-assistant-hq/CodingAssistant` |

Rust 标识符遵循同样的规则：模块与 crate 用 `coding_assistant_*`，类型用 `CodingAssistant*`，
环境变量用 `CODING_ASSISTANT_*`。

## 没有改的部分

- **模型提供商**：`DEEPSEEK_API_KEY`、`DEEPSEEK_BASE_URL`、`DEEPSEEK_MODEL`、
  `DEEPSEEK_PROVIDER`、`DEEPSEEK_PROFILE`，DeepSeek 的模型 ID，以及其他所有提供商集成的
  名称与行为都不变。
- **协议**：兼容 OpenAI 与 Anthropic 的线上格式、`config.toml` 的结构（除上面的第一方提供商
  名称外）、会话文件与技能目录都与原来一致。
- **旧 `.deepseek` 状态的读取回退**：仍然优先使用 `~/.coding-assistant/`，`~/.deepseek/` 继续
  作为旧版回退被读取。

## 占位的云端端点

云端功能此前与旧名称共用基础设施。本版本中它们的地址是 `coding-assistant.net` 下的占位域名：

| 功能 | 占位主机 |
|---|---|
| 账号登录与会话同步 | `app.coding-assistant.net` |
| Coding Assistant 云端 API | `api.coding-assistant.net` |
| 遥测上传 | `telemetry.coding-assistant.net` |
| 网站、插件市场、更新检查 | `coding-assistant.net` |

那里没有服务在监听。因此在你把这些地址指向自己的后端之前，账号登录、云同步、遥测上传、更新
检查与远程插件市场会失败或保持静默（配置键与环境变量不变，只是默认主机换了）。所有本地功能
——提供商、工具、会话、技能、记忆、MCP、Hermes 网关——都不依赖它们；如果你没有自建收集端，
请保持遥测关闭。

## 实际迁移

### 环境变量

只换了产品前缀，后缀不变。

| 之前 | 现在 |
|---|---|
| `CODEWHALE_LLM_MODE`、`CODEWHALE_HERMES_URL` | `CODING_ASSISTANT_LLM_MODE`、`CODING_ASSISTANT_HERMES_URL` |
| `CODEWHALE_HOME` | `CODING_ASSISTANT_HOME` |
| `CODEWHALE_CONFIG_PATH` | `CODING_ASSISTANT_CONFIG_PATH` |
| `CODEWHALE_*`（其他） | `CODING_ASSISTANT_*` |

旧名称不再被读取：请在 shell 配置、CI 和脚本里改名。`DEEPSEEK_*` 属于另一类变量（提供商凭据与
路由覆盖），不受影响。

取值内部的前缀同理：例如短别名 `codew` 现在是 `ca`；而 `cwwb_`、`cwrp_`、`cwc_key` 这类
令牌前缀（已签发的凭据、协议 ID）**保持原样**，以便既有令牌与客户端继续工作。

### 旧名称写入的状态

Coding Assistant 把自己的状态放在 `~/.coding-assistant/`（或 `$CODING_ASSISTANT_HOME`）。
它不会自行读取旧的主目录。`scripts/import-state.ps1` 会把旧目录复制过来，并且不改动源目录：

```powershell
# 把 ~/.codewhale 复制到 ~/.coding-assistant，并改写 .env 文件里的键名。
powershell -NoProfile -File scripts\import-state.ps1 -From "$HOME\.codewhale"

# 只列出将要复制的内容。
powershell -NoProfile -File scripts\import-state.ps1 -From "$HOME\.codewhale" -WhatIf

# 工作区级的目录。
powershell -NoProfile -File scripts\import-state.ps1 -From "D:\work\project\.codewhale" -To "D:\work\project\.coding-assistant"
```

脚本会复制 `config.toml`、`.env`、`sessions/`、`skills/`、`tasks/`、`memory/`、`mcp.json`、
`prompt_history/` 等文件；目标已存在时跳过（除非加 `-Force`）；对复制过来的 `.env` 文件，会把
`CODEWHALE_*` 键改写成 `CODING_ASSISTANT_*`。

导入后，用 `coding-assistant doctor`、`coding-assistant sessions` 和
`coding-assistant skills` 确认状态。确认满意之前请保留旧目录；不再需要时自行删除。导入脚本
不会删除任何东西。

### 配置键

属于产品自身的 `config.toml` 表随产品一起改名：

| 之前 | 现在 |
|---|---|
| `[providers.codewhale]`（以及别名 `cw-api`、`cw_api`、`codewhale-api`） | `[providers.coding-assistant]`（别名 `ca-api`、`coding-assistant-api`、`coding-assistant-cloud`） |
| `provider = "codewhale"` | `provider = "coding-assistant"` |
| `hermes.mode`、`hermes.url`、`hermes.bin` | 不变 |

### 重新构建开发检出

路径更名移动了几个入库目录（`vendor/coding-assistant-ratatui`、
`crates/*/coding-assistant-notices/`、`crates/engine/extension-host/dist/`）。拉取代码后，如果
残留的构建产物仍带着旧 crate 名，请执行 `cargo clean`；如果扩展宿主的摘要发生漂移，请在
`crates/engine/extension-host` 里用 `npm run build` 重新打包。

## 为什么改名

Coding Assistant 是产品自己的名字：面向开源与开放权重编码模型的智能体终端与引擎。项目起步
时所用的 DeepSeek 与其他提供商一样保留为第一等支持；本地还可运行 Hermes 智能体服务，让会话
彼此学习（见 [LLM_GATEWAY.md](LLM_GATEWAY.md)）。

## 反馈更名相关问题

如果迁移中安装出了问题，请在
<https://github.com/coding-assistant-hq/CodingAssistant/issues> 提交 issue，并附上：

- `coding-assistant --version` 的输出；
- 使用的安装方式（发布包、npm、cargo、手动）；
- 执行的完整命令与完整报错输出。

## 署名

`LICENSE`、`NOTICE`、`.mailmap`、`.github/AUTHOR_MAP` 与 `docs/CONTRIBUTORS.md` 有意保留了
上游项目的名称与版权行；它们记录了本产品所基于代码的作者。
