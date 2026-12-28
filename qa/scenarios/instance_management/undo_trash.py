# SPDX-License-Identifier: GPL-3.0-only
"""Restore a tagged Sheep instance, group, save and registered shortcut."""
import uuid
from . import shortcut, shortcut_delete
from .copy import fixture
from ..engine import held_engine
from ..workspace import library_menu


def unavailable(ax):
    menu = "pane/0/library-menu"
    ax.get_by_id("pane/0/library").click()
    ax.get_by_id(menu).wait_until_visible()
    ax.get_by_id(menu + "/undo-instance-trash").expect_absent()
    ax.within(menu).get_by_id(menu + "/new-group").click()
    ax.get_by_id(menu).expect_absent()
    ax.within("new-group-dialog").get_by_id("new-group-cancel").click()
    ax.get_by_id("new-group-dialog").expect_absent()
    print("Library menu verified without Undo", flush=True)


def restore(ax):
    ax.get_by_id("undo-instance-trash").expect_absent()
    library_menu(ax, "undo-instance-trash", "Undo Move to Trash")
    ax.get_by_id("pane/0/library-menu").expect_absent()


def isolate(ui, base, ident):
    # Copies from other scenarios may still reference the fixed source folder.
    display = "WoolTrash" + ident[:12]
    base += f'display={display}\n'
    ui.shell(base + r'''
        test -f "WoolSource/$tag" && test ! -L WoolSource && test ! -L "$cfg" || exit 55
        grep -Fxq "uuid=$id" "$cfg"
        test "$display" = "WoolTrash${id:0:12}" && test ! -e "$display" && test ! -L "$display" || exit 55
        sed -i '' "s/^name=WoolSource$/name=$display/" "$cfg"
        mv WoolSource "$display"
        test -f "$display/$tag" && test ! -L "$display" || exit 55
        test "$(grep -ilx "name=$display" ./*/instance.cfg | wc -l)" -eq 1
    ''')
    return base + 'cfg="$display/instance.cfg"\n', display


def exercise(ui, app):
    _exercise(ui, app, reassign=False)
    _exercise(ui, app, reassign=True)


def _reassign_during_removal(ui, app, base, display):
    with held_engine(ui, operation="shortcut-cleanup"):
        shortcut_delete.confirm(ui, app, base, display, cancel=False)
        snapshot = ui.shell(base + r"""
            pid=$(pgrep -x SheepLauncher)
            [[ "$pid" =~ ^[1-9][0-9]*$ ]] || exit 55
            checked() {
                /usr/sbin/lsof -a -p "$pid" -t "$script" | grep -qx "$pid" &&
                /usr/sbin/lsof -a -p "$pid" -t "$groups" | grep -qx "$pid"
            }
            for attempt in {1..60}; do
                if checked; then break; fi
                sleep .1
            done
            checked || exit 55
            test -f "$display/$tag" && test ! -L "$display" && test ! -L "$cfg" || exit 55
            grep -Fxq "uuid=$id" "$cfg" && grep -Fq "$id" "$script" || exit 55
            test ! -L "$groups" && test "$(plutil -extract groups.WoolUndo.instances.0 raw "$groups")" = "$display" || exit 55
            set -C
            printf '{"formatVersion":"1","groups":{"WoolLater":{"hidden":false,"instances":["%s"]}}}\n' "$display" > "$groups.$id"
            mv -f "$groups.$id" "$groups"
            stat -f %i "$groups"
            shasum -a 256 < "$groups"
        """, timeout=30)
    shortcut_delete.dismiss_warning(ui.ax(app), "The instance was deleted, but its group membership could not be updated. Check the library.")
    return snapshot


