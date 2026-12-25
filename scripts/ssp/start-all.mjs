#!/usr/bin/env node
/**
 * start-all — Coding Assistant 开发态一键启动
 *
 * 模式：
 *   --web         Runtime API + 内嵌浏览器客户端（coding-assistant web，默认）
 *   --server      仅 Runtime HTTP/SSE API（coding-assistant app-server --http）
 *   --mobile      Runtime API + 手机控制页（coding-assistant app-server --mobile）
 *   --all         web 模式 + 编译 VS Code 扩展 + 启动所有已配置的桥接服务
 *
 * 可选组件：
 *   --bridges <list|all|configured>
 *                 integrations/*-bridge 聊天桥接服务；
 *                 list 为逗号分隔的 feishu,telegram,dingtalk,wecom,weixin。
 *                 每个桥接从 integrations/<name>-bridge/.env 读取配置。
 *   --vscode      同时编译 VS Code 扩展（extensions/vscode）
 *   --no-build    跳过 cargo / npm 构建，直接使用已有产物
 *   --port N      Runtime 端口（默认 CODING_ASSISTANT_RUNTIME_PORT 或 7878）
 *   --workspace P Runtime 工作目录（默认仓库根目录）
 *   --token T     Runtime bearer token（默认 CODING_ASSISTANT_RUNTIME_TOKEN 或 coding-assistant-dev-token）
 *   -h, --help    显示帮助
 *
 * 运行态文件：
 *   scripts/ssp/.run/state.json      已启动进程（stop-all 使用）
 *   scripts/ssp/.run/runtime.env     Runtime URL / token / port
 *   scripts/ssp/.run/logs/*.log      各组件日志
 */
