# Run from the extracted Windows kit using Windows PowerShell.
[CmdletBinding()]
param(
    [string]$PackageRoot = $PSScriptRoot,
    [switch]$RequireSamsung,
    [string]$TestFile,
    [string]$ExpectedSHA256,
    [switch]$InstallMissingRuntime,
    [string]$ReportPath = (Join-Path $env:TEMP ("OmniRecovery-check-" + [guid]::NewGuid() + ".json"))
)
$ErrorActionPreference = 'Stop'
$cli = Join-Path $PackageRoot 'OmniRecovery-cli.exe'
$report = [ordered]@{windowsBuild=[Environment]::OSVersion.Version.ToString(); checkedUtc=[DateTime]::UtcNow.ToString('o')}
function RuntimeInstalled {
    $appId = '{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}'
    foreach ($key in @("HKCU:\Software\Microsoft\EdgeUpdate\Clients\$appId","HKLM:\Software\WOW6432Node\Microsoft\EdgeUpdate\Clients\$appId","HKLM:\Software\Microsoft\EdgeUpdate\Clients\$appId")) {
        $keyValue = Get-ItemProperty $key -Name pv -ErrorAction SilentlyContinue
        if ($keyValue -and $keyValue.pv -and $keyValue.pv -ne '0.0.0.0') { return $true }
    }
    return $false
}
function Read-DeviceJson([string[]]$CommandArgs) {
    $lines = & $cli @CommandArgs 2>$null
    if ($LASTEXITCODE -ne 0) { throw "The packaged CLI failed during $($CommandArgs[0])." }
    ConvertFrom-Json -InputObject ($lines -join [Environment]::NewLine)
}
$failed = $true
try {
    if ($ExpectedSHA256 -and (!$TestFile -or $ExpectedSHA256 -notmatch '^[0-9a-fA-F]{64}$')) { throw 'Supply the test filename and its 64-character SHA-256 digest.' }
    if (Test-Path -LiteralPath $ReportPath) { throw 'Choose a new report filename.' }
    $report.cliVersion = (& $cli --version) -join ''
    if ($LASTEXITCODE -ne 0) { throw 'The packaged Windows CLI failed to start.' }
    $report.runtimeBefore = RuntimeInstalled
    if (!$report.runtimeBefore -and $InstallMissingRuntime) {
        $installer = Join-Path $PackageRoot 'runtime\MicrosoftEdgeWebView2RuntimeInstallerX64.exe'
        $signature = Get-AuthenticodeSignature -FilePath $installer
        if ($signature.Status -ne 'Valid' -or $signature.SignerCertificate.Subject -notmatch 'O=Microsoft Corporation') { throw 'Could not verify Microsoft runtime installer.' }
        $report.installerExit = (Start-Process -FilePath $installer -ArgumentList '/install' -Wait -PassThru).ExitCode
    }
    $report.runtimeAfter = RuntimeInstalled
    if (!$report.runtimeAfter) { throw 'WebView2 is missing. Run Start OmniRecovery.cmd in the offline kit or enable InstallMissingRuntime.' }
    $process = Start-Process -FilePath (Join-Path $PackageRoot 'OmniRecovery.exe') -WorkingDirectory $PackageRoot -PassThru
    try {
        $timer = [Diagnostics.Stopwatch]::StartNew()
        do {
            Start-Sleep -Milliseconds 300
            $process.Refresh()
        } while (!$process.HasExited -and $process.MainWindowHandle -eq 0 -and $timer.Elapsed.TotalSeconds -lt 45)
        $report.desktopWindow = !$process.HasExited -and $process.MainWindowHandle -ne 0
        if (!$report.desktopWindow) { throw 'The desktop did not open a window.' }
    } finally {
        if (!$process.HasExited) { $null = $process.CloseMainWindow() }
    }
    $pnp = @(Get-PnpDevice -Class WPD -PresentOnly -ErrorAction SilentlyContinue)
    $report.windowsPortableDevices = $pnp.Count
    $adbPath = Join-Path $PackageRoot 'scrcpy\adb.exe'
    if (Test-Path -LiteralPath $adbPath) {
        $previousPreference = $ErrorActionPreference
        try {
            $ErrorActionPreference = 'Continue'
            $adbOutput = & $adbPath devices -l 2>$null
            $report.adbExit = $LASTEXITCODE
        } finally { $ErrorActionPreference = $previousPreference }
        if ($report.adbExit -ne 0) { throw "ADB enumeration exited with status $($report.adbExit)." }
        $report.adbAuthorized = @($adbOutput | Where-Object { $_ -match '^\S+\s+device(\s|$)' }).Count
        $report.adbUnauthorized = @($adbOutput | Where-Object { $_ -match '^\S+\s+unauthorized(\s|$)' }).Count
    }
    $phones = @(Read-DeviceJson -CommandArgs @('portable-devices','mtp') | Where-Object { $_ })
    $report.mtpDevices = $phones.Count
    $samsungWpd = @($pnp | Where-Object { $_.InstanceId -match 'VID_04E8' })
    $samsungNames = @($samsungWpd | ForEach-Object { $_.FriendlyName })
    $samsung = @($phones | Where-Object { $_.name -match 'Samsung|Galaxy|SM-[A-Za-z0-9]' -or $samsungNames -contains $_.name })
    if (!$samsung.Count -and $phones.Count -eq 1 -and $pnp.Count -eq 1 -and $samsungWpd.Count -eq 1) { $samsung = $phones }
    $report.samsungWindowsPortableDevices = $samsungWpd.Count
    $report.samsungCandidates = $samsung.Count
    $targets = if ($RequireSamsung) { $samsung } else { $phones }
    if ($RequireSamsung -and !$samsung.Count) { throw 'Samsung was not identified by its Windows portable-device name.' }
    $tested = @()
    foreach ($phone in $targets) {
        $root = @(Read-DeviceJson -CommandArgs @('portable-list','mtp',$phone.id) | Where-Object { $_ })
        if (!$root.Count) { throw 'Phone reported no shared storage. Unlock the phone and select File transfer.' }
        $tested += @{ exposedRootItems=$root.Count }
        if ($TestFile) {
            if (@($targets).Count -ne 1) { throw 'For a file-copy test, connect exactly one matching phone.' }
            $entries = $root
            $segments = $TestFile.Split('/')
            for ($i = 0; $i -lt $segments.Length; $i++) {
                $matchesHere = @($entries | Where-Object { $_.name -ceq $segments[$i] })
                if ($matchesHere.Count -ne 1) { throw 'The requested test fixture was missing or ambiguous.' }
                $item = $matchesHere[0]
                if ($i -lt $segments.Length-1) { $entries = @(Read-DeviceJson -CommandArgs @('portable-list','mtp',$phone.id,$item.id)) }
            }
            if ($item.is_dir -or $null -eq $item.size) { throw 'The test fixture must be a file of known size.' }
            $tmp = Join-Path $env:TEMP ([guid]::NewGuid().ToString() + '.omni-test')
            try {
                $receipt = Read-DeviceJson -CommandArgs @('portable-save','mtp',$phone.id,$item.id,$tmp,'--expected-bytes',([string]$item.size))
                $digest = (Get-FileHash -Algorithm SHA256 -LiteralPath $tmp).Hash
                $report.copyVerified = $receipt.sha256 -eq $digest -and (!$ExpectedSHA256 -or $ExpectedSHA256 -eq $digest)
                if (!$report.copyVerified) { throw 'The copied fixture failed SHA-256 verification.' }
            } finally { if (Test-Path -LiteralPath $tmp) { Remove-Item -LiteralPath $tmp } }
        }
    }
    $report.browsed = $tested
    $failed = $false
} catch {
    Write-Warning $_.Exception.Message
} finally {
    $report.passed = !$failed
    $report | ConvertTo-Json -Depth 4 | Out-File -Encoding utf8 -LiteralPath $ReportPath -NoClobber
    Write-Host "Report: $ReportPath"
}
if ($failed) { exit 1 }
