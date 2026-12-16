#!/usr/bin/env node
import { existsSync, readdirSync, statSync } from 'node:fs'
import { join } from 'node:path'
import assert from 'node:assert/strict'
import { cleanRun, doctor, launch, newRun, put, shutdown } from './desktop.mjs'
import { capture, journeys } from './journeys.mjs'

const [command = 'run', arg] = process.argv.slice(2)

async function verify(feature) {
  const cases = feature === 'all' ? Object.keys(journeys) : [feature]
  if (!cases.every((name) => Object.hasOwn(journeys, name)))
    throw Error('Choose all, startup, navigation or settings')
  const run = newRun(command === 'inspect' ? 'diagnostic' : feature)
  const passed = []
  const problems = []
  let current
  let interrupted = false
  let release
  const interrupt = () => {
    interrupted = true
    release?.()
  }
  process.once('SIGINT', interrupt)
  process.once('SIGTERM', interrupt)
  try {
    current = await launch(run)
    if (command === 'inspect') {
      console.log('Read-only check: npm.cmd --prefix verification run desktop -- doctor ' + run.id)
      await capture(run, current.page, 'inspect')
      await new Promise((resolve) => {
        const timer = setTimeout(resolve, 60000)
        release = () => {
          clearTimeout(timer)
          resolve()
        }
        current.exited.then(release)
        if (interrupted) release()
      })
    } else {
      await capture(run, current.page, '00-before')
      for (const name of cases) {
        if (interrupted) throw Error('Verification interrupted')
        run.log('begin', { name })
        current = (await journeys[name](run, current)) ?? current
        passed.push(name)
        run.log('pass', { name })
      }
    }
    await shutdown(run, current, { viaUI: true })
    assert.deepEqual(run.errors, [], 'Unexpected WebView errors: ' + run.errors.join(' | '))
    if (command === 'run' && interrupted) throw Error('Verification interrupted')
  } catch (e) {
    problems.push(e.stack ?? String(e))
    const last = run.sessions.at(-1)
    if (last?.page && !last.page.isClosed()) {
      await capture(run, last.page, 'failure').catch((e) => problems.push(String(e)))
    }
  } finally {
    for (const session of run.sessions.filter((s) => !s.stopped)) {
      try {
        await shutdown(run, session)
      } catch (e) {
        problems.push(String(e))
      }
    }
    try {
      await cleanRun(run)
    } catch (e) {
      problems.push(String(e))
    }
    process.off('SIGINT', interrupt)
    process.off('SIGTERM', interrupt)
  }

  // Proof is kept outside the disposable WebView profile. Verify it after teardown.
  const evidence = readdirSync(run.dir).filter((n) => n.endsWith('.png'))
  if (
    !evidence.length ||
    !evidence.every(
      (n) =>
        statSync(join(run.dir, n)).size > 0 &&
        existsSync(join(run.dir, n.replace(/\.png$/, '.aria.yml'))),
    )
  )
    problems.push('Missing UI evidence')
  if (!existsSync(join(run.dir, 'events.jsonl')) || !existsSync(join(run.dir, 'doctor-1.json')))
    problems.push('Missing action or doctor evidence')
  if (passed.includes('settings') && !existsSync(join(run.dir, 'saved-dark.json')))
    problems.push('Missing preferences proof')
  const summary = {
    id: run.id,
    feature,
    mode: command,
    status: problems.length ? 'failed' : 'passed',
    passed,
    errors: problems,
    webviewErrors: run.errors,
    cleaned: !existsSync(run.data),
    instances: run.sessions.map((s) => ({ pid: s.meta.pid, port: s.meta.port, stopped: s.stopped })),
    screenshots: evidence,
    hardwareVerified: false,
    finishedAt: new Date().toISOString(),
  }
  put(join(run.dir, 'result.json'), summary)
  console.log(JSON.stringify(summary, null, 2))
  if (problems.length) process.exitCode = 1
}

try {
  if (command === 'doctor') await doctor(arg)
  else if (command === 'run' || command === 'inspect') await verify(arg ?? 'all')
  else throw Error('Usage: run [startup|navigation|settings|all], inspect, doctor <run-id>')
} catch (e) {
  console.error(e.message)
  process.exitCode = e.code === 'WAITING_FOR_APP' ? 2 : 1
}
