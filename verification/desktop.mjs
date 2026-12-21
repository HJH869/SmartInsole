import assert from 'node:assert/strict'
import { spawn, execFileSync } from 'node:child_process'
import { createServer, connect } from 'node:net'
import {
  appendFileSync,
  existsSync,
  mkdirSync,
  readFileSync,
  realpathSync,
  writeFileSync,
} from 'node:fs'
import { rm, readdir, rmdir, unlink } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { randomUUID } from 'node:crypto'
import { setTimeout as delay } from 'node:timers/promises'
import { chromium } from 'playwright-core'
import { checkedBuild, executable, repo } from './target.mjs'

export const evidenceRoot = join(repo, 'artifacts', 'verification')
export const put = (p, data) => writeFileSync(p, JSON.stringify(data, null, 2) + '\n', 'utf8')
export const get = (p) => JSON.parse(readFileSync(p, 'utf8'))
const scratch = (id) => join(realpathSync(tmpdir()), 'smartsole-verify-' + id + '-独立配置')
const validId = (id) => assert(/^\d{13}-[a-f0-9]{12}$/.test(id), 'Invalid verification id')

async function privatePort() {
  const s = createServer()
  await new Promise((ok, fail) => s.once('error', fail).listen(0, '127.0.0.1', ok))
  const { port } = s.address()
  await new Promise((resolve) => s.close(resolve))
  return port
}

async function listening(port) {
  return new Promise((resolve) => {
    const socket = connect({ host: '127.0.0.1', port })
    const finish = (value) => {
      socket.destroy()
      resolve(value)
    }
    socket.on('error', () => finish(false))
    socket.setTimeout(500, () => finish(false))
    socket.on('connect', () => finish(true))
  })
}

// Only inspect the process we spawned. Never emit paths, arguments or titles.
function launchState(meta) {
  try {
    const data = execFileSync('powershell.exe', ['-NoProfile', '-NonInteractive', '-Command', `
      $ErrorActionPreference = 'Stop'
      $app = Get-CimInstance Win32_Process -Filter "ProcessId=$env:SS_CHECK_PID"
      if (!$app -or $app.ExecutablePath -ne $env:SMARTSOLE_VERIFY_EXE) { throw 'No owned host' }
      $p = Get-Process -Id $app.ProcessId
      $child = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$env:SS_CHECK_PID AND Name='msedgewebview2.exe'")
      $profile = $env:SS_CHECK_PROFILE
      $argsText = ($child.CommandLine -join ' ')
      [PSCustomObject]@{
        sessionZero = $app.SessionId -eq 0
        interactive = [Environment]::UserInteractive
        profileCreated = Test-Path -LiteralPath $profile
        webviewCount = $child.Count
        profileMatch = $argsText.Contains($profile)
        debugPortMatch = $argsText.Contains("--remote-debugging-port=$env:SS_CHECK_PORT")
        responding = $p.Responding
        hostWindow = $p.MainWindowHandle -ne 0
        threadStates = @($p.Threads | ForEach-Object { if ($_.ThreadState -eq 'Wait') { $_.WaitReason.ToString() } else { $_.ThreadState.ToString() } } | Sort-Object -Unique)
      } | ConvertTo-Json -Compress
    `], {
      encoding: 'utf8', windowsHide: true, timeout: 10000,
      env: { ...process.env, SS_CHECK_PID: String(meta.pid), SS_CHECK_PORT: String(meta.port),
        SS_CHECK_PROFILE: join(meta.data, meta.basic ? 'webview-basic' : 'webview') },
    })
    return JSON.parse(data)
  } catch {
    return { unconfirmed: true }
  }
}

export function newRun(feature) {
  const id = Date.now() + '-' + randomUUID().replaceAll('-', '').slice(0, 12)
  const dir = join(evidenceRoot, id)
  const data = scratch(id)
  const stamp = checkedBuild()
  mkdirSync(evidenceRoot, { recursive: true })
  mkdirSync(dir)
  mkdirSync(data)
  put(join(data, '.owner'), { id })
  put(join(dir, 'build.json'), stamp)
  console.log('Evidence:', dir)
  const log = (action, details = {}) =>
    appendFileSync(
      join(dir, 'events.jsonl'),
      JSON.stringify({ at: new Date().toISOString(), action, ...details }) + '\n',
    )
  return { id, data, dir, feature, log, stamp, sessions: [], errors: [] }
}

