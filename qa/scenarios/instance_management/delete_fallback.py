# SPDX-License-Identifier: GPL-3.0-only
"""Check explicit deletion after a failed Trash operation on a tagged fixture."""

import uuid

from .creation_root import configured_root
from .undo_trash import unavailable


STALE = "The instance changed or this confirmation expired. Try moving it to the Trash again."


def request_trash(ax, target, palette=None):
    ax.get_by_id("instance/" + target, name=target).click(45)
    ax.get_by_id("instance-sidebar", name="Selected instance: " + target).wait_until_visible()
    if palette:
        ax.get_by_id("open-command-palette").click()
        ax.get_by_id("command-palette").wait_until_visible()
        palette.type("delete instance")
        ax.get_by_id("delete_instance").click()
        palette.type("wooltrash")
        ax.get_by_id("palette-instance/" + target).click()
        title = "Delete Instance: "
    else:
        ax.get_by_id("sidebar-delete").click()
        title = "Remove Instance: "
    ax.get_by_id("delete-instance-dialog", name=title + target).wait_until_visible()
    print("Verified Trash confirmation dialog", flush=True)
    ax.within("delete-instance-dialog").get_by_id("delete-instance-confirm", name="Move to Trash").click()
    ax.get_by_id("delete-fallback-dialog", name="Permanently Delete Instance: " + target).wait_until_visible()
    fallback = ax.within("delete-fallback-dialog")
    notice = fallback.get_by_id("delete-fallback-status", name=f"The system Trash could not accept “{target}”. Permanently deleting the instance and its worlds, mods, and settings cannot be undone.")
    notice.wait_until_visible()
    confirm = fallback.get_by_id("delete-fallback-confirm", name="Permanently Delete")
    if not {"AXButton", "id", "AXPress"}.issubset(confirm.inspect()):
        raise AssertionError("Expected an explicit accessible permanent deletion action.")
    return fallback, confirm