import { spawn, spawnSync } from 'node:child_process'
import {
  closeSync,
  existsSync,
  mkdirSync,
  openSync,
  readFileSync,
  rmSync,
  statSync,
  writeFileSync,
} from 'node:fs'
import { dirname, join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import net from 'node:net'

const SCRIPT_DIR = dirname(fileURLToPath(import.meta.url))
const ROOT = resolve(SCRIPT_DIR, '..', '..')
const RUN_DIR = join(SCRIPT_DIR, '.run')
const LOG_DIR = join(RUN_DIR, 'logs')
const STATE_FILE = join(RUN_DIR, 'state.json')
const RUNTIME_ENV_FILE = join(RUN_DIR, 'runtime.env')
const IS_WIN = process.platform === 'win32'
const EXE = IS_WIN ? '.exe' : ''
const NPM = IS_WIN ? 'npm.cmd' : 'npm'

const BRIDGES = {
  feishu: { dir: 'feishu-bridge', required: ['FEISHU_APP_ID', 'FEISHU_APP_SECRET'] },
  telegram: { dir: 'telegram-bridge', required: ['TELEGRAM_BOT_TOKEN'] },
  dingtalk: {
    dir: 'dingtalk-bridge',
    required: [
      'DINGTALK_CLIENT_ID',
      'DINGTALK_CLIENT_SECRET',
      'DINGTALK_TENANT_ALLOWLIST',
      'DINGTALK_ACTOR_ALLOWLIST',
    ],
  },
  wecom: { dir: 'wecom-bridge', required: ['WECOM_BOT_ID', 'WECOM_BOT_SECRET'] },
  weixin: { dir: 'weixin-bridge', required: [] },
}

let opts
try {
  opts = parseArgs(process.argv.slice(2))
} catch (error) {
  console.error(`[start-all][ERROR] ${error.message}`)
  process.exit(1)
}
if (opts.help) {
  usage()
  process.exit(0)
}
const DEV_TOKEN = opts.token

const state = {
  startedAt: new Date().toISOString(),
  mode: opts.mode,
  port: opts.port,
  workspace: opts.workspace,
  root: ROOT,
  components: [],
}

main().catch(async (error) => {
  console.error(`[start-all][ERROR] ${error.message}`)
  await cleanupStarted()
  process.exit(1)
})

async function main() {
  const major = Number(process.versions.node.split('.')[0])
  if (major < 18) fail(`Node.js 18+ required (current ${process.versions.node})`)

  mkdirSync(LOG_DIR, { recursive: true })
  if (existsSync(STATE_FILE)) {
    const previous = readState()
    const alive = (previous?.components ?? []).filter((item) => isAlive(item.pid))
    if (alive.length > 0) {
      fail(
        `previous stack is still running (${alive.map((item) => item.name).join(', ')}); run scripts\\ssp\\stop-all first`,
      )
    }
    rmSync(STATE_FILE, { force: true })
  }
  if (await isPortOpen(opts.port)) {
    fail(`port ${opts.port} is already in use; stop the previous runtime first`)
  }

  const bridgeNames = resolveBridges(opts.bridges)
  const binary = resolveBinary()
  if (opts.build) {
    if (!process.env.CODING_ASSISTANT_BIN) {
      step('cargo build -p coding-assistant-cli', 'cargo', ['build', '--locked', '-p', 'coding-assistant-cli'])
    }
    if (opts.vscode) buildExtension()
  }
  if (!existsSync(binary)) {
    fail(`missing ${binary}; run without --no-build or execute cargo build -p coding-assistant-cli`)
  }

  const bridgePlans = bridgeNames.map((name) => prepareBridge(name))
  for (const plan of bridgePlans) ensureBridgeDeps(plan)

  const serverComponent = startServer(binary)
  await waitForPort(serverComponent)

  writeRuntimeEnv()
  for (const plan of bridgePlans) startBridge(plan)
  if (bridgePlans.length > 0) {
    await sleep(2000)
    for (const component of state.components.filter((item) => item.kind === 'bridge')) {
      if (!isAlive(component.pid)) {
        const tail = readLogTail(component.log, component.logStart)
        fail(`bridge ${component.name} exited during startup${tail ? `\n${tail}` : ''}`)
      }
    }
  }

  writeFileSync(STATE_FILE, JSON.stringify(state, null, 2))
  console.log('')
  console.log(
    `[start-all] mode=${opts.mode} port=${opts.port} bridges=${bridgeNames.join(',') || 'none'}`,
  )
  for (const component of state.components) {
    const suffix = component.url ? `  ${component.url}` : ''
    console.log(`  - ${component.name} (pid ${component.pid})${suffix}`)
  }
  console.log(`  workspace: ${opts.workspace}`)
  console.log(`  token: ${DEV_TOKEN}  (written to ${RUNTIME_ENV_FILE})`)
  console.log(`  logs: ${LOG_DIR}`)
  console.log('  stop: scripts\\ssp\\stop-all.bat')
}

function resolveBinary() {
  if (process.env.CODING_ASSISTANT_BIN) return resolve(process.env.CODING_ASSISTANT_BIN)
  return join(ROOT, 'target', 'debug', `coding-assistant${EXE}`)
}

function resolveBridges(value) {
  if (!value || value === 'none' || value === 'off') return []
  if (value === 'all') return Object.keys(BRIDGES)
  if (value === 'configured') {
    return Object.keys(BRIDGES).filter((name) => isBridgeConfigured(name))
  }
  const names = value
    .split(',')
    .map((item) => item.trim().toLowerCase())
    .filter(Boolean)
  for (const name of names) {
    if (!BRIDGES[name]) fail(`unknown bridge: ${name} (expected ${Object.keys(BRIDGES).join('|')})`)
  }
  return [...new Set(names)]
}

function isBridgeConfigured(name) {
  const dir = join(ROOT, 'integrations', BRIDGES[name].dir)
  if (existsSync(join(dir, '.env'))) return true
  const required = BRIDGES[name].required
  return required.length > 0 && required.every((key) => hasValue(process.env[key]))
}

function prepareBridge(name) {
  const spec = BRIDGES[name]
  const dir = join(ROOT, 'integrations', spec.dir)
  if (!existsSync(join(dir, 'src', 'index.mjs'))) {
    fail(`bridge ${name} not found at ${dir}`)
  }
  const dotenv = existsSync(join(dir, '.env')) ? loadDotEnv(join(dir, '.env')) : {}
  const env = {
    ...process.env,
    ...dotenv,
    CODING_ASSISTANT_RUNTIME_URL: `http://127.0.0.1:${opts.port}`,
    CODING_ASSISTANT_RUNTIME_TOKEN: DEV_TOKEN,
  }
  if (!hasValue(env.CODING_ASSISTANT_WORKSPACE)) env.CODING_ASSISTANT_WORKSPACE = opts.workspace
  const missing = spec.required.filter((key) => !hasValue(env[key]))
  if (missing.length > 0) {
    fail(
      `bridge ${name} is missing configuration: ${missing.join(', ')} (set them in integrations/${spec.dir}/.env)`,
    )
  }
  return { name, dir, env }
}

function hasValue(value) {
  if (typeof value !== 'string') return false
  const trimmed = value.trim()
  if (!trimmed) return false
  return !/^(replace-with|your-|cli_xxxx)/i.test(trimmed)
}

function loadDotEnv(file) {
  const result = {}
  const text = readFileSync(file, 'utf8')
  for (const rawLine of text.split(/\r?\n/)) {
    let line = rawLine.trim()
    if (!line || line.startsWith('#')) continue
    if (line.startsWith('export ')) line = line.slice('export '.length).trim()
    const eq = line.indexOf('=')
    if (eq <= 0) continue
    const key = line.slice(0, eq).trim()
    let value = line.slice(eq + 1).trim()
    if (
      (value.startsWith('"') && value.endsWith('"')) ||
      (value.startsWith("'") && value.endsWith("'"))
    ) {
      value = value.slice(1, -1)
    }
    if (key) result[key] = value
  }
  return result
}

function ensureBridgeDeps(plan) {
  const pkgPath = join(plan.dir, 'package.json')
  let pkg = {}
  try {
    pkg = JSON.parse(readFileSync(pkgPath, 'utf8'))
  } catch {
    // package.json is optional for a bare bridge source checkout
  }
  const deps = Object.keys(pkg.dependencies ?? {})
  if (deps.length === 0) return
  if (existsSync(join(plan.dir, 'node_modules'))) return
  const lock = existsSync(join(plan.dir, 'package-lock.json'))
  const args = lock
    ? ['ci', '--omit=dev', '--ignore-scripts', '--no-audit', '--no-fund']
    : ['install', '--omit=dev', '--ignore-scripts', '--no-audit', '--no-fund']
  step(`npm deps (${plan.name})`, NPM, args, plan.dir)
}

function buildExtension() {
  const dir = join(ROOT, 'extensions', 'vscode')
  if (!existsSync(join(dir, 'package.json'))) {
    console.warn('[start-all] extensions/vscode not found; skipping extension build')
    return
  }
  if (!existsSync(join(dir, 'node_modules'))) {
    step('npm ci (extensions/vscode)', NPM, ['ci', '--no-audit', '--no-fund'], dir)
  }
  step('npm run compile (extensions/vscode)', NPM, ['run', 'compile'], dir)
}

function serverArgs() {
  if (opts.mode === 'web') return ['web', '--port', String(opts.port)]
  if (opts.mode === 'mobile') {
    return ['app-server', '--mobile', '--host', '127.0.0.1', '--port', String(opts.port)]
  }
  return ['app-server', '--http', '--host', '127.0.0.1', '--port', String(opts.port)]
}

function serverUrl() {
  if (opts.mode === 'mobile') return `http://127.0.0.1:${opts.port}/mobile`
  return `http://127.0.0.1:${opts.port}`
}

function startServer(binary) {
  const log = join(LOG_DIR, 'server.log')
  const logStart = existsSync(log) ? statSync(log).size : 0
  const child = launch(
    'server',
    binary,
    serverArgs(),
    { CODING_ASSISTANT_RUNTIME_TOKEN: DEV_TOKEN },
    log,
    opts.workspace,
  )
  const component = {
    name: 'server',
    kind: 'server',
    pid: child.pid,
    port: opts.port,
    url: serverUrl(),
    log,
    logStart,
  }
  state.components.push(component)
  return component
}

function startBridge(plan) {
  const log = join(LOG_DIR, `${plan.name}.log`)
  const logStart = existsSync(log) ? statSync(log).size : 0
  const child = launch(plan.name, process.execPath, ['src/index.mjs'], plan.env, log, plan.dir)
  state.components.push({
    name: plan.name,
    kind: 'bridge',
    pid: child.pid,
    log,
    logStart,
  })
}

function writeRuntimeEnv() {
  writeFileSync(
    RUNTIME_ENV_FILE,
    [
      `CODING_ASSISTANT_RUNTIME_URL=${serverUrl()}`,
      `CODING_ASSISTANT_RUNTIME_TOKEN=${DEV_TOKEN}`,
      `CODING_ASSISTANT_RUNTIME_PORT=${opts.port}`,
      '',
    ].join('\n'),
  )
}

async function waitForPort(component) {
  const timeoutMs = opts.build ? 240_000 : 120_000
  const deadline = Date.now() + timeoutMs
  while (Date.now() < deadline) {
    if (!isAlive(component.pid)) {
      const tail = readLogTail(component.log, component.logStart)
      fail(
        `runtime exited during startup (pid ${component.pid}). Log: ${component.log}${tail ? `\n${tail}` : ''}`,
      )
    }
    if (await isPortOpen(opts.port)) return
    await sleep(300)
  }
  fail(
    `runtime did not listen on 127.0.0.1:${opts.port} within ${Math.round(timeoutMs / 1000)}s; check ${component.log}`,
  )
}

function launch(name, command, args, extraEnv, log, cwd) {
  writeFileSync(log, `\n=== ${name} ${new Date().toISOString()} ===\n`, { flag: 'a' })
  const fd = openSync(log, 'a')
  const options = {
    cwd,
    env: { ...process.env, ...extraEnv },
    stdio: ['ignore', fd, fd],
    windowsHide: true,
    detached: true,
  }
  const child = spawn(command, args, options)
  child.unref()
  closeSync(fd)
  if (!child.pid) fail(`${name} failed to spawn`)
  return child
}

function step(label, command, args, cwd = ROOT) {
  console.log(`[start-all] ${label} ...`)
  const useShell = IS_WIN && command.endsWith('.cmd')
  const result = useShell
    ? spawnSync([command, ...args].join(' '), {
        cwd,
        stdio: 'inherit',
        shell: true,
      })
    : spawnSync(command, args, {
        cwd,
        stdio: 'inherit',
      })
  if (result.status !== 0) {
    fail(`${label} failed with exit code ${result.status ?? 'unknown'}`)
  }
}

async function cleanupStarted() {
  if (state.components.length === 0) return
  for (const component of state.components) {
    stopPid(component.pid)
  }
  state.components = []
  rmSync(STATE_FILE, { force: true })
  rmSync(RUNTIME_ENV_FILE, { force: true })
}

function stopPid(pid) {
  if (!pid || !isAlive(pid)) return
  if (IS_WIN) {
    spawnSync('taskkill', ['/PID', String(pid), '/T', '/F'], { stdio: 'ignore' })
  } else {
    try {
      process.kill(pid, 'SIGTERM')
    } catch {
      // already gone
    }
  }
}

function isAlive(pid) {
  if (!pid) return false
  try {
    process.kill(pid, 0)
    return true
  } catch {
    return false
  }
}

function isPortOpen(port) {
  return new Promise((resolvePromise) => {
    const socket = net.connect({ host: '127.0.0.1', port })
    const done = (open) => {
      socket.destroy()
      resolvePromise(open)
    }
    socket.setTimeout(800)
    socket.once('connect', () => done(true))
    socket.once('timeout', () => done(false))
    socket.once('error', () => done(false))
  })
}

function sleep(ms) {
  return new Promise((resolvePromise) => setTimeout(resolvePromise, ms))
}

function readLogTail(file, start) {
  try {
    const content = readFileSync(file, 'utf8')
    const fresh = content.slice(Math.min(start, content.length)).trim()
    if (!fresh) return ''
    return fresh.split(/\r?\n/).slice(-15).join('\n')
  } catch {
    return ''
  }
}

function readState() {
  try {
    return JSON.parse(readFileSync(STATE_FILE, 'utf8'))
  } catch {
    return null
  }
}

function parseArgs(argv) {
  const parsed = {
    mode: 'web',
    build: true,
    vscode: false,
    bridges: '',
    port: Number(process.env.CODING_ASSISTANT_RUNTIME_PORT || process.env.CODING_ASSISTANT_PORT || 7878),
    workspace: ROOT,
    token: process.env.CODING_ASSISTANT_RUNTIME_TOKEN || 'coding-assistant-dev-token',
    help: false,
  }
  for (let index = 0; index < argv.length; index += 1) {
    const arg = argv[index]
    switch (arg) {
      case '--web':
      case '--server':
      case '--mobile':
        parsed.mode = arg.slice(2)
        break
      case '--all':
        parsed.mode = 'web'
        parsed.vscode = true
        if (!parsed.bridges) parsed.bridges = 'configured'
        break
      case '--vscode':
      case '--extension':
        parsed.vscode = true
        break
      case '--no-build':
        parsed.build = false
        break
      case '--bridges': {
        const value = argv[++index]
        if (!value || value.startsWith('-')) {
          fail('--bridges requires a value: all | configured | none | feishu,telegram,...')
        }
        parsed.bridges = value
        break
      }
      case '--port':
        parsed.port = Number(argv[++index])
        break
      case '--workspace':
        parsed.workspace = resolve(argv[++index] ?? '')
        break
      case '--token':
        parsed.token = argv[++index] ?? ''
        break
      case '-h':
      case '--help':
        parsed.help = true
        break
      default:
        if (arg.startsWith('--bridges=')) {
          parsed.bridges = arg.slice('--bridges='.length)
          break
        }
        if (arg.startsWith('--port=')) {
          parsed.port = Number(arg.slice('--port='.length))
          break
        }
        fail(`unknown argument: ${arg}`)
    }
  }
  if (!Number.isInteger(parsed.port) || parsed.port <= 0 || parsed.port > 65535) {
    fail('invalid --port')
  }
  if (!parsed.token) fail('--token must not be empty')
  if (!existsSync(parsed.workspace)) fail(`workspace not found: ${parsed.workspace}`)
  return parsed
}

function usage() {
  console.log(`Coding Assistant start-all

Usage: scripts/ssp/start-all [mode] [options]

Modes:
  --web                 Runtime API + embedded browser client (default)
  --server              Runtime HTTP/SSE API only (coding-assistant app-server --http)
  --mobile              Runtime API + mobile control page
  --all                 web mode + compile VS Code extension + configured bridges

Options:
  --bridges <value>     all | configured | none | feishu,telegram,dingtalk,wecom,weixin
                        bridge config is read from integrations/<name>-bridge/.env
  --vscode              compile extensions/vscode (npm ci when node_modules missing)
  --no-build            skip cargo / npm builds; reuse existing artifacts
  --port N              runtime port (default CODING_ASSISTANT_RUNTIME_PORT or 7878)
  --workspace PATH      runtime workspace directory (default repository root)
  --token T             runtime bearer token (default CODING_ASSISTANT_RUNTIME_TOKEN or coding-assistant-dev-token)
  -h, --help            show this help

Environment:
  CODING_ASSISTANT_BIN         use an existing coding-assistant executable instead of building

Logs : scripts/ssp/.run/logs
State: scripts/ssp/.run/state.json
Stop : scripts/ssp/stop-all.bat`)
}

function fail(message) {
  throw new Error(message)
}
