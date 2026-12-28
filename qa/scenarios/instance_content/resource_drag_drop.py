# SPDX-License-Identifier: GPL-3.0-only
"""Copy a disposable resource pack from Finder onto the Sheep resource table."""

import time

from ..engine import held_engine
from ..instance_management.copy import fixture, game_directory
from ..instance_management.creation_flow import identified
from .reset_metadata_resource_packs import open_resource_packs, row
from .world_refresh import guest_check


def drag(ui, start, target, *, cancel=False):
    ui.screen.mouseMove(*start)
    time.sleep(.15)
    ui.screen.mouseDown(1)
    try:
        for step in range(1, 21):
            ui.screen.mouseMove(*(round(a + (b - a) * step / 20) for a, b in zip(start, target)))
            time.sleep(.035)
        time.sleep(.45)
        if cancel:
            ui.key("esc")
    finally:
        ui.screen.mouseUp(1)
    time.sleep(.6)


def drop_geometry(frame, screen, scale):
    left, top, width, height = frame
    # The drop listener is on the body below the column headings. Keep the
    # first two Finder rows on screen while uncovering the top of the body.
    right = min(left + width, screen[0])
    bottom = min(top + height, screen[1])
    if min(left, top) < 0 or right - left < 120 or bottom - top < 100:
        raise RuntimeError("Installed resource table is not visible")
    y = top + min(105, max(72, (bottom - top) // 4))
    title_y = min(screen[1] - 190, y + 140)
    if title_y < y + 55:
        raise RuntimeError("Not enough room to show Finder and the resource table")
    return ((left + right) // 2 * scale, y * scale), title_y * scale


BOUNDS = '"$HOME/SheepQA/runtime/window-bounds"'


def drop_owner(ui, target, scale):
    x, y = target
    return ui.shell(f"{BOUNDS} drop-owner {x // scale} {y // scale}")


def refocus_editor(ui, ax, target, scale):
    # Closing Finder by keyboard can close the launcher if the drag switched
    # apps. Activate only the known test process and probe it in a new process.
    ui.screen.mouseMove(8, 8)
    active = f"{BOUNDS} launcher-active"
    if ui.shell(active) != "yes":
        state = ui.shell(f"{BOUNDS} activate-sheep")
        print("Drop QA activation", state, flush=True)
        deadline = time.monotonic() + 5
        clicked = False
        while ui.shell(active) != "yes":
            if time.monotonic() >= deadline:
                raise RuntimeError("Sheep did not become active after the Finder gesture")
            if not clicked and time.monotonic() >= deadline - 4 and drop_owner(ui, target, scale) == "launcher":
                ui.screen.mouseMove(*target)
                time.sleep(.12)
                ui.screen.mousePress(1)
                clicked = True
            time.sleep(.15)
    ax.get_by_id("editor-nav-Resource Packs", name="Resource Packs, selected").wait_until_visible()
    if drop_owner(ui, target, scale) != "launcher":
        raise RuntimeError("The running editor no longer covers the measured resource table")


def exercise(ui, app):
    from ..workspace import pointer_scale

    with fixture(ui, app, "resource_drag_drop", unique=True) as root:
        base = game_directory(root)
        disk = r'''
            test -f WoolDrop/Juniper.zip && test ! -L WoolDrop/Juniper.zip || exit 1
            test "$(cat resourcepacks/check)" = original
        '''
        guest_check(ui, base + r'''
            mkdir WoolDrop
            printf '%s' '{"pack":{"pack_format":15,"description":"Synthetic Juniper"}}' > pack.mcmeta
            /usr/bin/zip -q WoolDrop/Juniper.zip pack.mcmeta
        ''', "Could not prepare the tagged Finder source")
        ax = open_resource_packs(ui, app)
        add = ax.get_by_id("installed-resource-add", name="Add Local…")
        add.wait_until_actionable()
        table = ax.get_by_id("installed-resource-list", name="Installed resources").wait_until_visible()
        if not {"id", "AXGroup"}.issubset(table.inspect()):
            raise AssertionError("Missing installed resource group")
        scale = pointer_scale(ui)
        screen = tuple(map(int, ui.shell('"$HOME/SheepQA/runtime/window-bounds" screen').split()))
        print("Drop QA empty table", flush=True)

        def drop(file, *, cancel=False, many=False, empty=False):
            if empty:
                identified(ax.get_by_id("resource-count", name="0 installed and enabled"), "AXGroup")
                identified(ax.get_by_id("installed-resource-empty",
                                        name="Drop local files here or choose Add Local…"), "AXGroup")
                ax.get_by_id("resource-pack-row/0").expect_absent()
                if cancel:
                    ui.wait("Drop local files here")
            target, title_y = drop_geometry(table.frame(), screen, scale)
            reveal = "Alder.zip" if file == "Zinnia.zip" else file
            guest_check(ui, base + f'/usr/bin/open -R "$PWD/WoolDrop/{reveal}"\n',
                        "Could not reveal the synthetic archive in Finder")
            ui.wait("WoolDrop")
            ui.command_key("2")
            title = ui.wait("WoolDrop", exact=True)
            if title[1] < target[1] + 55 * scale or title[1] > (screen[1] - 145) * scale:
                drag(ui, title, (title[0], title_y))
                title = ui.wait("WoolDrop", exact=True)
            if title[1] < target[1] + 40 * scale:
                raise RuntimeError("Finder obscured the drop zone")

            label = file.split(".")[0].casefold()
            for _ in range(10):
                source = next(((x, y) for text, x, y in ui.words()
                               if label in text.casefold() and y > title[1] + 32 * scale), None)
                if source:
                    break
            if not source:
                raise RuntimeError("Synthetic Finder source not visible")
            if many:
                ui.shell(base + r"""
                    /usr/bin/osascript -l JavaScript -e '
                        ObjC.import("AppKit")
                        function run(argv) {
                            if (argv.length !== 2) throw Error("Expected a synthetic pair")
                            const urls = $(argv.map(p => $.NSURL.fileURLWithPath($(p))))
                            $.NSWorkspace.sharedWorkspace.activateFileViewerSelectingURLs(urls)
                        }' "$PWD"/WoolDrop/* >/dev/null
                """)
                time.sleep(.7)
                from io import BytesIO
                from PIL import Image
                ui.words()
                image = Image.open(BytesIO(ui.frame)).convert("RGB")
                x, y = source
                selected = [any(b > r + 45 and b > g + 10 for r, g, b in
                                (image.getpixel((xx, yy)) for xx in range(x, min(x+90*scale, image.width), 4*scale)))
                            for yy in range(max(0, y-7*scale), min(y+52*scale, image.height), scale)]
                print("Drop QA multi selection visible", sum(selected), flush=True)
                if sum(selected) < 25:
                    ui.screen.keyDown("shift")
                    try:
                        time.sleep(.22)
                        ui.screen.keyPress("down")
                        time.sleep(.22)
                    finally:
                        ui.screen.keyUp("shift")
            owner = drop_owner(ui, target, scale)
            if owner != "launcher":
                raise RuntimeError(f"Resource drop point is {owner} after positioning Finder")
            drag(ui, source, target, cancel=cancel)
            print("Drop QA native gesture", file, cancel, many, flush=True)
            return target

        empty_body = drop("Juniper.zip", cancel=True, empty=True)
        guest_check(ui, base + disk + 'test ! -e resourcepacks/Juniper.zip\n',
                    "Canceling a Finder drag changed the resource directory")
        refocus_editor(ui, ax, empty_body, scale)
        add.wait_until_actionable()
        drop("Juniper.zip", empty=True)
        row(ax, 0, "Juniper.zip").wait_until_visible()
        ax.get_by_id("installed-resource-empty").expect_absent()
        identified(ax.get_by_id("resource-count", name="1 installed and enabled"), "AXGroup")
        guest_check(ui, base + disk + r'''
            test -f resourcepacks/Juniper.zip && test ! -L resourcepacks/Juniper.zip || exit 1
            cmp -s WoolDrop/Juniper.zip resourcepacks/Juniper.zip
            test "$(stat -f %i WoolDrop/Juniper.zip)" != "$(stat -f %i resourcepacks/Juniper.zip)"
        ''', "The installed pack must be a separate copy of the source archive")
        print("Drop QA empty destination installed", flush=True)
        drop("Juniper.zip")
        ax.get_by_id("resource-pack-error", name="The destination already contains content with this name.").wait_until_visible()
        guest_check(ui, base + disk + r'''
            cmp -s WoolDrop/Juniper.zip resourcepacks/Juniper.zip
            mv WoolDrop/Juniper.zip original.zip
            cp original.zip WoolDrop/Alder.zip
            printf 'invalid' > WoolDrop/Zinnia.txt
        ''', "Duplicate replacement or fixture preparation failed")
        drop("Alder.zip", many=True)
        print("Drop QA partial published", ui.shell(base + 'if test -e resourcepacks/Alder.zip; then echo yes; fi') == "yes", flush=True)
        ax.get_by_id("resource-pack-error", name="The selected entry is not supported or is a link.").wait_until_visible()
        guest_check(ui, base + r'''
            test ! -e resourcepacks/Alder.zip && test ! -e resourcepacks/Zinnia.txt || exit 71
            cmp -s original.zip resourcepacks/Juniper.zip
            mv WoolDrop/Zinnia.txt Zinnia.txt
            ln -s ../original.zip WoolDrop/Zinnia.zip
        ''', "Mixed rejection published part of the batch")
        ax.get_by_id("editor-nav-Notes").click()
        ax.get_by_id("editor-nav-Resource Packs").click()
        row(ax, 0, "Juniper.zip").wait_until_visible()
        ax.get_by_id("resource-pack-error").expect_absent()
        drop("Zinnia.zip")
        ax.get_by_id("resource-pack-error", name="The selected entry is not supported or is a link.").wait_until_visible()
        guest_check(ui, base + r'''
            test ! -e resourcepacks/Zinnia.zip && test ! -e resourcepacks/original.zip || exit 72
            test -L WoolDrop/Zinnia.zip && unlink WoolDrop/Zinnia.zip
            cp original.zip WoolDrop/Cedar.zip
        ''', "A linked source was followed")
        # Replace the first installed copy with an identical file from
        # another writer, then occupy the second name before its rename.
        with held_engine(ui, operation="resource-added"):
            drop("Alder.zip", many=True)
            guest_check(ui, base + r'''
                for attempt in {1..100}; do
                    if test -f resourcepacks/Alder.zip || test -f resourcepacks/Cedar.zip; then break; fi
                    sleep .1
                done
                first=Alder
                last=Cedar
                if test -f resourcepacks/Cedar.zip; then first=Cedar; last=Alder; fi
                test -f "resourcepacks/$first.zip" && test ! -L "resourcepacks/$first.zip" || exit 73
                test ! -e "resourcepacks/$last.zip" && test ! -L "resourcepacks/$last.zip" || exit 74
                cmp -s "WoolDrop/$first.zip" "resourcepacks/$first.zip"
                set -C
                cat original.zip > replacement.zip
                test "$(stat -f %i replacement.zip)" != "$(stat -f %i "resourcepacks/$first.zip")"
                mv replacement.zip "resourcepacks/$first.zip"
                cat original.zip > "resourcepacks/$last.zip"
                for pack in Alder Cedar; do
                    stat -f %i "resourcepacks/$pack.zip" > "$pack.inode"
                done
            ''', "Could not simulate a second writer during a two-file import")
        ax.get_by_id("resource-pack-error", name=(
            "The content changed during installation. Some files were kept. "
            "Check the destination folder before trying again."
        )).wait_until_visible()
        guest_check(ui, base + r'''
            for pack in Alder Cedar; do
                test -f "resourcepacks/$pack.zip" && test ! -L "resourcepacks/$pack.zip" || exit 75
                test "$(stat -f %i "resourcepacks/$pack.zip")" = "$(cat "$pack.inode")"
                cmp -s "WoolDrop/$pack.zip" "resourcepacks/$pack.zip"
                unlink "resourcepacks/$pack.zip"
            done
            cmp -s original.zip resourcepacks/Juniper.zip
        ''', "Rollback changed a replacement or the other writer's archive")
        ax.get_by_id("editor-nav-Notes").click()
        ax.get_by_id("editor-nav-Resource Packs").click()
        row(ax, 0, "Juniper.zip").wait_until_visible()
        drop("Alder.zip", many=True)
        row(ax, 0, "Alder.zip").wait_until_visible()
        row(ax, 1, "Cedar.zip").wait_until_visible()
        ax.get_by_id("resource-pack-error").expect_absent()
        ui.stop(app, menu=False)
        ax = open_resource_packs(ui, app)
        for index, pack in enumerate(("Alder.zip", "Cedar.zip", "Juniper.zip")):
            row(ax, index, pack).wait_until_visible()
        ax.get_by_id("resource-pack-error").expect_absent()
        guest_check(ui, base + r'''
            for pack in Alder Cedar; do
                cmp -s "WoolDrop/$pack.zip" "resourcepacks/$pack.zip"
                test "$(stat -f %i WoolDrop/$pack.zip)" != "$(stat -f %i resourcepacks/$pack.zip)"
            done
            cmp -s original.zip resourcepacks/Juniper.zip
            test "$(cat resourcepacks/check)" = original
        ''', "Multi-drop failed its disk comparison")
        print("Finder drag used the native mouse gesture because AX has no file-drop action.", flush=True)


def local_add(ui, app, *, kind):
    from .online_resource_common import LEGACY, set_game_profile
    from .reset_metadata_resource_types import SCOPES, open_scope
    from .world_refresh import world_file
    import uuid
    _, prefix, target, extension = (("Resource Packs", "resource-pack", "resourcepacks", "zip")
                                    if kind == "resource_packs" else SCOPES[kind])
    with fixture(ui, app, "resource_picker", unique=True) as root:
        folder = "/private/tmp/wooladd" + uuid.uuid4().hex[:10]
        archive = "juniper." + extension
        base = game_directory(root)
        if kind == "texture_packs":
            guest_check(ui, base + set_game_profile(LEGACY), "Could not configure a legacy texture pack instance")
        base += f'src="{folder}"\ntarget="{target}"\narchive="{archive}"\n'
        if kind == "data_packs":
            guest_check(ui, base + "printf '\\nGlobalDataPacksEnabled=true\\n' >> ../instance.cfg",
                        "Could not enable global data packs for the tagged instance")
        if kind == "world_data_packs":
            guest_check(ui, base + world_file("CanopyWorld", "Canopy World"), "Could not prepare a tagged world")
        guest_check(ui, base + r'''
            mkdir "$src"
            touch "$src/$tag"
            printf '%s' '{"pack":{"pack_format":15,"description":"Synthetic Juniper"}}' > "$src/pack.mcmeta"
            (cd "$src" && /usr/bin/zip -q juniper.zip pack.mcmeta)
            if [[ "$archive" != juniper.zip ]]; then mv "$src/juniper.zip" "$src/$archive"; fi
            test ! -e "$target/$archive" && test ! -L "$target/$archive" || exit 1
        ''', "Preparing local add source failed")
        if kind == "resource_packs":
            guest_check(ui, base + r'''
                printf '%s' 'iVBORw0KGgoAAAANSUhEUgAAABAAAAAQCAIAAACQkWg2AAAAFklEQVR4nGOwmPmMJMQwqmFUw/DVAAC0YbcQXSq7eQAAAABJRU5ErkJggg==' | base64 -D > "$src/pack.png"
                (cd "$src" && /usr/bin/zip -q "$archive" pack.png)
            ''', "Could not add test pack artwork")
        try:
            if kind in ("core_mods", "nil_mods"):
                from .online_resource_common import open_section
                guest_check(ui, base + 'mkdir -p "$target"', "Could not seed the empty mod folder")
                ax = open_section(ui, app, "Mods", browse=False)
                ax.get_by_id("installed-resource-add").wait_until_actionable(30)
                ax.get_by_id(prefix + "-tab").expect_absent()
                ui.stop(app, menu=False)
                guest_check(ui, base + 'cp "$src/$archive" "$target/zinnia.' + extension + '"',
                            "Could not seed the existing mod")
            ax = open_resource_packs(ui, app) if kind == "resource_packs" else open_scope(ui, app, kind)
            print("Drop QA page ready", flush=True)
            add = ax.get_by_id("installed-resource-add", name="Add Local…")
            add.wait_until_actionable()
            if not {"id", "AXButton", "AXPress"}.issubset(add.inspect()):
                raise AssertionError("Missing Add Local action")
            table = ax.get_by_id("installed-resource-list", name="Installed resources")
            table.wait_until_visible()
            if not {"id", "AXGroup"}.issubset(table.inspect()):
                raise AssertionError("Missing installed resource group")
            add.click()
            print("Drop QA waiting for picker", flush=True)
            ui.wait("Cancel", exact=True)
            ui.key("esc")
            add.wait_until_actionable()
            guest_check(ui, base + 'test ! -e "$target/$archive"', "Cancel unexpectedly installed an archive")
            add.click()
            print("Drop QA picker reopened", flush=True)
            ui.wait("Cancel", exact=True)
            ui.command_key("shift-g")
            ui.command_key("a")
            ui.type(folder + "/" + archive)
            time.sleep(.8)
            ui.key("enter")
            time.sleep(.8)
            ui.key("enter")
            ax.get_by_id(prefix + "-row/0", name=archive).wait_until_visible(15)
            guest_check(ui, base + r'''
                test -f "$target/$archive" && test ! -L "$target/$archive" || exit 64
                cmp -s "$src/$archive" "$target/$archive"
                test "$(stat -f %i "$src/$archive")" != "$(stat -f %i "$target/$archive")"
                if [[ "$target" != datapacks ]]; then test ! -e "datapacks/$archive"; fi
            ''', "Add Local did not create the expected independent archive")
            print("Drop QA native picker and installed copy verified for " + kind, flush=True)
            if kind == "resource_packs":
                from ..mod_loaders.version_folders import verify_destination

                ax.get_by_id("resource-pack-artwork/0", name="Pack artwork").wait_until_visible()
                ax.get_by_id("copy-items").expect_absent()
                checkbox = ax.get_by_id("resource-pack-select/0")
                select_all = ax.get_by_id("resource-pack-select-all")
                checkbox.click()
                checkbox.expect_checked()
                select_all.expect_checked()
                select_all.click()
                from ..instance_management.create_template import unchecked
                unchecked(checkbox)
                unchecked(select_all)
                select_all.click()
                checkbox.expect_checked()
                ax.get_by_id("resource-pack-status/0").expect_checked()
                ax.get_by_id("resource-pack-status/0").click()
                ax.get_by_id(prefix + "-row/0", name=archive).wait_until_visible()
                unchecked(ax.get_by_id("resource-pack-status/0").wait_until_actionable())
                guest_check(ui, base + 'test ! -e "$target/$archive" && cmp -s "$src/$archive" "$target/$archive.disabled"',
                            "Disabling the resource pack did not preserve the archive")
                ax.get_by_id("resource-pack-status/0").click()
                ax.get_by_id("resource-pack-status/0").wait_until_actionable().expect_checked()
                guest_check(ui, base + 'test ! -e "$target/$archive.disabled" && cmp -s "$src/$archive" "$target/$archive"',
                            "Enabling the resource pack did not preserve the archive")
                ax.get_by_id("instance-resource-packs-open-folder", name="Open Folder").click()
                verify_destination(ui, root, ".minecraft/resourcepacks")
        finally:
            ui.shell(base + r'''
                test -f "$src/$tag" && test ! -L "$src" || exit 68
                rm -rf -- "$src"
            ''')



def global_data_pack_visibility(ui, app):
    from .online_resource_common import open_section, select_instance
    from .world_refresh import world_file

    with fixture(ui, app, "global_data_pack_visibility", unique=True) as root:
        config = root + 'test -f "WoolSource/$tag" || exit 61\ncfg=WoolSource/instance.cfg\n'
        ax = select_instance(ui, app)
        ax.get_by_id("sidebar-overview").click()
        packs = ax.get_by_id("editor-nav-Data Packs")
        minecraft = ax.get_by_id("editor-nav-Minecraft")
        enabled = ax.get_by_id("instance-global-data-packs")
        packs.expect_absent()
        minecraft.click()
        ax.get_by_id("instance-global-data-packs-path").wait_until_visible().expect_disabled()
        enabled.click()
        enabled.expect_checked()
        packs.wait_until_actionable()
        guest_check(ui, config + 'grep -iqx GlobalDataPacksEnabled=true "$cfg"',
                    "Enabling global data packs did not persist")
        packs.click()
        ax.get_by_id("editor-nav-Data Packs", name="Data Packs, selected").wait_until_visible()
        ax.get_by_id("instance-content-browse-downloads").click()
        ax.get_by_id("download-search-query").wait_until_visible()
        minecraft.click()
        enabled.expect_checked()
        enabled.click()
        packs.expect_absent()
        ax.get_by_id("instance-global-data-packs-path").wait_until_visible().expect_disabled()
        guest_check(ui, config + 'grep -iqx GlobalDataPacksEnabled=false "$cfg"',
                    "Disabling global data packs did not persist")
        ax.get_by_id("history-back").click()
        ax.get_by_id("download-search-query").expect_absent()
        packs.expect_absent()

        ui.stop(app, menu=False)
        guest_check(ui, config + "cd WoolSource/.minecraft\n" + world_file("Canopy", "QA Canopy"),
                    "Could not seed a world for independent data packs")
        ax = open_section(ui, app, "Data Packs", world=True, browse=False)
        packs.expect_absent()
        ax.get_by_id("editor-nav-Worlds", name="Worlds, selected").wait_until_visible()
        ax.get_by_id("installed-resource-list").wait_until_visible()
        ax.get_by_id("all-data-packs").expect_absent()
