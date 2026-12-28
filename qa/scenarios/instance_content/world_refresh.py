# SPDX-License-Identifier: GPL-3.0-only
"""Refresh synthetic worlds in a signed-in Sheep instance."""

import base64
import gzip
import shlex
import struct
import subprocess

from ax import AXError
from ..instance_management.copy import fixture


def nested_metadata():
    values = bytes(range(251)) * 1000
    return (b"\x0a\0\x03mod" + b"\x0a\0\x01x" * 90 + b"\x09\0\x05extra\x01"
            + struct.pack(">I", len(values)) + values + bytes(91))


def world_file(folder, name, extra=b""):
    name_bytes = name.encode("ascii")
    nbt = (
        b"\x0a\x00\x00\x0a\x00\x04Data\x08\x00\x09LevelName"
        + struct.pack(">H", len(name_bytes))
        + name_bytes
        + extra
        + b"\x00\x00"
    )
    data = base64.b64encode(gzip.compress(nbt, mtime=0)).decode("ascii")
    path = shlex.quote(f"saves/{folder}")
    return f"mkdir -p {path}\nprintf '%s' {shlex.quote(data)} | /usr/bin/base64 -D > {path}/level.dat\n"


def guest_check(ui, script, failure):
    try:
        ui.shell(script)
    except subprocess.CalledProcessError as error:
        raise AssertionError(f"{failure} (guest status {error.returncode}).") from None


def set_filter(ui, field, before, after):
    try:
        field.fill(after, timeout=3)
    except AXError as error:
        if error.reason != "unsupported":
            raise
        field.run("value", value=before)
        field.focus()
        ui.command_key("a")
        if after:
            ui.type(after)
        else:
            ui.key("bsp")
        print("Used keyboard input for the filter because AXValue is not writable.", flush=True)
    field.run("value", value=after)


def open_world_menu(ui, ax, name):
    row = ax.get_by_name(name)
    row.focus()
    ui.key("shift-f10")
    ax.get_by_id("worlds-row-menu").wait_until_visible()


