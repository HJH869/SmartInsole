import assert from 'node:assert/strict'
import { join } from 'node:path'
import { readdirSync, writeFileSync } from 'node:fs'
import { get, put, launch, shutdown } from './desktop.mjs'

const control = (page, name) => page.getByRole('button', { name, exact: true })
const dialog = (page) => page.getByRole('dialog', { name: '设置' })
const appearance = (page) => page.locator('html').getAttribute('data-appearance')
const files = (run) =>
  readdirSync(run.data)
    .filter((name) => !['webview', '.owner'].includes(name))
    .sort()

async function capture(run, page, name) {
  const path = join(run.dir, name)
  await page.screenshot({ path: path + '.png', scale: 'css', animations: 'disabled' })
  writeFileSync(path + '.aria.yml', (await page.locator('body').ariaSnapshot()) + '\n')
  run.log('observed', { evidence: name, appearance: await appearance(page), dataFiles: files(run) })
}

async function click(run, page, name) {
  run.log('click', { name })
  await control(page, name).click()
}

async function atWorkspace(session, label) {
  const page = session.page
  await page
    .getByRole('main', { name: label, exact: true })
    .getByRole('heading', { name: label, level: 1, exact: true })
    .waitFor()
  assert.equal(await control(page, label).getAttribute('aria-current'), 'page')
  assert.equal(await page.locator('[aria-current="page"]').count(), 1)
  assert.equal(
    await page.locator('[data-instance]').getAttribute('data-instance'),
    session.meta.instance,
  )
  assert.equal(await page.getByRole('status', { name: '设备连接状态' }).innerText(), '未连接设备')
  await page.getByText('尚未开始采集', { exact: true }).waitFor()
  assert.equal(Number(await page.locator('[data-instance]').getAttribute('data-pid')), session.meta.pid)
  assert.equal(await page.locator('[data-instance]').getAttribute('data-version'), session.meta.version)
}

async function layout(run, page, name) {
  const geometry = await page.evaluate(() =>
    [...document.querySelectorAll('aside, main, .monitor, .insoles, .signals')].map((el) => ({
      name: el.className || el.tagName,
      width: el.clientWidth, height: el.clientHeight,
      overflowX: el.scrollWidth - el.clientWidth, overflowY: el.scrollHeight - el.clientHeight,
    })),
  )
  run.log('layout', { name, geometry })
  assert(geometry.every((g) => !g.overflowX && !g.overflowY), JSON.stringify(geometry))
}

async function checkBrand(page) {
  const brand = page.getByRole('img', { name: 'Smartsole', exact: true })
  await brand.waitFor()
  const src = await brand.evaluate(async (img) => {
    await img.decode()
    return img.currentSrc
  })
  const scheme = await page.locator('html').evaluate((el) => getComputedStyle(el).colorScheme)
  assert(['light', 'dark'].includes(scheme))
  assert(new URL(src).pathname.startsWith('/assets/Smartsole-' + scheme + '-'))
  if ((await appearance(page)) !== 'system') assert.equal(scheme, await appearance(page))
}

async function checkIdle(run, session) {
  const { page } = session
  await atWorkspace(session, '实时监测')
  assert.equal(await page.getByRole('navigation').getByRole('button').count(), 5)
  const panel = page.getByRole('region', { name: '采集状态' })
  assert.equal(await panel.getByText('未连接', { exact: true }).count(), 2)
  await panel.getByText('暂无信号', { exact: true }).waitFor()
  assert.equal(await page.getByRole('status', { name: '保存状态' }).innerText(), '无待保存数据')
  assert.doesNotMatch(await page.getByRole('main').innerText(), /\d+(?:\.\d+)?\s*(?:Hz|%|N|kPa|V)|采集中|已保存/)
  await checkBrand(page)
  await page.getByText('等待连接鞋垫', { exact: true }).waitFor()
  assert.equal(await appearance(page), 'system')
  assert.deepEqual(files(run), [], 'Opening a clean profile must not create a trial')
  await capture(run, page, '01-start')
}

