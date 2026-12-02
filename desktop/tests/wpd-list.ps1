# The shipping Windows provider runs under Windows PowerShell 5.1. An implicit
# no-output branch used to serialize a folder size as {} instead of JSON null.
$ErrorActionPreference = 'Stop'
$implementation = [IO.File]::ReadAllText((Join-Path $PSScriptRoot '../../src/portable_mtp/wpd.ps1'))
$constructor = 'New-Object -ComObject Shell.Application'
if (!$implementation.Contains($constructor)) { throw 'WPD Shell constructor changed' }
$fixture = @'
function Folder($entries) {
    $f = [pscustomobject]@{ Rows = @($entries) }
    $f | Add-Member ScriptMethod Items { $this.Rows }
    return $f
}
function Item($name, $path, $isFolder, $size, $children) {
    $i = [pscustomobject]@{ Name=$name; Path=$path; IsFolder=$isFolder; IsFileSystem=$false; Size=$size; GetFolder=(Folder $children) }
    $i | Add-Member ScriptMethod ExtendedProperty { param($key) if ($key -eq 'System.Size') { return $this.Size } }
    return $i
}
$file = Item '.fixture' 'fixture/usb/internal/.fixture' $false 9 @()
$storage = Item 'Internal storage' 'fixture/usb/internal' $true $null @($file)
$phone = Item 'Fixture phone' 'usb#vid_aaaa&pid_1111#synthetic' $true $null @($storage)
$mock = [pscustomobject]@{ Inventory=(Folder @($phone)) }
$mock | Add-Member ScriptMethod Namespace { param($key) if ($key -eq 17) { return $this.Inventory } }
'@
$temporary = Join-Path ([IO.Path]::GetTempPath()) ('omni-wpd-' + [guid]::NewGuid().ToString() + '.ps1')
try {
    [IO.File]::WriteAllText($temporary, $fixture + [Environment]::NewLine + $implementation.Replace($constructor, '$mock'))
    # Use the same edition as the enclosing test, specifically powershell.exe in Windows CI.
    $runtime = (Get-Process -Id $PID).Path
    function Query($action, $device, $item) {
        $env:OMNI_WPD_ACTION=$action; $env:OMNI_WPD_DEVICE=$device; $env:OMNI_WPD_ITEM=$item
        $reply = & $runtime -NoProfile -NonInteractive -File $temporary | ConvertFrom-Json
        if ($LASTEXITCODE -ne 0 -or $reply.error) { throw "WPD fixture failed: $($reply.error)" }
        return $reply
    }
    $devices = (Query 'devices' '' '').result
    if ($devices.Count -ne 1) { throw 'Unexpected USB inventory' }
    $dirs = (Query 'list' $devices[0].id '').result
    if ($dirs.Count -ne 1 -or !$dirs[0].is_dir -or $null -eq $dirs[0].PSObject.Properties['size'] -or $null -ne $dirs[0].size) {
        throw 'WPD directory must serialize with a present JSON null size'
    }
    $files = (Query 'list' $devices[0].id $dirs[0].id).result
    if ($files.Count -ne 1 -or $files[0].name -ne '.fixture' -or $files[0].is_dir -or $files[0].size -ne 9) {
        throw 'WPD regular file should preserve its numeric length'
    }
    Write-Output "WPD directory null and file size passed under PowerShell $($PSVersionTable.PSVersion)."
} finally {
    if ([IO.File]::Exists($temporary)) { [IO.File]::Delete($temporary) }
}
