# Windows desktop QA

Run from the repository root in an unlocked, interactive Windows VM with
Windows PowerShell 5.1, an English Sheep UI and the trusted debug package.
Keep the executable and its adjacent JARs together. Quit Sheep first. Use a
dedicated guest with a user-enrolled Microsoft default, one library pane,
a visible sidebar, workspace restoration enabled and two synthetic instances.
Use `SheepWinQA` (display name `Sheep Windows QA`) and `SheepWinQA2`
(display name `SheepWinQA2`). Select either and quit Sheep before the run.
Each instance needs its own
`instance.cfg` and `mmc-pack.json`. Keep personal saves out of the guest.

Set `$qaData` to the existing signed-in Sheep data directory used with
`--dir`. Keep the desktop idle while the driver owns the pointer.

```powershell
powershell.exe -ExecutionPolicy RemoteSigned -NoProfile -NonInteractive -MTA -File .\qa\windows\run.ps1 -Data $qaData
```

Pass `-Launcher` to select a different trusted build. The default is
`build\windows\debug\SheepLauncher.exe`. The script compiles the UI
Automation client in memory. A failed step exits with code 1 and a fixed
phase label. Check that Sheep closed before retrying. Only the user can
restore a missing or expired session.

## Automated padding and toolbar regression tests

Use the synthetic setup above at 100% Windows display scale. Leave the launcher
unmaximized, fully visible and at least 800 × 540 client pixels. Save a
preference in Sheep first so the guest workspace has a `library\launcher.cfg`.
Keep the mouse and keyboard idle. Run this suite separately from benchmarks.

```powershell
powershell.exe -ExecutionPolicy RemoteSigned -NoProfile -NonInteractive -MTA -File .\qa\windows\run.ps1 -Data $qaData -WindowFrame -Layout
```

After the signed-in and restart checks, `-Layout` launches 23 cases. It compares
client-relative UI Automation bounds and samples pixels in memory for the pane
edges and both nested split gaps. Each split must show five pixels of background
and expose a ten-pixel resize target. The tests cover all four toolbar positions,
hidden navigation, the hidden Left header and both sides of every Right toolbar
threshold. At the 171-pixel Left toolbar minimum the driver opens Settings,
checks that Ctrl+F moves keyboard focus into search, then opens the command
palette. Ctrl+Enter must open the shortcut editor. Escape must return to the
palette and then close it without splitting the workspace. The driver never
records a replacement binding. A mismatch exits nonzero. The layout expectations are independent
of the launcher's Rust constants.

The runner saves adjacent `.layout-backup` copies of `launcher.cfg`,
`launcher-settings.json` and `workspace-session-v1.json` before changing them.
It restores and byte-compares each file after the layout cases, including on
assertion failure. If interrupted, quit Sheep and restore each remaining
backup over its original before retrying. The runner refuses stale backups.
Keep these files private in the guest.

## Startup and idle benchmark

Use the same guest and fixtures. Run the benchmark separately from the
library selection check.

```powershell
powershell.exe -ExecutionPolicy RemoteSigned -NoProfile -NonInteractive -MTA -File .\qa\windows\run.ps1 -Data $qaData -Benchmark -Runs 5 -IdleSeconds 30
```

The saved-session preflight warms the launcher before the timed runs.
Each run measures startup from the launch request through discovery of
the account button and selected sidebar, including the saved selection
check. After a fresh signed-in check and two seconds of settling, the
driver checks responsiveness and samples working set and private bytes
once per second. It reports the highest sampled values and the launcher's
CPU time as a percentage of one logical core over the measured idle
interval. A fully occupied core is 100%. The measurements cover only
the launcher process.

Shutdown timing runs from the window close request to process exit.
The driver then checks the default account. It requires exit code zero
within 15 seconds and checks the saved workspace after each exit. It
prints one numeric JSON record per successful run and stops on the first
failure. The defaults are five runs and 30 idle seconds. Use 2–100 runs
and 5–600 idle seconds. Compare results on the same guest and build
configuration. The benchmark has no performance thresholds.

At the pinned revision, Prism restores the window and selection on
startup. Closing the main window saves its geometry and state. Prism
exits when no windows or games remain. The benchmark checks Sheep's
restored selection and normal last-window exit with no game running.
It does not exercise setup cancellation, failed startup, window geometry
or shutdown while a game is running.

## Scope

At the [pinned Prism revision](../FEATURES.md), `AccountList::loadV3` reads
the active account and `fillQueue` prioritizes its refresh. Failed loads or
refreshes can leave the session unavailable. Sheep requires the saved
Microsoft default and the account manager's Signed In status. The driver
compares the default in memory across launches and closes the window
without changing account settings. It never exports profile details,
account files, window text or pixels.

