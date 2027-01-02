# SPDX-License-Identifier: GPL-3.0-only
# Loaded by run.ps1 after signed-in preflight and library restoration.
function Assert-Layout([string] $Check, $Actual, $Expected) {
    if ($Actual -ne $Expected) {
        # Only geometry, fixture constants and booleans are passed to this assertion.
        Write-Output "FAIL $Check expected=$Expected actual=$Actual"
        throw 'Layout mismatch'
    }
}

function Get-Box([string] $Id) {
    $control = $desktop.Find($Id)
    if (!$control) { throw "Missing $Id" }
    return $control.LayoutBounds()
}

function Click-Layout([string] $Id) {
    $script:phase = "$case / click $Id"
    $desktop.Find($Id).Click($false)
    Start-Sleep -Milliseconds 600
}

function Check-KeyboardShortcuts {
    Click-Layout 'open-launcher-settings'
    $script:phase = "$case / settings search"
    try {
        $search = Wait-Control 'launcher-settings-search' 50004
        if ($search.HasKeyboardFocus) {
            [Windows.Forms.SendKeys]::SendWait('{TAB}')
            Start-Sleep -Milliseconds 300
        }
        Assert-Layout 'search initially unfocused' $search.HasKeyboardFocus $false
        [Windows.Forms.SendKeys]::SendWait('^f')
        Start-Sleep -Milliseconds 400
        Assert-Layout 'Ctrl+F focuses search' $desktop.Find('launcher-settings-search').HasKeyboardFocus $true
    } finally {
        if ($desktop.Find('auxiliary-window-close')) { Click-Layout 'auxiliary-window-close' }
    }
    Click-Layout 'open-command-palette'
    $script:phase = "$case / palette shortcut editor"
    $null = Get-Box 'command-palette'
    [Windows.Forms.SendKeys]::SendWait('^{ENTER}')
    Start-Sleep -Milliseconds 400
    $null = Get-Box 'palette-keybinding-editor'
    [Windows.Forms.SendKeys]::SendWait('{ESC}')
    Start-Sleep -Milliseconds 400
    Assert-Layout 'shortcut editor dismissed' ([bool]$desktop.Find('palette-keybinding-editor')) $false
    $null = Get-Box 'command-palette'
    [Windows.Forms.SendKeys]::SendWait('{ESC}')
    Start-Sleep -Milliseconds 400
    Assert-Layout 'palette dismissed' ([bool]$desktop.Find('command-palette')) $false
    Assert-Layout 'Ctrl+Enter did not split' ([bool]$desktop.Find('pane-divider/0')) $false
    Write-Output 'PASS keyboard shortcuts and cancellation'
}

function Check-RightRail([int] $Inline, [int] $Width) {
    $more = 'right-toolbar-overflow'
    $rail = 'toggle-right-sidebar'
    $keys = @('toggle-instance-sidebar', 'open-command-palette', $rail, 'previous-tab', 'next-tab')
    $overflow = $Inline -lt $keys.Count
    $script:phase = "$case / inline actions"
    Assert-Layout 'More visibility' ([bool]$desktop.Find($more)) $overflow
    $end = 0
    for ($i = 0; $i -lt $keys.Count; $i++) {
        $item = $desktop.Find($keys[$i])
        Assert-Layout $keys[$i] ([bool]$item) ($i -lt $Inline)
        if ($item) {
            Assert-Layout 'inline availability' $item.IsEnabled ($i -lt 3)
            $box = $item.LayoutBounds()
            Assert-Layout 'inline order' ($box[0] -ge $end) $true
            $end = $box[0] + $box[4]
        }
    }
    if ($overflow) {
        $box = Get-Box $more
        $inset = [Math]::Max(171, $Width) - $box[2] - $box[4]
        Assert-Layout 'More inside rail' ($inset -ge 5) $true
        if ($Width -le 171) { Assert-Layout 'minimum More inset' $inset 5 }
        Assert-Layout 'More after inline actions' ($box[0] -ge $end) $true
        $end = $box[0] + $box[4]
    }
    Assert-Layout 'caption clearance' ((Get-Box 'window-minimize')[0] - $end) 7
    if ($overflow) {
        Click-Layout $more
        $script:phase = "$case / overflow actions"
        for ($i = 0; $i -lt $keys.Count; $i++) {
            $item = $desktop.Find("$more/$($keys[$i])")
            Assert-Layout "menu $($keys[$i])" ([bool]$item) ($i -ge $Inline)
            if (!$item) { continue }
            $box = $item.LayoutBounds()
            Assert-Layout 'menu action size' "$($box[4])x$($box[5])" '32x32'
            Assert-Layout 'single-tab availability' $item.IsEnabled ($i -lt 3)
            if ($i -gt $Inline) {
                Assert-Layout 'menu order' $box[0] $end
                Assert-Layout 'menu alignment' $box[1] $top
            }
            $top = $box[1]
            $end = $box[0] + $box[4]
        }
        if ($Inline -eq 3) {
            $null = Get-Box "$more/next-tab"
            [Windows.Forms.SendKeys]::SendWait('{TAB}')
            Start-Sleep -Milliseconds 200
        }
        # LayoutBounds also checks that the guest window still owns the keyboard.
        $null = Get-Box "$more/next-tab"
        [Windows.Forms.SendKeys]::SendWait('{ESC}')
        Start-Sleep -Milliseconds 350
        Assert-Layout 'menu dismissed' ([bool]$desktop.Find("$more/next-tab")) $false
    }
    if ($width -notin 140,360) { return }
    # Exercise both routes, including the only way back when the rail is collapsed.
    $side = 'toggle-instance-sidebar'
    foreach ($shown in $false,$true) {
        if (!$Inline) { Click-Layout $more; Click-Layout "$more/$side" }
        else { Click-Layout $side }
        Assert-Layout 'sidebar visibility' ([bool]$desktop.Find('instance-sidebar')) $shown
        if (!$shown) { Assert-Layout 'reclaimed title inset' (Get-Box 'pane-drag-handle/0')[0] 10 }
    }
    if (!$Inline) { Click-Layout $more; Click-Layout "$more/$rail" }
    else { Click-Layout $rail }
    Assert-Layout 'collapsed tabs' ([bool]$desktop.Find('workspace-tab/0')) $false
    Assert-Layout 'collapsed rail toggle' ([bool]$desktop.Find($rail)) $false
    Click-Layout $more
    Click-Layout "$more/$rail"
    Assert-Layout 'restored tabs' ([bool]$desktop.Find('workspace-tab/0')) $true
}