export async function cleanRun(run) {
  validId(run.id)
  const expected = scratch(run.id)
  assert.equal(run.data, expected)
  assert.notEqual(expected, run.dir)
  assert.equal(realpathSync(expected), expected)
  assert.equal(get(join(expected, '.owner')).id, run.id)
  assert(
    run.sessions.every((session) => session.stopped),
    'Refusing cleanup while an owned instance is running',
  )
  // WebView2 may finish writing its profile after the parent has already exited.
  // Keep the ownership token in place until all other files have been released.
  if (run.sessions.length) await delay(800)
  for (const entry of await readdir(expected, { withFileTypes: true })) {
    if (entry.name === '.owner') continue
    const path = join(expected, entry.name)
    assert(!entry.isSymbolicLink() && realpathSync(path) === path, 'Unexpected link in run data')
    await rm(path, { recursive: entry.isDirectory(), force: false, maxRetries: 16, retryDelay: 120 })
  }
  await unlink(join(expected, '.owner'))
  await rmdir(expected)
  assert(!existsSync(expected))
  assert(existsSync(join(run.dir, 'build.json')))
}

function inspect(meta) {
  validId(meta.id)
  assert.equal(meta.phase, 'live', '实例已经关闭，拒绝连接旧端口')
  assert.equal(meta.data, scratch(meta.id))
  assert.equal(realpathSync(meta.data), meta.data)
  assert.equal(get(join(meta.data, '.owner')).id, meta.id)
  const stamp = checkedBuild()
  assert.equal(stamp.binary, meta.binary)
  const status = JSON.parse(
    execFileSync(
      'powershell.exe',
      [
        '-NoLogo',
        '-NoProfile',
        '-NonInteractive',
        '-File',
        join(repo, 'verification/inspect-instance.ps1'),
        '-AppPid',
        String(meta.pid),
        '-Port',
        String(meta.port),
        '-Binary',
        executable,
        '-Profile',
          join(meta.data, meta.basic ? 'webview-basic' : 'webview'),
      ],
      { encoding: 'utf8', windowsHide: true, timeout: 15000 },
    ),
  )
  assert.equal(status.owner, meta.pid)
  assert.equal(status.port, meta.port)
  return status
}

