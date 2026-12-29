# SPDX-License-Identifier: GPL-3.0-only
import base64
import gzip
import struct

from .online_resource_common import content_fixture, open_section, confirm_prompt
from .world_refresh import guest_check, open_world_menu
from .server_refresh import servers_dat, icon_data


def server(ui, app, act):
    with content_fixture(ui, app, "focused_server") as base:
        entries = [("Aster", "127.0.0.1:1"), ("Birch", "127.0.0.1:2")]
        guest_check(
            ui,
            base + servers_dat(entries) + "cp servers.dat baseline",
            "Could not seed tagged servers",
        )
        ax = open_section(ui, app, "Servers", browse=False)

        def readrows(names):
            for i, name in enumerate(names):
                ax.get_by_id(f"servers-row/{i}", name=name).wait_until_visible()

        def menu(name):
            row = ax.get_by_name(name)
            row.click()
            row.focus()
            ui.key("shift-f10")
            ax.get_by_id("servers-row-menu").wait_until_visible()

        readrows(["Aster", "Birch"])
        if act == "open":
            ui.wait("127.0.0.1:1")
            print("Confirmed the saved address visually because the table detail has no AX text node.", flush=True)
            guest_check(
                ui,
                base + "cmp -s servers.dat baseline",
                "Opening changed stored entries",
            )
        elif act == "add":
            for choice in ("cancel", "save"):
                ax.get_by_id("instance-servers-add").click()
                ax.get_by_id("server-add-name").fill("Cedar")
                ax.get_by_id("server-add-address").fill("127.0.0.1:3")
                ax.get_by_id(choice + "-file-edit").click()
                if choice == "cancel":
                    guest_check(
                        ui,
                        base + "cmp -s servers.dat baseline",
                        "Cancel changed server entries",
                    )
            readrows(["Aster", "Birch", "Cedar"])
        elif act in ("up", "down"):
            menu("Birch" if act == "up" else "Aster")
            ax.get_by_id("server-" + act).click()
            readrows(["Birch", "Aster"])
        elif act == "remove":
            for choice in ("Cancel", "Remove"):
                ax.get_by_role("AXButton", name="Remove Aster").click()
                confirm_prompt(ui, ax, choice)
                if choice == "Cancel":
                    guest_check(
                        ui,
                        base + "cmp -s servers.dat baseline",
                        "Cancel changed server list",
                    )
            readrows(["Birch"])
        else:
            if act == "name":
                menu("Aster")
                ax.get_by_id("server-edit").click()
                field = ax.get_by_id("server-edit-name", name="Name")
                field.fill("Rejected edit")
                guest_check(ui, base + servers_dat([entries[1], entries[0]]) + "cp servers.dat reordered",
                            "Could not rearrange the saved list while the edit was open")
                ax.get_by_id("save-file-edit").click()
                failure = ax.get_by_id("instance-servers-error", name="The server list changed. Select the servers again.")
                failure.wait_until_visible()
                ax.get_by_id("save-file-edit").wait_until_actionable()
                guest_check(ui, base + "cmp -s servers.dat reordered", "An outdated edit changed the new list")
                ax.get_by_id("cancel-file-edit").click()
                failure.expect_absent()
                ax.get_by_id("instance-servers-refresh").click()
                readrows(["Birch", "Aster"])
                guest_check(ui, base + "cp baseline servers.dat", "Could not restore the original saved list")
                ax.get_by_id("instance-servers-refresh").click()
                readrows(["Aster", "Birch"])
            for policy in ("always", "never", "ask") if act == "policy" else ("ask",):
                menu("Aster")
                ax.get_by_id("server-edit").click()
                if act in ("name", "address"):
                    title, value = ("Name", "Cedar") if act == "name" else ("Server address", "127.0.0.1:4")
                    ax.get_by_id(f"server-edit-{act}", name=title).fill(value)
                else:
                    radio = ax.get_by_id("server-resource-packs/" + policy)
                    radio.click()
                    radio.expect_checked()
                ax.get_by_id("save-file-edit").click()
                ax.get_by_id("save-file-edit").expect_absent(20)
                if act in ("name", "address"):
                    guest_check(ui, base + f"grep -aFq '{value}' servers.dat", "Saved server value was absent from the persisted list")
                if act == "policy":
                    expected = {
                        "always": 'index($_,"acceptTextures\\x01")>=0',
                        "never": 'index($_,"acceptTextures\\x00")>=0',
                        "ask": 'index($_,"acceptTextures")<0',
                    }[policy]
                    guest_check(
                        ui,
                        base + "test -s servers.dat && /usr/bin/perl -0777 -ne 'exit !(" + expected + ")' servers.dat",
                        f"Stored resource policy differed after saving {policy}",
                    )
                    readrows(["Aster", "Birch"])
                    menu("Aster")
                    ax.get_by_id("server-edit").click()
                    ax.get_by_id("server-resource-packs/" + policy).expect_checked()
                    ax.get_by_id("cancel-file-edit").click()
                    ax.get_by_id("save-file-edit").expect_absent()
        ui.stop(app, menu=False)
        ax = open_section(ui, app, "Servers", browse=False)
        readrows(
            {
                "up": ["Birch", "Aster"],
                "down": ["Birch", "Aster"],
                "add": ["Aster", "Birch", "Cedar"],
                "name": ["Cedar", "Birch"],
                "remove": ["Birch"],
            }.get(act, ["Aster", "Birch"])
        )
        if act in ("address", "name"):
            old_value, new_value = ("127.0.0.1:1", "127.0.0.1:4") if act == "address" else ("Aster", "Cedar")
            guest_check(ui, base + f"grep -aFq '{new_value}' servers.dat && ! grep -aFq '{old_value}' servers.dat && grep -aFq 'Birch' servers.dat",
                        "Edit did not persist exactly the replacement value alongside the other server")
            if act == "address":
                ui.wait(new_value)
        if act == "policy":
            menu("Aster")
            ax.get_by_id("server-edit").click()
            ax.get_by_id("server-resource-packs/ask").expect_checked()
            ax.get_by_id("cancel-file-edit").click()
        ui.stop(app, menu=False)
        if act == "add":
            # Keep the root terminator within the 16 MiB read limit.
            guest_check(ui, base + servers_dat([("Boundary", "127.0.0.1:1")]) + r"""
                /usr/bin/perl -0777 -ne '
                    chop;
                    my $count = 16 * 1024 * 1024 - length($_) - 14;
                    print $_, pack("CnA5CN", 9, 5, "extra", 1, $count), ("\0" x ($count + 1))
                ' servers.dat > boundary
                cp boundary servers.dat
            """, "Could not create a readable server list at the file limit")
            ax = open_section(ui, app, "Servers", browse=False)
            readrows(["Boundary"])
            ax.get_by_id("instance-servers-add").click()
            ax.get_by_id("server-add-name").fill("Too many")
            ax.get_by_id("server-add-address").fill("127.0.0.1:3")
            ax.get_by_id("save-file-edit").click()
            ax.get_by_id("server-add-error", name="Could not save servers.dat.").wait_until_visible()
            ax.get_by_id("server-add-name").run("value", value="Too many")
            ax.get_by_id("cancel-file-edit").click()
            ui.stop(app, menu=False)
            ax = open_section(ui, app, "Servers", browse=False)
            readrows(["Boundary"])
            ax.get_by_id("servers-row/1").expect_absent()
            guest_check(ui, base + "cmp -s boundary servers.dat", "A failed add changed the saved server list")
            ui.stop(app, menu=False)


