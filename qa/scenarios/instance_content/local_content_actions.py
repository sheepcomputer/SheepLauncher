# SPDX-License-Identifier: GPL-3.0-only
import base64
import gzip
import struct

from ax import AXError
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
            for policy in ("always", "never", "ask") if act == "policy" else ("ask",):
                menu("Aster")
                ax.get_by_id("server-edit").click()
                if act in ("name", "address"):
                    title, value = ("Name", "Cedar") if act == "name" else ("Server address", "127.0.0.1:4")
                    field = ax.get_by_role("AXTextField", name=title)
                    field.wait_until_visible()
                    try:
                        field.fill(value)
                    except AXError as error:
                        if error.reason not in ("unsupported", "different"):
                            raise
                        # The edit form initially focuses Name. Move one standard tab stop to Address.
                        if act == "address":
                            ui.key("tab")
                        ui.key("meta-a")
                        guest_check(ui, base + f"printf %s {value} | pbcopy", "Cannot stage synthetic edit input")
                        ui.key("meta-v")
                        ui.wait(value, exact=True)
                        print("Used keyboard focus, select-all and paste; guest display confirmed the edited value.", flush=True)
                else:
                    ax.get_by_id("server-resource-packs/" + policy).click()
                ax.get_by_id("save-file-edit").click()
                if act in ("name", "address"):
                    ax.get_by_id("save-file-edit").expect_absent(20)
                    guest_check(ui, base + f"grep -aFq '{value}' servers.dat", "Saved server value was absent from the persisted list")
                if act == "policy":
                    expected = {
                        "always": 'index($_,"acceptTextures\\x01")>=0',
                        "never": 'index($_,"acceptTextures\\x00")>=0',
                        "ask": 'index($_,"acceptTextures")<0',
                    }[policy]
                    guest_check(
                        ui,
                        base + "perl -0777 -ne 'exit !(" + expected + ")' servers.dat",
                        "Stored resource policy differed",
                    )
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
        ui.stop(app, menu=False)


def shot(ui, app, act):
    with content_fixture(ui, app, "focused_images") as base:
        guest_check(
            ui,
            base
            + f"printf '%s' {icon_data()} | base64 -D > original.png\ncp original.png screenshots/Aster.png\n",
            "Cannot seed synthetic screenshot",
        )
        ax = open_section(ui, app, "Screenshots", browse=False)
        row = ax.get_by_name("Aster.png")
        row.wait_until_visible()
        ax.get_by_id("screenshots-layout").click()
        ax.get_by_id("screenshots-layout/rows").click()
        ax.get_by_id(
            "screenshots-layout", name="Screenshot layout: Rows"
        ).wait_until_visible()

        def item():
            row.click()
            row.focus()
            ui.key("shift-f10")
            ax.get_by_id("screenshot-row-menu").wait_until_visible()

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
                guest_check(
                    ui,
                    base
                    + '''test "$(osascript -l JavaScript -e 'ObjC.import("AppKit"); var u=$.NSPasteboard.generalPasteboard.stringForType("public.file-url"); ObjC.unwrap($.NSURL.URLWithString(u).path)')" = "$PWD/screenshots/Aster.png"''',
                    "Copied URL did not equal tagged screenshot",
                )
            else:
                # Inspect the window through the same in-memory guest display path as other native views.
                # Checking NSWorkspace uses no Apple Events or Automation permission.
                guest_check(ui, base + """osascript -l JavaScript -e 'function run(args) { ObjC.import("AppKit"); var w=$.NSWorkspace.sharedWorkspace; var u=w.URLForApplicationToOpenURL($.NSURL.fileURLWithPath(args[0])); var expected=$.NSBundle.bundleWithURL(u).bundleIdentifier; if(!expected.isEqualToString(w.frontmostApplication.bundleIdentifier)) throw Error("viewer mismatch"); }' "$PWD/screenshots/Aster.png" >/dev/null""",
                            "The configured image viewer did not become frontmost")
                ui.wait("Aster")
                ui.key("meta-w")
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
            ui.key("meta-w")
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
            section = "Worlds" if world else "Screenshots"
            ax = open_section(ui, app, section, browse=False)
            add = ax.get_by_id("instance-worlds-import" if world else "instance-screenshots-add")
            for cancel in (True, False):
                add.click()
                ui.wait("Cancel", exact=True)
                if cancel:
                    ui.key("esc")
                    add.wait_until_actionable()
                    guest_check(ui, base + "test ! -e saves/Cedar && test ! -e screenshots/Cedar.png", "Canceled picker imported content")
                    continue
                ui.key("meta-shift-g")
                ui.key("meta-a")
                ui.type(source + "/" + file)
                time.sleep(.8)
                ui.key("enter")
                time.sleep(.8)
                ui.key("enter")
            ax.get_by_name("Cedar" if world else file).wait_until_visible(20)
            if world:
                guest_check(ui, base + f"cmp -s {source}/saves/Input/level.dat saves/Cedar/level.dat && test -f saves/Example/check",
                            "Imported world bytes differed or unrelated save changed")
            else:
                guest_check(ui, base + f"cmp -s {source}/{file} screenshots/{file} && test -f screenshots/check",
                            "Imported image bytes differed or unrelated file changed")
            ui.stop(app, menu=False)
        finally:
            guest_check(ui, base + f'test -f {source}/"$tag" && test ! -L {source} && rm -rf -- {source}', "Cannot remove tagged picker source")


def configured_tool(ui, app):
    from .world_refresh import world_file

    with content_fixture(ui, app, "world_tool") as base:
        cfg = base + 'cfg=../../../sheeplauncher.cfg\ntest -f "$cfg" && test ! -L "$cfg" || exit 71\n'
        guest_check(ui, cfg + world_file("ToolSource", "Tool Source")
                    + 'sed -n "/^WorldTools=/p" "$cfg" > tool-pref.saved', "Cannot prepare external tool fixture")
        try:
            guest_check(ui, cfg + r"""
                sed -i '' '/^WorldTools=/d' "$cfg"
                printf '%s\n' 'WorldTools="{\"WoolMarker\":\"/usr/bin/touch sheep-tool-ran\"}"' > tool-pref.new
                sed -i '' "1r tool-pref.new" "$cfg"
            """, "Cannot configure the synthetic world tool")
            ax = open_section(ui, app, "Worlds", browse=False)
            open_world_menu(ui, ax, "Tool Source")
            ax.get_by_id("world-tools").click()
            # The configured tool choices use a native menu, outside the GPUI AX tree.
            # With exactly one synthetic entry, choose it using the keyboard.
            ui.key("down")
            ui.key("enter")
            guest_check(ui, base + """
                for attempt in {1..30}; do
                    test ! -f saves/ToolSource/sheep-tool-ran || break
                    sleep 0.1
                done
                test -f saves/ToolSource/sheep-tool-ran && test ! -e saves/Example/sheep-tool-ran
            """, "Selected tool did not run in the tagged world")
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



def launch_target(ui, app, *, world):
    """Observe the selected destination handed to a wrapper that never starts Java."""
    import time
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
test "$2" = -- && test -f "$3"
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
        print("Verified synthetic " + expected + " launch target. Real client launch was excluded.", flush=True)
        raise RuntimeError("Target routing passed; real client launch requires explicit authorization.")