function Check-LayoutCase([string] $Position, [int] $Width = 164, [int] $Inline = 0,
                          [switch] $NoNavigation, [switch] $Hidden, [switch] $Split) {
    $case = "layout $Position width=$Width navigation=$(!$NoNavigation) hidden=$Hidden split=$Split"
    $script:phase = "$case / setup"
    $behavior = if ($Hidden) { 'hidden' } else { 'always' }
    $nav = if ($NoNavigation) { 'false' } else { 'true' }
    $prefs = @($base, "ToolbarLayout=$Position", "ToolbarBehavior=$behavior", "ShowTabNavigation=$nav", 'ShowCommandPalette=true',
        'PaneHeaderBehavior=always', 'PaneStyle=comfortable')
    if ($Width) { $prefs += "LeftToolbarWidth=$Width", "RightToolbarWidth=$Width" }
    Confirm-LayoutPath $config
    [IO.File]::WriteAllLines($config, [string[]]$prefs)
    if ($Split) {
        Confirm-LayoutPath $session
        $snapshot = Read-Json $session
        $leaf = @{kind='library'; instance=$null}
        $snapshot.tabs[0].root = @{kind='split'; axis='vertical'; ratio=0.5; second=$leaf
            first=@{kind='split'; axis='horizontal'; ratio=0.5; first=$snapshot.tabs[0].root; second=$leaf}}
        [IO.File]::WriteAllText($session, ($snapshot | ConvertTo-Json -Depth 16))
    }
    Start-Sheep
    $null = Wait-Control 'window-close' 50000
    Start-Sleep -Milliseconds 500
    $script:phase = "$case / caption"
    $close = Get-Box 'window-close'
    Assert-Layout 'caption top/right' "$($close[1]),$($close[2])" '5,5'
    $desktop.Find('window-close').CheckFrame($desktop.Find('window-minimize'), $desktop.Find('window-zoom'))
    $script:phase = "$case / outer margin"
    if ($Position -ne 'above') { Assert-Layout 'pane top' ($main.PaneMargin($false)) 5 }
    if ($Position -ne 'below') { Assert-Layout 'pane bottom' ($main.PaneMargin($true)) 5 }
    $script:phase = "$case / tabs"
    $tab = Get-Box 'workspace-tab/0'
    $edge = @{above=1; below=3; left=0; right=2}[$Position]
    Assert-Layout 'tab edge' $tab[$edge] 5
    if ($Position -in 'above','below') {
        $leading = if ($NoNavigation) { $tab } else { Get-Box 'previous-tab' }
        Assert-Layout 'leading control' $leading[0] 5
    } else {
        Assert-Layout 'rail width' ($tab[$edge] + $tab[4]) ([Math]::Max(171, $Width))
        $footer = Get-Box 'open-launcher-settings'
        Assert-Layout 'footer edge' $footer[$edge] 5
        Assert-Layout 'footer bottom' $footer[3] 5
        if ($Hidden) { Assert-Layout 'hidden header' $tab[1] 5 }
    }
    $script:phase = "$case / sidebar"
    $art = Get-Box 'sidebar-change-icon'
    $outer = if ($Position -eq 'right') { 0 } else { 2 }
    Assert-Layout 'sidebar plus border' $art[$outer] 6
    if ($Position -ne 'above') { Assert-Layout 'sidebar top plus border' $art[1] 6 }
    if ($Position -eq 'right') {
        Check-RightRail $Inline $Width
    }
    if ($Split) {
        foreach ($index in 0,1) {
            $script:phase = "$case / divider $index"
            $divider = $desktop.Find("pane-divider/$index")
            $thickness = if ($index -eq 0) { 5 } else { 4 }
            Assert-Layout 'resize target' ($divider.LayoutBounds())[$thickness] 10
            Assert-Layout 'visible gap' ($divider.DividerGap($index -eq 1)) 5
        }
    }
    if ($Position -eq 'left' -and $Width -eq 171) { Check-KeyboardShortcuts }
    Stop-Sheep
    Write-Output "PASS $case"
}

