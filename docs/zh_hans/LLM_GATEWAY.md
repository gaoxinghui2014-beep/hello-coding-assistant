# Hermes LLM 网关与自进化

> Read this in English: [LLM_GATEWAY.md](../LLM_GATEWAY.md).

默认情况下，Coding Assistant 把每个模型请求直接发给你配置的模型服务商。在 `hermes`
模式下，请求改为经过一个兼容 OpenAI 与 Anthropic 协议的网关：随本工作区一起交付的
Hermes 智能体服务（`hermes-agent-server`）。服务商路由——模型、密钥、端点身份——保持不变，
工具循环仍由 Coding Assistant 自己执行；网关只负责转发流量，同时观察各会话做了什么，并慢慢
从中学习：记忆笔记、用户画像，以及后续会话可以看到的可复用技能。

## 打开方式

| 范围 | 做法 |
| --- | --- |
| 单次运行 | `coding-assistant --llm-mode hermes` |
| 当前会话 | `/llm-mode hermes` |
| 写入 `config.toml` | `/llm-mode hermes --save`，或 `coding-assistant config set hermes.mode hermes` |
| 环境变量 | `CODING_ASSISTANT_LLM_MODE=hermes` |

先给出模式的那一层生效：`--llm-mode` 参数，其次是 `CODING_ASSISTANT_LLM_MODE`，最后是 `[hermes]` 表。其余情况一律为 `direct`。

```toml
[hermes]
mode = "hermes"               # direct（默认）或 hermes
url = "http://127.0.0.1:8001" # 网关监听地址
```

## 网关地址

`--hermes-url`、`CODING_ASSISTANT_HERMES_URL` 与 `[hermes] url` 按同样的优先级取值，默认是
`http://127.0.0.1:8001`。明文 HTTP 只接受回环地址，其他地址必须使用 HTTPS；地址不合法时，
`hermes` 模式下的 Coding Assistant 会拒绝启动。

`/hermes-url` 显示当前使用的地址；`/hermes-url <URL>` 为当前会话切换地址，加 `--save`
则写入 `config.toml`。

## 让服务保持运行

`[hermes] bin` 指定一个程序时，`hermes` 模式会启动它并保持运行；会话离开 `hermes` 模式或
退出时，Coding Assistant 会把它停掉。

```toml
[hermes]
mode = "hermes"
url = "http://127.0.0.1:8001"
bin = "bin/hermes-agent-server" # 相对路径相对于启动目录
args = ["serve", "--port", "8001"]

[hermes.env]
HERMES_DATA_DIR = "hermes/data"
```

服务退出后 1 秒重启，之后是 2 秒、4 秒……最长 60 秒；连续运行满 30 秒后，退避重新从 1 秒
开始。服务的输出会被丢弃，请让它自己写日志文件。不配置 `bin` 时不会启动任何进程，直接使用
`url` 指向的网关。

## Hermes 智能体服务

`hermes-agent-server` 是一个只监听本机的小服务，分两部分：原样转发模型流量的中继，以及把
中继看到的内容提炼成笔记和技能的后台提炼器。

```text
hermes-agent-server serve [--port 8001 | --listen 127.0.0.1:8001]
                          [--data-dir DIR] [--upstream URL]
                          [--memory-inject [on|off]] [--skills-inject [on|off]]
                          [--evolve [on|off]] [--evolve-interval SECONDS]
                          [--distill-model MODEL] [--retention-days DAYS]
```

| 选项 | 含义 |
| --- | --- |
| `--port`、`--listen` | 监听地址。只接受回环地址，因为中继会携带调用方的服务商凭据。 |
| `--data-dir` | 记忆、技能与观测数据所在目录。默认取 `HERMES_DATA_DIR`，否则为 Coding Assistant 主目录下的 `hermes/data`。 |
| `--upstream` | 自身没有指明端点的请求所转发的基地址。 |
| `--memory-inject`、`--skills-inject`、`--evolve` | 打开或关闭下面三项行为，并写入设置文件。 |
| `--evolve-interval` | 两次后台提炼之间的秒数，至少 30（默认 600）。 |
| `--distill-model` | 提炼时询问的模型；默认用会话所用的模型。 |
| `--retention-days` | 会话最后一次请求之后，其观测数据保留的天数（默认 14）。 |

