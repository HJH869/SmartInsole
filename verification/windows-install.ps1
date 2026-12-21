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
    try {
        $env:PATH = "$env:SystemRoot\System32;$env:SystemRoot"
        $process = Start-Process -FilePath $Binary -ArgumentList $Params -WindowStyle Hidden -Wait -PassThru
        if ($process.ExitCode -ne 0) { throw "Setup exited with $($process.ExitCode)" }
    } finally {
        $env:PATH = $originalPath
    }
}

function Test-InstalledVersion([string] $Version, [string] $Journey) {
    if ((Get-Item -LiteralPath $desktop).VersionInfo.ProductVersion -ne $Version) { throw 'Unexpected installed version' }
    if ((Get-ItemProperty -LiteralPath $registry).DisplayVersion -ne $Version) { throw 'Unexpected registry version' }
    $env:SMARTSOLE_VERIFY_EXE = $desktop
    $env:SMARTSOLE_VERIFY_VERSION = $Version
    $env:SMARTSOLE_VERIFY_ISOLATED = '1'
    try {
        $prior = @(Get-ChildItem -LiteralPath "$root/artifacts/verification" -Directory).Name
        $output = npm.cmd --prefix verification run desktop -- run $Journey 2>&1
        $code = $LASTEXITCODE
        $dirs = @(Get-ChildItem -LiteralPath "$root/artifacts/verification" -Directory |
            Where-Object { $_.Name -notin $prior -and $_.Name -match '^\d{13}-[a-f0-9]{12}$' })
        if ($dirs.Count -ne 1) { throw "Missing verifier run ($code)" }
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
    New-NetFirewallRule -DisplayName "Smartsole offline setup $Version" -Program $setup -Direction Outbound -Action Block | Out-Null
    Invoke-IsolatedSetup $setup @('/S', '/NS', "/D=$install")
}

# Keep runner connectivity for the verifier and GitHub. Restrict the payloads.
foreach ($binary in @($desktop, $uninstaller, (Join-Path $env:TEMP 'MicrosoftEdgeWebView2RuntimeInstaller.exe'))) {
    New-NetFirewallRule -DisplayName "Smartsole offline $(Split-Path -Leaf $binary)" -Program $binary -Direction Outbound -Action Block | Out-Null
}
Install-Candidate $old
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
