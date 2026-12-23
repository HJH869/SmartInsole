// Read one explicitly named, closed diagnostic file. Never enumerate the
// directory, parse pressure values, write evidence or contact a device/GitHub.
import { createHash } from 'node:crypto'
import { open, lstat, realpath } from 'node:fs/promises'
import { isAbsolute, join, resolve } from 'node:path'
import { isDeepStrictEqual } from 'node:util'
import { fileURLToPath } from 'node:url'

const id = (value) => typeof value === 'string' && /^[a-f0-9]{8}-(?:[a-f0-9]{4}-){3}[a-f0-9]{12}$/.test(value)
const namePattern = /^T04-(S-)?([a-f0-9-]{36})(\.incomplete)?\.jsonl$/
const count = (value) => typeof value === 'string' && /^(0|[1-9]\d{0,19})$/.test(value)
const check = (ok) => { if (!ok) throw Error('Invalid diagnostic record') }
const same = (a, b) => check(isDeepStrictEqual(a, b))

// Bound both pending input and decoded record size, including a file with no LF.
async function* records(stream, hash) {
  let tail = Buffer.alloc(0)
  const utf8 = new TextDecoder('utf-8', { fatal: true })
  for await (const chunk of stream) {
    hash.update(chunk)
    const bytes = tail.length ? Buffer.concat([tail, chunk]) : chunk
    let start = 0
    for (let end = bytes.indexOf(10); end >= 0; end = bytes.indexOf(10, start)) {
      check(end > start && end - start <= 65536)
      yield JSON.parse(utf8.decode(bytes.subarray(start, end)))
      start = end + 1
    }
    tail = bytes.subarray(start)
    check(tail.length <= 65536)
  }
  check(!tail.length)
}

function marker(item, step, mode, serial) {
  same(item.step, step)
  same(item.action, !step ? mode === 'raw' ? 'rawStart' : 'unloaded' : step % 2 ? 'press' : 'release')
  if (!step) return
  same(item.physicalPoint, mode === 'both' ? 1 : Math.ceil(step / 2))
  if (serial) same(item.tentativeSide, mode === 'both' ? (step <= 2 ? 'L' : 'R') : mode === 'left' ? 'L' : 'R')
}

// Reassemble the declared line endings from raw blocks, without interpreting
// any measurement. A row spanning a marker must not credit the next segment.
function serialRows(item, data, state, incomplete) {
  check(Array.isArray(item.rowEnds) && typeof item.firstRowAcrossMarker === 'boolean')
  let offset = 0
  let row = 0
  let across = false
  for (let lf = data.indexOf(10); lf >= 0; lf = data.indexOf(10, offset)) {
    const bytes = Buffer.concat([state.tail, data.subarray(offset, lf + 1)])
    state.tail = Buffer.alloc(0)
    offset = lf + 1
    if (state.leading) {
      state.leading = false
      if (!incomplete) same(item.leadingEnd, offset)
      continue
    }
    const at = item.rowEnds[row]
    if (incomplete && at?.[0] !== offset) continue
    check(bytes.length >= 4 && bytes[1] === 44 && bytes.at(-2) === 13)
    const label = String.fromCharCode(bytes[0])
    check(label === 'L' || label === 'R')
    same(at, [offset, label])
    // rowEnds always preserves the wire label. Only v2 counts by physical foot.
    const index = state.wireToFoot[label] === 'L' ? 0 : 1
    state.frames[index]++
    if (state.split) {
      across = true
      state.split = false
    } else {
      state.segments[state.step][index]++
    }
    row++
  }
  same(row, item.rowEnds.length)
  if (!incomplete) {
    same(item.firstRowAcrossMarker, across)
    check(item.invalid === 0 && item.notices === 0 && item.replies === 0)
  }
  // Malformed overlong rows can occur in troubleshooting fragments.
  state.tail = Buffer.concat([state.tail, data.subarray(offset)]).subarray(-513)
}

