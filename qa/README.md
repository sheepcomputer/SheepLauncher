# Sheep Launcher desktop checks

Use Prism only as a source reference. Never build, package, enroll, launch or
test it for QA. Keep existing account data outside the runtime untouched.

These signed-in desktop checks run locally. The [native checks](../README.md#github-actions)
exercise the Rust engine and GUI in a separate test run. Only the signed-in VM
runner records results in the desktop checklist.

## Outline the selected feature first

Read [the checklist](FEATURES.md) and inspect the mapped code at the pinned
revision. For example, for per-instance account selection, start with

```sh
python3 -B qa/checklist.py
python3 -B qa/run.py --list
python3 -B qa/run.py --outline --scenario accounts.instance_profile
git show 2dc9d80eb8054303bc6b96161897448997ab1511:launcher/LaunchController.cpp
```

The outline command reads the checklist without starting Tart. Confirm the
behavior in source before implementation or testing. Describe the starting
state, user actions, visible results, persisted state, cancellation and
failure paths. Flag extensions and intended differences separately. For
example, Prism falls back to the default for a missing profile while Sheep
blocks launch until a valid choice is made. A passing recovery check on
Sheep does not establish parity for that difference.

## Prepare once

Run from the repository root on macOS with Tart, uv and the Sheep build
dependencies installed. Signed-in QA builds use Sheep's public Microsoft
application ID by default. Set `LAUNCHER_MSA_CLIENT_ID` to override it for a
specific registered app. The guest packager verifies both the launcher and
its Rust test executable against the hashes recorded together at build time.
Preparation builds Sheep immediately using Cargo
offline. Populate its cache once and skip the clone if the stopped base exists.

```sh
cargo fetch --locked --manifest-path launcher/Cargo.toml
tart clone ghcr.io/cirruslabs/macos-tahoe-base:latest sheep-qa-base
qa/prepare.sh
```

Rebuild changes with `qa/build-sheep.sh`.
Run live Tart commands outside the sandbox. A sandboxed Tart process may
report a running guest as stopped. Each persistent QA VM has its own lock
and a read-only payload share. Its installer replaces the QA runtime while
preserving saved accounts. Keep both VMs private, stopped between runs and
free of personal saves. Only the user signs in via each visible guest.

```sh
build/qa/venv/bin/python -B qa/run.py --enroll sheep
build/qa/venv/bin/python -B qa/run.py --authorize-ax
build/qa/venv/bin/python -B qa/run.py --accounts
```

Skip enrollment for a saved session. Stop on unavailable sign-in or rate limits.
Never fall back to demo mode. Check the active default before and after cases.
Keep preferences read-only unless the user authorizes a specific change.

### Choosing a signed-in VM

Ordinary signed-in checks use the first available enrolled slot, preferring
`sheep-qa-accounts` then `sheep-qa-secondary`. Each runner holds the slot
lock through guest shutdown. When all eligible slots are busy the runner
prints a waiting message and retries. Use `--vm NAME` to wait for one slot
without falling back. A session or authorization failure stops that run.
The saved-session check still runs on every signed-in test.

To reuse an existing secondary slot with a different name, put its exact
name on one line in the ignored file `qa/.secondary-vm` in each checkout.
Use that name in place of `sheep-qa-secondary` below. The name must start
with `sheep-qa-` and differ from the base and primary. The lock follows
the slot name across worktrees. Run `qa/run.py --help` with Python to see
the configured choices.

The guest driver leaves at least 90 seconds between recorded launch attempts
in separate Sheep processes. This includes repeated cold starts within a
single scenario. Mark each attempt immediately before triggering it. When a
fixture holds a timed resource, wait before setting it up. Keep concurrent
launches, retries and restarts in the same running app together.

When a launch reports a saved-account verification failure or a terminal rate
limit, the runner stops after cleanup and the default-account check. The guest
reports only the launch phase and a fixed category such as network or timeout.
If an accessibility or marker check fails first, inspect only the current
tagged launch before cleanup. Stop if the service is still backing off.
Leave the remaining cases unverified. Check the saved session before resuming.

Enrollment, Accessibility authorization, account scenarios other than the
saved-session check, and `instance_management.shortcut_secondary` default to
the primary slot. Account reordering and default changes require the original
two-account VM and reject an explicit secondary selection. To check an existing
secondary session explicitly, run the following command.

```sh
build/qa/venv/bin/python -B qa/run.py --vm sheep-qa-secondary --accounts
```

Only explicit setup with `--enroll sheep` or `--authorize-ax` can create a
missing private slot from the stopped clean base. Use the same `--vm` on
both commands for secondary setup. Never clone an enrolled disk or copy
account files. New slots start with a private `.sheep-qa-setup` file.
Successful enrollment promotes it to `.sheep-account-qa`. The legacy primary
retains that designation. The secondary also needs the empty, private
`.sheep-qa-enrolled` marker. A successful explicit `--vm` run with
`--accounts` or `--record` can confirm an existing session and create the
markers under lock. Accessibility authorization alone cannot enroll a VM.

## Run only the changed feature

Each signed-in recording keeps a guest-only copy of the workspace session,
selection settings and groups in a tagged `WoolWorkspace` directory beside
the runtime. After Sheep quits, the runner verifies and restores the files,
including which ones were absent before the run. If the runner cannot
confirm cleanup, leave the backup in place and inspect the guest before
running another check.

An interrupted run can leave the guest's settings backup in a tagged instance
or next to it. If fixture preparation reports a conflict, stop and verify
the original settings and workspace inside the guest before clearing the
fixture. Keep the backup in place until restoration is confirmed. Catalog,
archive and grouped library tests store the originals in a tagged `WoolCreation`
or `WoolArchive` directory next to the guest runtime. Tests that require one
pane preserve the session separately in `WoolPane`. Reinstalling the app
preserves these backups. A leftover directory blocks the next protected test.

Use `instance_management.group_recovery` to check discovery and rejected
edits with damaged and oversized synthetic group files.

Run `instance_management.group_migration` with the group checks. Use isolated
instance folders to verify that only the primary folder supplies legacy groups.
Check that a group file added after launch survives the first edit. Verify
valid memberships in a damaged file and reject edits to it. After repair,
compare the new file with the original, add a group, then restart. Verify
that the edit survives and both original files remain unchanged.

Run the launcher and instance playtime checks together with
`instance_management.playtime`, `instance_management.total_playtime` and
`instance_management.active_playtime`. Check both Minecraft settings pages
and their search results for the absence of Game Time controls before and
after restart. Verify that Overview shows each duration, the Library title
tooltip sums all instances, and a zero total hides the tooltip. Check the
day boundary in both displays.

The active case starts a bounded Java client through the normal signed-in
launch path. It checks live sorting and the title tooltip while saved times
stay fixed, then compares the elapsed and cumulative times after exit and
restart. The fixture uses automatic recording without any playtime options.

Select explicit IDs with repeated `--scenario` or a matching feature group.
The shortcuts group selects nine cases. accounts.instance_profile selects
four. Run all existing and new cases for the changed behavior on the current
Sheep build, plus directly affected workflows only. No full suite. For example,

```sh
build/qa/venv/bin/python -B qa/run.py --record --scenario instance_management.rename
```

Reset changed rows to Not run before testing. Only selected results and the
signed-in preflight are recorded. The tester sends the reviewer each expected
result, actual Sheep observation, differences and gaps. Follow AGENTS.md for
review and reruns. Withhold verification on missing checks, blocks or failures.
Never export profile details, credentials, logs or screenshots. Use in-memory
frames. Only on explicit request use a disposable signed-out diagnostic with
`qa/build-sheep.sh --offline` and `--offline` (rename) or `--account-ui`.
Only a reviewer-requested offline reproduction may use `--review-screenshots`.
Remove its files after review.

### Forwarding and shutdown

Run `workspace.forward_launch`, `workspace.cli_profile`,
`workspace.cli_world` and `workspace.cli_server` together. Start Sheep
once, request a secondary profile for the first game, then use the signed-in
default for the world and closed loopback port. Compare each actual player
inside the guest. Confirm that the saved account and instance settings
stay unchanged and that the game releases the synthetic world's lock.

Keep the temporary-name check separate. When offline launches are requested,
`workspace.cli_offline` exercises the short and long forms of the offline
option with different player names. Check the actual player in each client,
verify the same library and save outcomes and confirm neither name persists
in accounts, instance settings or workspace settings after exit. This
scenario still needs the signed-in preflight.

Run `workspace.forward_disconnect` with `workspace.cli_show_instance`. The
guest opens a real editor on startup and through a second invocation, then
closes a local client before the GUI accepts its next request. Check that the
original window stays active and no extra editor appears. The Rust tests also
close the primary with a pending request and check that the sender sees an error.

For `workspace.forward_failed_recovery`, temporarily put a tagged
`instance.cfg` directory in the running library root. Confirm the
rejection before removing it. The original request must stay cancelled
after refresh and the next one must reach pre-load exactly once.

For `workspace.forward_startup_recovery`, check launch, editor, shortcut and
import requests both after engine failure and during a held Retry. Activation
must still reach the same owner. Repair the fixture and verify the startup
marker, absence of a replay and a fresh editor request.

Run `workspace.forward_final_exit` with `launching.quit_after_game`. Send
an editor request during the final post-exit command. Hold library discovery
until the game closes. Confirm the original process survives to show the
requested instance and restores the fullscreen preference. Without that
request the launcher must still quit automatically.

Include `workspace.package_relocation` when changing startup or packaging.
It copies the trusted bundle and standalone executable with their Java helpers
to a tagged folder with spaces in its name. Both copies must report the same
version and help. Run JavaCheck directly, then run the matching Rust test
executable beside each launcher. It calls the same Java test method as the
settings dialog using a disposable data directory. After removing the test
executable, verify that each launcher brings the original window forward
without starting a game. Keep the guest data directory and existing
shortcuts in place. Give the test instance a UUID before taking its first
snapshot. Compare the entire configuration and check that no Minecraft log
appears after startup, after each activation and after launcher shutdown.

Run `workspace.package_launch_bundle` and `workspace.package_launch_standalone`
with that relocation check. Start each verified copy directly as the sole
primary with `--dir` pointing to the enrolled Sheep data and `--launch WoolSource`.
Use a fresh vanilla 1.20.1 instance, a tagged path containing spaces and no
DYLD overrides. Confirm the moved executable owns the data lock and the game
JVM opens its NewLaunch.jar. The guest AX helper trusts the installed app only.
Check the signed-in player inside Tart and use the in-memory title screen to
quit the client. Report any macOS Quit fallback. Verify automatic launcher
exit and lock release, then reopen the same instance through the installed
app and check the saved overrides and original package bytes. A cleanup signal
cannot count as automatic quit. Preserve backups if shutdown is uncertain.

Run `java.managed_alias` with the managed installation checks. After adding
a sibling symlink to the synthetic runtime, refresh the list and verify
that a single row shows and copies the installation's own executable path.
Cancel removal and check both paths. After confirmed removal and restart,
verify that the alias still exists and that the list is empty.

Run `java.downloader_quit` with `java.downloader_abort` and
`java.instance_download_abort` when changing managed Java cancellation.
Both the Java and archive quit checks wait for on-disk staging before requesting
a normal quit. Verify cleanup on exit and after reopening Sheep. The archive
check also compares the original inputs and the Java check compares both
launcher and instance settings.

Run `java.test_quit` with `java.global_test` and the Java discovery checks.
The test uses a temporary executable that waits when called with JavaCheck.
Verify the checker belongs to Sheep before quitting, then confirm that the
process has exited and the selected settings remain intact after restart.

Run `java.auto_download_failure` alongside `java.auto_download` and
`java.auto_update`. The failure case temporarily sets aside the guest's Mojang
Java catalog and checks its identity after restoration. A tagged replacement
omits the package type. Check the accessible build choice, first-install
errors and update warnings for missing checksums, an unknown download type,
an unwritable destination and malformed metadata. Two loopback manifests
exercise a missing file checksum and a runtime that fails its startup check.
Verify the installed files and saved hash stay unchanged on each failure.
The pre-launch command checks the selected executable before stopping.
The automatic Java scenarios space cold launches at least 90 seconds apart
within a run. Each new process verifies the saved session. Leave time for
this pause before the next launch and stop if the service limits requests.

Run `java.downloader_failure` with the Java provider cases. A provider
switch can load a cached list. Force a refresh against the held loopback
service for both providers and check the error and disabled download action.
The test compares the earlier cache, runtime list and Java selection.

Run `java.managed_remove` with the managed installation checks. Verify that
cancelling or replacing a selected folder leaves the installation and update
record intact. Force a cleanup failure on a tagged folder and check that
the warning names the remaining files. Restart before removing the fixture
to verify the retired runtime stays out of the list.

Use a dedicated local asset index for the synthetic loader and legacy window
checks. Verify its identity and contents before removing it. Omitting the
index selects the legacy asset collection, which these probes do not use.
Check asset reconstruction and repair separately with `launching.asset_paths`
and `launching.asset_index_recovery`.

Run `mod_loaders.keep_conflict_launch` and `launching.latest_loader` together
with `launching.latest_loader_unavailable`, `launching.latest_loader_replaced`,
`launching.latest_loader_override` and `launching.latest_loader_cancel`.
Keep both loaders when prompted. Check the warning on Forge, then launch
with Use Latest enabled. The local catalog offers a compatible release and a
newer snapshot. A wrapper checks both loaders’ JVM arguments and the selected
Java path, then runs the bundled Java checker. It leaves the game arguments
and standard input private.

Check the missing-loader diagnostic. Pause the catalog response for the
remaining runs. Replace the profile with an identical copy in one run
and add a Minecraft override in another. In the last run, cancel while the
server is still waiting and verify that the previous loader catalog survives.
Check the diagnostic, compare the file identities and bytes after restart
and confirm that the wrapper never reached the checker on any failed update.

Include `launching.catalog_recovery` with these checks. Leave Use Latest
off and damage only the fixture’s Minecraft index. Check the replacement
against the local server’s response. The original game and loader versions
must reach the Java checker and remain selected after restart.

Run `mod_loaders.dependency_recovery` and `mod_loaders.saved_duplicates` with
the Version page checks. Compare the profile and initialized settings before
and after a rejected change, repair the local requirement and retry. Confirm
that the first Minecraft entry controls demo availability and the editor
selection. Cancel the demo prompt without starting a client. Opening or
canceling an edit must preserve repeated entries on disk.

Run `launching.latest_dependency_recovery` with
`launching.prelaunch_profile_latest`. After a conflicting pre-launch change,
verify the exact console error, the command’s profile and both local patches.
Confirm that the command ran once, Java settings survived and the original
catalog was restored.

The global Custom Commands checks share one workflow. In
`launcher_settings.minecraft_command_variables`, verify that the logging
switch comes first and all six variables follow the four command fields.
Find the list by token and description, then clear the search and scroll
to the last row. Drag across lines and double-click a variable, including
its leading dollar sign. Check the selection highlight in memory and compare
the exact UTF-8 clipboard contents inside the guest after pressing Command-C.
Verify that the logging choice and command fields
survive a restart and that copying leaves the commands unchanged.

Run `launching.console_command_output` and `launching.console_log4j`
with the live console cases. The pre-launch command checks its expanded
instance ID and waits for a release before exiting with code 72. With
capture disabled, keep the command summary and failure visible. With
capture enabled, also require the child’s exit line, the final stderr
message, plain text and a split XML event containing a quoted closing tag.
Both runs check that the stored command still contains the variable.
Check explicit and inferred colors inside the guest console. Keep frames
in memory.

Run `launching.console_hook_start` with those checks. Use a missing program
and a script without execute permission. Check the system reason with capture
on, then repeat the missing program with capture off. In every case, check
the command, phase and failure code. Confirm that neither the script nor
Minecraft started and the saved settings stayed unchanged.

Run `launching.wrapper_exit`, `launching.profiler_wrapper_exit`,
`launching.wrapper_spawn_failure` and
`instance_settings.wrapper_missing` with the live console and custom command
cases. Use a local wrapper that closes stdin before it reads the large
launch script. Verify the exit code, the post-exit marker, unchanged playtime
and the absence of a game process. Check that both split libraries retain
their selections when the client never starts. Check the exact configured
window size in both the single and split console reports. Java receives the
embedded pane dimensions independently. Repeat with a wrapper that
closes stdin and starts the selected Java executable itself. Verify its PID,
elapsed playtime and single post-exit marker. With VisualVM selected, test
an immediate exit and a delayed exit after the wrapper closes stdin. Verify
that Sheep keeps the profiler selection, skips the profiler and post-exit
commands and stays open. Disable command output capture so the
post-exit command cannot add a second zero exit line. Check that launch details
show argument templates and omit private values. With automatic quit enabled,
check that exit 71 leaves Sheep open and a successful exit waits for the
post-exit command before quitting. Reopen Sheep. Check both an unavailable
wrapper and a missing interpreter using distinct Fatal and Error colors.
Keep frames in memory.

In `launching.stop`, confirm the tagged client recorded its normal shutdown,
released the game log and showed a zero exit code in the console. In
`launching.restart`, cancel a replacement command held on a pipe. Confirm
the process ended and only the forced stop produced a kill message.
Both cases must return to idle without a launch failure prompt.

In `launching.restart_running`, check the tagged pre-launch counter and
the Java owner before and after cancelling, then confirming Restart.
Require exactly one replacement. The console must stay closed during
restart and when cancelling Stop. With `ShowConsoleOnError` enabled,
confirming Stop opens the console because it cancels the launch. Check
that the replacement game still shuts down normally and exits with code
zero.

Run `launching.console_fatal_color` alongside the console and custom
theme cases. The stock colors can look identical for Error and Fatal.
Use the tagged theme to distinguish a failed pre-load command from its
launcher summary. The guest AX driver identifies the console viewport.
Check the highlight in memory, confirm that the command failed before a
game started and restore the original theme settings.

Run `launching.asset_paths` with the saved session. Its first pre-launch
command sees the virtual path and installs a tagged index that maps assets
to the game resources directory. The second launch starts with the index
cached. Check both paths through the command, inert wrapper and post-exit
hook. The wrapper checks a fixed set of synthetic arguments and stops
before the client runs. Preserve the resource sentinel and remove only the
index with the expected identity and contents.

Run `launching.asset_index_recovery` with `launching.asset_paths` and
`launching.download_failures`. The local server first offers an index with
an unsafe virtual path. Inspect the Network Error dialog, confirm the damaged
cache entry still shares its original file and serve a valid index. Use Retry,
verify exactly one more request, then check the wrapper, post-exit and resource
sentinel. Confirm that the original file still has its original bytes and
remove only the identified test index. The engine tests also check oversized
indexes, special files and a change between validation and use.

Run `launching.jar_mod_paths` for both `minecraft` and `.minecraft` layouts. The
synthetic wrapper inspects the classpath and native directory without running
the modified client. Check that the merged JAR remains available to the
post-exit command, the instance-root sentinel survives and temporary files
are removed. The visible game folder case uses a tagged second instance
with linked patches, a native library, an inert agent, a JAR mod and a file
inside a directory mod. Verify the agent argument and both merged entries.
Repeat the launch with an older shared `bin` directory, then with a
linked `bin/minecraft.jar` whose source has already been cleaned up.
Check the private classpath through post-exit in both cases. Confirm that the original link and
source JAR survive and that the temporary directory disappears. New copies
keep the generated JAR private and link the other files in `bin`.
Check all link destinations and original bytes after shutdown. Run the local
JAR editing and instance copy cases on the same build.

Run `launching.shutdown_signals` with the launch, quit, wrapper and command
checks. The fixture verifies a single process running the staged guest
executable and holding the guest library lock before sending any signal.
Interrupt two pending pre-launch commands with INT and HUP. Send TERM
during a wrapped game at its title screen. Verify a clean game exit and a
single post-exit command. During that command, check that Sheep retains
the lock and handles repeated signals. Check playtime, fullscreen settings,
lock release and a clean reopening.

In `instance_settings.post_exit` and `launching.quit_after_game`, check the
temporary windowed settings while the command runs. Verify that the original
fullscreen preference and any unrelated changes survive launcher shutdown.
In `instance_settings.wrapper`, compare the profiler target with the JVM
behind the waiting wrapper, including a Java path that forwards to the real
runtime. JavaCheck reports its runtime home only when Sheep requests it.

Run `launching.environment_snapshot_quit` with the environment launch cases.
Start each environment case with a single library pane and restore the
guest session after the case. Confirm an active copy inside the tagged
player folder before quitting. Check for staging files or partial players
and verify all 24,000 source files by name and contents. After restart,
select the original source in the saved split and repeat the file checks.

For `launching.environment_definitions`, check that the pointer hits the
name field in the frontmost editor. Verify a typed character and its
removal through accessibility and the saved file. Use the guest's detected
Command modifier, send Command-W once and verify that the window closes. Test the
native close button separately. Check the final edit on disk, then block
a save and confirm the editor stays open until the retry succeeds.

In `launching.environment_players`, check that each player's
instance has a distinct ID. Restarting the clients should preserve the IDs
and the separate save markers. Open Add Player from the palette and verify
that Sheep keeps focus while editing the name. Close the draft without
launching, reopen it, turn off Keep player for future launches and launch
the third player. Compare the original environment file after both actions.
After recovery, add a player with the switch enabled. Check the saved
definition and a marker in the new player's saves. Stop the clients and
quit Sheep. Raise the disposable source's minimum above guest RAM and
relaunch. Verify that all three copies still start with their own settings
and the retained player has the same identity and save.

Use a tagged secondary instance folder. Disconnect it before starting the
pair and leave it unavailable through the restarts and Add Player. Restore
it with a duplicate source ID. Check the failure status for each player and
compare the saved copies, settings and source before retrying. Move the
duplicate outside the instance roots, choose Restart Crashed and verify
that both clients reopen their own saves.

Run `instance_settings.window_concurrent` with the concurrent game checks.
Compare each tagged game’s player with the active account inside the guest.
Confirm distinct Java processes, an uninterrupted first game and the same
account file revision through both exits. Use synthetic engine tests for the
12-hour refresh boundary, expired sessions and attached refresh requests.
Include a manual refresh that completes before the launch claims the session
and a second refresh that starts as the first one finishes. The game must
receive the latest completed session. Keep the real account and its clock
untouched.

### Upgrading an existing library

Run the four instance folder settings cases together. Use a case-insensitive
guest volume to check that two names for a root load its instances once.
Repeat with identical paths. Nested folders in either order must leave the
folder list and bookmark intact and offer **Retry**. Test an inaccessible
root separately. Restore access and compare the saved folder list, instance
files and selection after restarting Sheep.

Include `instance_management.duplicate_root_ids` and
`instance_management.shortcut_duplicate_roots` on the same build. Check that
the first configured folder owns the visible row, that editing leaves the
hidden copy unchanged, and that removing an invalid first copy reveals its
successor. Check linked and unreadable instances before deletion. Verify
creation in the remembered folder and compare saved paths after restart.

Run `launcher_settings.relocated_template` with the template folder picker
and `instance_management.create_template`. Choose the tagged external
template, quit, rename the directory and create an instance after restarting.
Check its independent game file, the updated bookmark and the original
unknown Qt settings in the guest. A second restart should keep the new path,
bookmark and instance identifier. Remove just the synthetic bookmark, restart
and verify that Sheep can follow another rename. Keep all bookmark data inside
the guest.

For configuration changes, repeat the Notes cases and
`instance_settings.environment_prism_import`. Check the old command, linked
instances and variables before and after saving. Keep unknown binary fields,
lists and escaped section names distinct on disk. The long Notes fixture
mixes UTF-16 surrogate escapes, octal and hexadecimal values. Compare the
full text in the editor and on the guest clipboard before saving an edit.

### Installing and updating resources

For local additions, include `instance_content.resource_drag_drop`, the Add
Local pickers and the three entry points for the instance chooser. Compare
the launcher window and selected editor after Finder releases the drag.
Verify the accessible count and empty list before adding files. Compare
the files after a canceled drag, a mixed selection, a late conflict and a
successful retry. Check both the filename and the file identity. A replacement
can have the same bytes as the file Sheep copied. Verify the chooser’s
Instance and Version headings by their accessible names, positions and
visible text. Keep the final copy and restart checks.

Run `instance_content.resource_dependencies` with the queue and mod
verification cases. Disable the installed dependency and add a second copy
in separate attempts. Both must block installation. A second catalog version
that points to the same installed file must still allow it. The QA catalog
labels this case **Shared archive**. After restart, check both enabled rows
and compare the reused file’s identity and SHA-512 with the original.

Run `instance_content.resource_bulk_queue` and
`instance_content.resource_batch_interrupted` together. After Sheep installs
the first pack, edit it, replace it with an identical file, add a disabled
copy and disable it by renaming it in separate attempts. Check the error
message, which files remain, their identities and the link counts. After
a successful retry, verify both archive hashes and Packwiz indexes again
after restarting.

Run `instance_content.mod_replacement` with the resource toggles, removal
and metadata reset cases. Check the archive and its index separately.
Include an index that names a disabled texture pack, then enable the pack
and check the same index. For version changes, include
`instance_content.change_version_mods` and
`instance_content.resource_version_picker`. Replace the archive and the
index in separate attempts while a download is pending. Confirm the new
files survive a restart without creating a backup of an unapproved archive,
then check the backup on a successful retry.

For `instance_content.change_version_indexed_data_packs`, update a
tracked pack, then choose an older version. Verify cancellation and force
an index write failure in the tagged fixture. Check the original archive
and index, restore permissions and retry. Compare both backup hashes and
the current version in the saved index after restarting.

### Saving mod lists

Run `instance_content.mod_metadata_export` with the mod list checks. Verify
all six formats, picker cancellation and a new file. While saving, create or
replace the destination with a tagged file and compare its identity and bytes
after the error. Approve an overwrite of an unchanged file, then quit during
another save and check that both the mod list and installed archives survive
restart. The native picker supplies a path. Sheep checks for changes from the
moment it opens that path after approval.

### World, server and upload checks

Include `instance_content.world_export` with the world actions. Cancel the menu,
export a synthetic world and compare each ZIP entry with the original file.
Only the top-level session lock should be omitted. Reopen Sheep and verify
that a second export cannot replace the ZIP. Copy and rename a world
containing deeply nested mod data and a list with 251,000 elements. Compare
the uncompressed bytes after each edit. World edits and server creation also
use readable fixtures exactly 16 MiB in size. Check that an edit that would
exceed this limit reports an error in the editor. Reopen Sheep and compare
the originals.

Hold the QA engine while refreshing worlds, refreshing the server list
and opening the Quick Play server picker. Check the loading label, role
and disabled action. Release the worker, then verify the action is enabled,
the loading label has cleared and the expected rows have appeared.

Run `instance_settings.nested_scroll` with Quick Play. Use the chooser,
saved list and third destination frames in points and convert to display
pixels before sending wheel events. Check that the list scrolls in both
directions and stops at the edge while the chooser stays still. Scroll
outside the list and confirm the chooser moves. After quitting, verify
Quick Play is off and compare the original `servers.dat` bytes.

Run `instance_content.server_proxy` with the saved server and proxy checks.
The guest first confirms that connecting to the test port on `0.0.0.0`
reaches a listener bound to IPv4 loopback. It starts a proxy on IPv6
loopback and checks the authenticated HTTP and SOCKS5 requests. Each must
carry the expected Minecraft handshake and return the expected player
count. Refuse a refresh, check the offline row and recover on the next
refresh. The IPv4 listener must see no direct retries and `servers.dat`
must stay byte for byte unchanged. Restore the original proxy settings.

Run `instance_content.server_drag` with the server editor checks. AccessKit
reports GPUI list options as `AXStaticText` with `AXPress` on macOS.
Use the guest pointer over the name cell located from each accessibility frame.
Move the first server to the third position and then back. Reopen Sheep
after each move and confirm the order and saved icon. Compare the entire
file, including each server’s address, policy, mod data and unrelated root
fields.

Copy a save whose root file is named `Level.dat` on a case-insensitive
volume. Check both names after reopening and compare unknown tags, nested
files and the original save. For server refresh, keep a wrapped PNG in the
unreachable row. Verify its accessible image after reordering, the live
icon on the reachable row, and unchanged `servers.dat` bytes.

Run `workspace.launcher_log_severity` with the launcher log reader and
console color scenarios. The guest blocks the startup marker and rejects
a forwarded editor request while the test library root is invalid. Check
the exact warning and error tags in the guest and in Find. Measure the
colors in the accessible console region in memory, then repeat after log
rotation. Do not export the application log or copy it to the clipboard.

Run the screenshot, console and archived log upload scenarios with their
related selection and log checks. The QA build sends synthetic content only
to guest loopback services. Check cancellation, changed selections, rejected
responses, hosted links and the clipboard after navigating away during a
delayed response. Without a screenshot client ID, check the preparation
error without submitting a request.

### Pane layout regressions

Use a build containing the responsive headers, layout resolution and native
placement changes. Run the pane scenarios with the existing Compact split
check on the same signed-in build. The directional, focus, resizing and
close commands share one workflow. Select the relevant scenario IDs to
record each result. The pending game case uses two gated loopback downloads.

```sh
build/qa/venv/bin/python -B qa/run.py --record \
  --scenario launcher_settings.compact_split \
  --scenario workspace.pane_header_width \
  --scenario workspace.pane_layout_recovery \
  --scenario workspace.pane_overlay_games \
  --scenario workspace.pane_surface_games \
  --scenario workspace.game_pane \
  --scenario workspace.concurrent_game_panes \
  --scenario workspace.close_pending_game
```

For window sizing and the pane scenarios, start with one library tab and
a known windowed frame. In the Compact split and live game checks, group
the other fixtures so the tagged cards stay visible at half width. Verify
both libraries by AX ID before using the cards. Restore the original AppKit
frame, workspace and groups after each case. Check that a single pane fits
the requested dimensions. An oversized launch fills the usable display.
Maximized launches fill the display with Minecraft and leave Sheep windowed. Keep split, multiple-tab and fullscreen
bounds unchanged.

Measure AX and native frames in points. Scale the pointer positions and
image crops to framebuffer pixels on Retina displays. The runner checks
named AX buttons and measures their bounds. It uses
in-memory image crops for library titles and pointer input for divider,
header and native window interactions. The live case starts two tagged
Minecraft instances. Verify an independent title menu inside each native
game frame before testing focus or floating a pane. Check WindowServer
ordering, the frontmost process and both restored frames. With inactive
surface opacity set to zero, check that both native games remain opaque
and their titles and content keep their contrast through focus changes.
Send Command-Shift-Return from each game, check that only its pane expands
and restore the split. Cancel Command-W at the Close Pane prompt and
verify that both original title screens and frames remain. The nested
library case checks the native Sheep window frame. Confirm Close Other
Panes and Close Pane and verify the original Java owners still exist.
A signed-in
session and two playable synthetic Java clients are required.

Measure the client's GUI scale from the spacing of its menu buttons.
The guest display scale still applies to window bounds and pointer input.
Require two samples of the title above Sheep with the same handle position
and sufficient contrast before each gesture and after cancellation.

During each floating move and resize, hold the mouse button through three
checkpoints. Sample at 100 ms and require a match within 300 ms at each
checkpoint. Compare the title against both its original position and the
previous checkpoint. An intermediate frame must still show the title
along the pointer path. A missing title fails even if the next sample
reaches the target. Record timing and image error values only. Confirm
the panorama still moves while held before cancelling or releasing. After
Escape, require two samples with the original title, both native frames,
the game above Sheep and the handle in its original position.

### Local FTB App imports

Run `build/qa/venv/bin/python -B qa/run.py --record --scenario modpacks.ftb_app_import`
on the rebuilt Sheep app. The scenario uses synthetic installations in the guest
and requires both FTB App settings locations to be unused. It checks discovery,
the remembered folder, filtering, sorting, cancellation, copy failures and two
imports across restart. It compares the copied game files and source trees,
then removes the fixtures and restores the guest preferences. The native folder
picker uses keyboard navigation. Sort order uses in-memory text recognition.
The online FTB catalog and FTB Legacy are outside this scenario.

### Synthetic sign-in prompts

Use the signed-in preflight and the tagged guest fixtures for these checks.
The account manager shares a single run of `accounts.refresh_recovery`,
`accounts.restart_sign_in` and `accounts.cancel_sign_in`. Retry the
synthetic failure and check the QR image, its instruction and the enabled
copy action. Cancel and verify that the prompt clears, the same account
remains selected and the simulated recovery reaches its completion marker.

Include `accounts.profile_setup`, `launching.no_account_prompt` and
`launching.account_reauth`. Check that switching to the simulated browser
challenge removes the device controls and switching back restores them.
Inspect only the public controls by their accessibility IDs. Do not read
or copy codes, open verification pages or enroll an account. These checks
leave live enrollment, clipboard contents and QR scanning unverified.

For these prompts, per-instance profile checks and temporary offline and
demo launches, Sheep QA compares the default and ordered profile IDs and
names against the signed-in preflight after each scenario. The guest stores
only salted digests for the comparison and allows session renewal. The account
data and digests stay in the VM.

### Offline profiles and skins

The `accounts` group checks offline name validation, local skin files, invalid
download inputs and confirmation cancellation.

For `accounts.skin_preview` and `accounts.skin_model`, confirm that Sheep is
frontmost before sending the native Home key. Check the disabled Reset
control and compare the settled preview pixels in memory. Verify that
Classic changes the model, Slim restores it and the saved appearance
remains unchanged after restart.

Run `accounts.skin_rename_quit` with the local skin checks. It pauses a
confirmed rename while Sheep holds the original PNG and the new name.
Replace the new file with an identical copy and check that Sheep preserves
the copy, restores the original and leaves the model index unchanged through
restart. Repeat the rename and quit before Sheep writes the model index.
Verify the new PNG and Slim model
on disk and in the reopened wardrobe. Compare the unedited entries and
remove the synthetic files. This check leaves the saved appearance alone.

The following scenarios require explicit selection.

- `accounts.offline_profile` creates a temporary profile, restarts Sheep,
  checks duplicate rejection and removes the fixture. Get permission before
  each run or include reruns in the original request.
- `accounts.skin_import_url` and `accounts.skin_import_player` use the public
  MHF_Steve texture. They verify the downloaded bytes after restart and
  refuse to overwrite existing files.
- `accounts.skin_apply` and `accounts.skin_reset` run together. They temporarily
  change the public Minecraft appearance of the default profile. With explicit
  permission for apply, reset and restoration, set `SHEEP_QA_LIVE_SKIN=1`
  for the run and select either ID. Stop if the original appearance cannot be
  verified. Keep recovery material inside the guest.

### Guest accessibility controls

Run `build/qa/venv/bin/python -B qa/run.py --authorize-ax` once before testing
signed-in scenarios and again if the helper signature changes. Enable **SheepAX** under
Privacy & Security → Accessibility in the visible guest. This command starts
no launcher or test. The guest closes when the helper confirms trust or the
authorization wait expires. Do not grant host access or change the TCC database.
The signed-in package includes a locally compiled, ad-hoc signed LSUIElement
app. The runner starts it through LaunchServices in the guest. A normal query
checks trust without prompting. No network listener is installed.

Use stable IDs in Sheep. Query the focused window of the exact launcher, scope
actions to a dialog, and wait for the resulting state. For example, after
opening Create Shortcut on the tagged instance, use the following Python.

```python
dialog = ui.ax("sheep").within("shortcut-dialog")
dialog.get_by_id("shortcut-quick-play-server").click()
dialog.get_by_id("shortcut-quick-play-server").expect_checked()
dialog.get_by_id("shortcut-server-address").fill("example.invalid")
dialog.get_by_id("shortcut-submit").click()
dialog.get_by_id("shortcut-created").wait_until_visible()
```

The helper re-resolves controls while waiting and refuses ambiguous matches.
It never retries a dispatched press. Use `get_by_role("AXButton", name="OK")`
or `get_by_name(...)` with known synthetic or static labels only. Use
`inspect()` for role and action support, `tree()` for depth, role, presence
of an ID and allowlisted actions. Neither returns labels, IDs or field values.
Use `expect_selected()`, `expect_checked()`, `wait_until_actionable()` and
`focus()` where the platform exposes the corresponding state or action.

### ZIP and HTTPS imports

Run the combined Import page and the standalone commands together when
changing shared archive handling.

```sh
build/qa/venv/bin/python -B qa/run.py --record \
    --scenario modpacks.import_page --scenario modpacks.local_instance_zip_import \
    --scenario modpacks.mixed_zip_import \
    --scenario modpacks.local_mrpack_import --scenario modpacks.local_curseforge_import \
    --scenario modpacks.modrinth_trust_prompt --scenario modpacks.remote_import \
    --scenario modpacks.local_technic_import --scenario modpacks.import_quit \
    --scenario modpacks.duplicate_import_quit
```

Cancel extraction after browsing for an archive and after entering its path
in the command palette and the Create Instance window. The QA engine pauses
after writing the first file. Verify the staged file, progress and Cancel
action. Check that Cancel becomes disabled while cancellation is pending.
Release the worker, check the restored draft and compare the original inputs,
library and staging directories.

For loopback downloads, check the pending card, scoped status and absence
of the creation dialog on separate connections. Each accessibility query
scans the full window. Require each connection to stay open from the first
client bytes through the query. After each server disconnect, check the
error, retained name and unchanged library. Retry on a fresh connection and
press Cancel. The client must disconnect before the TLS timeout. Verify the
cancellation message and retry with local packs and a public Modrinth
download, then check files after restart.
Use keyboard navigation for the native file chooser. The source
field accepts accessibility input and hides its value from readback.

For `modpacks.duplicate_import_quit`, leave the choice between updating
and creating a separate instance unanswered. The pack sheet allows Quit
so the engine can cancel the import and remove the staged files.
Request Quit through AppKit
and repeat from the application menu. The native menu uses a visual check.
After each exit and restart, verify lock release, the shutdown log marker,
the original instance and its contents, both source archives and the absence
of a second instance or pending extraction.

Use `modpacks.export_debug_profile` to check a separate choice for
`debug-profile.json`. Compare the default ZIP, the explicitly selected
file and the reimported settings. Leave unrelated backup files out.

Run `modpacks.export_quit` with the instance export cases. Wait for the
temporary ZIP to contain a tagged source file. Replace it and check that
Sheep reports the conflict, preserves the replacement and publishes nothing.
Retry with a fresh temporary ZIP, then request Quit before publication.
Verify that neither the pending nor the destination ZIP remains after exit
and restart, and compare the source configuration, profile and game files.

`modpacks.managed_quit` exits Sheep with a replacement staged at the local
changes prompt. It compares the original instance, saves and staged directories
before and after restarting, alongside `modpacks.managed_override_conflicts`.

### Public archive compatibility

Run `build/qa/venv/bin/python -B qa/run.py --record --scenario modpacks.real_archive_import`
to exercise real local files through Create Instance. This opt-in check reads
only the named files below from the ignored `build/qa/archive-samples/` directory.
Review public inputs for personal files, links and unexpected content first.
The runner shares copies read-only. It never launches the imported games.
When the identical MRPACK triggers the duplicate prompt, verify the previous
ZIP instance by name, choose **Create Separate Instance** and recheck the
original instance, its configuration, index and installed files after restart.

| Local filename | Public sample |
| --- | --- |
| `curseforge.zip` | [CABIN 2.1.9](https://github.com/ThePansmith/CABIN/releases/tag/2.1.9) offline CurseForge archive |
| `modrinth.mrpack` | [Simply Optimized 1.21.1-6.0](https://cdn.modrinth.com/data/BYfVnHa7/versions/12lXTVh0/Simply%20Optimized-1.21.1-6.0.mrpack) |
| `modrinth.zip` | Byte-identical copy of that client pack for the ZIP extension check |
| `modrinth-server.zip` | [Re-Console server files](https://cdn.modrinth.com/data/g9O0WaGR/versions/cTx3sf9T/re-console-serverfiles.zip) without client metadata, expected rejection |
| `prism.zip` | [Beyond Adventures 1.7.1](https://github.com/MinecraftLabs/beyond-adventures-modpack/releases/tag/v1.7.1) Prism distribution |
| `multimc.zip` | [Fabulously Optimized 6.3.0](https://github.com/Fabulously-Optimized/fabulously-optimized/releases/tag/v6.3.0) auto-update instance |
| `polymc.zip` | [Steve & Soundless’ Tech Modpack 0.3.0](https://github.com/Steveplays28/steve-soundless-tech-modpack-minecraft/releases/tag/0.3.0) shared MultiMC/PolyMC distribution |
| `technic.zip` | [Sodium 1.21 + Minimap](https://www.technicpack.net/modpack/sodium-121-minimap.1992249) with native Technic version metadata |

Read each outcome separately. The three launcher distributions use Packwiz.
Check the host and the HTTP warning for the PolyMC sample. Inspect the
approved command and bootstrap bytes in the disposable copy after restart.
Also check cancellation and import without setup. Keep this inspection
scenario free of game and installer launches. Missing samples block verification.

### Live archive checks

When the shared import task changes, include `modpacks.export_instance_zip`
and the four provider round trips in the same run as the import scenarios.
Use `modpacks.modrinth_archive_roundtrip`, `modpacks.atlauncher_archive_roundtrip`,
`modpacks.ftb_archive_roundtrip` and `modpacks.technic_archive_roundtrip`.

The provider round trips install public packs in tagged disposable instances.
If Sheep finds an existing Modrinth project, choose Create Separate Instance.
Review optional mods separately. Select the disposable pack’s options, debug
display settings and saves when present. Compare every game file after
export, reimport and restart without launching Minecraft.
Use FTB Unstable 1.20 Fabric for the current FTB catalog case. Include
`modpacks.ftb_install` and `modpacks.ftb_empty_file` with the round trip.
The release must supply datapacks, resources, FancyMenu data and an empty
`mods/.gitkeep`. Verify its empty digest across all three copies. A pack
that lacks these inputs cannot verify this case.

If Sheep fails to quit, the runner can leave the tagged files in
the guest. Report the failed shutdown and incomplete cleanup. Confirm Sheep
has stopped and verify ownership of the fixtures before removing anything.

### Launching imported clients

Only select these scenarios when the user requests real client launches.
They execute third-party code with the guest's signed-in session. Review
the archives and pack sources first. Local launch cases check the archive
SHA-256 before import. Keep these cases out of ordinary inspection runs.
Use the trusted software GLFW build described below for Tart.

```sh
SHEEP_QA_SOFTWARE_GL=1 build/qa/venv/bin/python -B qa/run.py --record \
    --scenario modpacks.launch_import_modrinthpack
```

List the other cases with `python3 -B qa/run.py --list | grep modpacks.launch_`.
Each case imports a new disposable instance, checks it after restart and
starts it through Sheep. The provider reimport cases launch only the copy.
Select `modpacks.launch_compare_technic` explicitly to launch the original
and the ZIP copy from the same install. Check the copy's file digest again
before its launch. Record each outcome separately and stop on account,
rate-limit, preflight or cleanup errors.
Prism and MultiMC use the approved HTTPS Packwiz commands. Verify the setup
manifest, saved components and fresh client log. Stop on an unreviewed
Prism loader change. The separate Prism skip case and the HTTP-only
PolyMC sample launch bundled files alone.
The offline CurseForge case leaves unresolved dependencies alone. A title
screen in those cases does not verify the publisher’s complete mod list.
The server ZIP has no client to launch. Keep all cases out of worlds and
multiplayer servers. Stop on unavailable sign-in or rate limits.

The game checks disable first-run accessibility onboarding in the disposable
copy after comparing its original files. They use the guest Java 17 runtime
for compatible versions. Other releases use automatic Java selection and
download in a tagged directory. Verify that the launcher and client stopped
before removing that directory and restoring the original settings. The
original MultiMC check must accept the Packwiz update and reach the menu
in one launch. After quitting Sheep, check that both the saved profile and
the fresh game log show Fabric 0.19.3. The separate
`modpacks.launch_import_multimc_current_fabric` check applies Fabric 0.19.3
to a fresh copy to match the reviewed live index. This result cannot establish
that the archived loader or automatic update worked.

Check the fresh Java process, signed-in player, title controls and Sheep's
Running state together. Recognize the title and Quit Game in memory. When
a custom menu shows Singleplayer, Multiplayer and Options or Mods together
without a recognizable Quit Game control, use Sheep's Stop Game confirmation
on the selected test instance. If a verified title ignores visual Quit Game,
request normal macOS Quit only for the unique Java process owning both
the fixture log and game directory. Report this fallback separately.
Verify the shutdown log, released process and
library return. Report partial launches and the exit method separately.

### Sheep-only account chooser

The following three scenarios require authorization to temporarily clear and
restore the default via Sheep's own UI. They are excluded from general runs.

```sh
SHEEP_QA_SOFTWARE_GL=1 build/qa/venv/bin/python -B qa/run.py --record \
    --scenario accounts.clear_default --scenario accounts.choose_once
SHEEP_QA_SOFTWARE_GL=1 build/qa/venv/bin/python -B qa/run.py --record \
    --scenario accounts.pick_at_launch
```

Use separate VM boots for the two game launches to isolate shutdown checks.
All tests check the recovery path before clearing the default. A salted
comparison digest in the disposable guest fixture identifies the original
profile even if row order changes. The tests check Ask Each Time in the account
manager and quick switch menu. The first checks cancellation and the instance
pin bypass. The other two check one-time and remembered launches with actual
game players. All verify recovery in a finally block. No profile names or
identifiers leave the guest.

### Instance shortcuts

| Case under `instance_management` | Required observations |
| --- | --- |
| `shortcut` | Desktop app, icon, executable and registration. Sheep must reject stale IDs on cold and warm startup and reach JVM validation after a rename. |
| `shortcut_duplicate_roots` | Create a shortcut with distinct IDs, then duplicate the registration in a second folder. Check refusal to open, create or remove a shared shortcut and compare both instances and the original bundle after restart. |
| `shortcut_destinations` | Cancel the folder chooser, protect an occupied filename and verify both a custom folder and Applications shortcut after restart. |
| `shortcut_target` | The generated shortcut contains the synthetic server address. The runner never connects to it. |
| `shortcut_options` | The explicitly selected primary profile matches the generated shortcut. |
| `shortcut_delete` | Cancel preserves the instance and its shortcuts. Confirm removes the instance and registered app while Seed, a moved shortcut and an unrelated file survive restart. Repeat with a replacement at a registered path during cleanup. Verify the warning, its dismissal and both surviving copies after restart. |
| `shortcut_launch` | The saved command starts the real client, shows the title screen with the expected player, and exits through Quit Game. |
| `shortcut_world` | Create and save New World through Minecraft. A separate world shortcut must enter the save directly, hold its session lock and release it after Save and Quit. |
| `shortcut_secondary` | Sheep must pin and run the other enrolled profile while keeping the original default. |

The three live client scenarios use a clean, tagged Minecraft 1.20.1 instance
and a Java 17 runtime assembled by the host's Homebrew JDK. The VM needs
network access for vanilla metadata, dependencies and account refresh. Allow
up to ten minutes per client for first startup. The world case launches twice.
The runner compares the player from a fresh game log inside the guest. It
never returns player names, identifiers or log contents. The runner invokes
the saved Run.command with QA runtime paths. Finder activation is unverified.
For the default shortcut, locate Quit Game inside the tagged Java window.
Check the pointer position and the window under it. If AppKit returns no
window, require the frontmost visible game frame at that point and report
the bounds fallback. Check that the game records shutdown and releases
its log and working directory after the click.
A macOS Quit request can clean up the client but cannot verify the button.
Only remove tagged fixtures and matching bundles.

The stock Minecraft client can stop at GLFW error 65545 when Tart offers
only software OpenGL. Report this result separately. For a software-rendered
run, set `SHEEP_QA_SOFTWARE_GL=1` on the same signed-in runner command.
This requires the trusted local `build/qa/glfw-soft/src/libglfw.3.5.dylib`
build with the accelerated pixel format requirement removed. The fixture
sets Sheep's native GLFW override only on the disposable game instance.
The launcher builds, account preferences and global library settings are unchanged.

Use the official
GLFW 3.5.1 source archive from GitHub's refs/tags/3.5.1.tar.gz, verified against
Homebrew SHA-256 `5234f4f29473e9a06bc7847d8371858dd135d38466eeeaa652fdc9f8f9ff0c20`.
In the extracted QA copy under `build/qa/glfw-3.5.1`, remove only
`ADD_ATTRIB(NSOpenGLPFAAccelerated);` from `src/nsgl_context.m`. Then build locally.

```sh
cmake -S build/qa/glfw-3.5.1 -B build/qa/glfw-soft -G Ninja \
  -DBUILD_SHARED_LIBS=ON -DGLFW_BUILD_EXAMPLES=OFF -DGLFW_BUILD_TESTS=OFF \
  -DGLFW_BUILD_DOCS=OFF -DCMAKE_BUILD_TYPE=Release
cmake --build build/qa/glfw-soft
```

The copy scenarios create a tagged synthetic instance with a small world,
mod and config, packs, screenshots, preferences, server data and playtime.
The tester checks the new instance's configuration and file identities after
shutdown and writes only to a disposable copied save once it proves the
source has a separate file. The fixture removes its own tagged data after
each case. Sheep protects saves by default. Clone checks verify independent
data after copying and cannot measure physical disk block sharing.

In `instance_management.copy_link`, check that Sheep keeps top-level
directories local to the copy. This preserves the previous Sheep behavior
with a link depth of one. The pinned Prism source uses zero for shallow
links. Confirm that the copy links the existing export and patch files
and shares the game’s populated mods directory. Check the exports directory
itself before unlinking the copied ZIP. The original ZIP must survive and
a new file created in the copy must stay out of the source.

### Profiler launch

Select `launching.profiler`, `launching.profiler_cancel` and
`launching.profiler_failure` on the updated host build. These signed-in
cases use a disposable Minecraft 1.20.1 instance and guest-local profiler
stand-ins. They check the exact command arguments against the live bootstrap
JVM, the pause before Minecraft starts, cleanup after cancelling or receiving a
helper error, and the saved instance selection across restarts. The VisualVM
case continues to the real Minecraft title screen and checks that the optional
disable setting persisted. The cases verify the launch protocol and user
confirmation. Actual attachment and profiler data collection need the vendor
applications. The same software-rendered GLFW option applies to the title
screen.

#### Vendor verification on macOS (2026-12-15)

- **VisualVM 2.2.2 passed in Tart.** The profiler connected to the suspended
  JVM and stayed connected as that JVM loaded a disposable world. Live thread
  counts, CPU samples and heap data changed during play. Save and Quit released
  the world lock, and exiting Minecraft closed the connection.
- **JProfiler remains untested on native macOS.** In the Apple silicon Tart
  guest, attaching JProfiler 16.3.1 crashed the Java 17 game process with
  `SIGILL` in `libjprofilerti.jnilib`. The same crash occurred on an isolated
  Java 17 process with JProfiler 16.3.1 and 16.1. Live sampling and cancellation
  with an attached JProfiler client remain unverified. The passing automated
  cancellation case uses a stand-in.

## Theme color checks

Run `launcher_settings.theme_zip_import` with `theme_controls`,
`application_theme` and `icon_theme` in the same area after a change to theme
archives. Use synthetic color and icon packs. Check selection and extracted
bytes before and after restart. Cancel the native import panel in both galleries.

Run `python3 -B qa/theme_audit.py` to check for unreferenced registered colors and literal colors in workspace controls. The check excludes the theme definitions, native window artwork, picker swatches and fixed illustrations. It checks source references and cannot establish runtime visibility.

For local render comparisons, run `python3 -B qa/theme_audit.py --compare BEFORE AFTER` with Pillow installed. Both folders should contain a folder for each built-in theme named after its lowercase display name with spaces replaced by hyphens. Each contains `library.png`, `appearance.png`, `tabs.png`, `palette.png` and `dialog.png` captured with identical synthetic data and geometry. The check compares every RGBA channel. Keep local captures outside Git.

Check compact theme overrides against the final component backgrounds. A
four-color theme inherits the rest of its palette at runtime. Saving it
should keep explicit choices separate from inherited colors. A component
override in v2 affects only that component. Check the foreground after
changing the fill, including hover and pressed states. An explicit foreground
should survive those changes.

For visual comparisons, the Rex presets use sampled workspace and Settings
surfaces alongside the design tokens. Petal Paper, Iris Mist and Plum Dusk
retain their Sheep palettes. Compare Catppuccin against the
[upstream palette](https://catppuccin.com/palette/). Its selection blends
Overlay 2 at 25% over Base. Latte uses white on Blue for contrast. The
wallpaper illustrations stay fixed while the miniature windows reflect the
selected light and dark palettes.