def check_read_only_screenshot_removal(ui, ax, base):
    folder = base + """
        test -d screenshots && test ! -L screenshots || exit 71
    """
    guest_check(ui, folder + """
        stat -f '%d:%i' screenshots > folder-id
        stat -f '%Lp' screenshots > folder-mode
        stat -f '%d:%i' screenshots/Aster.png > image-id
    """, "Could not record the screenshot fixture identity and permissions")
    folder += "stat -f '%d:%i' screenshots | cmp -s - folder-id\n"
    try:
        guest_check(ui, folder + "chmod a-w screenshots && test ! -w screenshots",
                    "Could not make the tagged screenshot folder read-only")
        for choice in ("Cancel", "Move to Trash"):
            ax.get_by_role("AXButton", name="Delete Aster.png").click()
            confirm_prompt(ui, ax, choice)
            if choice == "Move to Trash":
                ax.get_by_id(
                    "instance-screenshots-error", name="Could not remove the selected content."
                ).wait_until_visible(20)
            ax.get_by_name("Aster.png").wait_until_visible()
            guest_check(ui, folder + """
                test ! -w screenshots
                stat -f '%d:%i' screenshots/Aster.png | cmp -s - image-id
                cmp -s original.png screenshots/Aster.png
                test -f screenshots/check
            """, "Cancellation or failed removal changed the read-only screenshot fixture")
    finally:
        guest_check(ui, folder + """
            chmod "$(cat folder-mode)" screenshots
            stat -f '%Lp' screenshots | cmp -s - folder-mode
        """, "Could not restore the tagged screenshot folder permissions")


