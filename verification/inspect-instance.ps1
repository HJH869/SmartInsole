param(
    [Parameter(Mandatory)][int]$AppPid,
    [Parameter(Mandatory)][int]$Port,
    [Parameter(Mandatory)][string]$Binary,
    [Parameter(Mandatory)][string]$Profile
)
$ErrorActionPreference = 'Stop'
$hostProcess = Get-CimInstance Win32_Process -Filter "ProcessId=$AppPid"
if (!$hostProcess -or $hostProcess.ExecutablePath -ne $Binary) { throw 'Unexpected app process' }
$listeners = @(Get-NetTCPConnection -State Listen -LocalPort $Port)
if ($listeners.Count -eq 0) { throw 'No listener' }
$verifiedPid = $null
foreach ($socket in $listeners) {
    if ($socket.LocalAddress -notin @('127.0.0.1', '::1')) { throw 'Non-loopback listener' }
    $browserPid = $socket.OwningProcess
    $process = Get-CimInstance Win32_Process -Filter "ProcessId=$browserPid"
    if ($process.Name -ne 'msedgewebview2.exe') { throw 'Listener is not WebView2' }
    if ($process.CommandLine.IndexOf($Profile, [StringComparison]::OrdinalIgnoreCase) -lt 0) {
        throw 'Profile does not match the isolated run'
    }
    $found = $false
    for ($i = 0; $i -lt 8 -and $process; $i++) {
        if ($process.ParentProcessId -eq $AppPid) { $found = $true; break }
        $parent = $process.ParentProcessId
        $process = Get-CimInstance Win32_Process -Filter "ProcessId=$parent"
    }
    if (!$found) { throw 'WebView2 is not a child of the launched app' }
    $verifiedPid = $browserPid
}
[PSCustomObject]@{ owner = $AppPid; webview = $verifiedPid; port = $Port; isolated = $true } | ConvertTo-Json -Compress
