# Prism feature checklist

These tables track user-facing behavior against Prism Launcher
[`2dc9d80eb`](https://github.com/PrismLauncher/PrismLauncher/tree/2dc9d80eb8054303bc6b96161897448997ab1511/launcher).
Recorded desktop results below cover macOS. Windows checks are tracked separately.

Prism is a source reference only. The desktop runner verifies Sheep.
Prism toolbar layouts, cat packs, legacy FTB and private codes are excluded.
Modrinth project links and direct HTTPS archive imports are covered separately.
Sheep supports only local CurseForge ZIP import and export. Online
CurseForge workflows are unavailable.
FTB App imports and the current FTB catalog are separate workflows.
The FTB Legacy catalog, installs and private codes are excluded.

Each row has a stable ID, a source reference on each side, an implementation assessment and the last recorded verification outcome.
The inventory includes platform-specific behavior, deliberate exclusions and Sheep additions.
The source review covers all 64 Qt forms at this revision, plus menus, shortcuts,
command-line actions and workflows defined in code. The validator checks for a
source mapping per form. Auditing individual actions, including dynamically
generated ones, still requires manual review when the pin changes.

| Area | Included behavior |
| --- | --- |
| [Launcher settings](features/launcher_settings.md) | General, language, appearance, Minecraft, tools, services and proxy |
| [Instance settings](features/instance_settings.md) | Per-instance overrides, launch options, commands and environment |
| [Instance management](features/instance_management.md) | Creation, icons, groups, copying, renaming, shortcuts and deletion |
| [Instance content](features/instance_content.md) | Resources, downloads, mods, packs, worlds, servers, screenshots, notes and logs |
| [Java](features/java.md) | Discovery, installations, runtime selection, memory, JVM arguments and testing |
| [Mod loaders](features/mod_loaders.md) | Minecraft version selection, loader families and component management |
| [Modpacks](features/modpacks.md) | Provider catalogs, install, import, export and updates |
| [Accounts](features/accounts.md) | Sign-in, selection, session reuse, skins and capes |
| [Launching](features/launching.md) | Launch actions, preparation, lifecycle and console |
| [Workspace](features/workspace.md) | Main window, setup, updates, CLI, links and Sheep tabs and panes |

## Reading a row

Paths in the Prism column start at `launcher/` in the pinned checkout.
Paths in the Sheep column start at `launcher/` in this checkout, so `ui/`
points to the current GPUI interface. The shorthand `gpui/` expands to
`launcher/src/` and `engine/` expands to `launcher/engine/src/`.
A dash means there is no corresponding source on that side. Multiple rows may exercise the
same underlying capability from different screens, so the totals count checklist entries.

| Implementation | Meaning |
| --- | --- |
| Present | A corresponding code path was identified. Runtime behavior is evaluated separately. |
| Partial | Sheep exposes part of the behavior. The mapping describes the gap. |
| Different | An alternate workflow, platform-specific adaptation or Sheep addition |
| Missing | No matching implementation was identified |
| Unavailable | Deliberately disabled or unavailable for the current target or provider |

`Not run` means there is no recorded result for the row. `Passed` means the linked
scenario's assertions succeeded on the recorded date. `Failed` means an assertion
disagreed with the expected behavior. `Blocked` means the runner could not complete
a check, for example because a control could not be identified. Treat results as
historical after code changes. Review the scenario before drawing conclusions about
nearby features. Opening a loader picker does not verify installation.

## Maintaining coverage

Run `python3 -B qa/checklist.py` from the repo root to validate source paths, IDs,
outcomes and scenario mappings and print totals. See the [runner guide](README.md)
for selecting scenarios and updating verification in place. Only a signed-in run
with `--record` writes results. Unselected rows retain their previous values.
Reset a changed behavior to `Not run` until it is verified again. To extend
coverage, add a row with a unique `area.action` ID and `Not run` as its
initial result. Register the associated scenario using the identical ID in
[`scenarios/__init__.py`](scenarios/__init__.py). Preserve IDs across changes to labels.

### Windows development checks

The Windows build and synthetic JVM check are documented in the
[development guide](../README.md#windows-development-preview). From the repository root on a Windows desktop, run
`./tools/test-windows.ps1 -InteractiveDesktop`. This builds the package,
checks the engine, Java helpers and desktop, then exercises WebView2 and a
native multi-file picker with Unicode names and cancellation. CI omits the
interactive checks. Follow the [Windows desktop driver instructions](windows/README.md)
for saved-session preflight, selection, restart and restoration in a dedicated VM.

For a second-process check, start the packaged executable with a separate
`--dir`, then start it again with the same directory and `--show` plus a
synthetic instance ID. Verify the original launcher displays that editor,
the secondary process exits successfully and only one launcher remains.

The native window fixture uses GDI. A real game check also requires a
working OpenGL driver. Verify title-screen input, a moving preview in a
visible pane, last-frame previews in hidden tabs, resizing, modal occlusion,
and graceful game exit. Keep Windows results separate from the signed-in
macOS checklist. A successful JVM start alone does not verify rendering.

For multi-client verification, launch a second synthetic instance from a
second invocation while the first game is at the title screen. Confirm
one launcher and two live Java processes with distinct embedded windows.
Switch tabs repeatedly. Check that only the selected game receives
keyboard input and that its preview changes while the hidden preview
holds its last frame. Quit one game and relaunch it while the other stays
open. Repeat with the launch order reversed. Verify both logs close
cleanly and neither client produces a JVM crash report.

With a synthetic screenshot, check image paste in Paint and file paste
in a scratch folder. Check failure with a busy clipboard. Open and cancel
a file picker with a missing initial directory. Verify the selected
managed Java folder accepts a nested runtime ZIP on a Windows drive.