def exercise(ui, app):
    with configured_root(ui, app, "wooltrash") as (base, prefix):
        target = prefix + "-target"
        base += f"id={uuid.uuid4().hex}\n"
        base += r'''
            target="$extra/$prefix-target"
            witness="$extra/witness"
            shortcut="$PWD/$guard/WoolDelete.app"
            run="$shortcut/Contents/MacOS/Run.command"
            before="$PWD/$guard/Before.app"
            test -d "$extra" && test ! -L "$extra" && test -f "$extra/$prefix" || exit 1
        '''
        ui.shell(base + r'''
            mkdir "$target" "$target/.minecraft"
            printf 'InstanceType=OneSix\nname=%s\niconKey=grass\n' "$prefix-target" > "$target/instance.cfg"
            test ! -e "$shortcut" && test ! -L "$shortcut" && test ! -e "$before" && test ! -L "$before" || exit 1
            mkdir -p "$shortcut/Contents/MacOS"
            printf '#!/bin/bash\nexec "/usr/bin/false" "--launch" "%s" "--data" "%s"\n' "$id" "$PWD" > "$run"
            chmod 700 "$run"
            printf 'uuid=%s\nshortcuts=[{\\"filePath\\":\\"%s\\",\\"name\\":\\"WoolDelete\\",\\"target\\":2}]\n' "$id" "$shortcut" >> "$target/instance.cfg"
            cp instances/Seed/mmc-pack.json "$target/"
            printf '%s\n' "$prefix" > "$target/$prefix"
            printf '%s\n' "$prefix" > "$witness"
            ln -s "../../witness" "$target/.minecraft/outside"
            chmod 500 "$extra"
        ''')
        present = r'''
            test -d "$target" && test ! -L "$target" && test ! -L "$target/instance.cfg" || exit 79
            grep -Fxq "name=$prefix-target" "$target/instance.cfg"
            grep -Fxq "$prefix" "$target/$prefix"
            grep -Fxq "uuid=$id" "$target/instance.cfg"
            grep '^shortcuts=' "$target/instance.cfg" | grep -Fq "$shortcut"
            test ! -L "$shortcut" && test -x "$run" && test ! -L "$run" && grep -Fq "$id" "$run" || exit 1
            test ! -e "instances/$prefix-target"
            test -L "$target/.minecraft/outside" && grep -Fxq "$prefix" "$witness" || exit 1
        '''
        ui.launch(app)
        ax = ui.ax(app)
        ui.shell(base + present)
        dialog, action = request_trash(ax, target)
        action.focus()
        ui.shell(base + present)
        ui.key("enter")
        ui.shell(base + present)
        ax.get_by_id("delete-fallback-error").expect_absent()
        dialog.get_by_id("delete-fallback-cancel", name="Cancel").click()
        ax.get_by_id("delete-fallback-dialog").expect_absent()
        ui.shell(base + present)

        print("Trash QA cancellation preserved target", flush=True)
        _, stale = request_trash(ax, target)
        ui.shell(base + present + r'''
            chmod 700 "$extra"
            mv "$target" "$guard/original"
            cp -RP "$guard/original" "$target"
            touch "$target/replacement"
            test "$(stat -f %i "$guard/original")" != "$(stat -f %i "$target")"
        ''' + present)
        stale.click()
        ax.get_by_id("delete-fallback-error", name=STALE).wait_until_visible()
        ui.shell(base + present + r'''
            test -f "$target/replacement" && grep -Fxq "$prefix" "$guard/original/$prefix" || exit 82
            mv "$target" "$guard/replacement"
            mv "$guard/original" "$target"
            chmod 500 "$extra"
        ''' + present)
        ui.key("esc")
        ax.get_by_id("delete-fallback-dialog").expect_absent()
        ui.shell(base + present)
        print("Trash QA replacement refused", flush=True)
        _, stale = request_trash(ax, target)
        ui.shell(base + present + r'''
            chmod 700 "$extra"
            cp "$target/instance.cfg" "$guard/before"
            printf '\nnotes=Changed\n' >> "$target/instance.cfg"
            cp "$target/instance.cfg" "$guard/changed"
        ''' + present)
        stale.click()
        ax.get_by_id("delete-fallback-error", name=STALE).wait_until_visible()
        ui.shell(base + present + r'''
            cmp -s "$target/instance.cfg" "$guard/changed"
            cp "$guard/before" "$target/instance.cfg"
            chmod 500 "$extra"
        ''' + present)
        ui.key("esc")
        ax.get_by_id("delete-fallback-dialog").expect_absent()
        ui.shell(base + present)
        print("Trash QA config change refused", flush=True)
        _, stale = request_trash(ax, target)
        ui.shell(base + present + f"other={uuid.uuid4().hex}\n" + r"""
            chmod 700 "$extra"
            sed -i '' "s/^uuid=$id$/uuid=$other/" "$target/instance.cfg"
            grep -Fxq "uuid=$other" "$target/instance.cfg"
            cp "$target/instance.cfg" "$guard/different-id"
        """)
        stale.click()
        ax.get_by_id("delete-fallback-error", name=STALE).wait_until_visible()
        ui.shell(base + r"""
            test -d "$target" && test ! -L "$target" && test ! -L "$target/instance.cfg" || exit 82
            cmp -s "$target/instance.cfg" "$guard/different-id"
            cp "$guard/before" "$target/instance.cfg"
            chmod 500 "$extra"
        """ + present)
        ui.key("esc")
        ax.get_by_id("delete-fallback-dialog").expect_absent()
        print("Trash QA changed instance identity refused", flush=True)
        _, stale = request_trash(ax, target)
        ui.shell(base + present + r'''
            test ! -e "$before" && test ! -L "$before" || exit 82
            chmod 700 "$extra"
            mv "$shortcut" "$before"
            ditto "$before" "$shortcut"
            test "$(stat -f %i "$before")" != "$(stat -f %i "$shortcut")"
            stat -f %i "$shortcut" "$run" > "$guard/replacement-id"
        ''' + present)
        stale.click()
        ax.get_by_id("delete-fallback-error", name=STALE).wait_until_visible()
        ui.shell(base + present + r'''
            stat -f %i "$shortcut" "$run" | cmp -s - "$guard/replacement-id" || exit 82
            cmp -s "$before/Contents/MacOS/Run.command" "$run" || exit 82
            mv "$shortcut" "$guard/Kept.app"
            mv "$before" "$shortcut"
            chmod 500 "$extra"
        ''' + present)
        ui.key("esc")
        ax.get_by_id("delete-fallback-dialog").expect_absent()
        print("Trash QA stale shortcut confirmation refused", flush=True)
        _, action = request_trash(ax, target, palette=ui)
        ui.key("enter")
        action.wait_until_actionable()
        ax.get_by_id("delete-fallback-error").expect_absent()
        ui.key("esc")
        ax.get_by_id("delete-fallback-dialog").expect_absent()
        ui.shell(base + present)
        ui.stop(app, menu=False)
        print("Trash QA palette preserved target", flush=True)
        ui.launch(app)
        ui.shell(base + present)
        _, confirm = request_trash(ax, target)
        ui.shell(base + present)
        confirm.focus()
        ui.key("space")
        ax.get_by_id(
            "delete-fallback-error",
            name="The instance folder cannot be removed because its parent folder is not writable.",
        ).wait_until_visible()
        ui.shell(base + present)
        ui.shell(base + 'chmod 700 "$extra"')
        ui.shell(base + present)
        confirm.click()
        ax.get_by_id("delete-fallback-dialog").expect_absent(20)
        deleted = r'''
            test ! -e "$target" && test ! -L "$target" && grep -Fxq "$prefix" "$witness" || exit 1
            test ! -e "$shortcut" && test ! -L "$shortcut" || exit 1
            kept="$guard/Kept.app"
            test ! -L "$kept" && grep -Fq "$id" "$kept/Contents/MacOS/Run.command" || exit 1
            stat -f %i "$kept" "$kept/Contents/MacOS/Run.command" | cmp -s - "$guard/replacement-id" || exit 82
        '''
        ui.shell(base + deleted)
        ax.get_by_id("instance/" + target).expect_absent(30)
        print("Confirmed permanent removal and preserved external witness", flush=True)
        unavailable(ax)
        ui.stop(app, menu=False)

        ui.launch(app)
        ax.get_by_id("instance/Seed").wait_until_visible(45)
        ax.get_by_id("instance/" + target).expect_absent()
        ui.stop(app, menu=False)
        ui.shell(base + deleted + 'test -f instances/Seed/instance.cfg')
        print("Permanent deletion required separate confirmation and preserved unrelated files.", flush=True)
