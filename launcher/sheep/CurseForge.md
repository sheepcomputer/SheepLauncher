# CurseForge backend

The private JSON-RPC socket exposes CurseForge after the normal `hello` handshake.
The service uses the launcher's existing CurseForge key configuration
(`FlameKeyOverride` or the build key). The key is never returned to the caller
or attached to artifact downloads. No request is made at startup.

## Catalog and file selection

Call `curseforge.capabilities` first. The `available` flag indicates whether a
key is configured. The `sections` list contains `modpacks`, `mods`, `resourcepacks`,
`shaderpacks` and `datapacks`. The default section is `modpacks`. Project and
version IDs are positive decimal strings. A version ID is a CurseForge file ID.

| Method | Parameters | Result |
| --- | --- | --- |
| `curseforge.categories` | `section` | `categories` |
| `curseforge.search` | `section`, optional `query`, `sort`, `categoryId`, `gameVersion`, `loader`, `offset` | `projects`, optional `next` |
| `curseforge.project` | `section`, `projectId` | `project` with summary and links |
| `curseforge.description` | `section`, `projectId` | Plain-text `description` |
| `curseforge.versions` | `section`, `projectId`, optional `gameVersion`, `loader`, `offset` | `versions`, optional `next` |
| `curseforge.file` | `section`, `projectId`, `versionId` | `file` with dependencies, release type, size and availability |

Use `next` as the next offset. Pages contain up to 50 results. Sort values are
`featured`, `popularity`, `updated`, `name`, `author` and `downloads`. Loader
values are `forge`, `fabric`, `quilt` and `neoforge`.

## Downloads and installation

`curseforge.download` accepts the same identifiers as `curseforge.file`. It
returns a verified temporary `path` and `operationId`. The path is valid until
`curseforge.release` with that ID or backend shutdown. To cancel an active
request, supply an `operationId` when starting it and call `curseforge.cancel`
with the same ID. During modpack extraction and dependency downloads, use
`instances.importStatus` and `instances.cancelImport` with that ID.

`curseforge.install` accepts the same identifiers plus an `instanceId` for a
resource, and optionally `world` for a data pack. The backend checks the
instance's game version and mod loader before publishing. A standalone install
adds one file. The caller can request dependency metadata and select additional
files separately.

For a modpack, pass `trust: true` after explicit confirmation. Optional creation
fields are `name`, `group`, `icon` and `creationRoot`. Sheep stages the archive
and resolves required manifest entries before committing the instance. Optional
entries stay in the reference list. A blocked or failed required file stops
the install. A blocked top-level file returns `status: "blocked"` and its file
metadata. No fallback download URL is guessed.

The existing `packs.catalog`, `packs.filterOptions`, `instances.downloads`,
`instances.downloads.update` and `instances.create` routes also accept explicit
`provider: "curseforge"` or `"flame"`. For resources use `action: "install"`
on the update route. These routes use the same CurseForge response shapes.
Managed pack updates, automatic resource updates and manual blocked-file
recovery are outside this interface.