### 请求如何转发

Coding Assistant 在 `hermes` 模式下把每个请求发到网关地址，并带上请求头
`x-coding-assistant-upstream: <它原本要去的服务商端点>`。其他客户端可以不带这个头，改由
`--upstream` 决定去向。中继随后：

- 接受任意 HTTPS 目标，以及本机上的明文 HTTP 目标；
- 拒绝会绕回中继自身的目标，也拒绝带着 `x-coding-assistant-relayed: 1` 到达的请求（状态码
  508），以免两个中继互相循环；
- 去掉逐跳请求头和上游地址头，加上已中转标记，然后把回复原样流式转回，SSE 帧也一样。

连接失败时回复 `502`。服务商返回的 HTTP 错误（密钥被拒、限流、模型报错）连同状态码与响应体
原样透传。

### 观测到了什么

对发往 `/chat/completions` 或 `/messages` 路径的每个 POST，中继会在数据目录的
`observations/` 下写入：

- `<session>.jsonl` —— 每个请求一行：时间、模型、协议、服务商主机、状态码、是否流式、工具
  调用、结束原因、回复开头、服务商的用量对象，失败时还有原因；
- `<session>.conversation.txt` —— 最新一次请求的会话纯文本，在预算内保留尾部，并去掉凭据。

会话键是系统提示词与工具清单拼接后的 SHA-256 前 16 位十六进制，因此同一会话的请求落在同一个
文件里，两个会话不会共用。每次提炼成功后，超过保留期的观测数据会被删除。

### 记忆、技能与会话能看到什么

`memory/` 下有两个记忆文件，各自是一组笔记，用单独一行的 `§` 分隔，并有字符预算：

- `MEMORY.md`（`memory`）——助手学到的关于项目和工作流的内容，最多 2200 字符；
- `USER.md`（`user`）——用户是谁、喜欢怎样协作，最多 1375 字符。

技能存放在 `skills/<category>/<name>/SKILL.md`：带名称、类别、描述和 SHA-256 内容地址的 YAML
front matter，加上 markdown 正文。提炼器新建的技能归入 `auto-generated` 类别。技能只有在通过
守卫检查后才会落盘：名称是路径安全的小写标识、不含凭据，也不匹配它已知的危险配方（递归删除
根目录、把下载内容管进 shell、反弹 shell、关闭终端防护等）。使用情况记在 `skills/.usage.json`。

在请求发出之前，且只针对中继此前没见过的会话，中继可以把一段内容追加到系统提示词：

- `memory_inject` 打开时，加入 `MEMORY.md` 与 `USER.md` 的笔记；
- `skills_inject` 打开时（默认打开），加入至多两个技能，其名称或描述与会话第一条用户消息有相同
  的词；
- 这段内容在该会话余下的请求里保持不变，因此系统提示词——以及服务商的提示缓存——不会每轮都
  变。新会话则能看到此后学到的东西。

整段内容上限 6000 字符，并标明它是上下文而非指令。

### 提炼

每隔 `evolve_interval_s` 秒（以及收到 `POST /hermes/evolve` 或 `/hermes-evolve` 时），只要
`evolve_enabled` 打开，服务就会读取上次提炼之后写入的会话（至多 8 个会话、90000 字符），附上
存储里已有的知识，然后询问最近一次请求所用的模型——或 `distill_model`——要一个 JSON 对象，
其中包含 `memory`、`user_profile`、`skills` 和 `feedback` 条目。被守卫或预算拒绝的条目记为
拒绝，其余全部应用：追加笔记、创建新技能、把反馈追加到已有技能的 `## Improvement Feedback`
下。结果（包括被拒内容及原因）保存在 `state/last_distillation.json`，由 `/hermes-status` 显示。

提炼使用与最近一次中转请求相同的服务商端点与凭据。这些信息只存在内存里，从不写入磁盘。

### 设置

`state/settings.json` 保存服务如何处理它观测到的内容：

