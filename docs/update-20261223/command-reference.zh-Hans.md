# Coding Assistant 命令速查表（zh-Hans）

> 本文件由 `scripts/gen-command-reference.py` 从 `coding-assistant docs-manifest` 和 `crates/localization/locales/zh-Hans.json` 自动生成，请勿手工修改。
> 重新生成：`python scripts/gen-command-reference.py`；漂移检查：`python scripts/gen-command-reference.py --check`。
> 数据源：命令注册表（含拼音别名）与语言包，共 119 条命令。

共 119 条命令（常用 92 / 进阶 27）。

## 核心（core，50 条）

| 命令 | 别名 | 用法 | 说明 | 级别 |
| --- | --- | --- | --- | --- |
| `/advisor` | `/watchers` `/watch` | `/advisor [on\|off\|status]` | 切换此会话的后台顾问 | 常用 |
| `/agent` | `/daili` | `/agent [N] <task>` | 打开持久的智能体会话 | 常用 |
| `/agents` | `/whales` | `/agents [list \| show <id> \| edit <id> \| route <id> <provider> <model>]` | 管理已保存的智能体配置 | 常用 |
| `/anchor` | `/maodian` | `/anchor <text> \| /anchor list \| /anchor remove <n>` | 固定一条关键事实，上下文压缩后仍会保留 | 进阶 |
| `/auto` | `/zidong` | `/auto` | 用自动审核工作——不必先设目标或工作流 | 常用 |
| `/clear` | `/qingping` | `/clear` | 清除对话历史 | 常用 |
| `/constitution` | `/law` | `/constitution [status\|preview\|base\|suggestions\|ratify <id>\|migrate\|rollback\|bundled\|edit\|review\|repair\|repo\|explain\|posture\|help]` | 管理长期宪章与预览 | 常用 |
| `/copy` |  | `/copy` | 复制最近完成的助手回复到剪贴板 | 常用 |
| `/dashboard` | `/board` | `/dashboard` | 打开实时智能体面板 | 常用 |
| `/effort` | `/thinking` `/reasoning` `/reason` | `/effort [<none\|minimal\|low\|medium\|high\|xhigh\|ultra\|max\|auto\|off>]` | 设置模型的思考强度（也可用 /thinking） | 常用 |
| `/exit` | `/quit` `/q` `/tuichu` | `/exit` | 退出应用 | 常用 |
| `/feedback` |  | `/feedback [bug [focus]\|review <id>\|edit <id> <change>\|feature\|security]` | 起草和审阅本地问题报告 | 常用 |
| `/fleet` |  | `/fleet [<task>\|on\|off\|board\|status\|watch\|changes\|checks\|resources\|select\|build\|builds\|compare\|restore\|reopen\|members\|setup\|teams\|workers\|context\|help]` | 查看并设置你的 Fleet 及其智能体 | 常用 |
| `/help` | `/?` `/bangzhu` `/帮助` | `/help [command]` | 命令、技能与快捷键 | 常用 |
| `/hermes-evolve` |  | `/hermes-evolve` | 让 Hermes 智能体服务立即把观察到的会话提炼为记忆和技能 | 常用 |
| `/hermes-memory` |  | `/hermes-memory [delete [user]]` | 显示 Hermes 智能体服务记住的内容，或删除其中的笔记 | 常用 |
| `/hermes-skills` |  | `/hermes-skills [on\|off]` | 显示 Hermes 智能体服务学到的技能，或开关技能注入 | 常用 |
| `/hermes-status` |  | `/hermes-status` | 显示 Hermes 智能体服务观察到的会话，以及上次提炼的时间 | 常用 |
| `/hermes-url` |  | `/hermes-url [URL] [--save]` | 显示或设置 Hermes LLM 网关地址 | 常用 |
| `/hf` | `/huggingface` | `/hf [mcp <status\|setup>\|concepts]` | 检查 Hugging Face MCP 设置和概念 | 进阶 |
| `/history` |  | `/history [clear]` | 列出或清空本会话提交过的提示词 | 常用 |
| `/home` | `/zhuye` `/shouye` | `/home` | 保留当前对话并打开主页 | 常用 |
| `/hooks` | `/hook` `/gouzi` | `/hooks [list\|events\|edit\|review\|approve <digest>\|revoke]` | 在插件中管理生命周期钩子 | 常用 |
| `/hotbar` | `/hotkeys` | `/hotbar` | 打开 Hotbar 设置 | 常用 |
| `/links` | `/api` `/lianjie` | `/links` | 显示 Coding Assistant、社区与提供商链接 | 常用 |
| `/llm-mode` |  | `/llm-mode [direct\|hermes] [--save]` | 显示或切换 LLM 路由：直连模型服务，或经 Hermes 网关 | 常用 |
| `/model` | `/moxing` `/route` | `/model [name\|refresh\|router]` | 切换或查看当前模型 | 常用 |
| `/modeldb` | `/model-reference` `/modelref` | `/modeldb` | 参考：浏览内置的模型数据库 | 进阶 |
| `/models` | `/moxingliebiao` | `/models` | 工具箱：从当前 API 获取实时模型 ID | 进阶 |
| `/overview` | `/stats` | `/overview` | 显示主页面板，含统计与快捷操作 | 常用 |
| `/pin` | `/mini` `/window-pin` | `/pin` | 置顶/还原当前窗口（小窗模式） | 常用 |
| `/profile` | `/dangan` | `/profile <name>` | 切换到已命名的配置方案 | 进阶 |
| `/provider` |  | `/provider [setup [name]\|name [model]]` | 切换提供商或模型 | 常用 |
| `/queue` | `/queued` | `/queue [list\|send <n>\|edit <n>\|drop <n>\|clear]` | 查看或编辑已排队的消息 | 常用 |
| `/rlm` | `/recursive` `/digui` | `/rlm [N] <file_or_text>` | 工具箱：打开持久 RLM 上下文 | 进阶 |
| `/router` |  | `/router [jev\|fast\|off\|custom\|save]` | 设置 Auto 模型路由的逐回合路由器 | 常用 |
| `/setup` |  | `/setup [fleet\|provider\|runtime\|constitution\|status\|hotbar\|tools\|remote\|persistence]` | 设置提供商和偏好 | 常用 |
| `/stash` | `/park` | `/stash [list\|pop\|clear]` | 暂存或恢复输入草稿 | 常用 |
| `/subagents` | `/zhinengti` | `/subagents [list]` | /fleet workers 的快捷方式：本会话的智能体 | 常用 |
| `/transcript` |  | `/transcript` | 打开实时对话覆盖层（Ctrl+Shift+T；尾部自动滚动） | 常用 |
| `/translate` | `/translation` `/transale` | `/translate` | 切换输出翻译为当前系统语言的开/关状态 | 常用 |
| `/turn` | `/turns` | `/turn inspect` | 打开整个回合的检查器 | 常用 |
| `/view` | `/agent-view` | `/view` | 打开智能体视图：并排查看所有对话和 Fleet 工作者 | 常用 |
| `/voice` | `/yuyin` `/语音` | `/voice` | 切换语音输入：录制语音并转录为文字 | 常用 |
| `/voicecontrol` | `/voice-control` `/yuyincontrol` `/语音控制` | `/voicecontrol` | 切换语音控制：能理解你草稿内容的听写 | 常用 |
| `/voicesend` | `/voice-send` `/yuyinsend` `/语音发送` | `/voicesend` | 切换语音自动发送：说出「send it」即可提交 | 常用 |
| `/workflow` | `/wf` | `/workflow [objective\|confirm\|run <path>\|status [run_id]\|cancel [run_id]\|settings]` | 当需要阶段、顺序或多路并行时运行多智能体脚本 | 常用 |
| `/workflows` |  | `/workflows` | 显示此工作区的工作流运行（列表、取消） | 常用 |
| `/workspace` | `/cwd` | `/workspace [path\|worktrees]` | 显示或切换工作区；worktrees 打开管理器 | 常用 |
| `/worktree` |  | `/worktree` | 打开 Git 工作树管理器 | 常用 |