export async function startup(run, session) {
  await checkIdle(run, session)
  const { page } = session
  assert.match(session.meta.instance, /^[0-9a-f-]{36}$/)
  // Only the isolated WebView goes offline. Leave the host and other apps alone.
  await page.context().setOffline(true)
  try {
    run.log('reload', { entry: '实时监测', offline: true })
    await page.reload({ waitUntil: 'domcontentloaded' })
    await atWorkspace(session, '实时监测')
    await checkBrand(page)
    const resources = await page.evaluate(() => ({
      online: navigator.onLine,
      origins: [...new Set(performance.getEntriesByType('resource').map((r) => new URL(r.name).origin))],
    }))
    run.log('resources', resources)
    assert.equal(resources.online, false)
    assert(resources.origins.every((origin) => ['http://tauri.localhost', 'http://ipc.localhost'].includes(origin)))
    assert.deepEqual(files(run), [])
    await capture(run, page, '02-reload')
  } finally {
    await page.context().setOffline(false)
  }
  const original = await page.evaluate(() => ({ width: innerWidth, height: innerHeight }))
  for (const [width, height] of [[900, 560], [1440, 600], [1586, 992], [original.width, original.height]]) {
    await page.setViewportSize({ width, height })
    const name = '03-layout-' + width + 'x' + height
    await capture(run, page, name)
    await layout(run, page, name)
  }
}

export async function navigation(run, session) {
  const { page } = session
  await atWorkspace(session, '实时监测')
  const routes = [
    ['查看设备', '设备管理', '鞋垫设备'],
    ['步态分析', '步态分析', '暂无步态数据'],
    ['IMU 姿态', 'IMU 姿态', '等待惯性数据'],
    ['历史记录', '历史记录', '暂无实验记录'],
    ['设备管理', '设备管理', '鞋垫设备'],
    ['实时监测', '实时监测', '等待连接鞋垫'],
  ]
  for (const [n, [entry, tab, content]] of routes.entries()) {
    await click(run, page, entry)
    await atWorkspace(session, tab)
    await page.getByText(content, { exact: true }).first().waitFor()
    if (tab === '设备管理') {
      assert.equal(
        await page
          .getByRole('region', { name: '鞋垫设备' })
          .getByText('未连接', { exact: true })
          .count(),
        2,
      )
    }
    await capture(run, page, '1' + n + '-navigation')
  }
  run.log('keyboard', { entry: '步态分析', key: 'Enter' })
  await control(page, '步态分析').focus()
  await page.keyboard.press('Enter')
  await atWorkspace(session, '步态分析')
  await capture(run, page, '16-keyboard')
  await click(run, page, '实时监测')
  await atWorkspace(session, '实时监测')
  // A reload requests another snapshot of the same native instance.
  await page.reload({ waitUntil: 'domcontentloaded' })
  await atWorkspace(session, '实时监测')
  assert.deepEqual(files(run), [], 'Browsing the workspaces must not produce a trial')
}

async function openAndSelect(run, page, label) {
  await click(run, page, '设置')
  await dialog(page).waitFor()
  run.log('select-radio', { name: label })
  await dialog(page).getByRole('radio', { name: label, exact: true }).check()
}

export async function settings(run, session) {
  const { page } = session
  const preferences = join(run.data, 'preferences.json')
  for (const [index, close] of ['取消', '关闭设置', 'Escape'].entries()) {
    await openAndSelect(run, page, '浅色')
    if (index === 0) await capture(run, page, '20-draft')
    if (close === 'Escape') {
      run.log('keyboard', { key: 'Escape' })
      await page.keyboard.press('Escape')
    } else await click(run, page, close)
    await dialog(page).waitFor({ state: 'hidden' })
    assert.equal(await appearance(page), 'system')
    assert(await control(page, '设置').evaluate((el) => document.activeElement === el))
    assert.deepEqual(files(run), [])
    await capture(run, page, '2' + (index + 1) + '-cancel')
  }

  for (const [label, value] of [
    ['浅色', 'light'],
    ['跟随系统', 'system'],
    ['深色', 'dark'],
  ]) {
    await openAndSelect(run, page, label)
    await click(run, page, '保存')
    await dialog(page).waitFor({ state: 'hidden' })
    assert.equal(await appearance(page), value)
    await checkBrand(page)
    assert.deepEqual(get(preferences), { appearance: value })
    assert.deepEqual(files(run), ['preferences.json'])
    put(join(run.dir, 'saved-' + value + '.json'), get(preferences))
    await capture(run, page, '24-saved-' + value)
  }
  await shutdown(run, session, { viaUI: true })
  const restart = await launch(run)
  assert.notEqual(restart.meta.instance, session.meta.instance)
  await atWorkspace(restart, '实时监测')
  assert.equal(await appearance(restart.page), 'dark')
  await click(run, restart.page, '设置')
  assert(await dialog(restart.page).getByRole('radio', { name: '深色' }).isChecked())
  assert.deepEqual(get(preferences), { appearance: 'dark' })
  await capture(run, restart.page, '25-restart')
  await click(run, restart.page, '取消')
  assert.deepEqual(files(run), ['preferences.json'])
  return restart
}

export const journeys = { startup, navigation, settings }
export { capture }