def exercise(ui, app, *, edits_only=False):
    from .online_resource_common import confirm_prompt

    with fixture(ui, app, "world_refresh", unique=True) as root:
        base = root + r'''
            set -o pipefail
            test -d WoolSource && test ! -L WoolSource && test -f "WoolSource/$tag" && test ! -L "WoolSource/$tag" || exit 1
            cd WoolSource/.minecraft
        '''
        before, after = "Canopy Original", "Canopy Updated"
        removed, added, hidden = "Canopy Removed", "Canopy Added", "Meadow Reserve"
        extra = nested_metadata()
        guest_check(ui, base + world_file("Survivor", before) + world_file("Removed", removed, extra)
                    + world_file("Hidden", hidden), "Could not seed disposable worlds")
        ui.launch(app)
        ax = ui.ax(app)
        ax.get_by_id("instance/WoolSource").click(45)
        ax.get_by_id("instance-sidebar", name="Selected instance: WoolSource").wait_until_visible()
        ax.get_by_id("sidebar-overview").click()
        nav = ax.get_by_id("editor-nav-Worlds", name="Worlds")
        nav.click()
        ax.get_by_id("editor-nav-Worlds", name="Worlds, selected").wait_until_visible()
        refresh = ax.get_by_id("instance-worlds-refresh", name="Refresh")
        refresh.wait_until_actionable(25)
        if not {"AXButton", "id", "AXPress"}.issubset(refresh.inspect()):
            raise AssertionError("Refresh should be an identified AX button with AXPress.")
        field = ax.get_by_id("instance-content-filter", name="Filter items")
        if "AXTextField" not in field.inspect():
            raise AssertionError("Expected an identified item filter.")

        def row(name):
            return ax.get_by_name(name)

        for name in (before, removed, hidden):
            row(name).wait_until_visible()
        ax.get_by_id("instance-worlds-row-padding").wait_until_actionable()
        for index in range(3):
            ax.get_by_id(f"worlds-artwork/{index}", name="World icon").wait_until_visible()
            for control in ("join", "delete"):
                button = ax.get_by_id(f"worlds-{control}/{index}")
                button.wait_until_actionable()
                if not {"AXButton", "id", "AXPress"}.issubset(button.inspect()):
                    raise AssertionError(f"Expected a labeled, actionable {control} button per world.")
        set_filter(ui, field, "", "canopy")
        row(hidden).expect_absent()
        guest_check(ui, base + "echo marker > saves/Removed/check && cp -R saves original-saves", "Could not snapshot synthetic worlds")
        row(removed).click()
        row(removed).expect_selected()
        for action in ("rename", "copy"):
            open_world_menu(ui, ax, removed)
            ax.get_by_id(f"world-{action}").click()
            dialog = ax.get_by_id(f"world-{action}-dialog")
            dialog.wait_until_visible()
            ax.get_by_id(f"world-{action}-name").wait_until_visible()
            ax.get_by_id("cancel-file-edit").click()
            dialog.expect_absent()
        open_world_menu(ui, ax, removed)
        ax.get_by_id("world-tools").click()
        ax.get_by_id("world-tools-unconfigured").wait_until_visible()
        ax.get_by_role("AXButton", name=f"Join {removed}").wait_until_actionable()
        ax.get_by_role("AXButton", name=f"Delete {removed}").click()
        confirm_prompt(ui, ax, "Cancel")
        row(removed).expect_selected()
        guest_check(ui, base + "diff -qr original-saves saves >/dev/null",
                    "Cancelling world actions changed the saves")
        print("Verified keyboard menus, Rename and Copy cancellation, World Tools notice, "
              "Join availability and Delete cancellation.", flush=True)

        if edits_only:
            for action in ("copy", "rename", "delete"):
                if action == "delete":
                    ax.get_by_role("AXButton", name=f"Delete {removed}").click()
                else:
                    open_world_menu(ui, ax, removed)
                    ax.get_by_id(f"world-{action}").click()
                    ax.get_by_id(f"world-{action}-name").fill("StaleTarget")
                guest_check(ui, base + """
                    mv saves/Removed parked-row
                    cp -R parked-row saves/Removed
                    [[ ! saves/Removed -ef parked-row ]] || exit 70
                """, "Could not replace the world while an action was pending")
                if action == "delete":
                    confirm_prompt(ui, ax, "Delete")
                    ax.get_by_id("instance-worlds-error").wait_until_visible()
                else:
                    ax.get_by_id("save-file-edit").click()
                    ax.get_by_id("world-edit-error").wait_until_visible()
                    ax.get_by_id(f"world-{action}-name").run("value", value="StaleTarget")
                    ax.get_by_id("cancel-file-edit").click()
                    ax.get_by_id(f"world-{action}-dialog").expect_absent()
                guest_check(ui, base + f"""
                    diff -qr original-saves saves >/dev/null
                    diff -qr original-saves/Removed parked-row >/dev/null
                    mv saves/Removed replacement-{action}
                    mv parked-row saves/Removed
                """, f"Stale {action} affected a save")
            print("Rejected pending copy, rename and delete after same-name world replacements.", flush=True)

        # Sheep uses the entered name for both the save folder and level.dat.
        for action, source, target in (("copy", removed, "CanopyCopy"),
                                       ("rename", "CanopyCopy", "CanopyRenamed")):
            open_world_menu(ui, ax, source)
            ax.get_by_id(f"world-{action}").click()
            name = ax.get_by_id(f"world-{action}-name").wait_until_visible()
            save = ax.get_by_id("save-file-edit")
            print(f"Checking {action} collision and retry", flush=True)
            name.fill("Survivor")
            save.click()
            error = ax.get_by_id("world-edit-error")
            error.wait_until_visible()
            name.run("value", value="Survivor")
            guest_check(ui, base + "diff -qr original-saves saves >/dev/null",
                        f"Rejected {action} changed a save")
            name.fill(target)
            save.click()
            ax.get_by_id(f"world-{action}-dialog").expect_absent()
            error.expect_absent()
            row(target).wait_until_visible()
            expected = ""
            if action == "rename":
                row(source).expect_absent()
                expected += "mv original-saves/CanopyCopy original-saves/CanopyRenamed\n"
            else:
                expected += "cp -R original-saves/Removed original-saves/CanopyCopy\n"
            expected += "mkdir -p expected && cd expected\n" + world_file(target, target, extra)
            expected += f"""
                cd ..
                /usr/bin/gzip -dc expected/saves/{target}/level.dat > expected.dat
                /usr/bin/gzip -dc saves/{target}/level.dat | cmp -s - expected.dat
                [[ ! saves/{target}/check -ef saves/Removed/check ]] || exit 70
                cp saves/{target}/level.dat original-saves/{target}/level.dat
                diff -qr original-saves saves >/dev/null
            """
            guest_check(ui, base + expected, f"Unexpected {action} result or modified sibling")
        row(removed).click()
        row(removed).expect_selected()
        ax.get_by_role("AXButton", name="Delete CanopyRenamed").click()
        confirm_prompt(ui, ax, "Delete")
        # The prompt and the asynchronous reload can each hide the entire table.
        # Check for the retained row and an actionable list before inspecting disk.
        row(removed).wait_until_visible()
        refresh.wait_until_actionable()
        row("CanopyRenamed").expect_absent()
        row(removed).wait_until_visible()
        refresh.wait_until_actionable()
        ax.get_by_id("instance-worlds-error").expect_absent()
        guest_check(ui, base + """
            for attempt in {1..20}; do
                test -e saves/CanopyRenamed || break
                sleep 0.25
            done
            test ! -e saves/CanopyRenamed && test ! -L saves/CanopyRenamed || exit 21
            mv original-saves/CanopyRenamed expected/deleted || exit 22
            for sibling in Survivor Removed Hidden; do
                test -d "saves/$sibling" && test ! -L "saves/$sibling" || exit 23
                diff -qr "original-saves/$sibling" "saves/$sibling" >/dev/null || exit 24
            done
            diff -qr original-saves saves >/dev/null || exit 25
        """, "Row Delete did not remove exactly the renamed copy")
        print("Verified collision retries, saved names, independent copy and row Delete.", flush=True)
        row(removed).click()
        row(removed).expect_selected()

        if edits_only:
            ui.stop(app, menu=False)
            check_world_copy_case(ui, app, base)
            check_world_limit(ui, app, base)
            return

        guest_check(ui, base + "mv saves/Removed removed-world\n" + world_file("Survivor", after)
                    + world_file("Added", added) + r'''
            cp -R saves saves-baseline
            cp ../instance.cfg instance-baseline
        ''', "Could not stage external changes to the disposable saves")
        for name in (before, removed):
            row(name).wait_until_visible()
        for name in (after, added):
            row(name).expect_absent()

        refresh.click()
        try:
            refresh.run("actionable", timeout=0)
        except AXError as error:
            if error.reason != "disabled":
                raise
            print("Refresh was disabled while the world list was loading.", flush=True)
            loading = ax.get_by_id("instance-worlds-status", name="Loading worlds…")
            try:
                loading.run("visible", timeout=0, role="AXProgressIndicator")
            except AXError as error:
                if error.reason != "missing":
                    raise
                loading.expect_absent(timeout=0)
                print("The loading status cleared before the next AX probe.", flush=True)
        else:
            print("The synthetic refresh completed before the next AX probe could see its busy state.",
                  flush=True)
        for name in (after, added):
            row(name).wait_until_visible()
        for name in (before, removed, hidden):
            row(name).expect_absent()
        refresh.wait_until_actionable()
        field.run("value", value="canopy")
        for name in (after, added):
            try:
                row(name).run("selected", timeout=0)
            except AXError as error:
                if error.reason != "unselected":
                    raise
            else:
                raise AssertionError("Refresh transferred stale selection to another world.")
        set_filter(ui, field, "canopy", "")
        row(hidden).wait_until_visible()
        verify_disk = 'diff -qr saves-baseline saves >/dev/null && cmp -s instance-baseline ../instance.cfg'
        guest_check(ui, base + verify_disk, "Refreshing changed the tagged save tree or instance configuration")
        print("Refresh added and removed rows, reread level.dat metadata, preserved the filter, "
              "and cleared stale selection without changing the fixture on disk.", flush=True)

        guest_check(ui, base + "mv saves saves-parked", "Could not park the synthetic save tree")
        refresh.click()
        empty = ax.get_by_id("instance-worlds-status", name="No worlds")
        empty.wait_until_visible()
        row(after).expect_absent()
        if "AXGroup" not in empty.inspect():
            raise AssertionError("Empty Worlds should expose an accessible status.")

        guest_check(ui, base + "printf '%s' fixture > saves", "Could not create the invalid saves path")
        refresh.click()
        error = ax.get_by_id("instance-worlds-error")
        error.wait_until_visible()
        if "AXGroup" not in error.inspect():
            raise AssertionError("A failed refresh should expose an accessible alert.")
        guest_check(ui, base + r'''
            test -f saves && test ! -L saves && test "$(cat saves)" = fixture || exit 1
            rm -- saves
            mv saves-parked saves
        ''', "The invalid saves path changed or the fixture could not be restored")
        refresh.click()
        for name in (after, added, hidden):
            row(name).wait_until_visible()
        error.expect_absent()
        empty.expect_absent()
        refresh.wait_until_actionable()
        guest_check(ui, base + verify_disk, "A refresh retry changed the tagged save tree or configuration")
        print("Verified missing-folder status, a recoverable error, and refresh after restoring the saves.",
              flush=True)
        ui.stop(app, menu=False)