async function appPage(browser, meta) {
  const deadline = Date.now() + 14000
  while (Date.now() < deadline) {
    const pages = browser
      .contexts()
      .flatMap((context) => context.pages())
      .filter((p) => /^https?:\/\/tauri\.localhost\//.test(p.url()))
    if (pages.length === 1) {
      const page = pages[0]
      page.setDefaultTimeout(7000)
      await page.locator('[data-instance]').waitFor({ state: 'visible' })
      await page.getByRole('navigation', { name: '工作区' }).waitFor()
      assert.equal(await page.title(), 'Smartsole')
      assert.equal(Number(await page.locator('[data-instance]').getAttribute('data-pid')), meta.pid)
      assert.equal(await page.locator('[data-instance]').getAttribute('data-version'), meta.version)
      const instance = await page.locator('[data-instance]').getAttribute('data-instance')
      if (meta.instance) assert.equal(instance, meta.instance)
      return { page, instance }
    }
    if (pages.length > 1) throw Error('Multiple Smartsole windows, refusing ambiguous target')
    await delay(150)
  }
  throw Error('No usable Smartsole desktop page. Check the WebView2 runtime and application log.')
}

async function attach(meta) {
  const status = inspect(meta)
  const browser = await chromium.connectOverCDP('http://127.0.0.1:' + meta.port, { timeout: 12000 })
  try {
    const { page, instance } = await appPage(browser, meta)
    return {
      browser,
      page,
      report: {
        ...status,
        id: meta.id,
        version: meta.version,
        instance,
        title: await page.title(),
        url: page.url(),
        build: meta.binary,
        ready: true,
      },
    }
  } catch (error) {
    await browser.close().catch(() => {})
    throw error
  }
}

// Read-only diagnostic. Only attach to an owned manifest, never to an arbitrary port.
export async function doctor(id) {
  validId(id)
  const meta = get(join(evidenceRoot, id, 'session.json'))
  assert.equal(meta.id, id)
  const { browser, report } = await attach(meta)
  try {
    console.log(JSON.stringify(report, null, 2))
  } finally {
    await browser.close()
  }
}

export async function launch(run, { basic = false } = {}) {
  const port = await privatePort()
  const seq = run.sessions.length + 1
  const env = {
    ...process.env,
    SMARTSOLE_DATA_DIR: run.data,
    SMARTSOLE_VERIFY_HIDDEN: '1',
    WEBVIEW2_USER_DATA_FOLDER: join(run.data, basic ? 'webview-basic' : 'webview'),
    WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS:
      '--remote-debugging-address=127.0.0.1 --remote-debugging-port=' + port,
  }
  // Keep build tools in the verifier only, not the launched desktop process.
  const systemRoot = process.env.SystemRoot
  assert(systemRoot, 'Windows system directory is unavailable')
  for (const key of Object.keys(env)) {
    if (/^(path$|node_|npm_|cargo_|rustup_|gh_|github_)/i.test(key)) delete env[key]
  }
  env.PATH = [join(systemRoot, 'System32'), systemRoot].join(';')
  const child = spawn(executable, basic ? ['--basic-graphics'] : [], {
    cwd: run.data,
    env,
    stdio: ['ignore', 'pipe', 'pipe'],
    windowsHide: true,
  })
  const meta = {
    id: run.id,
    pid: child.pid,
    port,
    version: run.stamp.version,
    binary: run.stamp.binary,
    data: run.data,
    phase: 'live',
    basic,
  }
  const session = { child, meta, seq, stopped: false }
  run.sessions.push(session)
  session.exited = new Promise((resolve) => {
    child.once('error', (error) => resolve({ error: error.message }))
    child.once('exit', (code, signal) => resolve({ code, signal }))
  })
  for (const key of ['stdout', 'stderr'])
    child[key].on('data', (bytes) => appendFileSync(join(run.dir, 'app-' + seq + '.log'), bytes))
  run.log('launch', { pid: meta.pid, port, seq, basic, appPath: 'windows-system-only' })
  put(join(run.dir, 'session.json'), meta)
  const end = Date.now() + 24000
  while (!(await listening(port))) {
    if (!child.pid || child.exitCode !== null || child.signalCode !== null)
      throw Error('App exited before ready')
    if (Date.now() > end) {
      const state = launchState(meta)
      run.log('launch-timeout', state)
      throw Error('Timed out waiting for the owned WebView2 ' + JSON.stringify(state))
    }
    await delay(160)
  }
  const { browser, page, report } = await attach(meta)
  session.browser = browser
  session.page = page
  meta.instance = report.instance
  put(join(run.dir, 'session.json'), meta)
  put(join(run.dir, 'doctor-' + seq + '.json'), report)
  run.log('doctor', report)
  console.log('Doctor OK', run.id, 'PID', child.pid)
  page.on('pageerror', (error) => run.errors.push(error.message))
  page.on('console', (msg) => {
    if (msg.type() === 'error') run.errors.push(msg.text())
  })
  return session
}

export async function shutdown(run, session, { viaUI = false } = {}) {
  if (session.stopped) return
  const { child, page, browser, meta } = session
  let error
  if (viaUI) {
    run.log('click', { name: '退出 Smartsole', pid: child.pid })
    try {
      await page
        .getByRole('button', { name: '退出 Smartsole', exact: true })
        .click({ timeout: 4500, noWaitAfter: true })
    } catch (e) {
      error = e
    }
  }
  const wait = async (ms) => {
    const timer = new AbortController()
    try {
      return await Promise.race([session.exited, delay(ms, null, { signal: timer.signal })])
    } finally {
      timer.abort()
    }
  }
  let result = await wait(viaUI ? 6000 : 200)
  let forced = false
  if (!result && child.pid && child.exitCode === null && child.signalCode === null) {
    forced = true
    child.kill()
    result = await wait(4500)
  }
  if (browser) await browser.close().catch(() => {})
  // WebView2 can drain the software renderer after the host has exited.
  // Wait for actual port release. Never force another process or skip this check.
  const portWait = Date.now()
  while (Date.now() - portWait < 15000 && (await listening(meta.port))) await delay(100)
  const portClosed = !(await listening(meta.port))
  session.stopped = Boolean(result && portClosed)
  meta.phase = session.stopped ? 'closed' : 'exit-unconfirmed'
  put(join(run.dir, 'session.json'), meta)
  run.log('exit', { pid: meta.pid, viaUI, forced, result, portClosed, portWaitMs: Date.now() - portWait })
  assert(result && portClosed, 'App exit or owned WebView2 shutdown was not confirmed')
  if (viaUI) {
    if (error && !/closed|destroyed/i.test(error.message)) throw error
    assert(!forced && result.code === 0, 'Native close did not return exit code 0')
  }
}