Prism's `MainWindow::instanceChanged` updates the toolbar and persists
`SelectedInstance`. `selectionBad` clears the controls and tries the saved
ID. Sheep stores an explicit selection in the shared workspace settings
and restores the library pane from the data directory. This check selects
the synthetic tile, verifies the sidebar and both saved IDs, then reopens
the same library. It selects the other fixture and restores the original
selection before checking the session file again. This smoke check covers
neither missing instances nor split panes, rename, or cancellation.

The driver scopes UI Automation queries to windows owned by the started
process. It invokes Manage Accounts through UI Automation and checks the
default row's FullDescription. AccessKit exposes ExpandCollapse for the
account toolbar button while Sheep handles Click. The selected instance
button also lacks Invoke. The driver reports both native pointer actions,
checks the foreground HWND and verifies the pointer target. The selection
check samples the synthetic tile for nonuniform pixels. This detects a flat render
but cannot establish visual fidelity. Windows results stay separate from
the macOS checklist. No game or Prism process is started.


## Window controls

Use `-WindowFrame` with the signed-in run in the default top toolbar
layout, starting with a restored window. The driver measures the client
origin and equal 44 by 32 logical pixel controls at the top right. It
clicks Maximize, invokes Restore via UI Automation and checks the restored
geometry. It also closes Accounts using the top-right button. Verify
dragging on empty toolbar space, edge resizing, minimize and close in the
guest. Check that corners are rounded when restored and fill the screen
when maximized. The native Windows title bar should stay hidden.

## Recycle Bin

Windows uses the shell Recycle Bin for supported local items. Restore them
in Explorer. Sheep does not offer in-app Undo for those items. The following
opt-in test creates a uniquely named disposable file and folder. It checks
that a locked file stays intact before recycling both fixtures. Run it only
in an interactive guest with the Recycle Bin enabled.

```powershell
cargo test --locked --manifest-path launcher/Cargo.toml -p sheep-engine --lib windows_recycle_disposable_items -- --ignored
```

Confirm that both new Sheep QA items appear in the Recycle Bin. Leave all
unrelated entries untouched.

## Registered Java

To test discovery on a machine with a registered JDK, set `JAVA_HOME` to
the installation directory recorded by its installer. Run the following
from the repository root. The test only reads registry entries and checks
the path to the executable.

```powershell
cargo test --locked --manifest-path launcher/Cargo.toml -p sheep-engine --lib windows_registry_finds_installed_jdk -- --ignored
```

## Package verification

Run `./qa/windows/package.ps1 -Archive $zip` to compare the adjacent digest,
verify the exact file list, extract into a temporary path containing spaces
and parse the installer. Use only trusted local packages. The disposable
`windows-2025` CI runner adds `-Install` on every build. This checks shortcut
conflicts, per-user installation, both shortcuts, Open With, a locked update,
rollback to distinct previous bytes, retry, uninstall and preservation of an
unrelated file. The lifecycle uses current-user folders, shortcut COM and
the per-user registry. It needs no interactive clicks or Sheep sign-in.

For local lifecycle checks use `-Install` only in a disposable profile with
no existing Sheep installation, shortcuts or file association. Leave the
fresh-profile guards enabled. If any guard fails, keep the existing setup
intact and run only the archive checks in that profile.

Repeat the signed-in run with `-Launcher` pointing first to a relocated
executable and then to the installed copy. Check that a running installation
refuses changes. Run benchmarks when compilation is idle. Startup includes
UI Automation readiness and saved selection verification. Shutdown ends at
process exit. CPU and sampled memory cover the launcher process only.

## Right toolbar and window spacing

With the default buttons enabled and a client width of at least 672 logical
pixels, verify both side toolbars default to 171, clamp a saved width of
140 to 171, and preserve widths of 171 and 172. At minimum width, More
must fit inside the Right toolbar with a 5-pixel inset. Resize the Right
toolbar up to 360. Check both sides
of each threshold. At 208 Instance Sidebar appears, at 230 Command Palette
appears, at 252 Hide Right Sidebar appears, and at 282 Previous and Next
appear together and More disappears. Remaining actions stay in More in
that order. A collapsed rail shows only More beside the caption. Reopen
the rail through its first menu item. Verify arrow keys, Enter, Escape and
the sidebar check state. With one tab and only disabled navigation in More,
Tab then Escape must dismiss it without activating a command. Confirm the
pane title reclaims the leading space when the instance sidebar closes.

In Comfortable, measure 5 logical pixels between the client edge and the
pane, sidebar border, tab strip and caption buttons on their exposed sides.
Compare Above and Below with navigation enabled and disabled. Check Left
with its header hidden, Right at both width limits and the footer controls
on each side. Check Compact's edge-to-edge panes separately.
