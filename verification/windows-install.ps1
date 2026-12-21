# Run only on a new GitHub-hosted Windows VM. Never install over a workstation.
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:SMARTSOLE_DISPOSABLE_VM -ne 'github-hosted' -or
    $env:RUNNER_OS -ne 'Windows' -or $env:RUNNER_ARCH -ne 'X64' -or
    $env:GITHUB_REPOSITORY -ne 'Weber-5/SmartInsole') {
    throw 'Requires the dedicated ephemeral Windows job.'
}
$root = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).ProviderPath
if ($root -ne $env:GITHUB_WORKSPACE) { throw 'Unexpected deployment workspace' }
$install = Join-Path $root 'artifacts\verification\中文安装路径'
$desktop = Join-Path $install 'smartsole.exe'
$uninstaller = Join-Path $install 'uninstall.exe'
$registry = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Smartsole'
$normal = Join-Path $env:LOCALAPPDATA 'io.github.weber-5.smartsole'
$marker = Join-Path $normal 'diagnostics\保留测试.txt'
$old = '4.0.0-alpha.4'
$new = (Get-Content -Raw -LiteralPath (Join-Path $root 'package.json') | ConvertFrom-Json).version
foreach ($path in @($install, $registry, $normal, 'HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Smartsole')) {
    if (Test-Path -LiteralPath $path) { throw 'VM is not clean' }
}

function Invoke-IsolatedSetup([string] $Binary, [string[]] $Params) {
    $originalPath = $env:PATH
    $originalTemp = $env:TEMP
    $originalTmp = $env:TMP
    try {
        $env:PATH = "$env:SystemRoot\System32;$env:SystemRoot"
        $env:TEMP = $env:TMP = $setupTemp
        $process = Start-Process -FilePath $Binary -ArgumentList $Params -WindowStyle Hidden -Wait -PassThru
        if ($process.ExitCode -ne 0) { throw "Setup exited with $($process.ExitCode)" }
    } finally {
        $env:PATH = $originalPath
        $env:TEMP = $originalTemp
        $env:TMP = $originalTmp
    }
}

function Block-PayloadNetwork([string] $Binary) {
    # Resolve the parent before registering paths that do not exist until setup.
    $parent = (Resolve-Path -LiteralPath (Split-Path -Parent $Binary)).ProviderPath
    $file = Split-Path -Leaf $Binary
    $full = Join-Path $parent $file
    $rule = "Smartsole offline $file"
    Write-Output "Registering outbound restriction for $file"
    netsh.exe advfirewall firewall add rule "name=$rule" dir=out action=block "program=$full" enable=yes profile=any
    if ($LASTEXITCODE -ne 0) { throw "Cannot restrict $file" }
    $active = @(Get-NetFirewallRule -PolicyStore ActiveStore -DisplayName $rule |
        Where-Object { $_.Direction -eq 'Outbound' -and $_.Enabled -eq 'True' -and $_.Action -eq 'Block' })
    if ($active.Count -ne 1 -or
        [Environment]::ExpandEnvironmentVariables(($active | Get-NetFirewallApplicationFilter).Program) -ne $full) {
        throw "No active outbound block for $file"
    }
}

function Get-WebViewVersion {
    $key = 'Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}'
    foreach ($base in @('HKLM:\SOFTWARE\WOW6432Node','HKCU:\SOFTWARE')) {
        $value = Get-ItemPropertyValue -LiteralPath "$base\$key" -Name pv -ErrorAction SilentlyContinue
        if ($value) { return $value }
    }
    return 'missing'
}

function Test-InstalledVersion([string] $Version, [string] $Journey) {
    if ((Get-Item -LiteralPath $desktop).VersionInfo.ProductVersion -ne $Version) { throw 'Unexpected installed version' }
    if ((Get-ItemProperty -LiteralPath $registry).DisplayVersion -ne $Version) { throw 'Unexpected registry version' }
    $env:SMARTSOLE_VERIFY_EXE = $desktop
    $env:SMARTSOLE_VERIFY_VERSION = $Version
    $env:SMARTSOLE_VERIFY_ISOLATED = '1'
    try {
        $prior = @(Get-ChildItem -LiteralPath "$root/artifacts/verification" -Directory).Name
        # WebView2 ignores environment debugging flags on elevated hosts.
        # Keep the release binary and machine policy unchanged. Both verifier
        # and desktop run at standard user integrity on this hosted VM.
        $output = & $medium --integrity Medium --direct --wait $node ./verification/verify.mjs run $Journey 2>&1
        $code = $LASTEXITCODE
        $dirs = @(Get-ChildItem -LiteralPath "$root/artifacts/verification" -Directory |
            Where-Object { $_.Name -notin $prior -and $_.Name -match '^\d{13}-[a-f0-9]{12}$' })
        if ($dirs.Count -ne 1) {
            $stage = if ($output -match 'WAITING_FOR_APP') { 'environment' } elseif ($output -match 'EACCES|EPERM|Access is denied') { 'permissions' } else { 'bootstrap' }
            throw "Missing verifier run ($code, $stage)"
        }
        $report = Get-Content -Raw -LiteralPath "$($dirs[0].FullName)/result.json" | ConvertFrom-Json
        if ($code -ne 0 -or $report.mode -ne 'run' -or $report.status -ne 'passed' -or
            $Journey -notin $report.passed -or !$report.cleaned -or !$report.screenshots.Count) {
            $errorType = ($report.errors[0] -split '\r?\n')[0]
            throw "Desktop $Journey failed. $errorType"
        }
        Write-Output "Verified $Version $Journey ($($report.screenshots.Count) captures, $($report.instances.Count) closed instances)"
    } finally {
        Remove-Item -LiteralPath Env:SMARTSOLE_VERIFY_EXE,Env:SMARTSOLE_VERIFY_VERSION,Env:SMARTSOLE_VERIFY_ISOLATED
    }
}

