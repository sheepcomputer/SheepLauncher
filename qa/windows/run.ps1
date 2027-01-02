# SPDX-License-Identifier: GPL-3.0-only
[CmdletBinding()]
param(
    [Parameter(Mandatory)] [string] $Data,
    [string] $Launcher = 'build\windows\debug\SheepLauncher.exe',
    [switch] $Benchmark,
    [switch] $WindowFrame,
    [switch] $Layout,
    [ValidateRange(2, 100)] [int] $Runs = 5,
    [ValidateRange(5, 600)] [int] $IdleSeconds = 30
)

$ErrorActionPreference = 'Stop'
$phase = 'setup'
$process = $null
$main = $null
$accounts = $null
$original = $null
$failed = $false
$restore = $false
$names = @{ SheepWinQA = 'Sheep Windows QA'; SheepWinQA2 = 'SheepWinQA2' }

function Read-Json([string] $Path) {
    $file = Get-Item -LiteralPath $Path
    if ($file.Attributes -band [IO.FileAttributes]::ReparsePoint) { throw 'Unsafe file' }
    return ([IO.File]::ReadAllText($file.FullName) | ConvertFrom-Json)
}

function Read-Default {
    $store = Read-Json "$Data\accounts.json"
    $active = @($store.accounts | Where-Object { $_.active -eq $true })
    if ($active.Count -ne 1 -or $active[0].type -cne 'MSA' -or
        $active[0].profile.id -notmatch '^[0-9a-f]{32}$' -or $store.sheepDemoSelected) {
        throw 'Saved Microsoft default required'
    }
    return $active[0].profile.id
}

function Wait-Control([string] $Id, [int] $Type, [string] $Label, [string] $Description) {
    $timer = [Diagnostics.Stopwatch]::StartNew()
    do {
        if ($process.HasExited) { throw 'Unexpected launcher exit' }
        try {
            $control = $desktop.Find($Id)
            if ($control -and $control.Matches($Type, $Label, $Description)) { return $control }
        } catch [Runtime.InteropServices.COMException] {
            # A window can disappear while UI Automation is querying it.
            if ($_.Exception.GetBaseException().HResult -ne -2147220991) { throw }
        }
        Start-Sleep -Milliseconds 200
    } while ($timer.Elapsed.TotalSeconds -lt 60)
    throw 'UI Automation timeout'
}