## 会话（session，19 条）

| 命令 | 别名 | 用法 | 说明 | 级别 |
| --- | --- | --- | --- | --- |
| `/branch` |  | `/branch <entry_id>` | 将分支指向某个条目，不重写历史记录 | 常用 |
| `/color` | `/colour` | `/color [red\|orange\|amber\|green\|cyan\|blue\|purple\|pink\|off]` | 设置此对话输入框的颜色 | 常用 |
| `/compact` | `/yasuo` | `/compact [focus]` | 触发上下文压缩以释放空间 | 常用 |
| `/export` | `/daochu` | `/export [clipboard\|file [path]\|turn [clipboard\|file [path]]] [--format md\|html\|json] [--no-tools] [--force]` | 将对话安全地复制导出，或写入到指定文件 | 常用 |
| `/fork` | `/f` | `/fork [session_id\|picker]` | 将当前对话分叉为兄弟会话 | 常用 |
| `/load` | `/jiazai` | `/load [path]` | 从文件加载会话 | 常用 |
| `/new` |  | `/new [<mode>] [--force] [--role <id>]` | 开始一个新的已保存会话 | 常用 |
| `/purge` | `/qingchu` | `/purge` | 让 Agent 分析对话历史，精确保留有用信息并移除冗余内容 | 进阶 |
| `/rc` | `/remote-control` | `/rc [status\|link\|open\|stop]` | 从 Coding Assistant 网页账号继续这个会话 | 常用 |
| `/relay` | `/batonpass` `/接力` | `/relay [focus]` | 为新线程创建会话接力 | 进阶 |
| `/remote-env` |  | `/remote-env [open]` | 从 GitHub 或 CNB 分支尖端打开新的托管 Work | 常用 |
| `/rename` | `/gaiming` `/chongmingming` | `/rename <new title>` | 重命名当前会话 | 进阶 |
| `/resume` | `/r` | `/resume [session_id\|path/to/export.json]` | 恢复会话，也可导入已导出的会话 JSON 文件 | 常用 |
| `/role` |  | `/role [<id>]` | 设置或查看会话角色 | 常用 |
| `/save` |  | `/save [path]` | 将会话保存到文件 | 常用 |
| `/sessions` |  | `/sessions [show\|open <id>\|archive <id>\|unarchive <id>\|prune <days>]` | 打开会话历史；archive 和 prune 用于管理旧会话 | 常用 |
| `/structcopy` |  | `/structcopy <turn <n>\|tool <call-id>\|plan\|workflow <run-id>> [stdout]` | 将一个会话对象复制为已脱敏的 JSON；不是模型工具 | 常用 |
| `/title` | `/tabtitle` `/window-title` | `/title [new title\|off]` | 设置终端中显示的标签页和窗口标题 | 常用 |
| `/tree` |  | `/tree [interactive]` | 以树形结构显示会话历史（叶节点为当前分支） | 常用 |

