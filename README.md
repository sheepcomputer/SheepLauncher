# SheepLauncher

SheepLauncher is a Minecraft Java Edition launcher for macOS. You can run two instances side by side in one window, move between them with keyboard shortcuts, and keep other instances open in tabs. Each game runs in its own JVM.

Choose **Accounts → Manage Accounts → Add Account** to open the Microsoft sign-in window. Scan the QR code or enter the displayed code on Microsoft's device sign-in page. The copy icon beside the code puts it on the clipboard. Click **Microsoft** below the code to sign in through your browser without entering a code. Use the Accounts menu to switch profiles. Skin and cape previews are local and leave your online appearance unchanged.

SheepLauncher is an independent fork of [Prism Launcher](https://prismlauncher.org/). The Prism Launcher project is unaffiliated with SheepLauncher and does not endorse it.

## Using the workspace

To play the demo once, right-click a supported instance, choose **Launch Demo** (⌘⌥O), and enter a player name. This leaves your default and per-instance account selections unchanged.

In **Launcher Settings → Minecraft → Resource Management**, set frame rate ceilings for active, visible inactive, and hidden games. The defaults keep the active game's own limit, cap visible background games at 30 FPS and hidden games at 5 FPS, and mute background audio. These global settings apply live to embedded games across Minecraft versions and mod loaders. Active FPS of 0 preserves Minecraft’s own limit. Sheep paces OpenGL and Metal presentations and pauses background audio on OpenAL devices supporting `ALC_SOFT_pause_device`. Mods that use separate rendering or audio systems can behave differently.

Right-click an empty area of the instance pane and choose **New Instance** to create a vanilla instance or **New Group** to organize instances. To play side by side, launch one instance, press `⌘D` to split the pane, then launch a different instance in the new pane.

| Action | Default shortcut |
| --- | --- |
| Open the command palette | `⌘⇧P` |
| Open a new tab | `⌘T` |
| Split right or down | `⌘D` or `⌘⇧D` |
| Focus an adjacent pane | `⌥⌘` + arrow key |
| Zoom or restore a pane | `⌘⇧Return` |
| Open settings | `⌘,` |

You can group and copy instances, set memory limits, edit notes, open saved worlds, and watch the live console. Use the instance editor to manage installed mods and screenshots. Browse Modrinth, ATLauncher, FTB and Technic packs from Create Instance.

## Testing with multiple players

Open **Launcher Settings → Environments** to manage or import environments. To create one in a specific group, open the group’s three-dot menu and choose **Add Environment**. **New Environment** on the Library background creates one in Ungrouped.

Use **General** to accept or edit the suggested name, choose or create a group, pick an icon and select a layout. Use **Accounts** to choose instances and preview each enabled account’s pane. Player names label panes in Sheep. The game uses the name on the selected account. Choose **Create Environment** to return to the Library with the new card selected. Sheep expands its group if needed. Choose **Cancel** to discard the draft. Valid edits to saved environments save automatically.

Look for the workflow icon before the environment name in the Library. Double-click to launch the enabled players together, or drag the card to another group. Right-click to launch, edit, rename, duplicate, export, or delete it. **Edit Environment** opens **Overview** in Launcher Settings, where you can review the layout, account assignments and each player’s Quick Play destination, launch the environment or return to running games.

- Configure each player’s destination under **Edit Instance → Minecraft → Quick Play**. Launches and restarts read the source instance’s current settings. Choose distinct eligible accounts for simultaneous server connections. Other players can share a profile with the server player when they use a local world or leave Quick Play off. A local world must exist in the player’s private copy.
- Open the **Command Palette** and search for **environment** to restore the layout, add a temporary player, retry failed clients, restart all clients, or stop the environment. Save game progress before confirming a stop or restart.

On first launch, each player gets a private copy of the selected instance under `.environment-players` in the Sheep data directory. Later runs reuse that copy. Changes to the original game files do not update existing copies. Large instances can take time and disk space to copy. Instances with symbolic links are unsupported. Deleting a definition keeps the player files.

**Export** saves the definition as JSON without account choices, game files or credentials. It includes player labels. Review them before sharing. Older definitions still open, and Sheep ignores their server overrides. **Import** opens an editable copy with new player identifiers. Check the local instances and accounts. Choose **Import** to keep the unchanged copy, or edit it to save automatically.

## Opening Sheep from the command line

Opening Sheep again brings the existing window forward. Each data directory has its own launcher, and you can still play multiple games in one window. Use `--dir PATH` to select a different Sheep data directory.

Run the executable inside the app bundle, for example `/Applications/SheepLauncher.app/Contents/MacOS/SheepLauncher`, with any of these arguments.

- `--launch MyInstance` launches by instance folder ID. Add `--profile Alex` for an exact saved profile name or `--offline Guest_1` for a temporary name. Add `--world MyWorld` or `--server localhost`. The server takes priority if both are given.
- `--import "My Pack.zip"` opens the import dialog. You can also pass files or direct HTTPS archive links as positional arguments. Sheep offers imports one at a time for review. A Modrinth modpack link opens a catalog search.

Use separate commands for launching and importing. Sheep forwards requests to the running launcher. A successful handoff means Sheep received the request. Check the launcher for the result.

## Launching offline and managing accounts

For one session, select an instance and choose **Launch Offline**. Enter a player name with 3–16 letters (A–Z or a–z), digits or underscores. Sheep uses the selected profile’s UUID and discards the temporary name when the session ends. You need a saved account that owns Minecraft Java Edition and the game files already installed. To play again, quit the game and choose **Launch Offline** again.

If Sheep can’t find an eligible account at launch, choose **Sign In**. If the saved session has expired, choose **Reauthenticate** and sign in with the same Microsoft account. Launch the instance again after sign-in. Cancelling the prompt leaves the game closed.

Once you sign in with a Microsoft account that owns Minecraft Java Edition, choose **Accounts → Manage Accounts → Add Offline Profile**. Enter a 3–16 character name using A–Z, a–z, 0–9 or underscores and press Return. Creating a profile keeps your current default. Select the new profile from Accounts to use it for offline play.

To manage skins, select a Microsoft profile in **Manage Accounts** and open **Skins**. Use **Import Skin** for a 64×64 or 64×32 PNG, **URL** for a direct HTTPS image link, or **Player** for a Minecraft username. Select a saved skin to rename it or permanently delete its local file. Sheep protects skins in use by saved profiles.

Choose Classic or Slim and preview the result before choosing **Apply**. **Reset skin** restores the default Minecraft skin. Both actions ask for confirmation before changing the online profile and keep your cape.

## Import and export instances

To copy a pack you already play in the **FTB App**, close the game and choose **New Instance → FTB App**. Sheep looks for installed packs in the folder configured by the FTB App. If a pack is missing, browse to the folder containing the individual instance folders. Sheep remembers that location.

Search by pack name or sort by Minecraft version or name. Select a pack, edit its name or group if desired, then choose **Import Instance**. Sheep creates an independent copy in its primary instances folder, including saves, mods, playtime and available artwork. It records the Minecraft and supported loader versions for launch. Changes to the copy stay in Sheep.

Only import installations you trust. Mods and Java arguments can affect what runs at launch. Sheep warns when it skips unsupported Java arguments or cannot identify the specified loader. Check the instance settings before launching if you see a warning. Imports containing file links or special files are rejected. FTB Legacy packs and private codes are unsupported.

Choose **New Instance → Import** to browse for a Prism, MultiMC, PolyMC, Technic or CurseForge ZIP, or a Modrinth client pack (`.mrpack` or `.zip`). You can also paste an absolute file path, a local `file://` URL or a direct HTTPS download link. Sheep suggests a name from the filename. Edit the name or choose a group, then select **Import Instance**. Only import files from sources you trust. Mods can run code when you launch the game.

HTTPS downloads must be direct links up to 2 GiB without redirects. You can cancel during download and while Sheep extracts the archive. If an import fails, correct the path or link and retry.

You can also drop a supported archive or a direct HTTPS link onto the instance library. Sheep opens multiple dropped items in order. Confirm or close each import to move to the next item. Drop a Modrinth project link such as `modrinth://modpack/fabulously-optimized` onto the library to review the project and choose a version. If macOS uses Sheep for `modrinth://` links, opening one in a browser brings up the same project.

CurseForge imports require a local ZIP. For v1 archives, Sheep installs the Minecraft and loader profile and bundled overrides. Sheep does not fetch CurseForge files. If the manifest lists dependencies, open **Instance Folder** and review `curseforge-files.json`. Install required files manually before playing. The list records the original project IDs, file IDs and required flags. It does not track subsequent changes.

Instance ZIPs transfer standard Minecraft and loader versions and the selected game files. Imported instances have a new identity and are independent of the original provider’s update service. Sheep skips server lists, screenshots, custom icons and folders outside the supported categories. Instances with custom launcher components are unsupported. Keep the original if you need a complete backup.

Some local instance ZIPs include a Packwiz installer. Sheep shows the pack host and asks before enabling the installer. Approval lets the bundled JAR run before each game launch and download files. Only approve archives and hosts you trust. Plain HTTP lets others alter those downloads in transit. You can skip setup to keep the included files, but the pack may be incomplete. Sheep discards other imported launch commands.

To share an instance, stop the game, select the instance and choose **Export Instance…**. Choose Instance ZIP, Modrinth (`.mrpack`) or CurseForge ZIP. Select categories, then optionally choose individual files within them. File preview supports up to 5,000 files. Save to a new file outside the instance folder.

Modrinth and CurseForge exports bundle selected files directly as overrides, including mod JARs. Review private information and redistribution permissions before sharing. Sheep does not look up hosted versions. To reimport a Modrinth archive with bundled mods, open it from disk and confirm that you trust its source. For CurseForge you can include the original references from `curseforge-files.json`. In that case, deselect any corresponding local copies to avoid duplicates.

- Sheep includes mods, mod configuration and scripts, resource packs, shader packs, and modpack data by default. **Modpack data** includes recipes and other data packs in `datapacks`, menu assets in `fancymenu_data`, and files in `resources` and `asm`. **Mods** also includes `bin/modpack.jar` and `bin/version.json` when present.
- Select **Game options** to include `options.txt` or **World saves** to include your worlds. Both are off by default.

### Create a theme

1. In **Settings → Appearance**, click **New** beside Light Mode or Dark Mode. To start with an existing preset, choose it and click **Edit Theme**.
2. Name the theme. In **Basic**, choose the background, surface, text and accent. Click a swatch or enter a hex color. Sheep derives the other colors and warns when common text and background pairs have low contrast.
3. Turn on **Live Preview** to try the colors across the launcher. **Cancel** discards the draft and restores the previous appearance. Save to keep it. Editing a built-in preset creates a copy.

**Advanced** changes shared colors such as hover fills, borders, status messages and console colors. **Component Overrides** changes a single element, such as the active tab. **Reset** removes an override and shows the inherited value. Sheep applies the full palette automatically in both light and dark modes. The **Colors** checkbox in the console controls whether log output uses those colors.

### Share a theme

Use **More → Export Theme** and import the ZIP from the corresponding Settings page. Use **Appearance** for color themes and **Icon Themes** for icon packs. Put one theme folder in each ZIP.

- New color themes use `sheep-theme-v2`. The [Midnight example](launcher/minecraft-workspace/examples/themes/Midnight/theme.json) is a complete four-color theme. Existing `sheep-theme-v1` themes retain their original editor and format. Earlier Sheep files with `"launcher": {"version": 1}` also load.
- For an icon pack, put `sheep-icons.json` beside your artwork folders. For example, `{"name":"Meadow","directories":["scalable","instances"],"inherits":["workspace"]}` searches the listed folders in order for SVG or PNG files, then falls back to the built-in workspace icons. Use `scalable/settings.svg` for the settings icon and `instances/grass.png` for the grass instance icon.

Choose the default sheep, a gradient, or your own image by clicking the instance icon in the sidebar. Use the upload button to add an image. Automatic tabs follow the instance artwork.

Sheep skips Prism widget themes and `index.theme` icon definitions. Existing files stay on disk.

<details>
<summary>How Sheep maps Rex colors to launcher components</summary>

| Sheep component | Color source |
| --- | --- |
| Workspace and Settings window | Rex canvas |
| Library, group headers, pane headers and pane contents | Rex pane fill |
| Active tab and its outline | Focused Rex tab fill and border |
| Instance and Settings sidebars | Rex sidebar fill and outline |
| Instance tiles and selected navigation rows | Rex navigation selection |
| Search field, Settings cards and active switches | Corresponding Rex Settings controls |
| Command palette and dialogs | Raised surface, overlay controls and accent selection |
| Launch buttons and checkmarks | Accent fill and its paired foreground |
| Destructive buttons | Danger surface and danger text |
| Game logs | Terminal background, selection and log-level colors |

To add a built-in theme, give it a stable ID and fill in one [palette](launcher/minecraft-workspace/src/workspace/preferences/schemes/presets.rs). To style a new component, reuse a [registered color](launcher/minecraft-workspace/src/workspace/theme/registry.rs) or add a role and [map it once](launcher/minecraft-workspace/src/workspace/theme/palette.rs) for all themes. Native window buttons, illustration artwork and game assets keep their own colors.

</details>

## Build and run on macOS

Install a current Rust toolchain with Cargo, Xcode with the Metal toolchain, and Homebrew. Run these commands from the repository root.

Sheep's public Microsoft application ID is the [CMake build default](CMakeLists.txt), used by local builds and packaged builds. Set `LAUNCHER_MSA_CLIENT_ID` before configuring to use a different registration, or set it to an empty string to disable Microsoft sign-in. CMake caches the override. To return an existing build to Sheep's default, unset the environment variable and add `-U Launcher_MSA_CLIENT_ID` when configuring. Changing registrations requires signing in again.

For browser sign-in, register `http://localhost` as a **Mobile and desktop applications** redirect URI on the Microsoft app registration. Sheep listens on a temporary local port. Device-code sign-in uses the **Allow public client flows** setting.

```sh
git submodule update --init libraries/libnbtplusplus
brew install cmake ninja qtbase qtnetworkauth extra-cmake-modules cmark \
  qrencode tomlplusplus libarchive pkgconf openjdk@17

export JAVA_HOME="$(brew --prefix openjdk@17)/libexec/openjdk.jdk/Contents/Home"
cmake -S . -B build/sheep -G Ninja \
  -DSHEEP_BACKEND=ON -DBUILD_TESTING=OFF -DCMAKE_BUILD_TYPE=Release \
  -DCMAKE_PREFIX_PATH="$(brew --prefix libarchive)" -DCMAKE_POLICY_VERSION_MINIMUM=3.5
cmake --build build/sheep --target sheep-backend --parallel 6

cargo build --locked --manifest-path launcher/minecraft-workspace/Cargo.toml \
  --target-dir build/sheep/cargo
cp build/sheep/cargo/debug/minecraft-workspace build/sheep/SheepLauncher
./build/sheep/SheepLauncher
```

For subsequent launches, run `./build/sheep/SheepLauncher`. Keep `sheep-backend` and its `jars/` directory together. The client looks for the backend beside its own executable unless you set `SHEEP_BACKEND` to the backend’s absolute path.

The first macOS Cargo build downloads checksum-pinned Nayuki QR Code Generator and OpenCV sources. To build without network access, set `SHEEP_QR_ARCHIVE_DIR` to an absolute directory containing the [Nayuki v1.8.0 archive](https://codeload.github.com/nayuki/QR-Code-generator/tar.gz/refs/tags/v1.8.0) as `nayuki.tar.gz` and the [OpenCV 4.13.0 archive](https://codeload.github.com/opencv/opencv/tar.gz/refs/tags/4.13.0) as `opencv.tar.gz`.

JDK 17 builds the launcher’s Java helpers. Minecraft may need a different Java version depending on the instance.

## Parallel development and test builds

Keep `main` as the default branch. Feature and GUI agents each work on a
topic branch in their own worktree. Each pushes only that branch and opens
a separate [pull request](.agents/skills/pull-request/SKILL.md) against
`main`. Keep current PRs on their existing bases. As soon as a change is
ready to try, send the PR agent the local branch and commit ID, dependencies
and known issues. Testing can start before the first push.

After a verified, authorized merge into `main`, the PR agent sends both
developers the merged PR numbers and updated main commit. Each agent
[checks upstream](.agents/skills/pull-request/SKILL.md#sync-with-main)
on receipt, before starting work and before submitting or updating a PR.
Completed topics stay intact. The next task starts on a fresh branch from
`origin/main`. Active topics incorporate upstream changes at a clean
checkpoint and repeat affected checks. These are agent responsibilities.
There is no background pull or automatic merge on build approval.

The PR agent alone owns the local `integration` worktree. Never publish that
branch or merge the combined snapshot into main. To request a build, name
the topics to include. The PR agent follows the
[integration build guide](.agents/skills/integration-build/SKILL.md).
With the macOS prerequisites installed, a populated Cargo cache, the pinned
submodule initialized and the public application ID configured, a typical
run from the tooling checkout looks like this

```sh
tool="$PWD/tools/integration_build.py"
cd ../integration
python3 -B "$tool" --plan "$feature_sha" "$gui_sha"
python3 -B "$tool" "$feature_sha" "$gui_sha"
```

Use the actual local commit IDs. The script requires Git with
`merge-tree --write-tree --merge-base` support. It uses the local
`origin/main` snapshot by default. Refresh that ref when needed or pass
`--base` explicitly. No push, GitHub check or merge is required.
Each invocation recomputes the requested combination and reuses unchanged
source files and Ninja and Cargo outputs. The private index leaves the
integration checkout, staged work and topic branches untouched.

Open `build/integration/SheepLauncher.app` in the integration worktree
after a successful build. The adjacent `inputs.json` records exactly what
was built. If topics conflict, resolve the conflict separately and retry.
The previous preview remains available. A preview does not replace
[signed-in verification](qa/README.md), reviewer signoff or CI.

## Local linting

From a clean checkout, run the following before pushing. Use the PR's actual target branch in place of `origin/main` for stacked changes.

```sh
python3 -B .github/scripts/quality.py lint --base origin/main
```

The command checks the committed diff since the merge base for private identifiers, whitespace, conflict markers, workspace comments and formatting. It runs Clippy when the PR would select it and clang-tidy on changed Sheep C++ files and changed lines in shared C++ code. The separate native check verifies the full Sheep backend.

On macOS, install the tools with `rustup component add rustfmt clippy` and `brew install llvm`. For C++ changes, prepare the compilation database and generated headers using the macOS build instructions above. Set `-DBUILD_TESTING=ON` and add `-DCMAKE_DISABLE_PRECOMPILE_HEADERS=ON` when configuring CMake, then run

```sh
cmake --build build/sheep --target Launcher_logic_autogen sheep-backend_autogen LauncherTests_autogen --parallel 4
```

If you use a separate build directory, set `SHEEP_BUILD_DIR` to that directory when running the lint command.

## GitHub Actions

**CI passed** runs as one Linux job with a three-minute timeout. Each PR and merge group checks the Git privacy scanner, formatting, the source diff and Linux Clippy with `linux-lint`. Dependency files must show that Clippy checked all seven client modules. Failure or timeout blocks the merge. Runner wait time is outside the job timeout.

Pushes to main refresh the Rust cache. Manual dispatch runs the same checks. The backend build, tests and Clang-Tidy run locally.

### Local native verification

On a trusted, clean checkout of the reviewed PR head, follow the [macOS setup](#build-and-run-on-macos), install Homebrew LLVM and run

```sh
bash .github/scripts/verify-macos.sh
```

The script builds and tests the backend, runs Clang-Tidy on Sheep sources and headers, native all-target Clippy and Rust cross-process integration tests, links the GPUI client and verifies the app bundle. It prints the commit SHA on success. Repeat after any head change. Keep signed-in VM verification separate.

Linux Clippy checks the client through its lint configuration. An ordinary Linux client build only compiles the unsupported-platform message. GitHub cannot enforce this local macOS check or verify native behavior on the combined queue commit. Report native and VM results separately from GitHub CI.

### Main merge queue

**Keep work in draft until it can ship.** Ready PRs targeting `main` automatically enter the queue when the author has write access, the branch belongs to this repository, GitHub reports a clean merge, and checks including **CI passed** succeed on the current head. Local native checks and VM results do not gate queue entry. Forks and outside contributors without write access require separate review and manual queue entry.

The [queue workflow](.github/workflows/enqueue.yml) checks after successful PR CI and when a draft becomes ready. A scheduled scan every 15 minutes catches changes such as resolved review threads. The workflow submits the exact checked SHA. If a PR is removed from the queue, investigate the reason and rerun CI or push a fix before automatic re-entry.

Store a fine-grained personal access token for SheepLauncher as the Actions secret `MERGE_QUEUE_TOKEN` with read and write access to Contents and Pull requests. The workflow reads eligibility with the built-in read-only token and uses the secret only to enqueue. Without the secret, automatic entry pauses. After adding or rotating it, run **Enqueue eligible PRs** manually or wait for the next scan.

The [main ruleset](.github/main-queue.json) requires resolved conversations and processes one PR at a time. GitHub tests the proposed merge against current main and merges only after **CI passed** succeeds within the three-minute queue deadline. No separate GitHub approval is required. Confirm the merge on remote main before sending the notifications in AGENTS.md.

**CodeQL** scans Actions, C/C++, Java, Python and Rust on Mondays at 06:23 UTC and on manual dispatch. Keep GitHub's CodeQL default setup disabled to avoid conflicting uploads.

Review sensitive material before pushing because Actions runs after commits reach GitHub. The [signed-in VM tests](qa/README.md) stay local. The [feature checklist](qa/FEATURES.md) tracks desktop coverage. Release packaging, signing and publishing remain disabled in CI. Inherited workflows are archived in `.github/disabled-workflows`.

## How it works

- The [Rust GPUI client](launcher/minecraft-workspace) draws the workspace and manages tabs, panes, themes, and keybindings. A [native macOS agent](launcher/minecraft-workspace/src/game_window_agent.m) in each JVM positions the game window and coordinates keyboard focus.
- The [C++/Qt backend](launcher/sheep) runs Prism’s launcher logic in a separate process without a visible Qt interface. It manages the instance library, Java runtimes, downloads, and game processes.
- The two processes communicate over a private Unix socket using JSON-RPC 2.0. The backend sends progress, prompts, logs, and exit status to the client.

New installations store game data under `~/Library/Application Support/SheepLauncher/`, with the default instance folder at `instances/` inside it. Existing installations using `~/Library/Application Support/Minecraft Workspace/Sheep/prism/` continue to use that library. GPUI preferences live under `~/Library/Application Support/Minecraft Workspace/Sheep/workspace/`. Set `SHEEP_DATA_DIR` to an absolute path dedicated to SheepLauncher to use a different game library.

## License and credits

The instance gradients use sRGB stops from [Ruben Hume’s Japanese-inspired sets I and II](https://x.com/rubenhume/status/2130761084772479164). Sheep interpolates the stops in OKLCH with the light end at the top.

The launcher code is licensed under [GPL-3.0-only](LICENSE). See [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) for upstream credits and third-party licenses, including work from Prism Launcher, PolyMC, and MultiMC. Prism Launcher’s logo and related assets are licensed under CC BY-SA 4.0.

SheepLauncher ships with its public Microsoft application ID. If you distribute a fork, use your own registration. The CurseForge and Imgur build credentials default to empty. See [CMakeLists.txt](CMakeLists.txt) for the build settings.
