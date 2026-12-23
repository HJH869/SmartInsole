import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { join } from 'node:path'
import { readdirSync, readFileSync, writeFileSync } from 'node:fs'
import { get, put, launch, shutdown } from './desktop.mjs'

const control = (page, name) => page.getByRole('button', { name, exact: true })
const dialog = (page) => page.getByRole('dialog', { name: '设置' })
const appearance = (page) => page.locator('html').getAttribute('data-appearance')
const files = (run) =>
  readdirSync(run.data)
    .filter((name) => !['webview', 'webview-basic', '.owner'].includes(name))
    .sort()

async function capture(run, page, name) {
  const path = join(run.dir, name)
  await page.screenshot({ path: path + '.png', scale: 'css', animations: 'disabled' })
  let tree = await page.locator('body').ariaSnapshot()
  // Discovery never selects a target. Keep neighbouring broadcast names out
  // of accessibility evidence, including failure captures.
  if (tree.includes('选择蓝牙设备')) {
    tree = tree.replace(/^(\s*- option ).*dBm.*$/gm, '$1"已隐藏附近设备标识"')
  }
  writeFileSync(path + '.aria.yml', tree + '\n')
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

export async function serial(run, session) {
  const { page } = session
  await atWorkspace(session, '实时监测')
  await click(run, page, '查看设备')
  await atWorkspace(session, '设备管理')
  const panel = page.getByRole('region', { name: '串口接收器' })
  const pick = (name) => panel.getByRole('combobox', { name, exact: true })
  const baud = panel.getByRole('spinbutton', { name: '波特率 (bit/s)' })
  const connect = control(page, '连接串口')
  const listStatus = panel.getByRole('status', { name: '串口列表状态' })
  const windowsPorts = () => execFileSync(
    'powershell.exe',
    ['-NoProfile', '-NonInteractive', '-Command', '[System.IO.Ports.SerialPort]::GetPortNames()'],
    { encoding: 'utf8', windowsHide: true, timeout: 15000 },
  ).trim().split(/\r?\n/).filter((s) => /^COM[1-9]\d*$/.test(s)).sort()
  const checkList = async () => {
    await listStatus.filter({ hasText: /已发现|未发现/ }).waitFor()
    const names = await pick('串口').locator('option:not([disabled])').evaluateAll(
      (options) => options.map((o) => o.value).sort(),
    )
    assert.deepEqual(names, windowsPorts(), 'Displayed ports must match independent Windows enumeration')
    run.log('serial-enumeration', { portCount: names.length, opened: false })
    return names
  }
  const checkPreset = async () => {
    assert.equal(await baud.inputValue(), '512000')
    for (const [label, value] of [['数据位', 'Eight'], ['校验', 'None'], ['停止位', 'One'], ['流控', 'None']])
      assert.equal(await pick(label).inputValue(), value)
  }
  const initial = await checkList()
  await checkPreset()
  assert(await connect.isDisabled())
  assert.equal(await pick('串口').inputValue(), '')
  await capture(run, page, '30-serial')
  await click(run, page, '刷新端口')
  assert.deepEqual(await checkList(), initial)
  if (initial.length) {
    run.log('select-port', { selected: true, openRequested: false })
    await pick('串口').selectOption(initial[0])
    assert(await connect.isEnabled())
    await click(run, page, '刷新端口')
    await checkList()
    assert.equal(await pick('串口').inputValue(), initial[0])
    if (initial.length > 1) {
      await pick('串口').selectOption(initial[1])
      assert.equal(await pick('串口').inputValue(), initial[1])
      run.log('switch-port', { openRequested: false })
    }
  } else {
    assert(await pick('串口').isDisabled())
    assert.match(await listStatus.innerText(), /检查驱动/)
  }
  run.log('edit-port', { baud: 0, expect: 'rejected' })
  await baud.fill('0')
  await panel.getByRole('alert').filter({ hasText: '波特率' }).waitFor()
  assert(await connect.isDisabled())
  await capture(run, page, '31-serial-invalid')
  await baud.fill('115200')
  await pick('校验').selectOption('Even')
  await pick('流控').selectOption('Hardware')
  await pick('停止位').selectOption('Two')
  await pick('数据位').selectOption('Five')
  await panel.getByRole('alert').filter({ hasText: '停止位' }).waitFor()
  assert(await connect.isDisabled())
  await pick('数据位').selectOption('Seven')
  assert.equal(await connect.isEnabled(), initial.length > 0)
  await capture(run, page, '32-serial-edited')
  await click(run, page, '恢复 4.0 预设')
  await checkPreset()
  assert.equal(await page.getByRole('alert').count(), 0)
  await page.getByText('原始字节预览', { exact: true }).waitFor()
  await capture(run, page, '33-serial-restored')
  const original = await page.evaluate(() => ({ width: innerWidth, height: innerHeight }))
  await page.setViewportSize({ width: 900, height: 560 })
  await capture(run, page, '34-serial-compact')
  assert(await panel.evaluate((el) => el.scrollWidth <= el.clientWidth))
  await page.setViewportSize(original)
  await click(run, page, '实时监测')
  await atWorkspace(session, '实时监测')
  assert.deepEqual(files(run), [], 'Configuring serial diagnostics cannot create a trial')
}

export async function bluetooth(run, session) {
  const { page } = session
  await atWorkspace(session, '实时监测')
  await click(run, page, '设备管理')
  await click(run, page, '蓝牙')
  await atWorkspace(session, '设备管理')
  const status = page.getByRole('status', { name: '扫描状态' })
  const selection = page.getByRole('combobox', { name: '选择蓝牙设备' })
  await status.filter({ hasText: '等待扫描' }).waitFor()
  assert.equal(await control(page, '蓝牙').getAttribute('aria-pressed'), 'true')
  assert(await control(page, '连接设备').isDisabled())
  assert(await selection.isDisabled())
  await page.getByText(join(run.data, 'diagnostics'), { exact: true }).waitFor()
  await capture(run, page, '40-ble-ready')
  const help = page.getByText('如何核对原始通知与六点留样', { exact: true })
  await help.click()
  await page.getByText(/通知或指示特征/).waitFor()
  await capture(run, page, '41-ble-guide')
  await help.click()
  const scan = async () => {
    await click(run, page, '扫描设备')
    await status.filter({ hasText: /正在扫描|扫描失败/ }).waitFor({ timeout: 10000 })
    if ((await status.innerText()).includes('扫描失败'))
      throw Error('Cannot verify scanning on this adapter: ' + (await page.getByRole('alert').first().innerText()))
  }
  await scan()
  await capture(run, page, '42-ble-scanning')
  await click(run, page, '取消扫描')
  await status.filter({ hasText: '已取消扫描' }).waitFor()
  await capture(run, page, '43-ble-cancelled')
  await scan()
  run.log('reload', { entry: '蓝牙扫描' })
  await page.reload({ waitUntil: 'domcontentloaded' })
  await status.filter({ hasText: '正在扫描' }).waitFor()
  await atWorkspace(session, '设备管理')
  await status.filter({ hasText: '扫描完成' }).waitFor({ timeout: 18000 })
  const count = await selection.locator('option:not([disabled])').count()
  assert((await status.innerText()).includes('发现 ' + count + ' 个设备'))
  assert.equal(await selection.inputValue(), '')
  assert.equal(await selection.isEnabled(), count > 0)
  assert(await control(page, '连接设备').isDisabled())
  assert.equal(await control(page, '开始本地留样').count(), 0)
  if (!count) await page.getByText(/未发现设备。请检查鞋垫/).waitFor()
  assert.deepEqual(files(run), [], 'Scanning must not create sample data')
  run.log('ble-scan', { count, connected: false, sampling: false })
  await capture(run, page, '44-ble-complete')
  await page.setViewportSize({ width: 900, height: 560 })
  await capture(run, page, '45-ble-compact')
  assert(await page.getByRole('main').evaluate((el) => el.scrollWidth <= el.clientWidth))
  await scan()
  await shutdown(run, session, { viaUI: true })
  const restart = await launch(run)
  assert.notEqual(restart.meta.instance, session.meta.instance)
  await atWorkspace(restart, '实时监测')
  assert.deepEqual(files(run), [])
  return restart
}

// These are the two published manual examples, through the real read-only
// text inspector. Do not feed fixtures to a port or an application subscription.
export async function receiver(run, session) {
  const { page } = session
  await atWorkspace(session, '实时监测')
  await click(run, page, '查看设备')
  await click(run, page, '串口')
  await click(run, page, '核对串口文本')
  const inspector = page.getByRole('dialog', { name: '离线文本核对' })
  const input = inspector.getByRole('textbox', { name: '串口原文' })
  const output = inspector.getByRole('region', { name: '文本核对结果' })
  const [wireL, wireR] = readFileSync(new URL('./fixtures/rf-bm-2642.txt', import.meta.url), 'utf8').trim().split(/\r?\n/)
  assert(wireL.startsWith('L,') && wireR.startsWith('R,'))
  assert(await control(page, '核对文本').isDisabled())
  const check = async (text) => {
    run.log('inspect-offline-text', { source: 'manual / validation cases', lines: text.split('\n').length })
    await input.fill(text)
    await output.waitFor({ state: 'hidden' })
    await click(run, page, '核对文本')
    await output.waitFor()
  }
  await check([wireR, wireR, 'RATE=100', wireL, 'OK RATE=50', 'ERR RATE'].join('\n'))
  assert.match(await output.innerText(), /调频回复 3 · 异常 0/)
  assert.match(await output.innerText(), /左脚对应 R 报文，右脚对应 L 报文/)
  for (const [side, count] of [['左脚', 2], ['右脚', 1]]) {
    const region = output.getByRole('region', { name: side + '诊断' })
    assert((await region.innerText()).includes(count + ' 行'))
    assert((await region.innerText()).includes('3.87 V'))
  }
  const cells = (name, side) => output.getByRole('table', { name }).getByRole('row', { name: new RegExp(side) }).getByRole('cell').allTextContents()
  for (const [side, line] of [['左脚',wireR], ['右脚',wireL]]) {
    assert.deepEqual(await cells('六轴原始信号', side), line.split(',').slice(1,7))
    assert.deepEqual(await cells('FSR 原始电压（V）', side), line.split(',').slice(7,13))
  }
  assert.doesNotMatch(await output.innerText(), /Hz|kPa|%|kg/)
  await capture(run, page, '50-receiver-text')
  await check([wireL.replace('3.274212','NaN'),wireR.replace('3.282271',''),wireL].join('\n'))
  assert.match(await output.innerText(), /异常 2/)
  assert.match(await output.innerText(), /存在空字段/)
  assert.match(await output.getByRole('region', { name: '左脚诊断' }).innerText(), /无有效行/)
  assert.match(await output.getByRole('region', { name: '右脚诊断' }).innerText(), /3\.87 V/)
  assert.deepEqual(await cells('FSR 原始电压（V）', '右脚'), wireL.split(',').slice(7,13))
  await capture(run, page, '51-receiver-recovery')
  const original = await page.evaluate(() => ({ width: innerWidth, height: innerHeight }))
  await page.setViewportSize({ width: 900, height: 560 })
  assert(await inspector.evaluate((el) => el.scrollWidth <= el.clientWidth))
  await capture(run, page, '52-receiver-compact')
  await page.setViewportSize(original)
  await check(wireL.split(',').slice(1,13).join(','))
  assert.match(await output.innerText(), /旧版 12 字段行/)
  // Untrusted pasted text stays in the editor. It cannot create DOM content,
  // attach to a device or grant a one-shot rate command.
  const origin = page.url()
  await check('<strong id="external-result">检查</strong>\nRATE=50\nOK RATE=50')
  assert.equal(await page.locator('#external-result').count(), 0)
  assert.match(await output.innerText(), /调频回复 2 · 异常 1/)
  assert.doesNotMatch(await output.innerText(), /external-result/)
  assert.equal(page.url(), origin)
  assert.equal(page.context().pages().length, 1)
  assert.deepEqual(files(run), [])
  await capture(run, page, '55-text-only')
  await page.keyboard.press('Escape')
  await inspector.waitFor({ state: 'hidden' })
  await click(run, page, '核对串口文本')
  assert.equal(await input.inputValue(), '')
  assert.equal(await output.count(), 0)
  await click(run, page, '关闭文本核对')
  const toggle = page.getByText('逐脚采样率', { exact: true })
  await toggle.click()
  assert(await page.getByText(/^调频目标\s*未确认$/).isVisible())
  const rateInput = page.getByRole('spinbutton', { name: '期望采样率 (Hz)' })
  const guard = page.getByRole('checkbox', { name: /只有目标鞋垫供电/ })
  const rateStatus = page.getByRole('status', { name: '调频状态' })
  assert.match(await rateStatus.innerText(), /先确认单脚有效数据/)
  assert.equal(await rateInput.inputValue(), '100')
  for (const value of ['0','101','1.5','1','50','100']) {
    await rateInput.fill(value)
    const invalid = ['0','101','1.5'].includes(value)
    assert.equal(await rateInput.getAttribute('aria-invalid'), String(invalid))
    assert.equal(await page.getByText(/采样率须为/).count(), Number(invalid))
    assert(await guard.isDisabled())
    assert(await control(page, '查询采样率').isDisabled())
    assert(await control(page, '设置采样率').isDisabled())
    run.log('rate-editor', { value, invalid, noDevice: true })
    await control(page, '设置采样率').scrollIntoViewIfNeeded()
    if (value === '101') await capture(run, page, '53-rate-invalid')
  }
  await capture(run, page, '54-rate-no-source')
  await toggle.click()
  await click(run, page, '实时监测')
  await atWorkspace(session, '实时监测')
  assert.deepEqual(files(run), [])
}

export async function graphics(run, session) {
  const before = files(run)
  await shutdown(run, session, { viaUI: true })
  const restart = await launch(run, { basic: true })
  assert.notEqual(restart.meta.instance, session.meta.instance)
  const { page } = restart
  await atWorkspace(restart, '实时监测')
  assert.match(await page.getByRole('status', { name: '图形模式' }).innerText(), /基础图形模式/)
  const capabilities = await page.evaluate(() => ({
    webgl: !!document.createElement('canvas').getContext('webgl2'),
    canvas: !!document.createElement('canvas').getContext('2d'),
    page: location.origin,
  }))
  run.log('graphics-check', capabilities)
  assert.deepEqual(capabilities, { webgl: false, canvas: true, page: 'http://tauri.localhost' })
  assert(run.data.includes('独立配置'))
  await capture(run, page, '60-basic')
  await click(run, page, '查看设备')
  await atWorkspace(restart, '设备管理')
  await page.getByText('串口接收器', { exact: true }).waitFor()
  await capture(run, page, '61-basic-devices')
  await click(run, page, '历史记录')
  await atWorkspace(restart, '历史记录')
  await click(run, page, '实时监测')
  await page.context().setOffline(true)
  await page.reload({ waitUntil: 'domcontentloaded' })
  await atWorkspace(restart, '实时监测')
  await page.getByRole('status', { name: '图形模式' }).waitFor()
  await page.context().setOffline(false)
  assert.deepEqual(files(run), before)
  await capture(run, page, '62-basic-reload')
  return restart
}

export async function sampling(run, session) {
  const { page } = session
  await atWorkspace(session, '实时监测')
  await click(run, page, '设备管理')
  await click(run, page, '串口')
  await click(run, page, '准备留样')
  const panel = page.getByRole('region', { name: '串口原始留样' })
  const modes = panel.getByRole('group', { name: '留样方式' })
  const condition = panel.getByRole('status', { name: '留样条件' })
  const confirmation = panel.getByRole('checkbox')
  const hardware = panel.getByRole('textbox', { name: '硬件版本' })
  const firmware = panel.getByRole('textbox', { name: '固件版本' })
  assert.equal(await modes.locator('[aria-pressed="true"]').count(), 0)
  assert(await confirmation.isDisabled())
  assert(await control(page, '开始串口留样').isDisabled())
  assert.equal(await control(page, '打开留样目录').count(), 0)
  await panel.getByText(join(run.data, 'diagnostics'), { exact: true }).waitFor()
  await capture(run, page, '70-sample-options')
  for (const [name, hint] of [
    ['右脚六点', '只给右脚供电，核对 L 报文'], ['左脚六点', '只给左脚供电，核对 R 报文'],
    ['双足同口', '同时收到 L 和 R'], ['排查原文', '文件标为不完整'],
  ]) {
    await click(run, page, name)
    assert.equal(await control(page, name).getAttribute('aria-pressed'), 'true')
    assert.equal(await modes.locator('[aria-pressed="true"]').count(), 1)
    assert((await panel.innerText()).includes(hint))
    assert.match(await condition.innerText(), /先连接主机串口/)
    assert(await confirmation.isDisabled())
    assert(await control(page, name === '排查原文' ? '开始保留原文' : '开始串口留样').isDisabled())
    // The collapsed instructions describe a successful save. Verify the
    // actual receipt region and live controls separately from this help text.
    assert.doesNotMatch(await panel.ariaSnapshot(), /已保存并回读|留样中|已保留不完整片段/)
    assert.equal(await panel.getByRole('region', { name: '本次运行的串口留样', includeHidden: true }).count(), 0)
    assert.equal(await panel.getByRole('button', { name: /^停止并/ }).count(), 0)
    assert.deepEqual(files(run), [])
    if (name === '双足同口') await capture(run, page, '71-sample-both')
  }
  await hardware.fill('not/a/version')
  assert.equal(await hardware.getAttribute('aria-invalid'), 'true')
  await panel.getByRole('alert').filter({ hasText: '请勿填写地址' }).waitFor()
  await hardware.fill('RF-BM-2642')
  await firmware.fill('0000.0000.0000')
  assert.equal(await firmware.getAttribute('aria-invalid'), 'true')
  await capture(run, page, '72-sample-metadata')
  await firmware.fill('v4.0')
  assert.equal(await panel.getByRole('alert').count(), 0)
  assert.equal(await firmware.getAttribute('maxlength'), '32')
  await click(run, page, '右脚六点')
  await panel.getByText('如何按压和保存', { exact: true }).click()
  await panel.getByText(/点位顺序不代表 FSR/).waitFor()
  await capture(run, page, '73-sample-guide')
  const viewport = await page.evaluate(() => ({ width: innerWidth, height: innerHeight }))
  await page.setViewportSize({ width: 900, height: 560 })
  await control(page, '开始串口留样').scrollIntoViewIfNeeded()
  await capture(run, page, '74-sample-compact')
  assert(await panel.evaluate((el) => el.scrollWidth <= el.clientWidth))
  assert(await page.getByRole('main').evaluate((el) => el.scrollWidth <= el.clientWidth))
  await page.setViewportSize(viewport)
  await click(run, page, '收起留样')
  await modes.waitFor({ state: 'hidden' })
  await click(run, page, '蓝牙')
  await click(run, page, '串口')
  await click(run, page, '准备留样')
  assert.equal(await hardware.inputValue(), '')
  assert.equal(await firmware.inputValue(), '')
  assert.equal(await modes.locator('[aria-pressed="true"]').count(), 0)
  assert(await control(page, '开始串口留样').isDisabled())
  await click(run, page, '实时监测')
  await atWorkspace(session, '实时监测')
  assert.deepEqual(files(run), [], 'No device, no diagnostic file or trial')
  run.log('sample-guards', { opened: false, sampling: false, hardwareVerified: false })
}

export const journeys = { startup, navigation, serial, receiver, sampling, bluetooth, settings, graphics }
export { capture }
