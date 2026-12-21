// Inspect a previously built local NSIS package. Does not run the installer.
import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { constants, copyFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, realpathSync, writeFileSync } from 'node:fs'
import { basename, join, resolve } from 'node:path'
import { repo } from './target.mjs'

assert.equal(process.platform, 'win32')
const { version } = JSON.parse(readFileSync(join(repo, 'package.json'), 'utf8'))
assert.match(version, /^\d+\.\d+\.\d+(-[0-9a-zA-Z.-]+)?$/)
const release = join(repo, 'src-tauri', 'target', 'release')
const name = 'Smartsole_' + version + '_x64-setup.exe'
const setup = join(release, 'bundle', 'nsis', name)
const original = join(release, 'smartsole.exe')
const tool = process.env.SMARTSOLE_7ZIP ?? join(process.env.ProgramFiles, '7-Zip', '7z.exe')
assert(existsSync(tool), '安装 7-Zip 或设置 SMARTSOLE_7ZIP 指向本机 7z.exe')
const dir = join(repo, 'artifacts', 'verification')
mkdirSync(dir, { recursive: true })
assert.equal(realpathSync(dir), resolve(dir))
const evidence = mkdtempSync(join(dir, 'bundle-' + version + '-'))
console.log('Evidence:', evidence)
const runtime = join(evidence, 'MicrosoftEdgeWebView2RuntimeInstaller.exe')
const extracted = join(evidence, 'smartsole.exe')
execFileSync(tool, ['e', '-aos', '-o' + evidence, setup, basename(extracted), '$TEMP\\' + basename(runtime)],
  { windowsHide: true, timeout: 120000 })
const verify = `$ErrorActionPreference = 'Stop'
$env:PSModulePath = Join-Path $PSHOME 'Modules'
$signature = Get-AuthenticodeSignature -LiteralPath $env:SMARTSOLE_SIGNED_RUNTIME
if ($signature.Status -ne 'Valid' -or $signature.SignerCertificate.Subject -notmatch '^CN=Microsoft Corporation,') {
    throw 'Missing valid Microsoft signature on embedded runtime'
}
(Get-Item -LiteralPath $env:SMARTSOLE_EMBEDDED_APP).VersionInfo.ProductVersion`
const embeddedVersion = execFileSync('powershell.exe', ['-NoProfile', '-NonInteractive', '-Command', verify], {
  encoding: 'utf8', windowsHide: true, timeout: 60000,
  env: { ...process.env, SMARTSOLE_SIGNED_RUNTIME: runtime, SMARTSOLE_EMBEDDED_APP: extracted },
}).trim()
assert.equal(embeddedVersion, version)
const standalone = readFileSync(original)
const app = readFileSync(extracted)
assert.equal(standalone.length, app.length)
const marker = standalone.findIndex((byte, index) => byte !== app[index])
if (marker !== -1) {
  // Tauri stamps the NSIS type while packaging, then restores the build.
  assert.equal(standalone.toString('ascii', marker, marker+3), 'UNK')
  assert.equal(app.toString('ascii', marker, marker+3), 'NSS')
  assert(standalone.subarray(marker+3).equals(app.subarray(marker+3)), 'Unexpected payload changes')
}
const hash = (file) => createHash('sha256').update(readFileSync(file)).digest('hex')
const files = [extracted, setup]
const target = join(repo, 'artifacts', 'windows', version)
mkdirSync(target, { recursive: true })
assert.equal(realpathSync(target), resolve(target))
const checks = files.map((src) => {
  const dest = join(target, basename(src))
  const digest = hash(src)
  if (!existsSync(dest)) copyFileSync(src, dest, constants.COPYFILE_EXCL)
  assert.equal(hash(dest), digest, 'Another build is already staged under this version. Increment the version.')
  return digest + '  ' + basename(dest)
})
writeFileSync(join(target, 'SHA256SUMS.txt'), checks.join('\n') + '\n')
const report = { version, embeddedRuntime: 'Microsoft Corporation', appBundleType: marker === -1 ? 'unchanged' : 'NSS',
  checks, installationVerified: false, hardwareVerified: false }
writeFileSync(join(evidence, 'inventory.json'), JSON.stringify(report, null, 2) + '\n')
console.log('Payloads verified:', target, report)
