# Assemble a local Windows package. Never publish from this script.
[CmdletBinding()]
param(
    [ValidateSet('debug', 'release')] [string] $Configuration = 'release',
    [ValidateSet('arm64', 'x64')] [string] $Architecture,
    [switch] $RequireSigned,
    [ValidatePattern('^[0-9A-Fa-f]{40}$')] [string] $SignerThumbprint
)

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.IO.Compression.FileSystem
$root = Split-Path $PSScriptRoot -Parent
$build = Join-Path $root "build\windows\$Configuration"
$exe = Join-Path $build 'SheepLauncher.exe'
$installer = Join-Path $PSScriptRoot 'install-windows.ps1'
# Deny writes and replacement until the exact validated inputs are archived.
$locks = [Collections.Generic.List[IO.FileStream]]::new()
try {
    foreach ($file in $exe, $installer) { $locks.Add([IO.File]::OpenRead($file)) }
    $reader = [IO.BinaryReader]::new([IO.File]::OpenRead($exe))
    try {
        if ($reader.ReadUInt16() -ne 0x5a4d) { throw 'Missing DOS header.' }
        $reader.BaseStream.Position = 60
        $reader.BaseStream.Position = $reader.ReadInt32()
        if ($reader.ReadUInt32() -ne 0x4550) { throw 'Missing PE header.' }
        $machine = $reader.ReadUInt16()
        if ($machine -eq 0xaa64) { $arch = 'arm64' }
        elseif ($machine -eq 0x8664) { $arch = 'x64' }
        else { throw 'Unsupported executable architecture.' }
        if ($Architecture -and $Architecture -ne $arch) { throw 'Wrong executable architecture.' }
    } finally {
        $reader.Dispose()
    }
    $info = [Diagnostics.FileVersionInfo]::GetVersionInfo($exe)
    if ($info.ProductName -ne 'Sheep Launcher' -or $info.ProductVersion -notmatch '^\d+\.\d+\.\d+([.-][a-zA-Z0-9.-]+)?$') {
        throw 'Missing launcher product or version metadata.'
    }
    $label = "$Configuration-preview"
    if ($RequireSigned -or $SignerThumbprint) {
        if (!$SignerThumbprint) { throw 'Specify the expected signer thumbprint.' }
        if ($Configuration -ne 'release') { throw 'Signing checks require a release build.' }
        foreach ($file in $exe, $installer) {
            $signature = Get-AuthenticodeSignature -LiteralPath $file
            if ($signature.Status -ne 'Valid' -or !$signature.TimeStamperCertificate -or
                $signature.SignerCertificate.Thumbprint -ne $SignerThumbprint) {
                throw 'Expected valid, timestamped Authenticode signatures on both the installer and launcher.'
            }
        }
        $label = 'release'
    }
    $helpers = @{
        JavaCheck = 'JavaCheck.class'
        NewLaunch = 'org/prismlauncher/EntryPoint.class'
        NewLaunchLegacy = 'org/prismlauncher/legacy/LegacyLauncher.class'
    }
    $files = [ordered]@{
        'SheepLauncher.exe' = $exe
        'install-windows.ps1' = $installer
        'LICENSE' = (Join-Path $root 'LICENSE')
        'THIRD_PARTY_NOTICES.md' = (Join-Path $root 'THIRD_PARTY_NOTICES.md')
    }
    foreach ($name in $helpers.Keys) {
        $path = Join-Path $build "jars\$name.jar"
        $locks.Add([IO.File]::OpenRead($path))
        $jar = [IO.Compression.ZipFile]::OpenRead($path)
        try {
            if (!$jar.GetEntry($helpers[$name])) { throw "Missing class in $name.jar" }
        } finally { $jar.Dispose() }
        $files["jars/$name.jar"] = $path
    }

    $out = Join-Path $root 'build\windows\packages'
    [void][IO.Directory]::CreateDirectory($out)
    $name = "SheepLauncher-$($info.ProductVersion)-windows-$arch-$label.zip"
    $target = Join-Path $out $name
    # Only one process may replace a given archive and checksum pair.
    $locks.Add([IO.FileStream]::new("$target.lock", [IO.FileMode]::CreateNew,
        [IO.FileAccess]::Write, [IO.FileShare]::None, 4096, [IO.FileOptions]::DeleteOnClose))
    $temp = Join-Path $out ([IO.Path]::GetRandomFileName())
    try {
        $archive = [IO.Compression.ZipFile]::Open($temp, 'Create')
        try {
            foreach ($entry in $files.GetEnumerator()) {
                [void][IO.Compression.ZipFileExtensions]::CreateEntryFromFile(
                    $archive, $entry.Value, $entry.Key, [IO.Compression.CompressionLevel]::Fastest)
            }
        } finally { $archive.Dispose() }
        $hash = (Get-FileHash -LiteralPath $temp -Algorithm SHA256).Hash.ToLowerInvariant()
        [IO.File]::WriteAllText("$temp.sha256", "$hash  $name" + [Environment]::NewLine)
        $previous = [IO.File]::Exists($target)
        if ($previous) { [IO.File]::Replace($temp, $target, "$temp.old") }
        else { [IO.File]::Move($temp, $target) }
        try {
            if ([IO.File]::Exists("$target.sha256")) {
                [IO.File]::Replace("$temp.sha256", "$target.sha256", "$temp.oldhash")
            } else {
                [IO.File]::Move("$temp.sha256", "$target.sha256")
            }
        } catch {
            if ($previous) { [IO.File]::Replace("$temp.old", $target, $temp) }
            else { [IO.File]::Delete($target) }
            throw
        }
        [IO.File]::Delete("$temp.old")
        [IO.File]::Delete("$temp.oldhash")
        Write-Output "Created $name and SHA-256 checksum"
    } finally {
        [IO.File]::Delete($temp)
        [IO.File]::Delete("$temp.sha256")
    }
} finally {
    foreach ($lock in $locks) { $lock.Dispose() }
}
