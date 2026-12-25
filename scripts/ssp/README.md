# SSP 整体打包 / 启动 / 停止脚本

目录：`scripts/ssp/`

参照 `dynamic-general-workflow-editor` 的 `package-all.bat` / `start-all.bat` / `stop-all.bat`，
为 hello-coding-assistant（Coding Assistant）提供对应的整体打包、整体启动、整体停止入口。

## 文件

| 文件 | 说明 |
| --- | --- |
| `package-all.bat` | 整体打包：CLI（`coding-assistant.exe` / `cod.exe`）、文档、npm 包装、聊天桥接、VS Code 扩展、发布启动/停止脚本、`SHA256SUMS` |
| `start-all.bat` / `start-all.mjs` | 整体启动：构建并启动 Runtime API / 内嵌浏览器客户端 / 聊天桥接 / VS Code 扩展编译 |
| `stop-all.bat` / `stop-all.mjs` | 整体停止：按 `scripts/ssp/.run/state.json` 的 PID 结束进程树，无 state 时回退按端口查找 `coding-assistant.exe` |
| `templates/release-start.bat`、`templates/release-stop.bat` | 打包产物内 `start.bat` / `stop.bat` 模板 |

## 整体打包

```bat
scripts\ssp\package-all.bat [target] -o <output-root>
```

- `target`：`all`（默认） / `runtime` / `cli` / `npm` / `bridges` / `extension`
  - `runtime`：CLI 二进制 + 文档 + 发布启动/停止脚本 + `SHA256SUMS`
  - `cli`：只输出 `coding-assistant.exe`、`cod.exe`
  - `npm`：`npm/coding-assistant`、`npm/runtime-sdk`
  - `bridges`：`integrations/*-bridge` 及其生产依赖（`npm ci --omit=dev`）
  - `extension`：编译 `extensions/vscode` 并打出 `.vsix`
  - `all`：`runtime` + `npm` + `bridges` + `extension`
- `-o`：输出根目录，默认 `<repo>\release`
- 输出目录：`<output-root>\coding-assistant-<timestamp>\`
- 日志：`<repo>\logs\package-<timestamp>-<stage>.log`
- `cargo build` 的实时输出会同时显示在控制台并追加到 `logs\package-<timestamp>-cli.log`

常用环境变量：

| 变量 | 说明 |
| --- | --- |
| `CODING_ASSISTANT_PROFILE` | `release`（默认）或 `dist`（发布级 LTO，耗时很长） |
| `CODING_ASSISTANT_PACKAGE_BIN` | 指定已有的 `coding-assistant.exe`，跳过 `cargo build`（便于本地/CI 复用产物） |
| `SKIP_GATES=1` | 跳过 `cargo fmt --all -- --check` |
| `SKIP_NPM=1` / `SKIP_BRIDGES=1` / `SKIP_EXTENSION=1` | `all` 时跳过对应组件 |

示例：

```bat
scripts\ssp\package-all.bat all
scripts\ssp\package-all.bat runtime -o D:\packages
set CODING_ASSISTANT_PROFILE=dist && scripts\ssp\package-all.bat runtime
```

打包产物内：

- `coding-assistant.exe` / `cod.exe` / `coding-assistant.bat`：直接运行 TUI/CLI
- `start.bat`：后台启动本地 Runtime API（默认 `http://127.0.0.1:7878`），自动生成/读取 `.coding-assistant-runtime-token`，PID 写入 `.coding-assistant-server.pid`，日志在 `logs\`
- `stop.bat`：按 `.coding-assistant-server.pid` 停止 Runtime API
- `VERSION.txt`、`SHA256SUMS`、`README-package.txt`

## 整体启动

```bat
scripts\ssp\start-all.bat [mode] [options]
```

模式：

- `--web`（默认）：启动 `coding-assistant web`，Runtime API + 内嵌浏览器客户端，并打开浏览器
- `--server`：启动 `coding-assistant app-server --http`（无界面 API）
- `--mobile`：启动 `coding-assistant app-server --mobile`（API + 手机控制页）
- `--all`：`web` 模式 + 编译 VS Code 扩展 + 启动所有已配置的桥接服务

选项：

- `--bridges <all|configured|none|feishu,telegram,dingtalk,wecom,weixin>`
  - 桥接配置读取 `integrations/<name>-bridge/.env`（参考各自的 `.env.example`）
  - `CODING_ASSISTANT_RUNTIME_URL` / `CODING_ASSISTANT_RUNTIME_TOKEN` 会强制指向本次启动的 Runtime
- `--vscode`：编译 `extensions/vscode`（缺少 `node_modules` 时自动 `npm ci`）
- `--no-build`：跳过 `cargo build` / `npm` 构建，复用已有产物
- `--port N`：Runtime 端口，默认 `CODING_ASSISTANT_RUNTIME_PORT` 或 `7878`
- `--workspace PATH`：Runtime 工作目录，默认仓库根目录
- `--token T`：Runtime token，默认 `CODING_ASSISTANT_RUNTIME_TOKEN` 或 `coding-assistant-dev-token`
- `CODING_ASSISTANT_BIN` 环境变量：直接指定已有的 `coding-assistant.exe`，不再执行 `cargo build`

运行态：

- `scripts/ssp/.run/state.json`：已启动进程
- `scripts/ssp/.run/runtime.env`：`CODING_ASSISTANT_RUNTIME_URL` / `CODING_ASSISTANT_RUNTIME_TOKEN` / `CODING_ASSISTANT_RUNTIME_PORT`
- `scripts/ssp/.run/logs/*.log`：各组件日志

示例：

```bat
scripts\ssp\start-all.bat
scripts\ssp\start-all.bat --server --port 7878
scripts\ssp\start-all.bat --all
scripts\ssp\start-all.bat --web --bridges feishu,telegram
```

说明：Windows 下如桥接的 `.env` 使用默认 `/var/lib/...` 状态路径，请改为本地可写路径
（例如 `FEISHU_THREAD_MAP_PATH=D:\coding-assistant-data\feishu-thread-map.json`）。

## 整体停止

```bat
scripts\ssp\stop-all.bat
```

优先结束 `scripts/ssp/.run/state.json` 中记录的进程树；state 不存在时按端口
（`CODING_ASSISTANT_RUNTIME_PORT` / `7878`）查找并仅结束镜像名为 `coding-assistant.exe` 的监听进程。
日志保留在 `scripts/ssp/.run/logs/`。
