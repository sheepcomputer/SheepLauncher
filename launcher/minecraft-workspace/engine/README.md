# Sheep engine

The macOS app links this crate directly. [The workspace](../src/workspace/sheep.rs)
owns an [`Engine`](src/lib.rs) for the selected Sheep data directory. Cloning
the handle shares its account store, instance locks, file watcher and active
jobs. The GUI uses the name `Backend` for this same type.

## Following a request

1. [Startup](../src/backend.rs) resolves the Sheep data directory. A
   [second invocation](../src/backend/shortcut.rs) forwards its open request
   to the window that owns that directory. This is the only reason a CLI
   invocation needs to contact another launcher process.
2. The owner calls `Engine::open`, loads account summaries and discovers the
   library. [Account storage](src/accounts/store.rs) and authentication stay
   in the engine. The UI receives profile summaries and sign-in progress.
3. For a one-shot operation, the GUI passes a Rust method and typed arguments
   to `Engine::run` and awaits the result. `Engine::queue` starts work immediately
   and returns a receiver. Operations with ordering or cancellation requirements
   have dedicated entry points such as `queue_account_edit` and `queue_launch`.
4. The workspace handles [events](src/events.rs) for library changes, imports
   and launches. A launch receipt means that Sheep accepted a request. Wait
   for `Started` or `Exited` to learn what happened. Prompt responses carry
   both the launch ID and the prompt ID.
5. On quit, `shutdown` stops accepting work, drains queued account edits,
   requests cancellation, waits for staging cleanup and releases the watcher.

## Where state lives

| Workflow | Code | What to preserve |
| --- | --- | --- |
| Existing libraries | [Settings](src/storage.rs), [Qt values](src/storage/qsettings.rs), [macOS bookmarks](src/storage/bookmarks.rs) | Keep unknown fields, typed lists and binary values intact when editing settings. |
| Instance editing | [Library](src/library.rs), [document revisions](src/storage/documents.rs) | Bind edits to the selected ID, path, UUID and directory identity. Recheck the target before publishing a change. |
| Local file saves | [Mod lists](src/content/resources/export.rs), [skins](src/skins/directory.rs), [instance exports](src/archive/export.rs) | Keep the original file open during a save. Check both the directory and the file before publication. Remove only staging files the operation still owns. |
| Local resources | [Batch import](src/content/files/publication.rs), [staging](src/content/files/publication/work.rs), [installed files](src/content/resources.rs) | Check both enabled and disabled names. Keep a replacement file when a later part of a batch fails. |
| Resource updates | [Version selection](src/downloads/browse.rs), [installation](src/downloads/install.rs) | Recheck the chosen archive and its Packwiz index after downloading. Keep the original file name and an instance-local backup. |
| ZIP contents | [Entry reader](src/zip_entry.rs) | Use the shared reader when opening entries. It checks decoder memory, length and checksum. The caller still limits the total extracted size and validates destination paths. |
| Import and updates | [Archives](src/archive.rs), [providers](src/packs.rs), [components](src/versions.rs) | Keep selections and approval prompts tied to the source that was reviewed. Stage files before publishing them. |
| Version changes | [Component resolution](src/metadata/profile.rs), [catalogs](src/metadata.rs), [overrides](src/versions/revision.rs) | Match stock components to the new Minecraft version. Prefer a compatible recommendation, then a release. Recheck the profile and overrides after fetching metadata and before saving. |
| Game startup | [Launch](src/launch.rs), [preparation](src/launch/prepare.rs), [Java](src/runtime/java.rs), [process](src/launch/process.rs) | Keep the instance lock during the session. Run one JVM per game and route output to its [console](../src/launch/console.rs). |
| Multiplayer environments | [Definitions](src/environments.rs), [player copies](src/launch/player.rs), [source folders](src/library.rs) | Launch from an available folder even when a secondary folder is offline. Reject duplicate source IDs before creating or reopening a player copy. Keep full folder checks for shortcuts and operations that change other instances. |
| World and server files | [Worlds](src/content/worlds.rs), [servers](src/content/servers.rs), [NBT](src/nbt.rs) | Preserve unrelated tags and reject edits that would produce an unreadable file. |

## Launch and exit events

`Started` identifies a running client. Its PID lets the workspace arrange
the game window and route focus. A wrapper can close stdin and exit before
there is a client to identify. In that case `Exited` carries the outcome
without a preceding `Started`. Restore the library pane that the launch
temporarily replaced. A profiler requires a Java process, so an early wrapper
exit fails a profiled launch. Use the final status and any error together.
For example, a zero process exit can be followed by a failed post-exit command.

The [workspace](../src/workspace.rs) applies the quit preference from
`Exited` only after a clean finish and checks for other sessions and pending
work. [Launch diagnostics](src/launch/diagnostics.rs) use templates for game
arguments. Keep resolved credentials, environment values and join targets
out of the summary.

## Library refreshes

[Listing](src/library/listing.rs) reads valid group memberships even when
other entries are malformed. Keep the stricter [group checks](src/library/groups.rs)
on writes so a refresh cannot silently replace a damaged document. While
recording game time, each refresh adds elapsed seconds to the displayed
total. Only the finishing launch writes those seconds to the instance.

[Saved server checks](src/content/servers.rs) resolve the endpoint locally.
[Proxy selection](src/proxy.rs) skips loopback. A failed HTTP or SOCKS5
[tunnel](src/content/servers/tunnel.rs) ends the check without retrying
the server directly.

## Editing installed mods

Use the declared mod ID to find dependents. An older disabled copy and a
newer enabled copy can have different file names and the same ID. Either
copy should show the same dependent mods when the user removes it. Keep
files with no declared ID separate.

For a required mod, prefer an enabled copy. Match requirements from an
update index by provider and project. If the manifest and the index name
the same mod and all copies are disabled, offer the matching project.
Check each file once when walking a dependency chain, even if two paths
lead to it. **Only Selected** leaves all other files unchanged.

## Editing Minecraft data

When reading NBT, expand the containers the editor needs. For example,
the world editor reads the world name and seed, while the server editor
needs the list and its individual entries. Validate other nested lists and
compounds with an explicit stack and retain their original bytes. This
lets a rename preserve a mod’s data even when one list has hundreds of
thousands of elements.

Sheep limits each document to 16 MiB, including the uncompressed contents
of a world file. The reader allows up to 1,024 levels in preserved data.
The editable tree is limited to 250,000 tags and 64 levels. The reader
also limits the number of keys it tracks at once in preserved compounds
to 250,000. Validate the size of the result before replacing a file.

## Checking changes

Use the [macOS build instructions](../../../README.md#build-and-run-on-macos)
to prepare the toolchain. For a focused Rust test run from this directory,
use a module filter such as `cargo test --locked -p sheep-engine storage::`.
For the [desktop checks](../../../qa/README.md), build with
`qa/build-sheep.sh` from the repository root and select the affected signed-in
scenarios. The `qa-fixtures` feature is reserved for test builds.