function Confirm-LayoutPath([string] $Path) {
    foreach ($item in (Split-Path $Path),$Path) {
        if ((Get-Item -LiteralPath $item).Attributes -band [IO.FileAttributes]::ReparsePoint) {
            throw 'Unsafe layout fixture'
        }
    }
}

function Confirm-LayoutFixtures {
    $config = Join-Path (Split-Path $settings) 'library\launcher.cfg'
    $session = Join-Path $Data 'workspace-session-v1.json'
    $paths = @($config,$session,$settings)
    foreach ($path in $paths) {
        Confirm-LayoutPath $path
        if (Test-Path -LiteralPath "$path.layout-backup") { throw 'Previous layout backup exists' }
    }
}

function Test-LauncherLayout {
    $script:phase = 'layout / fixture backup'
    Confirm-LayoutFixtures
    $config = Join-Path (Split-Path $settings) 'library\launcher.cfg'
    $session = Join-Path $Data 'workspace-session-v1.json'
    $paths = @($config,$session,$settings)
    Add-Type -AssemblyName System.Windows.Forms
    $saved = @()
    $base = [IO.File]::ReadAllText($config) -replace '(?m)^(ToolbarLayout|ToolbarBehavior|RightToolbarWidth|LeftToolbarWidth|ShowTabNavigation|ShowCommandPalette|PaneHeaderBehavior|PaneStyle)=.*\n?', ''
    try {
        foreach ($path in $paths) {
            [IO.File]::Copy($path, "$path.layout-backup", $false)
            $saved += $path
        }
        Check-LayoutCase above
        Check-LayoutCase below
        foreach ($w in 0,140,171,172) { Check-LayoutCase left $w }
        Check-LayoutCase above -NoNavigation
        Check-LayoutCase below -NoNavigation
        Check-LayoutCase left -Hidden
        foreach ($w in 0,140,171,172,207,208,229,230,251,252,281,282,360) {
            $count = if ($w -lt 208) { 0 } elseif ($w -lt 230) { 1 } elseif ($w -lt 252) { 2 }
                     elseif ($w -lt 282) { 3 } else { 5 }
            Check-LayoutCase right $w $count
        }
        Check-LayoutCase above -Split
    } finally {
        $cleanupFailed = $false
        if ($process) {
            try { Stop-Sheep } catch { $cleanupFailed = $true }
        }
        if (($process -and !$process.HasExited) -or (Get-Process SheepLauncher -ErrorAction SilentlyContinue)) {
            Write-Output 'BLOCKED layout restoration: quit Sheep and recover .layout-backup files'
            throw 'Launcher still running'
        }
        foreach ($path in $saved) {
            try {
                Confirm-LayoutPath $path
                Confirm-LayoutPath "$path.layout-backup"
                $bytes = [IO.File]::ReadAllBytes("$path.layout-backup")
                [IO.File]::WriteAllBytes($path, $bytes)
                if (![Linq.Enumerable]::SequenceEqual($bytes, [IO.File]::ReadAllBytes($path))) {
                    throw 'Layout restoration mismatch'
                }
                [IO.File]::Delete("$path.layout-backup")
            } catch {
                $cleanupFailed = $true
                Write-Output 'BLOCKED layout file restoration: check remaining .layout-backup files'
            }
        }
        if ($cleanupFailed) { throw 'Layout cleanup failed' }
        Write-Output 'RESTORED layout fixtures'
    }
}