export async function inspectSample(name, root) {
  const parts = namePattern.exec(name)
  check(parts && id(parts[2]) && isAbsolute(root))
  const serial = !!parts[1]
  const incomplete = !!parts[3]
  const directory = resolve(root, 'diagnostics')
  const path = join(directory, name)
  check((await lstat(directory)).isDirectory() && (await lstat(path)).isFile())
  same(await realpath(path), path)
  const file = await open(path, 'r')
  try {
    const before = await file.stat()
    const hash = createHash('sha256')
    const stream = file.createReadStream({ autoClose: false })
    let index = 0, blocks = 0, bytes = 0
    let epoch, mode, sequence, end, schema
    let clock = 0n
    const state = { step: -1, frames: [0, 0], segments: [], tail: Buffer.alloc(0), leading: false, split: false }
    for await (const item of records(stream, hash)) {
      check(!end && item && item.recordNo === String(++index) && count(item.rxNs) && count(item.unixMs))
      if (!incomplete) check(BigInt(item.rxNs) >= clock && !item.outOfOrder)
      clock = BigInt(item.rxNs)
      if (index === 1) {
        check(item.type === 'header' && item.sampleId === parts[2] && item.sideVerified === false)
        check(id(item.hostSession) && id(item.connectionEpoch))
        epoch = item.connectionEpoch.slice(0, 8)
        same(item.transport, serial ? 'serial' : 'BLE')
        mode = serial ? item.mode : item.tentativeSide
        check(['left', 'right'].includes(mode) || (serial && (mode === 'both' || (mode === 'raw' && incomplete))))
        if (serial) {
          schema = item.schema
          if (schema === 'smartsole.serial.diagnostic.v1') {
            same(item.wireToFoot, undefined)
            state.wireToFoot = { L: 'L', R: 'R' }
          } else {
            same(schema, 'smartsole.serial.diagnostic.v2')
            same(item.wireToFoot, { L: 'R', R: 'L' })
            state.wireToFoot = item.wireToFoot
          }
          check(count(item.precedingBlock) && typeof item.startsMidLine === 'boolean')
          sequence = BigInt(item.precedingBlock)
          state.leading = item.startsMidLine
        } else {
          same(item.schema, 'smartsole.ble.diagnostic.v1')
          check(id(item.sourceId) && id(item.subscriptionId))
          check(id(item.feature?.service) && id(item.feature?.characteristic))
        }
        const length = mode === 'raw' ? 1 : mode === 'both' ? 5 : 13
        state.segments = Array.from({ length }, () => serial ? [0, 0] : false)
      } else if (item.type === 'marker') {
        check(++state.step < state.segments.length)
        marker(item, state.step, mode, serial)
        state.split = state.tail.length > 0
      } else if (item.type === 'end') {
        end = item
      } else {
        check(state.step >= 0 && item.step === state.step)
        same(item.type, serial ? 'block' : 'notification')
        const seq = serial ? item.streamBlock : item.subscriptionSeq
        check(count(seq) && BigInt(seq) > 0n && (sequence === undefined || BigInt(seq) === sequence + 1n))
        sequence = BigInt(seq)
        check(Number.isInteger(item.length) && item.length >= Number(serial) && item.length <= 4096)
        check(typeof item.hex === 'string' && item.hex.length === item.length * 2 && /^[0-9A-F]*$/.test(item.hex))
        blocks++
        bytes += item.length
        if (serial) serialRows(item, Buffer.from(item.hex, 'hex'), state, incomplete)
        else if (item.length) state.segments[state.step] = true
      }
    }
    check(end && state.step >= 0 && end.marks === state.step + 1 && end.complete === !incomplete)
    same(end.bytes, String(bytes))
    same(serial ? end.blocks : end.notifications, String(blocks))
    if (serial) {
      same(end.framesLR, state.frames.map(String))
      if (!incomplete) {
        same(end.segmentFramesLR, state.segments.map((pair) => pair.map(String)))
        same(end.silentIntervalsLR, ['0', '0'])
        check(!state.leading && end.endsMidLine === !!state.tail.length)
        check(end.sideConflict === false && end.reason === null)
        check(end.invalid === '0' && end.notices === '0' && end.replies === '0')
        check(state.segments.every(([l, r]) => (l > 0) === (mode !== 'right') && (r > 0) === (mode !== 'left')))
      }
    } else {
      same(end.segmentsWithBytes, state.segments)
      if (!incomplete) check(state.segments.every(Boolean) && end.silentIntervals === '0' && end.allStepsRecorded === true)
    }
    if (!incomplete) check(end.outOfOrder === false && bytes > 0 && end.marks === state.segments.length)
    const after = await file.stat()
    check(before.size === after.size && before.mtimeMs === after.mtimeMs)
    return {
      scope: 'local-file-only', state: incomplete ? 'INCOMPLETE' : 'STRUCTURE_CHECKED',
      sample: parts[2].slice(0, 8), epoch, mode, transport: serial ? 'serial' : 'BLE',
      blocks, bytes, marks: end.marks, ...(serial && { schema, framesLR: state.frames }),
      sha256: hash.digest('hex'), hardwareVerified: false,
    }
  } finally {
    await file.close()
  }
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  try {
    const root = process.env.SMARTSOLE_DATA_DIR || join(process.env.LOCALAPPDATA, 'io.github.weber-5.smartsole')
    check(process.argv.length === 3)
    const result = await inspectSample(process.argv[2], root)
    console.log(JSON.stringify(result, null, 2))
    if (result.state === 'INCOMPLETE') process.exitCode = 2
  } catch {
    console.error('未能核实留样。请传入留样目录内单个 T04 文件名，核对文件是否可读、完整且属于原连接。请保留原文件。')
    process.exitCode = 1
  }
}
