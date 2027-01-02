#Requires -Version 5.1
[CmdletBinding()]
param(
    [switch]$Uninstall,
    [switch]$DesktopShortcut,
    [switch]$RegisterMrpack,
    [ValidateNotNullOrEmpty()][string]$Version
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$local = [Environment]::GetFolderPath('LocalApplicationData')
$programs = [Environment]::GetFolderPath('Programs')
$desktop = [Environment]::GetFolderPath('DesktopDirectory')
if (!$local -or !$programs -or !$desktop) {
    throw 'Windows could not locate the current user folders.'
}
$root = Join-Path $local 'Programs\SheepLauncher'
$exe = Join-Path $root 'SheepLauncher.exe'
$script = Join-Path $root 'install-windows.ps1'
$startLink = Join-Path $programs 'Sheep Launcher.lnk'
$desktopLink = Join-Path $desktop 'Sheep Launcher.lnk'
$uninstallKey = 'Software\Microsoft\Windows\CurrentVersion\Uninstall\SheepLauncher'
$powerShell = Join-Path ([Environment]::SystemDirectory) 'WindowsPowerShell\v1.0\powershell.exe'
$uninstallCommand = '"{0}" -NoProfile -ExecutionPolicy RemoteSigned -File "{1}" -Uninstall' -f $powerShell, $script
$progId = 'SheepLauncher.Mrpack'
$classKey = "Software\Classes\$progId"
$openWithKey = 'Software\Classes\.mrpack\OpenWithProgids'
$importCommand = '"{0}" --import "%1"' -f $exe
$registry = [Microsoft.Win32.Registry]::CurrentUser
$nonce = [guid]::NewGuid().ToString('N')
$files = [Collections.Generic.List[object]]::new()
$changes = [Collections.Generic.List[object]]::new()
$shell = New-Object -ComObject WScript.Shell

function Assert-OrdinaryPath([string]$Path) {
    if (Test-Path -LiteralPath $Path) {
        $item = Get-Item -LiteralPath $Path -Force
        if ($item.Attributes -band [IO.FileAttributes]::ReparsePoint) {
            throw "Refusing to modify a redirected installation path: $Path"
        }
    }
}

function Get-Registration([string]$Key, [string]$Name) {
    $entry = $registry.OpenSubKey($Key)
    if ($null -ne $entry) {
        try { return $entry.GetValue($Name) }
        finally { $entry.Dispose() }
    }
}

function Remove-EmptyKey([string]$Key) {
    $entry = $registry.OpenSubKey($Key)
    if ($null -eq $entry) { return }
    try { $empty = $entry.ValueCount -eq 0 -and $entry.SubKeyCount -eq 0 }
    finally { $entry.Dispose() }
    if ($empty) { $registry.DeleteSubKey($Key, $false) }
}

function Set-Registration([string]$Key, [string]$Name, $Value, $Kind) {
    if ($null -eq $Value) {
        $entry = $registry.OpenSubKey($Key, $true)
        if ($null -eq $entry) { return }
        try {
            $entry.DeleteValue($Name, $false)
        } finally { $entry.Dispose() }
        Remove-EmptyKey $Key
        if ($Key -eq "$classKey\shell\open\command") {
            Remove-EmptyKey "$classKey\shell\open"
            Remove-EmptyKey "$classKey\shell"
        }
    } else {
        $entry = $registry.CreateSubKey($Key)
        try { $entry.SetValue($Name, $Value, $Kind) }
        finally { $entry.Dispose() }
    }
}

function Add-Registration([string]$Key, [string]$Name, $Value, [string]$Kind = 'String') {
    $previous = $null
    $previousKind = $null
    $entry = $registry.OpenSubKey($Key)
    if ($null -ne $entry) {
        try {
            if ($entry.GetValueNames() -contains $Name) {
                $previous = $entry.GetValue($Name, $null, 'DoNotExpandEnvironmentNames')
                $previousKind = $entry.GetValueKind($Name)
            }
        } finally { $entry.Dispose() }
    }
    $changes.Add([pscustomobject]@{
        Key = $Key
        Name = $Name
        Value = $Value
        Kind = $Kind
        Previous = $previous
        PreviousKind = $previousKind
    })
}

function Add-File([string]$Target, [string]$Source, [bool]$Owned, [bool]$Shortcut = $false) {
    Assert-OrdinaryPath $Target
    $exists = Test-Path -LiteralPath $Target
    if ($exists -and (!$Owned -or !(Test-Path -LiteralPath $Target -PathType Leaf))) {
        throw "A file already occupies a Sheep Launcher destination: $Target"
    }
    if ($exists -and $Shortcut) {
        $link = $shell.CreateShortcut($Target)
        if ($link.TargetPath -ne $exe -or $link.Arguments) {
            if ($Uninstall) { return }
            throw "The shortcut points to another destination: $Target"
        }
    }
    if ($Uninstall -and !$exists) { return }
    $originalHash = if ($exists) { (Get-FileHash -LiteralPath $Target -Algorithm SHA256).Hash }
    $files.Add([pscustomobject]@{
        Target = $Target
        OriginalHash = $originalHash
        Source = $Source
        Shortcut = $Shortcut
        Staged = "$Target.$nonce.new"
        Backup = "$Target.$nonce.old"
        Exists = $exists
        BackedUp = $false
        Published = $false
    })
}

function Remove-EmptyDirectory([string]$Path) {
    if ([IO.Directory]::Exists($Path) -and ![IO.Directory]::GetFileSystemEntries($Path).Length) {
        try { [IO.Directory]::Delete($Path) }
        catch [IO.IOException] { Write-Warning "Could not remove empty directory: $Path" }
    }
}

function Prepare-Installation {
    $registration = $registry.OpenSubKey($uninstallKey)
    $installed = $null -ne $registration
    if ($installed) {
        try {
            if ($registration.GetValue('InstallLocation') -ne $root -or
                $registration.GetValue('UninstallString') -ne $uninstallCommand) {
                throw 'The existing Windows uninstall entry belongs to another installation.'
            }
        } finally { $registration.Dispose() }
    }
    if ($Uninstall -and !$installed) { return }

    foreach ($path in @((Split-Path $root -Parent), $root, (Join-Path $root 'jars'))) {
        Assert-OrdinaryPath $path
    }
    foreach ($process in [Diagnostics.Process]::GetProcessesByName('SheepLauncher')) {
        try {
            if (!$process.HasExited -and $process.MainModule.FileName -eq $exe) {
                throw 'Close Sheep Launcher before updating or uninstalling it.'
            }
        } finally { $process.Dispose() }
    }

    $hadDesktop = $installed -and (Get-Registration $uninstallKey 'DesktopShortcut') -eq 1
    $hadMrpack = $installed -and (Get-Registration $uninstallKey 'RegisterMrpack') -eq 1
    $useDesktop = $hadDesktop -or $DesktopShortcut
    $useMrpack = $hadMrpack -or $RegisterMrpack
    $required = @('SheepLauncher.exe', 'install-windows.ps1', 'jars\JavaCheck.jar',
        'jars\NewLaunch.jar', 'jars\NewLaunchLegacy.jar')
    $notices = @('LICENSE', 'THIRD_PARTY_NOTICES.md')
    foreach ($name in ($required + $notices)) {
        $source = Join-Path $PSScriptRoot $name
        $target = Join-Path $root $name
        $owned = $installed -and ($name -in $required -or (Get-Registration $uninstallKey $name) -eq 1)
        if ($Uninstall) {
            if ($owned) { Add-File $target '' $true }
        } elseif (Test-Path -LiteralPath $source -PathType Leaf) {
            Assert-OrdinaryPath (Split-Path $source -Parent)
            Assert-OrdinaryPath $source
            if (!(Get-Item -LiteralPath $source).Length) { throw "Empty package file: $name" }
            Add-File $target $source $owned
            if ($name -in $notices) { Add-Registration $uninstallKey $name 1 DWord }
        } else {
            throw "Missing package file: $name"
        }
    }
    Add-File $startLink '' $installed $true
    if ($useDesktop -and (!$Uninstall -or $hadDesktop)) {
        Add-File $desktopLink '' $hadDesktop $true
    }

    if ($useMrpack -and (!$Uninstall -or $hadMrpack)) {
        $commandKey = "$classKey\shell\open\command"
        $existingCommand = Get-Registration $commandKey ''
        $class = $registry.OpenSubKey($classKey)
        if ($null -ne $class) {
            $class.Dispose()
            if (!$hadMrpack -or $existingCommand -ne $importCommand) {
                if (!$Uninstall) { throw 'The Sheep Launcher .mrpack registration is already in use.' }
                $useMrpack = $false
            }
        }
        if ($useMrpack) {
            Add-Registration $commandKey '' $importCommand
            $label = Get-Registration $classKey ''
            if (!$label -or $label -eq 'Sheep Launcher modpack') {
                Add-Registration $classKey '' 'Sheep Launcher modpack'
            }
            $openWith = $registry.OpenSubKey($openWithKey)
            $conflict = $false
            if ($null -ne $openWith) {
                try {
                    $conflict = $openWith.GetValueNames() -contains $progId -and
                        (!$hadMrpack -or $openWith.GetValueKind($progId) -ne 'None' -or
                            $openWith.GetValue($progId).Length -ne 0)
                } finally { $openWith.Dispose() }
            }
            if (!$conflict) {
                Add-Registration $openWithKey $progId ([byte[]]@()) None
            } elseif (!$Uninstall) {
                throw 'A conflicting .mrpack Open With entry already exists.'
            }
        }
    }

    $displayVersion = $Version
    if (!$Uninstall -and !$displayVersion) {
        $displayVersion = [Diagnostics.FileVersionInfo]::GetVersionInfo(
            (Join-Path $PSScriptRoot 'SheepLauncher.exe')).ProductVersion
    }
    if (!$displayVersion) { $displayVersion = 'Preview' }
    Add-Registration $uninstallKey 'DisplayName' 'Sheep Launcher'
    Add-Registration $uninstallKey 'Publisher' 'Sheep Launcher Contributors'
    Add-Registration $uninstallKey 'DisplayVersion' $displayVersion
    Add-Registration $uninstallKey 'DisplayIcon' $exe
    Add-Registration $uninstallKey 'InstallLocation' $root
    Add-Registration $uninstallKey 'UninstallString' $uninstallCommand
    Add-Registration $uninstallKey 'NoModify' 1 DWord
    Add-Registration $uninstallKey 'NoRepair' 1 DWord
    Add-Registration $uninstallKey 'DesktopShortcut' ([int]$useDesktop) DWord
    Add-Registration $uninstallKey 'RegisterMrpack' ([int]$useMrpack) DWord
    if ($Uninstall) {
        foreach ($name in $notices) { Add-Registration $uninstallKey $name $null }
    }
}

function Invoke-Installation {
    $applied = 0
    try {
        if (!$Uninstall) {
            [void][IO.Directory]::CreateDirectory((Join-Path $root 'jars'))
            foreach ($file in $files) {
                if ($file.Shortcut) {
                    $file.Staged += '.lnk'
                    $link = $shell.CreateShortcut($file.Staged)
                    $link.TargetPath = $exe
                    $link.WorkingDirectory = $root
                    $link.IconLocation = "$exe,0"
                    $link.Save()
                } else {
                    [IO.File]::Copy($file.Source, $file.Staged)
                }
            }
        }
        foreach ($file in $files) {
            if ($file.Exists) {
                Assert-OrdinaryPath $file.Target
                if ((Get-FileHash -LiteralPath $file.Target -Algorithm SHA256).Hash -ne $file.OriginalHash) {
                    throw 'Installation destination changed during staging.'
                }
                [IO.File]::Move($file.Target, $file.Backup)
                $file.BackedUp = $true
            }
            if (!$Uninstall) {
                [IO.File]::Move($file.Staged, $file.Target)
                $file.Published = $true
            }
        }
        foreach ($change in $changes) {
            $applied++
            $value = $change.Value
            if ($Uninstall) { $value = $null }
            Set-Registration $change.Key $change.Name $value $change.Kind
        }
    } catch {
        $failure = $_
        for ($index = $applied - 1; $index -ge 0; $index--) {
            $change = $changes[$index]
            try { Set-Registration $change.Key $change.Name $change.Previous $change.PreviousKind }
            catch { Write-Warning "Could not restore $($change.Key): $_" }
        }
        foreach ($file in $files) {
            try {
                if ($file.Published) { [IO.File]::Delete($file.Target) }
                if ($file.BackedUp) { [IO.File]::Move($file.Backup, $file.Target) }
                [IO.File]::Delete($file.Staged)
            } catch { Write-Warning "Could not restore $($file.Target): $_" }
        }
        throw $failure
    }
    foreach ($file in $files) {
        if ($file.BackedUp) {
            try { [IO.File]::Delete($file.Backup) }
            catch { Write-Warning "Could not remove the previous file: $($file.Backup)" }
        }
    }
    if ($Uninstall) {
        Remove-EmptyDirectory (Join-Path $root 'jars')
        Remove-EmptyDirectory $root
        Write-Output 'Sheep Launcher uninstalled.'
    } else {
        Write-Output "Sheep Launcher installed in $root"
    }
}

$mutex = [Threading.Mutex]::new($false, 'Local\SheepLauncher.Install')
try {
    if (!$mutex.WaitOne(0)) { throw 'Another Sheep Launcher installation is in progress.' }
    try {
        Prepare-Installation
        if ($changes.Count) { Invoke-Installation }
    } finally { $mutex.ReleaseMutex() }
} finally { $mutex.Dispose() }
