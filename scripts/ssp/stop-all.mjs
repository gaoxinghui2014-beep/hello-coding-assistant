#!/usr/bin/env node
/**
 * stop-all — 停止 start-all 启动的 Coding Assistant 开发进程。
 *
 * 优先读取 scripts/ssp/.run/state.json 中的 PID（taskkill /T /F 结束进程树）；
 * state 缺失时回退按默认端口 CODING_ASSISTANT_RUNTIME_PORT / 7878 查找监听进程，
 * 并且只结束镜像名为 coding-assistant.exe 的进程。
 */
import { spawnSync } from 'node:child_process'
import { dirname, join, resolve } from 'node:path'
import { existsSync, readFileSync, rmSync } from 'node:fs'
import { fileURLToPath } from 'node:url'

const SCRIPT_DIR = dirname(fileURLToPath(import.meta.url))
const RUN_DIR = join(SCRIPT_DIR, '.run')
const STATE_FILE = join(RUN_DIR, 'state.json')
const RUNTIME_ENV_FILE = join(RUN_DIR, 'runtime.env')
const IS_WIN = process.platform === 'win32'
const PORT = Number(process.env.CODING_ASSISTANT_RUNTIME_PORT || process.env.CODING_ASSISTANT_PORT || 7878)

if (process.argv.includes('-h') || process.argv.includes('--help')) {
  console.log(`Coding Assistant stop-all

Usage: scripts/ssp/stop-all

Stops processes recorded by scripts/ssp/start-all (state.json).
If state is missing, kills the coding-assistant.exe listener on port ${PORT}.`)
  process.exit(0)
}

const state = readState()
let stopped = 0

if (state?.components?.length) {
  for (const component of state.components) {
    if (killPid(component.pid)) {
      stopped += 1
      console.log(`[stop-all] stopped ${component.name} (pid ${component.pid})`)
    }
  }
} else {
  console.log('[stop-all] no state.json; falling back to port lookup')
  for (const pid of portOwners(PORT)) {
    if (killPid(pid)) {
      stopped += 1
      console.log(`[stop-all] stopped coding-assistant.exe pid ${pid} on port ${PORT}`)
    }
  }
}

rmSync(STATE_FILE, { force: true })
rmSync(RUNTIME_ENV_FILE, { force: true })
if (existsSync(join(RUN_DIR, 'logs'))) {
  console.log(`[stop-all] logs kept at ${join(RUN_DIR, 'logs')}`)
}
console.log(`[stop-all] done (${stopped} process tree(s) stopped)`)

function readState() {
  try {
    return JSON.parse(readFileSync(STATE_FILE, 'utf8'))
  } catch {
    return null
  }
}

function killPid(pid) {
  if (!pid || !isAlive(pid)) return false
  if (IS_WIN) {
    const forced = spawnSync('taskkill', ['/PID', String(pid), '/T', '/F'], {
      stdio: 'ignore',
    })
    if (forced.status === 0) return true
    return !isAlive(pid)
  }
  try {
    process.kill(pid, 'SIGTERM')
  } catch {
    return false
  }
  if (waitGone(pid, 3000)) return true
  try {
    process.kill(pid, 'SIGKILL')
    return true
  } catch {
    return false
  }
}

function waitGone(pid, timeoutMs) {
  const deadline = Date.now() + timeoutMs
  while (Date.now() < deadline) {
    if (!isAlive(pid)) return true
    Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, 200)
  }
  return !isAlive(pid)
}

function isAlive(pid) {
  try {
    process.kill(pid, 0)
    return true
  } catch {
    return false
  }
}

function portOwners(port) {
  if (!IS_WIN) return []
  const result = spawnSync('netstat', ['-ano'], { encoding: 'utf8' })
  if (result.status !== 0) return []
  const owners = new Set()
  for (const line of result.stdout.split(/\r?\n/)) {
    if (!line.includes('LISTENING') || !line.includes(`:${port} `)) continue
    const fields = line.trim().split(/\s+/)
    const pid = Number(fields[fields.length - 1])
    if (!Number.isInteger(pid) || pid <= 0) continue
    if (!isCodingAssistantProcess(pid)) continue
    owners.add(pid)
  }
  return [...owners]
}

function isCodingAssistantProcess(pid) {
  const result = spawnSync('tasklist', ['/FI', `PID eq ${pid}`, '/FO', 'CSV', '/NH'], {
    encoding: 'utf8',
  })
  if (result.status !== 0) return false
  return /coding-assistant\.exe/i.test(result.stdout)
}