function Start-Sheep {
    $script:process = Start-Process -FilePath $Launcher -ArgumentList "--dir `"$Data`"" -PassThru
    $script:desktop = [Desktop]::new($process.Id)
    $script:main = Wait-Control 'account-manager' 50000
}

function Stop-Sheep([Diagnostics.Stopwatch] $Timer) {
    if ($accounts) {
        $accounts.CloseWindow()
        $script:accounts = $null
    }
    if ($main) { $main.CloseWindow() }
    if (!$process.WaitForExit(15000) -or $process.ExitCode -ne 0) { throw 'Shutdown failed' }
    if ($Timer) { $Timer.Stop() }
    $script:main = $null
    $process.Dispose()
    $script:process = $null
    if ((Read-Default) -ne $original) { throw 'Default changed' }
}

function Check-Session {
    $script:phase = 'accounts.saved_session / open manager'
    # AccessKit exposes ExpandCollapse for aria_expanded. Sheep handles Click.
    Write-Output 'INPUT account-manager via native pointer (Expand unsupported)'
    $main.Click($false)
    (Wait-Control 'account-manager/manage' 50011 'Manage Accounts').Invoke()
    $script:accounts = Wait-Control 'add-account' 50000
    $script:phase = 'accounts.saved_session / signed-in default'
    $store = Read-Json "$Data\accounts.json"
    $index = 0
    foreach ($row in $store.accounts) {
        if ($row.active -and $row.profile.id -eq $original) { break }
        $index++
    }
    if ($index -ge $store.accounts.Count) { throw 'Default changed' }
    $null = Wait-Control "account-profile/$index" 50000 $null 'Signed In, Default Account'
    if ($desktop.Find('demo-account') -or $desktop.Find('account-default-mode-ask')) {
        throw 'Unexpected sign-in mode'
    }
    if ($WindowFrame) {
        $script:phase = 'window frame / accounts'
        $close = Wait-Control 'auxiliary-window-close' 50000 'Close Window'
        $close.CheckFrame($null, $null)
        $close.Click($false)
        Start-Sleep -Milliseconds 500
        if ($desktop.Find('add-account')) { throw 'Account manager still open' }
    } else {
        $accounts.CloseWindow()
    }
    $script:accounts = $null
    if ((Read-Default) -ne $original) { throw 'Default changed' }
}

function Measure-Launcher([int] $Run) {
    $script:phase = "benchmark $Run / startup"
    $startup = [Diagnostics.Stopwatch]::StartNew()
    Start-Sheep
    Check-Selection $prior
    $startup.Stop()
    Check-Session

    $script:phase = "benchmark $Run / idle"
    Start-Sleep -Seconds 2
    $process.Refresh()
    $cpuStart = $process.TotalProcessorTime
    $idle = [Diagnostics.Stopwatch]::StartNew()
    $peakWorkingSet = 0
    $peakPrivate = 0
    do {
        Start-Sleep -Seconds 1
        $process.Refresh()
        if ($process.HasExited -or !$process.Responding) { throw 'Launcher unavailable' }
        $peakWorkingSet = [Math]::Max([long]$peakWorkingSet, $process.WorkingSet64)
        $peakPrivate = [Math]::Max([long]$peakPrivate, $process.PrivateMemorySize64)
    } while ($idle.Elapsed.TotalSeconds -lt $IdleSeconds)
    $cpu = $process.TotalProcessorTime - $cpuStart
    $idle.Stop()
    Check-Selection $prior

    $script:phase = "benchmark $Run / shutdown"
    $shutdown = [Diagnostics.Stopwatch]::StartNew()
    Stop-Sheep $shutdown
    Check-RestartState $prior
    $result = [ordered]@{
        run = $Run
        startup_ms = $startup.ElapsedMilliseconds
        idle_ms = $idle.ElapsedMilliseconds
        idle_cpu_percent_one_core = [Math]::Round(100 * $cpu.TotalSeconds / $idle.Elapsed.TotalSeconds, 2)
        idle_peak_working_set_bytes = $peakWorkingSet
        idle_peak_private_bytes = $peakPrivate
        shutdown_ms = $shutdown.ElapsedMilliseconds
        exit_code = 0
    }
    Write-Output ($result | ConvertTo-Json -Compress)
}

function Check-Selection([string] $Id) {
    $null = Wait-Control 'instance-sidebar' 50026 "Selected instance: $($names[$Id])"
    for ($i = 0; $i -lt 40; $i++) {
        if ((Read-Json $settings).selected_instance -ceq $Id) { return }
        Start-Sleep -Milliseconds 150
    }
    throw 'Selection mismatch'
}

function Select-Fixture([string] $Id) {
    $tile = Wait-Control "instance/$Id" 50000 $names[$Id]
    Write-Output 'INPUT synthetic tile via native pointer (button selection lacks Invoke)'
    $tile.Click($true)
    Check-Selection $Id
}

function Check-RestartState([string] $Id) {
    $session = Read-Json "$Data\workspace-session-v1.json"
    if ($session.tabs.Count -ne 1 -or $session.tabs[$session.selected].root.instance -cne $Id) {
        throw 'Session mismatch'
    }
}

try {
    if ($Layout -and $Benchmark) { throw 'Choose layout or benchmark' }
    $Data = (Resolve-Path -LiteralPath $Data).Path
    $Launcher = (Resolve-Path -LiteralPath $Launcher).Path
    $settings = "$env:LOCALAPPDATA\SheepLauncher\workspace\launcher-settings.json"
    if (Get-Process SheepLauncher -ErrorAction SilentlyContinue) { throw 'Close Sheep first' }
    if ($Layout) {
        $phase = 'layout / fixture validation'
        . "$PSScriptRoot\layout.ps1"
        Confirm-LayoutFixtures
    }
    $prior = (Read-Json $settings).selected_instance
    if ($prior -cnotin $names.Keys) { throw 'Select a synthetic fixture first' }
    Check-RestartState $prior
    $target = if ($prior -ceq 'SheepWinQA') { 'SheepWinQA2' } else { 'SheepWinQA' }
    foreach ($id in $names.Keys) {
        $fixture = "$Data\instances\$id"
        foreach ($path in @($Data, "$Data\instances", $fixture, "$fixture\instance.cfg", "$fixture\mmc-pack.json")) {
            if ((Get-Item -LiteralPath $path).Attributes -band [IO.FileAttributes]::ReparsePoint) {
                throw 'Unsafe fixture'
            }
        }
        if ([IO.File]::ReadAllLines("$fixture\instance.cfg") -cnotcontains "name=$($names[$id])") {
            throw 'Synthetic fixture required'
        }
    }
    Add-Type -Path "$PSScriptRoot\Desktop.cs" -ReferencedAssemblies 'System.Drawing.dll'
    $phase = 'accounts.saved_session / saved Microsoft default'
    $original = Read-Default
    $phase = 'accounts.saved_session / launcher startup'
    Start-Sheep
    Check-Session
    $phase = 'accounts.saved_session / shutdown'
    Stop-Sheep
    Write-Output 'PASS accounts.saved_session'

    if ($Benchmark) {
        for ($run = 1; $run -le $Runs; $run++) { Measure-Launcher $run }
        Write-Output "PASS benchmark $Runs clean shutdowns"
        return
    }

    $phase = 'library selection / launcher startup'
    Start-Sheep
    Check-Selection $prior
    if ($WindowFrame) {
        $phase = 'window frame / alignment'
        $close = Wait-Control 'window-close' 50000 'Close Window'
        $minimize = Wait-Control 'window-minimize' 50000 'Minimize Window'
        $zoom = Wait-Control 'window-zoom' 50000 'Maximize Window'
        $close.CheckFrame($minimize, $zoom)
        $phase = 'window frame / maximize'
        $zoom.Click($false)
        $restoreButton = Wait-Control 'window-zoom' 50000 'Restore Window'
        $phase = 'window frame / restore'
        $restoreButton.Invoke()
        $zoom = Wait-Control 'window-zoom' 50000 'Maximize Window'
        $close.CheckFrame($minimize, $zoom)
        Write-Output 'PASS window frame, alignment and maximize / restore'
    }
    $phase = 'library selection / rendered tile and native pointer'
    $restore = $true
    Select-Fixture $target
    Stop-Sheep
    Check-RestartState $target
    $phase = 'library selection / restart'
    Start-Sheep
    Check-Selection $target
    Check-Session
    $phase = 'library selection / restore'
    Select-Fixture $prior
    Stop-Sheep
    Check-RestartState $prior
    $restore = $false
    Write-Output 'PASS library selection, rendered tile, native pointer and restart'
    if ($Layout) { Test-LauncherLayout }
} catch {
    $failed = $true
    Write-Output "BLOCKED $phase"
} finally {
    if ($restore) {
        try {
            if (!$process) { Start-Sheep }
            if ($accounts) { $accounts.CloseWindow(); $accounts = $null }
            if ((Read-Json $settings).selected_instance -cne $prior) { Select-Fixture $prior }
            Stop-Sheep
            Check-RestartState $prior
        } catch { Write-Output 'BLOCKED selection restoration' }
    }
    if ($process) {
        try { Stop-Sheep } catch {
            $failed = $true
            Write-Output 'BLOCKED clean shutdown or default account comparison'
        }
    }
}
if ($failed) { exit 1 }
