# Hermes LLM 网关

> Read this in English: [LLM_GATEWAY.md](../LLM_GATEWAY.md).

默认情况下，Coding Assistant 把每个模型请求直接发给你配置的模型服务商。在 `hermes`
模式下，请求改为经过一个兼容 OpenAI 与 Anthropic 协议的网关（通常是同一台机器上的
Hermes agent 服务）。服务商路由——模型、密钥、端点身份——保持不变，工具循环仍由
Coding Assistant 自己执行；网关只负责转发流量。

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
args = ["serve"]

[hermes.env]
HERMES_DATA_DIR = "hermes/data"
```

服务退出后 1 秒重启，之后是 2 秒、4 秒……最长 60 秒；连续运行满 30 秒后，退避重新从 1 秒
开始。服务的输出会被丢弃，请让它自己写日志文件。不配置 `bin` 时不会启动任何进程，直接使用
`url` 指向的网关。

## 网关不可用时

首次经由网关发请求之前，以及每次冷却期结束之后，Coding Assistant 会先确认该地址能否建立 TCP
连接（限时 750 毫秒）。连不上时，这次请求直接发往服务商，网关在 60 秒内不再被使用。原本
健康的网关在发送途中连接失败时也按同样方式处理：这次请求改为直连重发——它从未离开本机——并
开始冷却。

只有连接失败会触发回退。网关身后返回的 HTTP 错误（密钥被拒、限流、模型报错等）按直连路由
原有方式报告并重试。

使用网关期间，底部状态栏显示 `/llm-mode hermes`；冷却期间显示 `/llm-mode direct`。直接输入
`/llm-mode` 会显示模式、地址与网关状态。

## 没有网关时如何验证

`scripts/smoke-hermes-relay.ps1` 用本地替身运行 `coding-assistant exec`：它启动一个假模型服务和一个
假网关，然后检查网关在线时请求被逐字节转发、网关停掉时被绕过、`direct` 模式从不经过网关：

```powershell
powershell -NoProfile -File scripts\smoke-hermes-relay.ps1
```