def check_world_copy_case(ui, app, base):
    from .online_resource_common import open_section

    extra = b"\x03\0\x07Mystery\0\0\0\x17"
    guest_check(ui, base + world_file("Mixed", "Mixed Original", extra) + """
        mv saves/Mixed/level.dat saves/Mixed/intermediate
        mv saves/Mixed/intermediate saves/Mixed/Level.dat
        if ! test -f saves/Mixed/level.dat; then
            cp saves/Mixed/Level.dat saves/Mixed/level.dat
            printf 'case-sensitive sibling' > saves/Mixed/Level.dat
        fi
        mkdir saves/Mixed/nested
        printf keep > saves/Mixed/nested/level.dat
        cp -R saves/Mixed mixed-baseline
        mkdir mixed-expected || exit 60
        cd mixed-expected || exit 60
    """ + world_file("MixedCopy", "MixedCopy", extra), "Could not seed mixed-case world data")
    ax = open_section(ui, app, "Worlds", browse=False)
    ax.get_by_name("Mixed Original").wait_until_visible()
    open_world_menu(ui, ax, "Mixed Original")
    ax.get_by_id("world-copy").click()
    ax.get_by_id("world-copy-name").fill("MixedCopy")
    ax.get_by_id("save-file-edit").click()
    ax.get_by_id("world-copy-dialog").expect_absent()
    ax.get_by_name("MixedCopy").wait_until_visible()
    ui.stop(app, menu=False)
    guest_check(ui, base + """
        diff -qr mixed-baseline saves/Mixed >/dev/null || exit 61
        /usr/bin/gzip -dc mixed-expected/saves/MixedCopy/level.dat > mixed.dat
        /usr/bin/gzip -dc saves/MixedCopy/level.dat | cmp -s - mixed.dat || exit 62
        [[ ! saves/MixedCopy/level.dat -ef saves/Mixed/level.dat ]] || exit 63
        diff -qr mixed-baseline/nested saves/MixedCopy/nested >/dev/null || exit 64
        if [[ ! saves/Mixed/Level.dat -ef saves/Mixed/level.dat ]]; then
            cmp -s mixed-baseline/Level.dat saves/MixedCopy/Level.dat || exit 65
        fi
    """, "World copy changed the original, an unrelated file or unknown metadata")
    print("Verified mixed-case world copy and original data after closing Sheep.", flush=True)