def check_screenshot_clipboard(ui, base, *, multiple):
    expected = ' "$PWD/screenshots/Birch.png"' if multiple else ""
    guest_check(ui, base + """
        result=$(/usr/bin/osascript -l JavaScript -e '
            ObjC.import("AppKit")
            function run(expected) {
                const items = $.NSPasteboard.generalPasteboard.pasteboardItems
                // JavaScript for Automation can bridge NSUInteger as a string.
                const count = Number(items.count)
                if (count !== expected.length) return "count"
                const paths = []
                for (let i = 0; i < count; i++) {
                    const value = items.objectAtIndex(i).stringForType("public.file-url")
                    const url = $.NSURL.URLWithString(value)
                    if (!url.isFileURL) return "type"
                    paths.push(ObjC.unwrap(url.path))
                }
                return JSON.stringify(paths.sort()) === JSON.stringify(expected.sort()) ? "match" : "paths"
            }
        ' "$PWD/screenshots/Aster.png" """ + expected + """) || exit 75
        case "$result" in
            match) ;;
            count) exit 72 ;;
            type) exit 73 ;;
            paths) exit 74 ;;
            *) exit 75 ;;
        esac
    """, "Unexpected screenshot clipboard for " + ("two files" if multiple else "one file"))
    print("Verified exact clipboard file URLs for", 2 if multiple else 1, "screenshots", flush=True)


