import test from 'node:test'
import assert from 'node:assert/strict'
import { readFileSync, readdirSync } from 'node:fs'
import { join } from 'node:path'
import { journeys } from './journeys.mjs'
import { cleanRun, doctor } from './desktop.mjs'
import { repo, checkedBuild, tools } from './target.mjs'
import { spawnSync } from 'node:child_process'

test('验收技能的功能地图与真实命令一一对应', () => {
  const root = join(repo, '.cursor/skills/verify-smartsole')
  const text = (file) => readFileSync(join(root, file), 'utf8').replaceAll('\r', '')
  const instructions = text('SKILL.md')
  assert.match(instructions, /^---\nname: verify-smartsole\ndescription: .+\n---/)
  for (const key of ['Launch', 'Doctor', 'Drive', 'Evidence', 'Cleanup', 'Helpers']) {
    assert(instructions.includes('## ' + key + '\n'))
  }
  const index = text('features/README.md')
  const entries = readdirSync(join(root, 'features')).filter(
    (k) => k.endsWith('.md') && k !== 'README.md',
  )
  assert.deepEqual(
    entries.sort(),
    Object.keys(journeys)
      .map((n) => n + '.md')
      .sort(),
  )
  for (const file of entries) {
    const name = file.slice(0, -3)
    const content = text('features/' + file)
    assert(index.includes('](' + file + ')'))
    assert.deepEqual(content.match(/^## .+$/gm), [
      '## Sub-features',
      '## How to get to it (user POV)',
      '## Driving it with Smartsole Desktop',
      '## Gotchas',
    ])
    assert(content.includes('Preconditions:'))
    assert(content.includes('npm.cmd --prefix verification run desktop -- run ' + name))
    assert.equal(typeof journeys[name], 'function')
  }
})

test('诊断和清理拒绝任意路径或非本次工作区', async () => {
  await assert.rejects(doctor('../unknown'), /Invalid verification id/)
  await assert.rejects(cleanRun({ id: '../unknown', data: repo }), /Invalid verification id/)
  await assert.rejects(cleanRun({ id: '1234567890123-abcdef123456', data: repo }), {
    code: 'ERR_ASSERTION',
  })
})

test('没有实际应用时桌面验收必须以 WAITING_FOR_APP 退出，不能虚报成功', () => {
  assert.throws(() => checkedBuild({}), { code: 'WAITING_FOR_APP' })
  const result = spawnSync(process.execPath, ['verify.mjs', 'run', 'startup'], {
    cwd: tools, env: { ...process.env, SMARTSOLE_VERIFY_EXE: '' }, encoding: 'utf8',
    windowsHide: true, timeout: 15000,
  })
  assert.equal(result.status, 2)
  assert.match(result.stderr, /WAITING_FOR_APP/)
  assert.doesNotMatch(result.stdout, /Doctor OK|passed/)
})

test('桌面验收不能以外部程序冒充项目目标', () => {
  assert.throws(() => checkedBuild({
    SMARTSOLE_VERIFY_EXE: process.execPath, SMARTSOLE_VERIFY_ISOLATED: '1',
    SMARTSOLE_VERIFY_VERSION: process.version,
  }), /当前仓库|Windows/)
})