def check_world_limit(ui, app, base):
    from .online_resource_common import open_section

    # An extra byte list fills the 16 MiB file. Adding LevelName must fail.
    prefix = b"\x0a\0\0\x0a\0\x04Data\0\x09\0\x05extra\x01"
    count = 16 * 1024 * 1024 - len(prefix) - 5
    nbt = prefix + struct.pack(">I", count) + bytes(count + 1)
    data = base64.b64encode(gzip.compress(nbt, mtime=0)).decode("ascii")
    guest_check(ui, base + f"""
        mkdir saves/Boundary
        printf %s {data} | /usr/bin/base64 -D > saves/Boundary/level.dat
        cp -R saves boundary-saves
    """, "Could not seed world at the uncompressed file limit")
    ax = open_section(ui, app, "Worlds", browse=False)
    ax.get_by_name("Boundary").wait_until_visible()
    ax.get_by_name("Mixed Original").wait_until_visible()
    ax.get_by_name("MixedCopy").wait_until_visible()
    for action in ("copy", "rename"):
        open_world_menu(ui, ax, "Boundary")
        ax.get_by_id(f"world-{action}").click()
        field = ax.get_by_id(f"world-{action}-name")
        field.fill("LimitTarget")
        ax.get_by_id("save-file-edit").click()
        ax.get_by_id("world-edit-error", name="Could not prepare level.dat with the new world name.").wait_until_visible()
        field.run("value", value="LimitTarget")
        ax.get_by_id("cancel-file-edit").click()
        guest_check(ui, base + "diff -qr boundary-saves saves >/dev/null",
                    f"Over-limit {action} changed saved data")
    ui.stop(app, menu=False)
    ax = open_section(ui, app, "Worlds", browse=False)
    ax.get_by_name("Boundary").wait_until_visible()
    ax.get_by_name("LimitTarget").expect_absent()
    guest_check(ui, base + "diff -qr boundary-saves saves >/dev/null", "World changed on restart")
    ui.stop(app, menu=False)


def edits(ui, app):
    """The same save history proves copy, rename and removal for all three checklist rows."""
    result = getattr(ui, "world_edit_result", None)
    if result is None:
        try:
            exercise(ui, app, edits_only=True)
        except (AssertionError, RuntimeError, TimeoutError) as error:
            ui.world_edit_result = error
            raise
        ui.world_edit_result = True
    elif result is not True:
        raise result