## 配置（config，18 条）

| 命令 | 别名 | 用法 | 说明 | 级别 |
| --- | --- | --- | --- | --- |
| `/auth` |  | `/auth xai-device\|chatgpt\|chatgpt-revoke\|orcarouter\|orcarouter-revoke` | 管理提供商身份验证流程 | 常用 |
| `/config` |  | `/config [ask-rules\|status\|<key> [value]]` | 查看与修改设置（原始键在高级详情） | 常用 |
| `/connect` |  | `/connect [account\|<provider>]` | 连接模型 | 常用 |
| `/disconnect` |  | `/disconnect <provider>` | 删除插件提供商的本机登录凭据 | 常用 |
| `/import-claude` | `/import_claude` | `/import-claude [--apply]` | 生成可审阅的 Claude Code 设置与 MCP 服务器导入计划 | 常用 |
| `/login` |  | `/login [status\|account\|key]` | 登录 Coding Assistant | 常用 |
| `/logout` |  | `/logout` | 退出 Coding Assistant | 常用 |
| `/mode` | `/jihua` | `/mode [work\|plan [view\|save\|edit\|build]\|1\|2\|<conversation mode>]` | 切换权限或打开模式选择器 | 常用 |
| `/permissions` | `/permission-rules` `/permission_rules` | `/permissions [list\|remove <rule-number> [--confirm <token>]]` | 列出并安全删除权限规则 | 常用 |
| `/settings` |  | `/settings [text]` | 打开类型化设置编辑器 | 进阶 |
| `/status` |  | `/status` | 显示当前运行状态 | 进阶 |
| `/statusline` |  | `/statusline` | 配置底栏要显示哪些条目 | 常用 |
| `/theme` |  | `/theme [name\|underwater\|custom:<name>\|schema\|path\|import <file>]` | 切换主题或打开主题选择器 | 进阶 |
| `/trust` | `/xinren` | `/trust [on\|off [--save]\|add <path>\|remove <path>\|list]` | 更改本会话的文件信任；--save 还会持久保存对项目技能、命令、钩子、MCP 服务器和上下文的信任 | 进阶 |
| `/verbose` |  | `/verbose [on\|off]` | 切换实时思考内容的完整显示 | 进阶 |
| `/view-plan` | `/view_plan` | `/view-plan [view\|save\|edit\|build]` | 打开已保存的会话计划 | 常用 |
| `/whale` |  | `/whale [full\|still\|name <text>\|color <name\|#rrggbb\|default>]` | 在主视图中将此会话显示为鲸 | 常用 |
| `/workbar` | `/rail` `/sidebar` | `/workbar [bottom\|top\|left\|right\|off\|tasks\|agents\|terminal\|context\|pinned] [--save]` | 放置任务面板（bottom/top/left/right/off） | 进阶 |