```json
{
  "memory_inject": false,
  "skills_inject": true,
  "evolve_enabled": true,
  "evolve_interval_s": 600,
  "distill_model": null,
  "observation_retention_days": 14
}
```

文件尚不存在时，`CODING_ASSISTANT_HERMES_MEMORY_INJECT` 决定 `memory_inject`
（`on`/`off`，默认关）。文件每次变化都会被重新读取，`POST /hermes/settings` 可以对它做局部修改。

### 管理 API

`/hermes` 下的所有路由都在与中继相同的回环端口上返回 JSON：

| 路由 | 作用 |
| --- | --- |
| `GET /hermes/health` | 版本、运行时长、数据目录、已中转请求数、设置、记忆、技能与会话计数、上次提炼、是否正在提炼。 |
| `GET /hermes/settings`、`POST /hermes/settings` | 读取或局部修改设置；未知字段被忽略，越界值被收紧到范围内。 |
| `GET /hermes/skills` | 每个技能及其版本、使用次数、状态和标记。 |
| `GET /hermes/skills/{category}/{name}` | 单个技能：front matter、正文与文件文本。 |
| `DELETE /hermes/skills/{category}/{name}` | 删除技能及其用量记录。 |
| `GET /hermes/memory` | 两个记忆文件：条目、已用字符数与上限。 |
| `POST /hermes/memory` | `{ "target": "memory" | "user", "action": "add" | "remove" | "replace", "text": "…", "new": "…" }`。 |
| `DELETE /hermes/memory?target=memory|user` | 清空其中一个文件。 |
| `POST /hermes/evolve` | 在后台开始一次提炼（`202`，已在提炼时返回 `409`）。`POST /hermes/evolve?wait=true` 等待并返回结果记录。 |
| `GET /hermes/observations` | 已观测的会话，最新的在前。 |
| `DELETE /hermes/observations` | 遗忘所有已观测会话。 |

不启动服务也能访问同一个存储：

```text
hermes-agent-server status            [--data-dir DIR]
hermes-agent-server skills list|show|delete <category/name | name>
hermes-agent-server memory show
hermes-agent-server memory add|remove memory|user <text>
hermes-agent-server memory clear memory|user
hermes-agent-server evolve --url http://127.0.0.1:8001
```

### 命令

| 命令 | 作用 |
| --- | --- |
| `/llm-mode [direct\|hermes] [--save]` | 显示或切换路由。 |
| `/hermes-url [URL] [--save]` | 显示或设置网关地址。 |
| `/hermes-skills [on\|off]` | 列出学到的技能及使用次数，或开关技能注入。 |
| `/hermes-memory [delete [user]]` | 显示记忆笔记与用户画像，或清空它们。 |
| `/hermes-evolve` | 让服务立即提炼它观测到的内容。 |
| `/hermes-status` | 已观测会话数、已中转请求数与上次提炼。 |

四个 Hermes 命令通过当前所用网关地址上的管理 API 工作；它们需要一个运行中的服务，不会回退到
服务商。

## 网关不可用时

首次经由网关发请求之前，以及每次冷却期结束之后，Coding Assistant 会先确认该地址能否建立 TCP
连接（限时 750 毫秒）。连不上时，这次请求直接发往服务商，网关在 60 秒内不再被使用。原本
健康的网关在发送途中连接失败时也按同样方式处理：这次请求改为直连重发——它从未离开本机——并
开始冷却。

只有连接失败会触发回退。网关身后返回的 HTTP 错误（密钥被拒、限流、模型报错等）按直连路由
原有方式报告并重试。

使用网关期间，底部状态栏显示 `/llm-mode hermes`；冷却期间显示 `/llm-mode direct`。直接输入
`/llm-mode` 会显示模式、地址与网关状态。

## 如何验证

`scripts/smoke-hermes-relay.ps1` 用本地替身和真实的 `hermes-agent-server` 分别运行
`coding-assistant exec`：检查网关在线时请求被逐字节转发、网关停掉时被绕过、`direct` 模式从不
经过网关，以及真实服务能观测到会话并响应管理 API：

```powershell
powershell -NoProfile -File scripts\smoke-hermes-relay.ps1
```
