# SPDX-License-Identifier: GPL-3.0-only
"""Use only generated fixture images and a unique, disposable icon key."""
import time
import uuid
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


def choose(ui, control, source, *, button="instance-icon-add"):
    control(button).click()
    time.sleep(3 if button == "creation-icon-import" else 1)
    if source is None:
        ui.key("esc")
        control(button).wait_until_actionable()
        return
    ui.key("meta-shift-g")
    time.sleep(.4)
    ui.key("meta-a")
    ui.type(source)
    time.sleep(.8)
    ui.key("enter")
    time.sleep(.8)
    ui.key("enter")


def custom_menu(ui, control, custom):
    x, y, width, height = custom.frame()
    scale = pointer_scale(ui)
    ui.screen.mouseMove(round((x + width / 2) * scale), round((y + height / 2) * scale))
    ui.screen.mousePress(3)
    control("instance-icon-menu").wait_until_visible()
    for action in ("Replace", "Delete"):
        item = control("instance-icon-" + action.lower(), name=action).wait_until_actionable()
        if not {"AXMenuItem", "id", "AXPress"}.issubset(item.inspect()):
            raise AssertionError("Missing accessible icon menu action: " + action)


def exercise(ui, app, *, remove):
    with fixture(ui, app, "shortcut") as root:
        key = "woolicon" + uuid.uuid4().hex[:12]
        source = "/tmp/" + key + ".png"
        base = root + "key=" + key + r'''
            src="/tmp/$key.png"
            dest="../icons/$key.png"
            cfg=WoolSource/instance.cfg
            settings="$HOME/Library/Application Support/Minecraft Workspace/Sheep/workspace/launcher-settings.json"
            test -f "WoolSource/$tag" && test ! -L ../icons || exit 70
        '''
        ui.shell(base + r'''
            [[ ! -e "$src" && ! -L "$src" && ! -e "$dest" && ! -L "$dest" && ! -L "$settings" ]] || exit 71
            if [[ -e "$settings" ]]; then cp -p "$settings" "WoolSource/settings-$tag"; fi
            set -C
            printf '%s' iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII= | base64 -D > "$src"
            cp "$src" "WoolSource/src-$tag"
        ''')
        try:
            if remove:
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
            if remove:
                custom.wait_until_visible()
                custom.expect_checked()
                print("Icon selected for removal verified", flush=True)
                ui.shell(base + r'''cmp -s "$dest" "WoolSource/src-$tag"''')
                custom_menu(ui, window.get_by_id, custom)
                choose(ui, window.get_by_id, None, button="instance-icon-replace")
                ui.shell(base + r'''cmp -s "$dest" "WoolSource/src-$tag"''')
                custom_menu(ui, window.get_by_id, custom)
                window.get_by_id("instance-icon-delete").click()
                control("instance-icon-status", name="Custom icon moved to the Trash.").wait_until_visible()
                custom.expect_absent()
                control("instance-icon-built-in/grass").wait_until_actionable()
                control("instance-icon-done").click()
                ui.stop(app, menu=False)
                ui.shell(base + r'''test ! -e "$dest" && cmp -s "$src" "WoolSource/src-$tag"''')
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
                test ! -L "$settings"
                if [[ -f "WoolSource/settings-$tag" ]]; then cp -p "WoolSource/settings-$tag" "$settings"; else rm -f -- "$settings"; fi
            ''')