## 调试（debug，14 条）

| 命令 | 别名 | 用法 | 说明 | 级别 |
| --- | --- | --- | --- | --- |
| `/balance` |  | `/balance` | 查看当前提供商账号余额 | 进阶 |
| `/cache` |  | `/cache [count\|calls [count]\|inspect\|stats\|zones\|warmup]` | 显示最近回合的缓存命中/未命中统计 | 进阶 |
| `/change` |  | `/change [version]` | 显示最新的更新日志 | 进阶 |
| `/context` | `/ctx` | `/context [report\|json\|prompt-json\|summary\|limit <tokens\|reset>]` | 打开压缩会话上下文检查器或源映射报告 | 进阶 |
| `/cost` |  | `/cost [details]` | 显示本次会话的费用明细 | 常用 |
| `/diff` |  | `/diff` | 显示会话开始以来的文件变更 | 进阶 |
| `/edit` |  | `/edit` | 修改并重新提交最后一条消息 | 进阶 |
| `/preview-request` | `/dryrun` `/preview_request` | `/preview-request [json] [--prompt <text>]` | 在不发送的情况下，以脱敏清单形式预览下一个请求 | 进阶 |
| `/receipts` | `/receipt` | `/receipts [json] [<turn>]` | 显示本次会话做了什么：文件、命令、审批 | 常用 |
| `/retry` | `/chongshi` | `/retry` | 重试上一次请求 | 常用 |
| `/system` | `/xitong` | `/system` | 显示当前系统提示词 | 进阶 |
| `/tokens` |  | `/tokens` | 显示本次会话的 token 用量 | 常用 |
| `/tools` | `/tool-studio` | `/tools [text\|json]` | 查看最近一次已准备的工具请求（只读） | 进阶 |
| `/undo` |  | `/undo [force\|select]` | 撤销上一次请求及其文件改动 | 常用 |

## 项目（project，4 条）

