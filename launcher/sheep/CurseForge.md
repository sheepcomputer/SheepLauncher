# Local CurseForge archives

Sheep Launcher supports offline import and export of local CurseForge ZIPs.
The app has no online CurseForge catalog, file resolver or provider API.

On [import](../minecraft-workspace/engine/src/archive/import.rs), Sheep reads
the v1 manifest, sets up the Minecraft and loader versions and unpacks the
overrides. If the manifest lists files, Sheep saves those references in
`curseforge-files.json` and warns the user to install the missing files.

On [export](../minecraft-workspace/engine/src/archive/export.rs), Sheep creates
a manifest and bundles selected files in the overrides folder. Users can
choose whether to include the original file references.

The C++ files in this directory are retained for the existing C++ test
target. The Sheep app and its Rust engine do not link them.