def _exercise(ui, app, *, reassign):
    with fixture(ui, app, "shortcut") as root:
        ident = uuid.uuid4().hex
        name = "WoolUndo" + ident[:8]
        base = root + "id=" + ident + r'''
            bundle="$HOME/Desktop/WoolUndo${id:0:8}.app"
            script="$bundle/Contents/MacOS/Run.command"
            cfg=WoolSource/instance.cfg
            groups=../instgroups.json
            settings="$HOME/Library/Application Support/SheepLauncher/workspace/launcher-settings.json"
        '''
        ui.shell(base + r'''
            [[ ! -e "$bundle" && ! -L "$bundle" ]] || exit 50
            for file in "$groups" "$settings"; do
                [[ ! -L "$file" && ! -e "$file.$tag" && ! -L "$file.$tag" ]] || exit 51
                if [[ -e "$file" ]]; then test -f "$file"; cp -p "$file" "$file.$tag"; fi
            done
        ''')
        try:
            ui.shell(base + r'''
                printf 'uuid=%s\n' "$id" >> "$cfg"
            ''')
            shortcut.create(ui, base, app, "delete", name=name)
            base, display = isolate(ui, base, ident)
            ui.shell(base + r'''
                printf '{"formatVersion":"1","groups":{"WoolUndo":{"hidden":false,"instances":["%s"]}}}\n' "$display" > "$groups"
                test "$(plutil -extract groups.WoolUndo.instances.0 raw "$groups")" = "$display"
            ''')
            ui.launch(app)
            ax = ui.ax(app)
            ax.get_by_id("instance/" + display).wait_until_visible(45)
            unavailable(ax)
            if reassign:
                snapshot = _reassign_during_removal(ui, app, base, display)
            else:
                shortcut_delete.confirm(ui, app, base, display, cancel=False)
            ax.get_by_id("delete-instance-dialog").expect_absent(25)
            ax.get_by_id("instance/" + display).expect_absent(25)
            print("Trash removal confirmed", flush=True)
            ui.shell(base + '[[ ! -e "$display" && ! -e "$bundle" ]] || exit 52')
            check = base + 'test ! -L "$groups" && stat -f %i "$groups" && shasum -a 256 < "$groups"'
            if reassign and ui.shell(check) != snapshot:
                raise AssertionError("Removal replaced a newer group assignment.")
            restore(ax)
            if reassign:
                shortcut_delete.dismiss_warning(ax, "Some items couldn’t be restored. Check the instance group and look in the Trash for the instance or its shortcuts.")
                if ui.shell(check) != snapshot:
                    raise AssertionError("Undo replaced the newer group assignment.")
            else:
                ax.get_by_id("launcher-error-dialog").expect_absent()
            ax.get_by_id("instance/" + display).wait_until_visible(25)
            print("Library Undo restored the instance", flush=True)
            ax.get_by_id("library-status").expect_absent()
            unavailable(ax)
            ui.stop(app, menu=False)
            ui.launch(app)
            ax.get_by_id("instance/" + display).wait_until_visible(45)
            unavailable(ax)
            ui.stop(app, menu=False)
            shortcut.verify(ui, base, app, "delete")
            if reassign and ui.shell(check) != snapshot:
                raise AssertionError("The newer group assignment changed after restart.")
            expected_group = "WoolLater" if reassign else "WoolUndo"
            base += "expected_group=" + expected_group + "\n"
            ui.shell(base + r'''
                test -f "$display/$tag" && test -f Seed/instance.cfg && test -x "$script" || exit 53
                test "$(cat "$display/.minecraft/saves/Example/check")" = original
                test "$(plutil -extract "groups.$expected_group.instances.0" raw "$groups")" = "$display"
                grep -Fxq "uuid=$id" "$cfg"
            ''')
        finally:
            if ui.process and ui.process.poll() is None:
                ui.stop(app, menu=False)
            ui.shell(base + r'''
                for file in "$groups" "$settings"; do
                    test ! -L "$file" && test ! -L "$file.$tag" || exit 54
                    if [[ -f "$file.$tag" ]]; then mv -f "$file.$tag" "$file"; else rm -f -- "$file"; fi
                done
                if [[ -d "$bundle" && ! -L "$bundle" && -f "$script" ]] && grep -Fq "$id" "$script"; then
                    rm -rf -- "$bundle"
                fi
            ''')