| 命令 | 别名 | 用法 | 说明 | 级别 |
| --- | --- | --- | --- | --- |
| `/goal` |  | `/goal [objective\|status\|pause\|resume\|done\|blocked\|clear] [budget: N]` | 跨多回合持续推进同一个目标 | 常用 |
| `/init` |  | `/init [cancel]` | 为项目生成 AGENTS.md | 常用 |
| `/lsp` |  | `/lsp [status\|approve <name>\|revoke <name>]` | 批准、撤销或查看语言服务器 | 进阶 |
| `/share` |  | `/share [confirm]` | 将当前会话导出为可共享的 Web URL | 进阶 |

## 技能（skills，4 条）

| 命令 | 别名 | 用法 | 说明 | 级别 |
| --- | --- | --- | --- | --- |
| `/restore` |  | `/restore [N\|list [N]]` | 将工作区回滚到某个回合的快照 | 常用 |
| `/review` | `/shencha` | `/review <target>` | 对文件、diff 或 PR 进行结构化代码审查 | 常用 |
| `/skill` | `/jineng` | `/skill <name\|install <spec>\|update <name>\|uninstall <name>\|trust <name>>` | 激活技能，或安装/更新/卸载/信任社区技能 | 常用 |
| `/skills` | `/jinengliebiao` | `/skills [manage\|--remote\|sync\|inspect\|suggest <task>\|<prefix>]  (bare opens Plugins)` | 列出本地技能、按前缀筛选，或浏览精选远程注册表 | 常用 |

## 记忆（memory，2 条）

| 命令 | 别名 | 用法 | 说明 | 级别 |
| --- | --- | --- | --- | --- |
| `/memory` |  | `/memory [status\|path\|search\|get\|remember\|import\|export\|reindex\|clear\|help]` | 查看或管理持久结构化用户记忆 | 常用 |
| `/note` |  | `/note [add\|list\|show\|edit\|remove\|clear\|path]` | 添加、列出、编辑或删除工作区笔记 | 常用 |

## 插件（plugins，1 条）

| 命令 | 别名 | 用法 | 说明 | 级别 |
| --- | --- | --- | --- | --- |
| `/plugin` | `/plugins` `/extensions` | `/plugin [list\|status\|show\|create\|suggest\|validate\|export\|install\|import\|update\|uninstall\|trust\|enable\|restage\|disable\|revoke\|reload\|doctor\|tools\|marketplace\|dismissals]` | 检查和管理受信任的插件包；旧版可执行工具保持独立 | 常用 |

## 工具（utility，7 条）

| 命令 | 别名 | 用法 | 说明 | 级别 |
| --- | --- | --- | --- | --- |
| `/attach` | `/image` `/media` `/fujian` | `/attach <path>` | 附加图片或视频媒体；文本文件或目录请使用 @path | 常用 |
| `/automation` | `/automations` `/scheduled` | `/automation [list\|show <id>\|print <id>\|pause <id>\|resume <id>\|adopt <id>\|delete <id> [--confirm <token>]\|run <id>]` | 管理计划自动化；list 打开管理器 | 常用 |
| `/jobs` | `/job` `/zuoye` | `/jobs [list\|show <id>\|poll <id>\|wait <id>\|stdin <id> <input>\|cancel <id\|all>]` | 查看并管理后台 shell 作业 | 常用 |
| `/mcp` | `/mcps` | `/mcp [init\|review\|approve <digest>\|revoke\|import\|import approve <name>\|import decline <name>\|recommendations\|add recommended <id>\|add stdio <name> <command> [args...]\|add http <name> <url>\|enable <name>\|disable <name>\|remove <name>\|retry <name>\|reconnect <name>\|switch-account <name>\|doctor\|validate\|restart\|reload]` | 打开或管理 MCP 服务器；init 添加服务器，doctor 检查服务器 | 常用 |
| `/network` |  | `/network [list\|allow <host>\|deny <host>\|remove <host>\|default <allow\|deny\|prompt>]` | 管理网络允许和拒绝规则 | 进阶 |
| `/task` | `/tasks` | `/task [add <prompt>\|list\|digest\|show <id>\|cancel <id>]` | 管理后台任务 | 常用 |
| `/update` | `/upgrade` | `/update [check\|install\|cancel]` | 检查并安装新的 Coding Assistant 版本 | 常用 |
