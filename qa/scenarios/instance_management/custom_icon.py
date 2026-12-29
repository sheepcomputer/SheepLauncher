# SPDX-License-Identifier: GPL-3.0-only
"""Use only generated fixture images and a unique, disposable icon key."""
import time
import uuid
from ax import AXError
from .copy import fixture
from ..workspace import pointer_scale


def picker(ui, app):
    ui.launch(app)
    ax = ui.ax(app)
    ax.get_by_id("instance/WoolSource").click(45)
    ax.get_by_id("instance-sidebar", name="Selected instance: WoolSource").wait_until_visible()
    ax.get_by_id("sidebar-change-icon").click()
    ax.get_by_id("instance-icon-dialog").wait_until_visible()
    print("Icon picker visible", flush=True)
    return ax.within("instance-icon-dialog").get_by_id


def choose(ui, control, source, *, button="instance-icon-add", before_accept=None):
    trigger = control(button)
    trigger.click()
    # The native chooser is outside the GPUI icon dialog. Wait for it to own focus.
    window = trigger.ax.within(None)
    window.get_by_role("AXButton", name="Open").wait_until_visible(20)
    cancel = window.get_by_role("AXButton", name="Cancel").wait_until_actionable(20)
    print("Native icon chooser ready", flush=True)
    if source is None:
        cancel.click()
        picker = "instance-icon-add" if button == "instance-icon-replace" else button
        control(picker).wait_until_actionable(20)
        return
    ui.command_key("shift-g")
    time.sleep(.4)
    ui.command_key("a")
    ui.type(source)
    time.sleep(.8)
    if before_accept:
        before_accept()
    ui.key("enter")
    time.sleep(.8)
    ui.key("enter")


def icon_tile(control, key, prefix="instance-icon"):
    for index in range(128):
        tile = control(f"{prefix}-custom/{index}", name=key)
        try:
            info = tile.inspect()
        except AXError as error:
            if error.reason == "missing":
                continue
            raise
        if not {"AXRadioButton", "id", "AXPress"}.issubset(info):
            raise AssertionError("Custom icon lacks an accessible radio button action")
        return tile
    raise AssertionError("Custom icon did not expose its indexed accessibility ID")


def custom_menu(ui, control, custom):
    if "AXShowMenu" in custom.inspect():
        custom.run("show-menu")
    else:
        print("AXShowMenu unavailable. Right-clicking inside the custom icon AX frame.", flush=True)
        x, y, width, height = custom.frame()
        scale = pointer_scale(ui)
        ui.screen.mouseMove(round((x + width / 2) * scale), round((y + height / 2) * scale))
        ui.screen.mousePress(3)
    control("instance-icon-menu").wait_until_visible()
    for action in ("Replace", "Delete"):
        item = control("instance-icon-" + action.lower(), name=action).wait_until_actionable()
        if not {"AXMenuItem", "id", "AXPress"}.issubset(item.inspect()):
            raise AssertionError("Missing accessible icon menu action: " + action)


