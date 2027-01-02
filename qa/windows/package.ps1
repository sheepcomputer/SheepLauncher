# Run -Install only in a disposable Windows test account without an existing installation.
[CmdletBinding()]
param(
    [Parameter(Mandatory)] [string] $Archive,
    [switch] $Install
)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.IO.Compression.FileSystem
$zip = (Resolve-Path -LiteralPath $Archive).Path
$digest = (Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash
if ([IO.File]::ReadAllText("$zip.sha256").Trim() -ne "$digest  $([IO.Path]::GetFileName($zip))") {
    throw 'Package checksum mismatch.'
}
$expected = @('SheepLauncher.exe','install-windows.ps1','LICENSE','THIRD_PARTY_NOTICES.md',
    'jars/JavaCheck.jar','jars/NewLaunch.jar','jars/NewLaunchLegacy.jar')
$reader = [IO.Compression.ZipFile]::OpenRead($zip)
try {
    if (Compare-Object $expected @($reader.Entries.FullName) -CaseSensitive) { throw 'Unexpected ZIP contents.' }
    if ($reader.Entries | Where-Object Length -eq 0) { throw 'Empty package file.' }
} finally { $reader.Dispose() }
$work = Join-Path $env:TEMP ("Sheep package " + [guid]::NewGuid().ToString('N'))
$installed = Join-Path $env:LOCALAPPDATA 'Programs\SheepLauncher'
$key = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\SheepLauncher'
$classes = 'HKCU:\Software\Classes'
$progId = 'SheepLauncher.Mrpack'
$links = @('Programs','DesktopDirectory') | ForEach-Object {
    Join-Path ([Environment]::GetFolderPath($_)) 'Sheep Launcher.lnk'
}
$owned = $false
try {
    [IO.Compression.ZipFile]::ExtractToDirectory($zip, $work)
    $setup = Join-Path $work 'install-windows.ps1'
    $parseErrors = $null
    $null = [Management.Automation.Language.Parser]::ParseFile($setup, [ref]$null, [ref]$parseErrors)
    if ($parseErrors) { throw 'Installer parse error.' }
    Write-Output 'PASS checksum, exact manifest, extraction and installer syntax'
    if (!$Install) { return }
    foreach ($item in @($installed, $key, "$classes\$progId") + $links) {
        if (Test-Path -LiteralPath $item) { throw 'Use a fresh Windows test profile.' }
    }
    $open = "$classes\.mrpack\OpenWithProgids"
    if ((Test-Path $open) -and (Get-Item $open).GetValueNames() -contains $progId) {
        throw 'Use a test profile without a Sheep file association.'
    }
    # An existing shortcut must never be replaced on first installation.
    $shell = New-Object -ComObject WScript.Shell
    $other = $shell.CreateShortcut($links[0])
    $other.TargetPath = Join-Path ([Environment]::SystemDirectory) 'notepad.exe'
    $other.Save()
    $shortcutHash = (Get-FileHash -LiteralPath $links[0]).Hash
    try {
        $refused = $false
        try { $null = & $setup } catch { $refused = $true }
        if (!$refused -or (Test-Path $key) -or (Test-Path $installed)) { throw 'Shortcut conflict ignored.' }
    } finally {
        if ((Get-FileHash -LiteralPath $links[0]).Hash -ne $shortcutHash) { throw 'Existing shortcut changed.' }
        [IO.File]::Delete($links[0])
    }
    Write-Output 'PASS preexisting shortcut preserved'
    $null = & $setup -DesktopShortcut -RegisterMrpack -Version '0.1.0-fixture'
    $owned = $true
    $app = Join-Path $installed 'SheepLauncher.exe'
    foreach ($link in $links) {
        if ($shell.CreateShortcut($link).TargetPath -ne $app) { throw 'Shortcut mismatch.' }
    }
    if ((Get-Item "$classes\$progId\shell\open\command").GetValue('') -ne ('"{0}" --import "%1"' -f $app) -or
        (Get-Item $open).GetValueNames() -notcontains $progId) { throw 'Open With mismatch.' }
    $sentinel = Join-Path $installed 'unrelated.txt'
    [IO.File]::WriteAllText($sentinel, 'keep')
    Write-Output 'PASS per-user install, shortcuts and Open With'

    # Make the existing installer distinct from the update before locking a later file.
    $installedScript = Join-Path $installed 'install-windows.ps1'
    [IO.File]::AppendAllText($installedScript, [Environment]::NewLine + '# Prior test revision')
    $priorHash = (Get-FileHash -LiteralPath $installedScript).Hash
    # Block moving a later file after earlier files have been replaced.
    $lock = [IO.File]::OpenRead((Join-Path $installed 'jars\NewLaunch.jar'))
    $rejected = $false
    try {
        try { $null = & $setup -Version '0.1.0-blocked' }
        catch { $rejected = $true }
    } finally { $lock.Dispose() }
    if (!$rejected -or (Get-ItemProperty $key).DisplayVersion -ne '0.1.0-fixture') {
        throw 'Locked update unexpectedly succeeded.'
    }
    foreach ($entry in $expected) {
        $expectedHash = if ($entry -eq 'install-windows.ps1') { $priorHash }
                        else { (Get-FileHash -LiteralPath (Join-Path $work $entry)).Hash }
        if ((Get-FileHash -LiteralPath (Join-Path $installed $entry)).Hash -ne $expectedHash) { throw 'Incomplete rollback.' }
    }
    if (Get-ChildItem -LiteralPath $installed -Recurse -Force | Where-Object Name -Match '\.(old|new|new\.lnk)$') {
        throw 'Staging files remain after rollback.'
    }
    $null = & $setup -Version '0.1.0-retry'
    if ((Get-FileHash -LiteralPath $installedScript).Hash -ne (Get-FileHash -LiteralPath $setup).Hash) {
        throw 'Retry did not replace the prior installer.'
    }
    if ((Get-ItemProperty $key).DisplayVersion -ne '0.1.0-retry') { throw 'Update failed.' }
    Write-Output 'PASS locked update rollback and retry'
    $null = & (Join-Path $installed 'install-windows.ps1') -Uninstall
    $owned = $false
    foreach ($item in @($app, $key, "$classes\$progId") + $links) {
        if (Test-Path -LiteralPath $item) { throw 'Uninstall left registration or program files.' }
    }
    if ((Test-Path $open) -and (Get-Item $open).GetValueNames() -contains $progId) {
        throw 'Uninstall left Open With registration.'
    }
    if ([IO.File]::ReadAllText($sentinel) -ne 'keep') { throw 'Unrelated file changed.' }
    [IO.File]::Delete($sentinel)
    [IO.Directory]::Delete($installed)
    Write-Output 'PASS uninstall and unrelated file preservation'
} finally {
    if ($owned) { $null = & $setup -Uninstall }
    if ([IO.Directory]::Exists($work)) { [IO.Directory]::Delete($work, $true) }
}
