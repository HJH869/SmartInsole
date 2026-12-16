// Repository-independent runner. No build action or fallback application.
import assert from 'node:assert/strict'
import { createHash } from 'node:crypto'
import { existsSync, readFileSync, realpathSync, statSync } from 'node:fs'
import { dirname, extname, isAbsolute, relative, resolve, sep } from 'node:path'
import { fileURLToPath } from 'node:url'

export const tools = dirname(fileURLToPath(import.meta.url))
export const repo = dirname(tools)
export const executable = process.env.SMARTSOLE_VERIFY_EXE || ''

export function checkedBuild(env = process.env) {
  const target = env.SMARTSOLE_VERIFY_EXE
  if (!target || !existsSync(target)) {
    const error = new Error('WAITING_FOR_APP · 请先完成 #1 并指定实际验收程序 SMARTSOLE_VERIFY_EXE。没有启动软件，也没有通过桌面验收。')
    error.code = 'WAITING_FOR_APP'
    throw error
  }
  assert.equal(process.platform, 'win32', '桌面验收要求 Windows + WebView2')
  assert(isAbsolute(target) && extname(target).toLowerCase()==='.exe', '必须指定实际程序的绝对路径')
  const canonical=realpathSync(target)
  const location=relative(realpathSync(repo),canonical)
  assert(!isAbsolute(location) && !location.startsWith('..'+sep) && statSync(canonical).isFile(),
    '只验收当前仓库中的本地桌面构建')
  assert.equal(canonical.toLowerCase(),resolve(target).toLowerCase(),'拒绝重定向的程序路径')
  assert(env.SMARTSOLE_VERIFY_VERSION?.trim(), '请指定被验版本 SMARTSOLE_VERIFY_VERSION')
  assert.equal(env.SMARTSOLE_VERIFY_ISOLATED,'1','先核实目标支持隔离用户数据，再设置 SMARTSOLE_VERIFY_ISOLATED=1')
  const binary = createHash('sha256').update(readFileSync(target)).digest('hex')
  return { version:env.SMARTSOLE_VERIFY_VERSION, binary }
}