function Install-Candidate([string] $Version) {
    $setup = Join-Path $root "packages\Smartsole_${Version}_x64-setup.exe"
    $hash = (Get-FileHash -LiteralPath $setup).Hash
    if ($hash -ne (Get-Content -LiteralPath "$root/packages/$Version.sha256" -Raw).Trim()) {
        throw 'Package digest mismatch'
    }
    Write-Output "Installing $Version SHA-256 $hash"
    Block-PayloadNetwork $setup
    Invoke-IsolatedSetup $setup @('/S', '/NS', "/D=$install")
}

# Keep runner connectivity for the verifier and GitHub. Restrict the payloads.
$setupTemp = Join-Path $root 'artifacts\verification\setup-temp'
New-Item -ItemType Directory -Path $install, $setupTemp | Out-Null
# Only a verification dependency on the ephemeral VM. No installation or PATH changes.
$archive = Join-Path $env:RUNNER_TEMP 'gsudo.portable.zip'
$helper = Join-Path $env:RUNNER_TEMP 'medium-integrity'
Invoke-WebRequest -Uri 'https://github.com/gerardog/gsudo/releases/download/v2.6.1/gsudo.portable.zip' -OutFile $archive
if ((Get-FileHash -LiteralPath $archive).Hash -ne '21130BF178D7B9891207F00BFF56F05B6B363CE9CEC7B2D084E45FB12EE51F44') {
    throw 'Unexpected integrity helper digest'
}
Expand-Archive -LiteralPath $archive -DestinationPath $helper
$medium = Join-Path $helper 'x64\gsudo.exe'
$node = (Get-Command node.exe -CommandType Application | Select-Object -First 1).Source
$account = [System.Security.Principal.WindowsIdentity]::GetCurrent().User.Value
# Only the current VM account needs write access to the test output directory.
icacls.exe "$root\artifacts\verification" /grant "*$($account):(OI)(CI)M" | Out-Null
if ($LASTEXITCODE) { throw 'Cannot prepare evidence directory for this account' }
$identity = & $medium --integrity Medium --direct --wait whoami.exe /groups
if ($LASTEXITCODE -ne 0 -or !($identity -match 'S-1-16-8192\b')) { throw 'Expected a standard-integrity test session' }
Write-Output 'Standard user integrity confirmed for desktop verification.'
if (@(Get-NetFirewallProfile -PolicyStore ActiveStore | Where-Object Enabled -ne 'True').Count) {
    Set-NetFirewallProfile -Profile Domain,Private,Public -Enabled True
}
if (@(Get-NetFirewallProfile -PolicyStore ActiveStore | Where-Object Enabled -ne 'True').Count) {
    throw 'VM firewall is inactive'
}
Write-Output "WebView2 before install: $(Get-WebViewVersion)"
foreach ($binary in @($desktop, $uninstaller, (Join-Path $setupTemp 'MicrosoftEdgeWebView2RuntimeInstaller.exe'))) {
    Block-PayloadNetwork $binary
}
Install-Candidate $old
Write-Output "WebView2 after install: $(Get-WebViewVersion)"
if ((Get-WebViewVersion) -eq 'missing') { throw 'WebView2 is unavailable after setup' }
Test-InstalledVersion $old 'startup'
$before = (Get-FileHash -LiteralPath $desktop).Hash
New-Item -ItemType Directory -Path (Split-Path -Parent $marker) -Force | Out-Null
Set-Content -LiteralPath $marker -Value 'Isolated retention check. No user data.'
$originalHash = (Get-FileHash -LiteralPath $marker).Hash
Install-Candidate $new
if ((Get-FileHash -LiteralPath $desktop).Hash -eq $before) { throw 'Upgrade did not replace application' }
if ((Get-FileHash -LiteralPath $marker).Hash -ne $originalHash) { throw 'User data changed during upgrade' }
Test-InstalledVersion $new 'startup'
Test-InstalledVersion $new 'settings'
Test-InstalledVersion $new 'graphics'
if ((Resolve-Path -LiteralPath $uninstaller).ProviderPath -ne $uninstaller) { throw 'Unexpected uninstaller location' }
Invoke-IsolatedSetup $uninstaller @('/S')
if ((Test-Path -LiteralPath $desktop) -or (Test-Path -LiteralPath $registry)) { throw 'Uninstall did not complete' }
if ((Get-FileHash -LiteralPath $marker).Hash -ne $originalHash) { throw 'User data changed during uninstall' }
Write-Output "PASS. Clean install $old, upgrade to $new, reload, restart, graphics fallback and uninstall retained the data digest."