def exercise(ui, app, *, remove=False, replace=False):
    with fixture(ui, app, "shortcut") as root:
        key = "woolicon" + uuid.uuid4().hex[:12]
        source = "/tmp/" + key + ".png"
        base = root + "key=" + key + r'''
            src="/tmp/$key.png"
            dest="../icons/$key.png"
            cfg=WoolSource/instance.cfg
            settings="$HOME/Library/Application Support/SheepLauncher/workspace/launcher-settings.json"
            test -f "WoolSource/$tag" && test ! -L ../icons || exit 70
        '''
        ui.shell(base + r'''
            [[ ! -e "$src" && ! -L "$src" && ! -e "$dest" && ! -L "$dest" && ! -L "$settings" ]] || exit 71
            [[ ! -e "$HOME/.Trash/$key.png" && ! -L "$HOME/.Trash/$key.png" ]] || exit 71
            if [[ -e "$settings" ]]; then cp -p "$settings" "WoolSource/settings-$tag"; fi
            set -C
            printf '%s' iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII= | base64 -D > "$src"
            cp "$src" "WoolSource/src-$tag"
        ''')
        try:
            if remove or replace:
                ui.shell(base + r'''
                    test -d ../icons || mkdir ../icons
                    cp -n "$src" "$dest"
                    sed -i '' "s/^iconKey=grass$/iconKey=$key/" "$cfg"
                ''')
            control = picker(ui, app)
            window = ui.ax(app)
            custom = window.within("instance-icon-dialog").get_by_role("AXRadioButton", name=key)
            control("instance-icon-use").expect_absent(0)
            control("instance-icon-remove").expect_absent(0)
            if remove or replace:
                custom.wait_until_actionable()
                custom = icon_tile(control, key)
            if replace:
                custom.wait_until_visible()
                custom.expect_checked()
                ui.shell(base + r'''
                    sips -z 3 2 "$src" --out "WoolSource/change-$tag.png" >/dev/null
                    cp "WoolSource/change-$tag.png" "WoolSource/installed-$tag"
                ''')

                def external_change():
                    ui.shell(base + r'''
                        cmp -s "$dest" "WoolSource/src-$tag"
                        mv "WoolSource/change-$tag.png" "$dest"
                    ''')

                custom_menu(ui, window.get_by_id, custom)
                choose(ui, window.get_by_id, source, button="instance-icon-replace", before_accept=external_change)
                changed = "The custom icon changed. Reopen the icon picker and try again."
                control("instance-icon-error", name=changed).wait_until_visible(20)
                ui.shell(base + r'''cmp -s "$dest" "WoolSource/installed-$tag"''')
                custom.click()
                control("instance-icon-error").expect_absent()
                custom_menu(ui, window.get_by_id, custom)
                window.get_by_id("instance-icon-delete").click()
                control("instance-icon-error", name=changed).wait_until_visible(20)
                ui.shell(base + r'''cmp -s "$dest" "WoolSource/installed-$tag"''')
                custom.click()
                control("instance-icon-done").click()
                ui.stop(app, menu=False)
                control = picker(ui, app)
                custom.expect_checked()
                custom_menu(ui, window.get_by_id, custom)
                choose(ui, window.get_by_id, source, button="instance-icon-replace")
                control("instance-icon-status", name="Custom icon replaced.").wait_until_visible(20)
                custom.expect_checked()
                ui.shell(base + r'''
                    grep -Fxq "iconKey=$key" "$cfg"
                    cmp -s "$src" "WoolSource/src-$tag"
                    ! cmp -s "$dest" "WoolSource/installed-$tag" || exit 1
                    sips -g pixelWidth -g pixelHeight "$dest" | awk '
                        /pixelWidth:/ { w = $2 } /pixelHeight:/ { h = $2 } END { exit !(w == 1 && h == 1) }'
                    cp "$dest" "WoolSource/installed-$tag"
                ''')
                control("instance-icon-done").click()
                ui.stop(app, menu=False)
                control = picker(ui, app)
                custom.expect_checked()
                control("instance-icon-done").click()
                ui.shell(base + r'''
                    grep -Fxq "iconKey=$key" "$cfg"
                    cmp -s "$dest" "WoolSource/installed-$tag"
                    cmp -s "$src" "WoolSource/src-$tag"
                ''')
                print("Stale replacement and deletion refused. Fresh icon dimensions and key persisted.", flush=True)
            elif remove:
                custom.wait_until_visible()
                custom.expect_checked()
                print("Icon selected for removal verified", flush=True)
                ui.shell(base + r'''cmp -s "$dest" "WoolSource/src-$tag"''')
                custom_menu(ui, window.get_by_id, custom)
                choose(ui, window.get_by_id, None, button="instance-icon-replace")
                window.get_by_id("instance-icon-menu").expect_absent()
                custom.expect_checked()
                ui.shell(base + r'''cmp -s "$dest" "WoolSource/src-$tag"''')
                custom_menu(ui, window.get_by_id, custom)
                window.get_by_id("instance-icon-delete").click()
                control("instance-icon-status", name="Custom icon moved to the Trash.").wait_until_visible()
                custom.expect_absent()
                control("instance-icon-built-in/grass").wait_until_actionable()
                control("instance-icon-done").click()
                ui.stop(app, menu=False)
                ui.shell(base + r'''
                    test ! -e "$dest" && cmp -s "$src" "WoolSource/src-$tag" || exit 1
                    cmp -s "$HOME/.Trash/$key.png" "WoolSource/src-$tag"
                ''')
                control = picker(ui, app)
                control("instance-icon-add").wait_until_actionable()
                custom.expect_absent()
                control("instance-icon-done").click()
            else:
                control("instance-icon-add").wait_until_actionable()
                choose(ui, control, None)
                print("Icon native chooser cancelled", flush=True)
                ui.shell(base + r'''test ! -e "$dest" && grep -qx iconKey=grass "$cfg"''')
                choose(ui, control, source)
                control("instance-icon-status", name="Imported icons ready to use.").wait_until_visible(20)
                custom.wait_until_actionable()
                custom = icon_tile(control, key)
                control("instance-icon-built-in/grass", name="Sheep · Default, selected").wait_until_visible()
                upload = control("instance-icon-add").frame()
                imported = custom.frame()
                if upload[1] != imported[1] or upload[0] >= imported[0] or upload[2:] != imported[2:]:
                    raise AssertionError("The upload tile must lead the custom icon row")
                print("Icon import preserved the active built-in icon", flush=True)
                ui.shell(base + r'''test -s "$dest" && cp "$dest" "WoolSource/installed-$tag"''')
                choose(ui, control, source)
                control("instance-icon-error", name="An icon with this name already exists. Rename the image and retry.").wait_until_visible(20)
                control("instance-icon-built-in/grass", name="Sheep · Default, selected").wait_until_visible()
                print("Icon duplicate rejected", flush=True)
                ui.shell(base + r'''cmp -s "$dest" "WoolSource/installed-$tag"''')
                custom.click()
                custom.expect_checked()
                control("instance-icon-built-in/grass", name="Sheep · Default").wait_until_visible()
                ui.shell(base + 'grep -qx iconKey=grass "$cfg"')
                control("instance-icon-done").click()
                ui.ax(app).get_by_id("instance-icon-dialog").expect_absent()
                ui.stop(app, menu=False)
                ui.shell(base + r'''grep -Fxq "iconKey=$key" "$cfg" && cmp -s "$src" "WoolSource/src-$tag"''')
                control = picker(ui, app)
                custom.expect_checked()
                control("instance-icon-built-in/grass", name="Sheep · Default").wait_until_visible()
                control("instance-icon-done").click()
            ui.stop(app, menu=False)
        finally:
            if ui.process and ui.process.poll() is None:
                ui.key("esc")
                ui.stop(app, menu=False)
            ui.shell(base + r'''
                if [[ -f "$src" && ! -L "$src" ]] && cmp -s "$src" "WoolSource/src-$tag"; then rm -- "$src"; fi
                if [[ -f "$dest" && ! -L "$dest" ]] && { cmp -s "$dest" "WoolSource/src-$tag" || cmp -s "$dest" "WoolSource/installed-$tag"; }; then rm -- "$dest"; fi
                trash="$HOME/.Trash/$key.png"
                if [[ -f "$trash" && ! -L "$trash" ]] && cmp -s "$trash" "WoolSource/src-$tag"; then rm -- "$trash"; fi
                test ! -L "$settings"
                if [[ -f "WoolSource/settings-$tag" ]]; then cp -p "WoolSource/settings-$tag" "$settings"; else rm -f -- "$settings"; fi
            ''')
