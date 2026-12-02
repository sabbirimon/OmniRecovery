$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = New-Object System.Text.UTF8Encoding($false)
function ItemKey($node) {
    $bytes = [Text.Encoding]::UTF8.GetBytes([string]$node.Path)
    [BitConverter]::ToString($script:hash.ComputeHash($bytes)).Replace('-', '').ToLowerInvariant()
}
function SizeOf($node) {
    $length = $node.ExtendedProperty('System.Size')
    if ($null -ne $length -and [string]$length -ne '') { return [uint64]$length }
    return $null
}
try {
    $script:hash = [Security.Cryptography.SHA256]::Create()
    $shell = New-Object -ComObject Shell.Application
    $phones = @($shell.Namespace(17).Items() | Where-Object {
        $path = [string]$_.Path
        $_.IsFolder -and !$_.IsFileSystem -and ($path -match '(?i)(usb#vid_|wpdbusenum|6ac27878-a6fa-4155-ba85-f98f491d4f33)')
    })
    $action = $env:OMNI_WPD_ACTION
    if ($action -eq 'devices') {
        $result = @($phones | ForEach-Object { @{ id=('wpd-' + (ItemKey $_)); name=[string]$_.Name } })
    } else {
        $device = $env:OMNI_WPD_DEVICE
        $phone = @($phones | Where-Object { ('wpd-' + (ItemKey $_)) -ceq $device })
        if ($phone.Count -ne 1) { throw 'The selected file-transfer phone is disconnected.' }
        $node = $phone[0]
        $item = $env:OMNI_WPD_ITEM
        $prefix = $device
        if ($item) {
            $parts = $item.Split('/')
            if ($parts.Length -lt 2 -or $parts[0] -cne $device) { throw 'This file belongs to a different device.' }
            foreach ($key in $parts[1..($parts.Length-1)]) {
                if ($key -cnotmatch '^[0-9a-f]{64}$' -or !$node.IsFolder) { throw 'Invalid file-transfer folder.' }
                $children = @($node.GetFolder.Items() | Where-Object { (ItemKey $_) -ceq $key })
                if ($children.Count -ne 1) { throw 'The selected file-transfer item changed or is no longer available.' }
                $node = $children[0]
            }
            $prefix = $item
        }
        if ($action -eq 'list') {
            if (!$node.IsFolder) { throw 'Choose a portable-device folder.' }
            $result = @($node.GetFolder.Items() | ForEach-Object {
                $size = $null
                if (!$_.IsFolder) { $size = SizeOf $_ }
                @{ name=[string]$_.Name; id=($prefix + '/' + (ItemKey $_)); is_dir=[bool]$_.IsFolder; size=$size }
            })
        } elseif ($action -eq 'export') {
            if ($node.IsFolder) { throw 'Choose a portable-device file.' }
            $size = SizeOf $node
            if ($null -eq $size) { throw 'Windows did not report a size for this file.' }
            $dest = $shell.Namespace([string]$env:OMNI_WPD_OUTPUT)
            if (!$dest) { throw 'Windows could not access the temporary export folder.' }
            $dest.CopyHere($node, 1556)
            $timer = [Diagnostics.Stopwatch]::StartNew()
            $complete = $false
            while ($timer.Elapsed.TotalMinutes -lt 30) {
                $files = @(Get-ChildItem -LiteralPath $env:OMNI_WPD_OUTPUT -Force -File)
                if ($files.Count -eq 1 -and $files[0].Length -eq $size) {
                    try {
                        $stream = [IO.File]::Open($files[0].FullName,'Open','Read','None')
                        try { $complete = $stream.Length -eq $size } finally { $stream.Dispose() }
                    } catch [IO.IOException] {}
                    if ($complete) { break }
                }
                Start-Sleep -Milliseconds 250
            }
            if (!$complete) { throw 'Windows did not finish copying the selected file.' }
            $result = $size
        } else { throw 'Unknown portable-device operation.' }
    }
    $reply = @{ result=$result }
} catch {
    $reply = @{ error=$_.Exception.Message }
}
[Console]::WriteLine((ConvertTo-Json -InputObject $reply -Depth 5 -Compress))