def check_multiple_screenshot_files(ui, ax, base, row):
    import time
    from ..workspace import pointer_scale

    # Only a pointer click carries the Shift modifier to the screenshot row.
    second = ax.get_by_id("screenshot-row/1", name="Birch.png").wait_until_visible()
    scale = pointer_scale(ui)
    x, y, width, height = second.frame()
    ui.screen.mouseMove((x + width // 2) * scale, (y + height // 2) * scale)
    ui.screen.keyDown("shift")
    try:
        time.sleep(.25)
        ui.screen.mousePress(1)
        time.sleep(.25)
    finally:
        ui.screen.keyUp("shift")
    row.expect_selected()
    second.expect_selected()
    row.focus()
    ui.key("shift-f10")
    ax.get_by_id("screenshot-row-menu").wait_until_visible()
    ax.get_by_id("screenshot-copy-image").expect_disabled()
    ax.get_by_id("screenshot-copy-files").click()
    check_screenshot_clipboard(ui, base, multiple=True)
    print("Used Shift-click at the AX row center to select both screenshots.", flush=True)


def shot(ui, app, act):
    with content_fixture(ui, app, "focused_images") as base:
        guest_check(
            ui,
            base
            + f"printf '%s' {icon_data()} | base64 -D > original.png\ncp original.png screenshots/Aster.png\n",
            "Cannot seed synthetic screenshot",
        )
        if act == "files":
            guest_check(ui, base + """
                cp original.png screenshots/Birch.png
                cp original.png screenshots/Cedar.png
                touch -t 202501010102 screenshots/Aster.png
                touch -t 202501010101 screenshots/Birch.png
                touch -t 202501010100 screenshots/Cedar.png
            """, "Cannot seed adjacent screenshots and an unselected file")

        def open_rows():
            # Each new editor starts in Grid. Only Rows exposes the Delete button.
            ax = open_section(ui, app, "Screenshots", browse=False)
            ax.get_by_name("Aster.png").wait_until_visible()
            ax.get_by_id("screenshots-layout").click()
            ax.get_by_id("screenshots-layout/rows").click()
            ax.get_by_id("screenshots-layout", name="Screenshot layout: Rows").wait_until_visible()
            return ax, ax.get_by_id("screenshot-row/0", name="Aster.png").wait_until_visible()

        ax, row = open_rows()

        def item():
            row.click()
            row.focus()
            ui.key("shift-f10")
            ax.get_by_id("screenshot-row-menu").wait_until_visible()

        if act == "replacement":
            message = "The selected screenshot changed. Refresh Screenshots and try again."
            for operation in ("rename", "remove"):
                print("Checking stale screenshot", operation, flush=True)
                if operation == "rename":
                    item()
                    ax.get_by_id("screenshot-rename").click()
                    field = ax.get_by_id("screenshot-rename-name")
                    field.fill("Birch")
                    field.focus()
                else:
                    ax.get_by_role("AXButton", name="Delete Aster.png").click()
                    ax.get_by_role("AXButton", name="Move to Trash").wait_until_visible()
                guest_check(ui, base + r"""
                    test ! -L screenshots && test ! -L screenshots/Aster.png || exit 71
                    cp original.png next.png
                    test ! next.png -ef screenshots/Aster.png
                    mv -f next.png screenshots/Aster.png
                    stat -f '%d:%i' screenshots/Aster.png > expected-owner
                """, "Could not replace the selected screenshot")
                if operation == "rename":
                    ui.key("enter")
                else:
                    confirm_prompt(ui, ax, "Move to Trash")
                ax.get_by_id("instance-screenshots-error", name=message).wait_until_visible(20)
                if operation == "rename":
                    field.focus()
                    ui.key("esc")
                    field.expect_absent()
                ui.stop(app, menu=False)
                guest_check(ui, base + r"""
                    test ! -e screenshots/Birch.png
                    test -f screenshots/check
                    cmp -s original.png screenshots/Aster.png
                    stat -f '%d:%i' screenshots/Aster.png | cmp -s - expected-owner
                """, "A stale screenshot edit changed the replacement")
                ax, row = open_rows()
                ax.get_by_id("instance-screenshots-error", name=message).expect_absent()
            print("Stale screenshot rename and deletion preserved both replacements after restart.", flush=True)
        if act == "gallery":
            guest_check(
                ui,
                base + "cp original.png screenshots/Newer.png",
                "Cannot add newest fixture",
            )
            ax.get_by_id("screenshot-row/0", name="Newer.png").wait_until_visible(20)
            ax.get_by_id("screenshots-layout").click()
            ax.get_by_id("screenshots-layout/grid").click()
            ax.get_by_id(
                "screenshots-layout", name="Screenshot layout: Grid"
            ).wait_until_visible()
        if act == "rename":
            for choice in ("cancel", "save"):
                item()
                ax.get_by_id("screenshot-rename").click()
                name = ax.get_by_id("screenshot-rename-name")
                name.fill("Birch")
                name.focus()
                ui.key("esc" if choice == "cancel" else "enter")
                if choice == "cancel":
                    guest_check(
                        ui,
                        base
                        + "cmp -s original.png screenshots/Aster.png && test ! -e screenshots/Birch.png",
                        "Rename cancel changed file",
                    )
            ax.get_by_name("Birch.png").wait_until_visible()
            guest_check(
                ui,
                base
                + "cmp -s screenshots/Birch.png original.png && test ! -e screenshots/Aster.png",
                "Rename failed to preserve bytes",
            )
        if act == "remove":
            check_read_only_screenshot_removal(ui, ax, base)
            for choice in ("Cancel", "Move to Trash"):
                ax.get_by_role("AXButton", name="Delete Aster.png").click()
                confirm_prompt(ui, ax, choice)
                if choice == "Cancel":
                    guest_check(
                        ui,
                        base + "cmp -s screenshots/Aster.png original.png",
                        "Delete cancel changed file",
                    )
            row.expect_absent()
            guest_check(
                ui,
                base + "test ! -e screenshots/Aster.png && test -f screenshots/check",
                "Wrong file removal",
            )
        if act in ("image", "files", "open"):
            item()
            action = {
                "image": "screenshot-copy-image",
                "files": "screenshot-copy-files",
                "open": "screenshot-view",
            }[act]
            ax.get_by_id(action).click()
            if act == "image":
                guest_check(
                    ui,
                    base
                    + """osascript -l JavaScript -e 'ObjC.import("AppKit"); var im=$.NSImage.alloc.initWithPasteboard($.NSPasteboard.generalPasteboard); if(!im || im.size.width!==64 || im.size.height!==64) throw Error("unexpected pixels")' >/dev/null""",
                    "Image clipboard dimensions differ",
                )
            elif act == "files":
                check_screenshot_clipboard(ui, base, multiple=False)
                check_multiple_screenshot_files(ui, ax, base, row)
            else:
                # Inspect the window through the same in-memory guest display path as other native views.
                # Checking NSWorkspace uses no Apple Events or Automation permission.
                guest_check(ui, base + """osascript -l JavaScript -e 'function run(args) { ObjC.import("AppKit"); var w=$.NSWorkspace.sharedWorkspace; var u=w.URLForApplicationToOpenURL($.NSURL.fileURLWithPath(args[0])); var expected=$.NSBundle.bundleWithURL(u).bundleIdentifier; if(!expected.isEqualToString(w.frontmostApplication.bundleIdentifier)) throw Error("viewer mismatch"); }' "$PWD/screenshots/Aster.png" >/dev/null""",
                            "The configured image viewer did not become frontmost")
                ui.wait("Aster")
                ui.command_key("w")
        ui.stop(app, menu=False)


def screenshot_folder(ui, app):
    with content_fixture(ui, app, "screenshot_directory") as base:
        ax = open_section(ui, app, "Screenshots", browse=False)
        ax.get_by_id("instance-screenshots-open-folder").click()
        from ..mod_loaders.version_folders import verify_destination
        verify_destination(ui, base + "cd ../..\n", ".minecraft/screenshots")
        ui.stop(app, menu=False)


def world(ui, app, act):
    with content_fixture(ui, app, "focused_world") as base:
        nbt = (
            b"\x0a\x00\x00\x0a\x00\x04Data\x08\x00\x09LevelName\x00\x05Aster\x04\x00\x0aRandomSeed"
            + struct.pack(">q", 4321098765)
            + b"\x03\x00\x08GameType\x00\x00\x00\x01\x00\x00"
        )
        encoded = base64.b64encode(gzip.compress(nbt)).decode()
        guest_check(
            ui,
            base
            + f"mkdir saves/Named\nprintf %s {encoded} | base64 -D > saves/Named/level.dat\nprintf %s {icon_data()} | base64 -D > saves/Named/icon.png\ncp -R saves/Named original",
            "Cannot seed synthetic world",
        )
        ax = open_section(ui, app, "Worlds", browse=False)
        row = ax.get_by_name("Aster")
        row.wait_until_visible()
        if act == "open":
            ui.wait("Creative")
            print("Read the game-mode cell visually because it has no AX text node.", flush=True)
        if act == "seed":
            open_world_menu(ui, ax, "Aster")
            ax.get_by_id("world-copy-seed").click()
            guest_check(
                ui, base + 'test "$(pbpaste)" = 4321098765', "Clipboard seed differed"
            )
        if act == "folder":
            open_world_menu(ui, ax, "Aster")
            ax.get_by_id("world-reveal").click()
            ui.wait("Named")
            ui.key("meta-alt-c")
            guest_check(
                ui,
                base + 'test "$(pbpaste)" = "$PWD/saves/Named"',
                "Finder did not reveal selected world",
            )
            ui.command_key("w")
        if act == "icon":
            for choice in ("Cancel", "Reset Icon"):
                open_world_menu(ui, ax, "Aster")
                ax.get_by_id("world-reset-icon").click()
                confirm_prompt(ui, ax, choice)
                if choice == "Cancel":
                    guest_check(
                        ui,
                        base + "diff -qr saves/Named original >/dev/null",
                        "Reset cancel changed world",
                    )
            guest_check(
                ui,
                base
                + "test ! -e saves/Named/icon.png && cmp -s saves/Named/level.dat original/level.dat",
                "Icon reset changed world data or left icon",
            )
        else:
            guest_check(
                ui,
                base + "diff -qr saves/Named original >/dev/null",
                "World inspection changed saved data",
            )
        ui.stop(app, menu=False)


def export_world(ui, app):
    from .world_refresh import world_file

    with content_fixture(ui, app, "world_export") as base:
        guest_check(ui, base + world_file("Named", "Aster") + """
            mkdir saves/Named/region
            printf 'session in use' > saves/Named/session.lock
            printf 'nested data' > saves/Named/region/session.lock
            printf 'synthetic chunk' > saves/Named/region/r.0.0.mca
            cp -R saves original
            test ! -e ../exports/Named.zip
        """, "Cannot seed a world for local ZIP export")

        def export_menu(ax):
            open_world_menu(ui, ax, "Aster")
            item = ax.get_by_id("world-export", name="Export ZIP").wait_until_actionable()
            if not {"AXMenuItem", "id", "AXPress"}.issubset(item.inspect()):
                raise AssertionError("Export ZIP must be an actionable, labeled menu item")
            return item

        ax = open_section(ui, app, "Worlds", browse=False)
        export_menu(ax)
        ui.key("esc")
        ax.get_by_id("worlds-row-menu").expect_absent()
        guest_check(ui, base + "test ! -e ../exports/Named.zip", "Dismissing the menu exported a world")
        export_menu(ax).click()
        ui.wait("Named")
        ui.key("meta-alt-c")
        guest_check(ui, base + r"""
            out="$(dirname "$PWD")/exports/Named.zip"
            test -f "$out" && test ! -L "$out" && test "$(pbpaste)" = "$out" || exit 63
            unzip -Z1 "$out" | LC_ALL=C sort > listing
            printf '%s\n' Named/ Named/level.dat Named/region/ Named/region/r.0.0.mca Named/region/session.lock | cmp -s - listing
            for file in level.dat region/session.lock region/r.0.0.mca; do
                unzip -p "$out" "Named/$file" | cmp -s - "original/Named/$file" || exit 64
            done
            diff -qr original saves >/dev/null
            cp "$out" exported
            stat -f '%d:%i' "$out" > exported-id
            printf '' | pbcopy
        """, "Finder selection, ZIP entries, original save or exported bytes did not match")
        ui.command_key("w")
        ui.stop(app, menu=False)
        guest_check(ui, base + "printf 'another chunk' > saves/Named/region/r.0.0.mca",
                    "Could not edit the synthetic world before the collision check")
        ax = open_section(ui, app, "Worlds", browse=False)
        export_menu(ax).click()
        ax.get_by_id("instance-worlds-error",
                     name="An export with this name already exists in the instance exports folder.").wait_until_visible()
        ui.stop(app, menu=False)
        guest_check(ui, base + r"""
            cmp -s exported ../exports/Named.zip
            stat -f '%d:%i' ../exports/Named.zip | cmp -s - exported-id
            test "$(cat saves/Named/region/r.0.0.mca)" = 'another chunk'
            cmp -s saves/Named/level.dat original/Named/level.dat
            cmp -s saves/Named/session.lock original/Named/session.lock
        """, "A ZIP collision overwrote the export or changed the source world")
        print("Verified Finder reveal by visible selection and Copy Path. Export omitted only the root lock and survived a collision after restart.", flush=True)


def imported_file(ui, app, *, world):
    import time
    import uuid
    from .world_refresh import world_file

    with content_fixture(ui, app, "content_import") as base:
        source = "/private/tmp/woolimport" + uuid.uuid4().hex
        file = "Cedar.zip" if world else "Cedar.png"
        guest_check(ui, base + f"umask 077\nmkdir {source}\ntouch {source}/$tag", "Cannot prepare picker fixture")
        try:
            if world:
                guest_check(ui, base + f"cd {source}\n" + world_file("Input", "Cedar")
                            + "cd saves/Input && zip -q ../../Cedar.zip level.dat", "Cannot prepare world ZIP")
            else:
                guest_check(ui, base + f"printf %s {icon_data()} | base64 -D > {source}/{file}", "Cannot prepare input image")
                from io import BytesIO
                from PIL import Image

                jpeg = BytesIO()
                Image.new("RGB", (64, 64), (20, 140, 95)).save(jpeg, format="JPEG")
                encoded = base64.b64encode(jpeg.getvalue()).decode("ascii")
                guest_check(ui, base + f"""
                    printf %s {encoded} | base64 -D > original.jpeg
                    cp original.jpeg {source}/Birch.jpeg
                """, "Cannot prepare synthetic JPEG")
            section = "Worlds" if world else "Screenshots"
            ax = open_section(ui, app, section, browse=False)
            add = ax.get_by_id("instance-worlds-import" if world else "instance-screenshots-add")

            def pick(filename, *, cancel=False):
                add.click()
                ui.wait("Cancel", exact=True)
                if cancel:
                    ui.key("esc")
                    add.wait_until_actionable()
                    guest_check(ui, base + "test ! -e saves/Cedar && test ! -e screenshots/Cedar.png", "Canceled picker imported content")
                    return
                ui.command_key("shift-g")
                ui.command_key("a")
                ui.type(source + "/" + filename)
                time.sleep(.8)
                ui.key("enter")
                time.sleep(.8)
                ui.key("enter")

            pick(file, cancel=True)
            pick(file)
            ax.get_by_name("Cedar" if world else file).wait_until_visible(20)
            if world:
                guest_check(ui, base + f"cmp -s {source}/saves/Input/level.dat saves/Cedar/level.dat && test -f saves/Example/check",
                            "Imported world bytes differed or unrelated save changed")
            else:
                guest_check(ui, base + f"cmp -s {source}/{file} screenshots/{file} && test -f screenshots/check",
                            "Imported image bytes differed or unrelated file changed")
                add.wait_until_actionable()
                pick("Birch.jpeg")
                ax.get_by_name("Birch.jpeg").wait_until_visible(20)
                verify_images = base + f"""
                    cmp -s original.jpeg {source}/Birch.jpeg
                    cmp -s original.jpeg screenshots/Birch.jpeg
                    cmp -s {source}/Cedar.png screenshots/Cedar.png
                    test -f screenshots/check
                """
                guest_check(ui, verify_images, "JPEG import changed the source or either screenshot")
                ui.stop(app, menu=False)
                ax = open_section(ui, app, "Screenshots", browse=False)
                ax.get_by_name("Cedar.png").wait_until_visible(20)
                ax.get_by_name("Birch.jpeg").wait_until_visible(20)
                guest_check(ui, verify_images, "Imported PNG or JPEG changed after restart")
            ui.stop(app, menu=False)
        finally:
            guest_check(ui, base + f'test -f {source}/"$tag" && test ! -L {source} && rm -rf -- {source}', "Cannot remove tagged picker source")


def configured_tool(ui, app):
    from .world_refresh import world_file

    with content_fixture(ui, app, "world_tool") as base:
        cfg = base + 'cfg=../../../sheeplauncher.cfg\ntest -f "$cfg" && test ! -L "$cfg" || exit 71\n'
        guest_check(ui, cfg + world_file("Tool $WORLD_PATH", "Tool Source")
                    + 'sed -n "/^WorldTools=/p" "$cfg" > tool-pref.saved', "Cannot prepare external tool fixture")
        try:
            guest_check(ui, cfg + r"""
                cat > 'saves/Tool $WORLD_PATH/sheep-tool-check.sh' <<'SCRIPT'
set -eu
here=$(pwd -P)
test "$#" -eq 4 && test "$1" = "$here" && test "$2" = "$here" || exit 73
test "$3" = '$WORLD_PATH_SUFFIX' && test "$4" = "$here:$here" || exit 74
test -s level.dat && touch sheep-tool-ran
SCRIPT
                sed -i '' '/^WorldTools=/d' "$cfg"
                printf '%s\n' 'WorldTools="{\"WoolMarker\":\"/bin/sh ./sheep-tool-check.sh ${WORLD_PATH} $WORLD_PATH $WORLD_PATH_SUFFIX $WORLD_PATH:${WORLD_PATH}\"}"' > tool-pref.new
                sed -i '' "1r tool-pref.new" "$cfg"
            """, "Cannot configure the synthetic world tool")
            ax = open_section(ui, app, "Worlds", browse=False)
            open_world_menu(ui, ax, "Tool Source")
            ax.get_by_id("world-tools").click()
            ax.get_by_id("world-tools-menu/0", name="WoolMarker").click()
            guest_check(ui, base + r"""
                world='saves/Tool $WORLD_PATH'
                for attempt in {1..30}; do
                    test ! -f "$world/sheep-tool-ran" || break
                    sleep 0.1
                done
                test -f "$world/sheep-tool-ran" && test ! -e saves/Example/sheep-tool-ran || exit 1
            """, "Selected tool did not receive the correct world directory and arguments")
        finally:
            try:
                if ui.process and ui.process.poll() is None:
                    ui.key("esc")
                    ui.stop(app, menu=False)
            finally:
                guest_check(ui, cfg + r"""
                    sed -i '' '/^WorldTools=/d' "$cfg"
                    sed -i '' "1r tool-pref.saved" "$cfg"
                    sed -n '/^WorldTools=/p' "$cfg" | cmp -s - tool-pref.saved
                """, "Could not verify restoration of the world tool preference")



def wrapper_target(ui, app, *, world):
    """Observe the selected destination handed to a wrapper that never starts Java."""
    import time
    from ..instance_management import shortcut_game as game
    from ..launching import expect_console_diagnostic
    from ..launching.runtime_arguments import fixture as wrapper_fixture
    from ..launching.stop import preserve_workspace
    from .world_refresh import world_file

    with preserve_workspace(ui, app) as root:
        wrapper_fixture(ui, root)
        base = root + 'test -f "WoolSource/$tag" && cd WoolSource/.minecraft || exit 71\n'
        guest_check(ui, base + world_file("CedarWorld", "Cedar World")
                    + servers_dat([("Cedar Server", "127.0.0.1:25561")]), "Cannot seed tagged launch targets")
        # The launcher protocol sends the destination before identity or session arguments.
        # Emit only a fixed marker after recognizing the selected synthetic destination.
        guest_check(ui, root + r"""
            cd WoolSource
            grep -Fq "WrapperCommand=/bin/sh $PWD/qa-wrapper.sh $PWD -- $tag" instance.cfg
            cat > qa-wrapper.sh <<'PROBE'
set -eu
cd "$1"
test "$2" = --
test -f "$3"
touch wrapper-started
address=no
while IFS= read -r line; do
    case "$line" in
        'worldName CedarWorld') printf world > target-observed; exit 71 ;;
        'serverAddress 127.0.0.1') address=yes ;;
        'serverPort 25561') test "$address" = yes && printf server > target-observed; exit 71 ;;
        'param '*|'userName '*|'sessionId '*) exit 71 ;;
    esac
done
exit 71
PROBE
        """, "Cannot install the non-launching target recorder")
        page = "Worlds" if world else "Servers"
        ax = open_section(ui, app, page, browse=False)
        if world:
            join = ax.get_by_role("AXButton", name="Join Cedar World")
            join.wait_until_actionable()
            guest_check(ui, base + """
                mv saves/CedarWorld prior-world
                cp -R prior-world saves/CedarWorld
                [[ ! saves/CedarWorld -ef prior-world ]] || exit 70
            """, "Could not substitute a disposable world before Join")
            game.mark_launch(ui, root)
            join.click()
            deadline = time.monotonic() + 30
            while game.rate_limit(ui, root) != "failed-validation":
                if time.monotonic() >= deadline:
                    raise AssertionError("A stale world selection was not rejected before launch.")
                time.sleep(.2)
            expect_console_diagnostic(ax, "The selected world changed. Refresh Worlds and try again.")
            guest_check(ui, base + """
                test ! -e ../wrapper-started
                test ! -e ../target-observed
                test ! -e logs/latest.log
                diff -qr prior-world saves/CedarWorld >/dev/null
            """, "A stale selection ran a wrapper, started a game or modified a save")
            ui.stop(app, menu=False)
            print("Repeated folder name rejected before the wrapper or game ran.", flush=True)
            ax = open_section(ui, app, page, browse=False)
        ax.get_by_role("AXButton", name="Join " + ("Cedar World" if world else "Cedar Server")).click()
        expected = "world" if world else "server"
        deadline = time.monotonic() + 120
        while time.monotonic() < deadline:
            if ui.shell(base + f'if test -f ../target-observed && grep -Fxq {expected} ../target-observed; then printf observed; fi') == "observed":
                break
            time.sleep(1)
        else:
            raise TimeoutError("The selected synthetic destination did not reach the non-launching wrapper.")
        guest_check(ui, base + 'test ! -e logs/latest.log', "The target-only fixture unexpectedly produced a game log")
        print("Verified the synthetic " + expected + " target at the wrapper.", flush=True)


def connection_evidence(ui, base, port):
    # Return only fixed booleans. The guest must never export the log or a
    # network packet, including when the game or the listener failed.
    probes = {
        "log": 'test -s "$log" && test ! -L "$log"',
        "player": '''grep -Fq 'Setting user:' "$log"''',
        "client": '''/usr/sbin/lsof -a -c java -t "$log" 2>/dev/null | grep -q .''',
        "connection": '''grep -Fq 'Connecting to ' "$log"''',
        "endpoint": f'''grep -Fq 'Connecting to 127.0.0.1, {port}' "$log"''',
        "listener": '''kill -0 "$(cat WoolSource/.minecraft/status-pid)" 2>/dev/null''',
        **{item: f"test -f WoolSource/.minecraft/{item}" for item in (
            "socket-accepted", "handshake-complete", "status-observed", "login-intent",
            "login-port", "login-localhost", "login-observed",
        )},
    }
    checks = "\n".join(f"if {probe}; then printf 1; else printf 0; fi" for probe in probes.values())
    flags = ui.shell(base + checks)
    if len(flags) != len(probes) or set(flags) - set("01"):
        return "Guest diagnostics unavailable"
    return ", ".join(f"{key}={flag}" for key, flag in zip(probes, flags))


def launch_target(ui, app, *, world):
    from ..instance_management import shortcut_game as game
    from ..instance_settings.window_layout_guards import launch, quit_game
    from ..workspace.single_instance import launch_fixture, same_process
    from .server_refresh import loopback_server

    wrapper_target(ui, app, world=world)
    with launch_fixture(ui, app) as (base, ax):
        def join(page, name):
            ax.get_by_id("sidebar-overview").click()
            ax.get_by_id("editor-nav-" + page).click()
            button = ax.get_by_role("AXButton", name="Join " + name)
            if not {"AXButton", "id", "AXPress"}.issubset(button.wait_until_actionable().inspect()):
                raise AssertionError("Selected destination lacks a labeled Join button.")
            game.mark_launch(ui, base)
            button.click()

        if world:
            launch(ui, ax, base)
            game.create_world(ui)
            entered = r'''test -s "$world/level.dat" && grep -q 'joined the game' "$log" &&
                /usr/sbin/lsof -a -c java -t "$world/session.lock" 2>/dev/null | grep -q .'''
            game.wait_for(ui, base, entered, "The synthetic save did not start", 240)
            game.leave_world(ui, base)
            quit_game(ui, base)
            ax.get_by_id("instance/WoolSource").wait_until_visible(30)
            guest_check(ui, base + 'mv "$log" "WoolSource/initial-$tag.log"', "Cannot isolate the creation log")
            join("Worlds", "New World")
            game.wait_for(ui, base, entered, "Join did not enter and lock the selected save", 300, starting=True)
            game.check_player(ui, base, False)
            same_process(ui, base)
            game.leave_world(ui, base)
            quit_game(ui, base)
            guest_check(ui, base + r'''
                test -s "$world/level.dat"
                ! /usr/sbin/lsof -t "$world/session.lock" "$log" >/dev/null 2>&1
            ''', "The client did not preserve and release the selected save")
            print("Entered and released the selected disposable world in the signed-in client.", flush=True)
        else:
            folder = base + 'cd WoolSource/.minecraft || exit 71\n'
            with loopback_server(ui, folder) as port:
                guest_check(ui, folder + servers_dat([("Cedar Server", "127.0.0.1:" + port)])
                            + "test ! -e login-observed && cp servers.dat servers.before",
                            "Cannot seed the saved loopback target")
                join("Servers", "Cedar Server")
                connected = rf'''grep -Fq 'Connecting to 127.0.0.1, {port}' "$log" &&
                    grep -Fxq loopback WoolSource/.minecraft/login-observed &&
                    /usr/sbin/lsof -a -c java -t "$log" 2>/dev/null | grep -q .'''
                try:
                    game.wait_for(ui, base, connected, "The selected loopback endpoint did not receive a login handshake",
                                  300, starting=True)
                except (AssertionError, TimeoutError):
                    print("Server launch evidence", connection_evidence(ui, base, port), flush=True)
                    raise
                game.check_player(ui, base, False)
                same_process(ui, base)
                ax.get_by_id("toggle-instance-sidebar", name="Show Instance Sidebar").click(20)
                ax.get_by_id("sidebar-stop", name="Stop Game").click(20)
                ax.within("stop-game-dialog").get_by_id("stop-game-confirm").click()
                game.wait_for(ui, base, '! /usr/sbin/lsof -t "$log" >/dev/null 2>&1',
                              "The client did not release its log", 60)
                guest_check(ui, folder + "cmp -s servers.before servers.dat", "Join changed the saved server list")
                print("The loopback server received the signed-in client's login handshake and disconnected.", flush=True)
        ax.get_by_id("instance/WoolSource").wait_until_visible(30)
        same_process(ui, base)
        ui.stop(app, menu=False)
        guest_check(ui, base + r'''
            ! grep -Eq '^(InstanceAccountId|JoinWorldOnLaunch|JoinServerOnLaunchAddress)=.' "$cfg"
        ''', "Joining changed the saved startup preferences")
