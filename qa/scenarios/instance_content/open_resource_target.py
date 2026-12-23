# SPDX-License-Identifier: GPL-3.0-only
from contextlib import contextmanager
import subprocess
from ax import AXError
from .online_resource_common import content_fixture
from .world_refresh import guest_check, set_filter, world_file


def no_downloads_prompt(ui):
    labels = " ".join(word.casefold() for word, _, _ in ui.words())
    if "downloads" in labels and "allow" in labels and "access" in labels:
        # Close Sheep directly so fixture cleanup cannot send Escape to the prompt.
        ui.stop("sheep", menu=False)
        raise RuntimeError("macOS requested Downloads access. Left the permission prompt untouched.")


@contextmanager
def finder_drop(ui, base):
    from ..workspace import pointer_scale
    from .resource_drag_drop import drag

    scale = pointer_scale(ui)
    bounds = '"$HOME/SheepQA/runtime/window-bounds"'
    x, y, width, height = map(int, ui.shell(bounds + " sheep frame").split())
    target = ((x + width // 2) * scale, (y + height // 3) * scale)
    source = base + r'''
        dir="$HOME/Downloads/WoolDrop-${tag: -8}"
        test -d "$HOME/Downloads" && test ! -L "$HOME/Downloads" || exit 61
    '''
    guest_check(ui, source + r'''
        mkdir -m 700 "$dir"
        touch "$dir/.$tag"
        cp Incoming/Aspen.zip "$dir/WoolQuartz.zip"
    ''', "Could not stage a disposable Downloads document")
    try:
        guest_check(ui, source + '/usr/bin/open -R "$dir/WoolQuartz.zip"',
                    "Finder could not reveal the tagged Downloads file")
        ui.wait("WoolDrop")
        ui.key("meta-2")
        title = ui.wait("WoolDrop")
        if title[1] < target[1] + 60 * scale:
            drag(ui, title, (title[0], target[1] + 100 * scale))
            title = ui.wait("WoolDrop")
        if title[1] < target[1] + 40 * scale:
            raise RuntimeError("Finder obscures the library drop target")
        start = ui.wait("WoolQuartz")
        if start[1] <= title[1]:
            raise RuntimeError("Expected the selected Downloads file below the Finder toolbar")
        drag(ui, start, target)
        no_downloads_prompt(ui)
        try:
            yield
        finally:
            no_downloads_prompt(ui)
        guest_check(ui, source + r'''
            cmp -s "$dir/WoolQuartz.zip" resourcepacks/WoolQuartz.zip
            test ! -L resourcepacks/WoolQuartz.zip
            test "$(stat -f %i "$dir/WoolQuartz.zip")" != "$(stat -f %i resourcepacks/WoolQuartz.zip)"
        ''', "Finder drop did not install an independent copy")
    finally:
        guest_check(ui, source + r'''
            test -d "$dir" && test ! -L "$dir" && test -f "$dir/.$tag" || exit 62
            cmp -s Incoming/Aspen.zip "$dir/WoolQuartz.zip"
            rm -- "$dir/WoolQuartz.zip" "$dir/.$tag"
            if test -f "$dir/.DS_Store"; then rm -- "$dir/.DS_Store"; fi
            rmdir "$dir"
        ''', "Could not clean the tagged Downloads folder")


def exercise(ui, app):
    if not hasattr(ui, "os_import_result"):
        try:
            run(ui, app)
        except Exception as error:
            ui.os_import_result = error
            raise
        ui.os_import_result = True
    if ui.os_import_result is not True:
        raise ui.os_import_result


def drop_resource(ui, app):
    run(ui, app, library_drop=True)


def run(ui, app, *, library_drop=False):
    with content_fixture(ui, app, "open_resource_target", fabric=True) as base:
        guest_check(ui, base + world_file("Draft", "Wool Draft") + r'''
            sed -i '' 's/^name=WoolSource$/name=WoolSource Forest Camp/' ../instance.cfg
            mv mods ../original-mods
            mkdir -p Incoming/{assets,data,shaders}
            cd Incoming
            printf '%s' '{"schemaVersion":1,"id":"qa_canopy","version":"1.0","name":"QA Canopy","environment":"*","depends":{"fabricloader":"*"}}' > fabric.mod.json
            zip -q Canopy.jar fabric.mod.json
            printf invalid > Invalid.zip
            printf '%s' '{"pack":{"pack_format":15,"description":"QA"}}' > pack.mcmeta
            touch assets/marker data/marker shaders/marker
            zip -qr Aspen.zip pack.mcmeta assets
            zip -qr Spruce.zip pack.mcmeta data
            zip -qr Shade.zip shaders
            printf 'Legacy' > pack.txt
            zip -q Legacy.zip pack.txt
            (cd ../saves && zip -qr ../Incoming/Forest.zip Draft)
        ''', "Could not prepare the synthetic local resources")
        if library_drop:
            from ..modpacks.archives import cancel as cancel_archive
            from ..modpacks.external_packs import archive_draft, drop

            guest_check(ui, base + "zip -q Incoming/WoolBundle.zip ../mmc-pack.json ../instance.cfg -j",
                        "Could not prepare a synthetic instance archive")
            incoming = ui.shell(base + 'cd Incoming && pwd')
            ui.launch(app)
        else:
            ui.app = app
            ui.process = subprocess.Popen([*ui.remote, base + r'''
            rt="$HOME/SheepQA/runtime"
            exec /usr/bin/open -W -a "$rt/SheepLauncher.app" --env "SHEEP_DATA_DIR=$HOME/SheepQA/sheep" --env "DYLD_FRAMEWORK_PATH=$rt/lib" --env "DYLD_LIBRARY_PATH=$rt/lib" --env "QT_PLUGIN_PATH=$rt/plugins" --env "QT_QPA_PLATFORM_PLUGIN_PATH=$rt/plugins/platforms" "$PWD/Incoming/Canopy.jar"
            '''], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        ax = ui.ax(app)
        dialog = ax.within("resource-target-dialog")
        search = dialog.get_by_id("resource-target-search")
        source = dialog.get_by_role("AXRadioButton", name="WoolSource Forest Camp · 1.20.1")
        submit = dialog.get_by_id("resource-target-submit", name="Import")
        cancel = dialog.get_by_id("resource-target-cancel", name="Cancel")
        done = dialog.get_by_id("resource-target-cancel", name="Done")

        grid = dialog.get_by_id("resource-target-grid", name="Grid view")
        listing = dialog.get_by_id("resource-target-list", name="List view")

        def unchecked(control):
            try:
                control.expect_checked(0)
            except AXError as error:
                if error.reason != "unchecked":
                    raise
            else:
                raise AssertionError("Unexpected checked resource picker radio")

        def layout(selected, other):
            selected.expect_checked()
            for control in (selected, other):
                if not {"AXRadioButton", "id", "AXPress"}.issubset(control.wait_until_actionable().inspect()):
                    raise AssertionError("Missing resource layout radio action")
            unchecked(other)
            if selected is listing:
                # The shared table headings are static text. Check their rendered order.
                for _ in range(5):
                    words = ui.words() + ui.enlarged_words()
                    names = [(x, y) for text, x, y in words if text.strip().casefold() == "instance"]
                    versions = [(x, y) for text, x, y in words if text.strip().casefold() == "version"]
                    if any(x < right and abs(y - row) < 8 for x, y in names for right, row in versions):
                        break
                else:
                    raise AssertionError("Expected Instance and Version headings on the same table row")

        def send(name):
            guest_check(ui, base + f'/usr/bin/open -a "$HOME/SheepQA/runtime/SheepLauncher.app" "$PWD/Incoming/{name}"',
                        "LaunchServices could not send a synthetic archive")
        def ready(name="Canopy.jar"):
            file = dialog.get_by_id("resource-target-file", name=f"File: {name}")
            file.wait_until_visible(35)
            if not {"AXStaticText", "id"}.issubset(file.inspect()):
                raise AssertionError("Resource file marker has the wrong role")
            search.wait_until_visible()
            dialog.get_by_id("resource-target-show-all").expect_absent()
            ax.get_by_id("resource-target-dialog", name="Choose an instance").wait_until_visible()
        def choose():
            set_filter(ui, search, "", "WoolSource")
            source.click()
            source.expect_checked()
            if not {"AXRadioButton", "id", "AXPress"}.issubset(source.inspect()):
                raise AssertionError("Missing resource radio action")
        def imported():
            submit.click()
            dialog.get_by_id("resource-target-status", name="Resource imported.").wait_until_visible(35)
            done.click()
            done.expect_absent()
        def refused(message):
            submit.click()
            dialog.get_by_id("resource-target-error", name=message).wait_until_visible(15)
            cancel.click()
            cancel.expect_absent()

        if library_drop:
            library = ax.get_by_id("pane/0/library", name="Installed instances")
            library.wait_until_visible(45)
            if not {"AXGroup", "id"}.issubset(library.inspect()):
                raise AssertionError("Missing library drop target")
            jar = incoming + "/Canopy.jar"
            pack = incoming + "/Aspen.zip"
            drop(ui, jar, cancel=True)
            ax.get_by_id("resource-target-dialog").expect_absent()
            drop(ui, incoming + "/Shade.zip", incoming + "/WoolBundle.zip", pack, jar)
            ready("Shade.zip")
            choose()
            cancel.click()
            draft = archive_draft(ax, name="WoolBundle")
            guest_check(ui, base + "test ! -e shaderpacks/Shade.zip && test ! -e resourcepacks/Aspen.zip",
                        "An unconfirmed resource was installed")
            cancel_archive(ax, draft)
            ready("Aspen.zip")
            choose()
            layout(grid, listing)
            listing.click()
            layout(listing, grid)
            source.expect_checked()
            submit.wait_until_actionable()
            imported()
            ready()
            choose()
            imported()
            ui.stop(app, menu=False)
            ui.launch(app)
            ax.get_by_id("instance/WoolSource").wait_until_visible(45)
            ax.get_by_id("resource-target-dialog").expect_absent()
            ax.get_by_id("creation-dialog").expect_absent()
            ax.get_by_id("launcher-error").expect_absent()
            guest_check(ui, base + r'''
                test ! -e ../../WoolBundle
                test ! -e shaderpacks/Shade.zip
                for target in mods/Canopy.jar resourcepacks/Aspen.zip; do
                    original="Incoming/${target##*/}"
                    test -f "$target" && test ! -L "$target"
                    cmp -s "$original" "$target"
                    test "$(stat -f %i "$original")" != "$(stat -f %i "$target")"
                    test ! -e "../../Seed/.minecraft/$target"
                done
            ''', "Dropped resources did not persist independently in the chosen instance")
            with finder_drop(ui, base):
                ready("WoolQuartz.zip")
                choose()
                imported()
            return

        ready()
        layout(grid, listing)
        source.wait_until_visible()
        peer = dialog.get_by_role("AXRadioButton", name="WoolTest · 1.21.1")
        peer.wait_until_visible()
        # Other compatible Fabric instances can precede our fixture.
        submit.wait_until_actionable()
        unchecked(peer)
        peer.click()
        peer.expect_checked()
        search.focus()
        search.run("value", value="")
        peer.expect_checked()
        listing.click()
        layout(listing, grid)
        peer.expect_checked()
        source.click()
        source.expect_checked()
        grid.click()
        layout(grid, listing)
        source.expect_checked()
        unchecked(peer)
        set_filter(ui, search, "", "WoolSource Forest Camp")
        source.expect_checked()
        peer.expect_absent()
        cancel.click()
        cancel.expect_absent()
        guest_check(ui, base + "test ! -e mods/Canopy.jar", "Cancel wrote resource")
        send("Invalid.zip")
        dialog.get_by_id("resource-target-status", name="This file is not a supported Minecraft resource.").wait_until_visible(25)
        done.click()
        done.expect_absent()
        for change, command in (
            ("source", "mv Incoming/Canopy.jar Incoming/held.jar && cp Incoming/held.jar Incoming/Canopy.jar"),
            ("link", "mv Incoming/Canopy.jar Incoming/replaced.jar && ln -s held.jar Incoming/Canopy.jar"),
            ("target", "cp ../instance.cfg ../instance.new && mv ../instance.new ../instance.cfg"),
            ("root", 'cd ../.. && test ! -e "../held-$tag" && mv WoolSource "../held-$tag" && cp -R "../held-$tag" WoolSource && mv "../held-$tag" "WoolSource/held-$tag"'),
        ):
            send("Canopy.jar")
            ready()
            choose()
            guest_check(ui, base + command, "Could not change tagged fixture")
            refused("The destination changed. Open the resource again and choose an instance." if change in ("target", "root")
                    else "The resource changed. Open the file again before importing it.")
            guest_check(ui, base + "test ! -e mods && test ! -L mods", "Stale import was accepted")
            if change == "root":
                guest_check(ui, base + 'test ! -e "../held-$tag/.minecraft/mods"', "Original root changed")
            if change == "link":
                guest_check(ui, base + "test -L Incoming/Canopy.jar && unlink Incoming/Canopy.jar && mv Incoming/replaced.jar Incoming/Canopy.jar", "Could not restore tagged source")
        send("Canopy.jar")
        ready()
        set_filter(ui, search, "", "Not an instance")
        dialog.get_by_id("resource-target-status", name="No matching instances.").wait_until_visible()
        submit.expect_disabled()
        set_filter(ui, search, "Not an instance", "WoolSource Forest Camp")
        source.expect_checked()
        source.click()
        source.expect_checked()
        imported()
        send("Canopy.jar")
        ready()
        choose()
        refused("The destination already contains content with this name.")
        for name, kind, folder in (("Forest.zip", "world save", "saves"), ("Aspen.zip", "resource pack", "resourcepacks"),
                                   ("Shade.zip", "shader pack", "shaderpacks"), ("Legacy.zip", "texture pack", "texturepacks"),
                                   ("Spruce.zip", "data pack", "datapacks")):
            send(name)
            ready(name)
            if kind == "data pack":
                set_filter(ui, search, "", "WoolSource")
                dialog.get_by_id("resource-target-status", name="No available instances for this resource.").wait_until_visible()
                source.expect_disabled()
                submit.expect_disabled()
                listing.click()
                layout(listing, grid)
                source.expect_disabled()
                submit.expect_disabled()
                cancel.click()
                continue
            choose()
            imported()
            if kind == "world save":
                guest_check(ui, base + "cmp -s saves/Forest/level.dat saves/Draft/level.dat", "World import changed level data")
            else:
                guest_check(ui, base + f"cmp -s Incoming/{name} {folder}/{name}", "Pack import changed the archive")
        ui.stop(app, menu=False)
        guest_check(ui, base + """test ! -e datapacks/Spruce.zip
            printf '\nGlobalDataPacksEnabled=true\n' >> ../instance.cfg
        """, "Unavailable data pack target was written")
        ui.launch(app)
        ax.get_by_id("instance/WoolSource").wait_until_visible(45)
        send("Spruce.zip")
        ready("Spruce.zip")
        choose()
        imported()
        ui.stop(app, menu=False)
        guest_check(ui, base + r'''
            test -f mods/Canopy.jar && test ! -L mods/Canopy.jar
            cmp -s Incoming/Canopy.jar mods/Canopy.jar
            test "$(stat -f %i Incoming/Canopy.jar)" != "$(stat -f %i mods/Canopy.jar)"
            test ! -e ../../Seed/.minecraft/mods/Canopy.jar
            cmp -s Incoming/Spruce.zip datapacks/Spruce.zip
        ''', "The resource was not independently installed only into the chosen instance")
