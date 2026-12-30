# SPDX-License-Identifier: GPL-3.0-only
"""Library actions on a synthetic instance, including real Finder destinations."""
from contextlib import contextmanager
from functools import partial
import subprocess
import time
import uuid

from ax import AXError
from . import custom_icon, grid, group_icon, restore_selection, shortcut_game, undo_trash
from .copy import destination, fixture
from ..accounts.instance_profile import select_instance
from ..engine import held_engine
from ..launching.stop import preserve_workspace
from ..workspace import enable_sidebar_actions, pointer_scale, tab_count

FOLDERS = {
    "instance": ("instance-folder", "."),
    "game": ("minecraft-folder", ".minecraft"),
    "mods": ("mods-folder", ".minecraft/mods"),
    "configs": ("config-folder", ".minecraft/config"),
    "screenshots": ("screenshots", ".minecraft/screenshots"),
    "worlds": ("worlds", ".minecraft/saves"),
}


def cases(scenario):
    for action in (grid.edit_on_activate, grid.activate_card):
        yield scenario("launching." + action.__name__, action.__doc__, action,
                       manages_app=True, game=action is grid.activate_card)
    for key, (button, directory) in FOLDERS.items():
        yield scenario("instance_management.reveal_" + key, "Verify Finder shows the tagged " + key + " folder",
                       partial(reveal, button=button, directory=directory), manages_app=True)
    for action in (select, context_menu, edit, quick_memory, refresh, refresh_active, rename_folder, change_icon, trash, protect_running):
        yield scenario("instance_management." + action.__name__, action.__doc__, action,
                       manages_app=True, game=action is protect_running)


def reveal(ui, app, button, directory):
    with preserve_workspace(ui, app, playable=False) as root:
        ax = select_instance(ui, app)
        target = root + f'dir="WoolSource/{directory}"\n' + r'''
            test -f "WoolSource/$tag" && test -d "$dir" && test ! -L "$dir" || exit 71
            marker="$dir/Maple Orchard"
        '''
        ui.shell(target + 'test ! -e "$marker" && test ! -L "$marker"')
        if button in ("config-folder", "worlds"):
            enable_sidebar_actions(ax, button)
        ax.get_by_id("sidebar-" + button).click()
        deadline = time.monotonic() + 15
        while ui.shell("""osascript -l JavaScript -e '
            ObjC.import("AppKit");
            ObjC.unwrap($.NSWorkspace.sharedWorkspace.frontmostApplication.bundleIdentifier)
                === "com.apple.finder" ? "finder" : "other"' """) != "finder":
            if time.monotonic() > deadline:
                raise AssertionError("Finder did not open")
            time.sleep(.25)
        print("Checking Finder marker with in-memory OCR", flush=True)
        try:
            ui.shell(target + 'mkdir "$marker"')
            ui.wait("Maple Orchard", timeout=18)
            ui.shell(target + 'rmdir "$marker"')
            ui.wait_gone("Maple Orchard")
        finally:
            ui.command_key("w")
        ax.get_by_id("instance-sidebar", name="Selected instance: WoolSource").wait_until_visible()
        ui.stop(app, menu=False, timeout=35)


@contextmanager
def visible_pair(ui, app, mode):
    from ..launching.environments import library_groups

    with fixture(ui, app, mode, unique=True) as root, library_groups(ui, app, root, pin_seed=True):
        yield root


def select(ui, app):
    """Switch between two cards and verify selected sidebar and actions."""
    from ..modpacks.archives import single_pane

    with single_pane(ui, app), visible_pair(ui, app, "select") as root:
        ax = select_instance(ui, app)
        for key, label in (("Seed", "WoolTest"), ("WoolSource", "WoolSource")):
            ax.get_by_id("instance/" + key, name=label).click()
            ax.get_by_id("instance-sidebar", name="Selected instance: " + label).wait_until_visible()
            for action in ("launch", "overview", "copy", "rename"):
                ax.get_by_id("sidebar-" + action).wait_until_actionable()
        ui.stop(app, menu=False, timeout=35)
        try:
            grid.verify_selection(ui, app, root)
        except Exception as error:
            import traceback
            sites = [(f.f_code.co_name, n) for f, n in traceback.walk_tb(error.__traceback__)]
            print("Grid verification interrupted", type(error).__name__, sites[-4:], flush=True)
            if ui.process and ui.process.poll() is None:
                ui.key("esc")
                ui.stop(app, menu=False, timeout=35)
            raise


def check_instance_menu(ax):
    menu = "pane/0/instance-context-menu"
    ax.get_by_id(menu).wait_until_visible()
    scope = ax.within(menu)
    actions = (
        ("launch", "Launch"),
        ("rename", "Rename"),
        ("edit", "Edit Instance"),
        ("change-icon", "Change Icon"),
        ("change-group", "Change Group"),
        ("delete", "Delete"),
    )
    if sum(",AXMenuItem," in row for row in scope.tree()) != len(actions):
        raise AssertionError("Unexpected number of instance menu actions")
    positions = []
    for key, label in actions:
        item = scope.get_by_id(f"{menu}/{key}", name=label).wait_until_actionable()
        if not {"AXMenuItem", "AXPress", "id"}.issubset(item.inspect()):
            raise AssertionError(f"Missing menu action semantics for {label}")
        positions.append(item.frame()[1])
    if any(top >= bottom for top, bottom in zip(positions, positions[1:])):
        raise AssertionError("Instance actions are out of order")
    return scope


def context_menu(ui, app):
    """Control-click a different card, open its rename dialog and cancel."""
    with visible_pair(ui, app, "context") as root:
        ui.shell(root + """test -f "WoolSource/$tag" && sed -i '' 's/^name=WoolSource$/name=Amber Vale/' WoolSource/instance.cfg""")
        ui.launch(app)
        ax = ui.ax(app)
        seed = ax.get_by_id("instance/Seed")
        seed.click(45)
        selected = ax.get_by_id("instance-sidebar", name="Selected instance: Amber Vale")
        tile = ax.get_by_id("instance/WoolSource", name="Amber Vale").wait_until_actionable()
        if not {"id", "AXButton", "AXPress"}.issubset(tile.inspect()):
            raise AssertionError("The instance card is missing its accessible label or action.")
        scale = pointer_scale(ui)

        def hit_point():
            x, y, width, height = tile.frame()
            return (x + width // 2) * scale, (y + height // 2) * scale

        # Verify the same real pointer path by left-clicking the card first.
        ui.screen.mouseMove(*hit_point())
        ui.screen.mousePress(1)
        selected.wait_until_visible()
        seed.click()
        ax.get_by_id("instance-sidebar", name="Selected instance: WoolTest").wait_until_visible()
        print("Using Control-click on the labelled AX card and GPUI menu AXPress", flush=True)
        ui.screen.mouseMove(*hit_point())
        ui.screen.keyDown("ctrl")
        try:
            time.sleep(.2)
            ui.screen.mousePress(1)
            time.sleep(.3)
        finally:
            ui.screen.keyUp("ctrl")
        check_instance_menu(ax).get_by_role("AXMenuItem", name="Rename").click()
        ax.get_by_id("rename-instance-name", name="Name").wait_until_visible()
        ui.command_key("w")
        selected.wait_until_visible()
        ui.stop(app, menu=False)
        ui.shell(root + 'test -f "WoolSource/$tag" && grep -qx "name=Amber Vale" WoolSource/instance.cfg')


def edit(ui, app):
    """Open the selected instance editor and check Minecraft and Version navigation."""
    with fixture(ui, app, "edit", unique=True):
        ax = select_instance(ui, app)
        ax.get_by_id("sidebar-overview").click()
        ax.get_by_id("rename-instance-name").wait_until_visible()
        ax.get_by_id("editor-nav-Minecraft").wait_until_visible()
        ax.get_by_id("editor-nav-Version").wait_until_actionable()
        ui.wait("WoolSource")
        ui.stop(app, menu=False)


def quick_memory(ui, app):
    """Check memory limits and inheritance through both the sidebar and Command Palette."""
    with preserve_workspace(ui, app, playable=False) as root:
        check = root + r'''
            cfg=WoolSource/instance.cfg
            test -f "WoolSource/$tag" && test -f "$cfg" && test ! -L "$cfg" || exit 78
        '''
        inherited = check + r'''
            if grep -Eq '^(OverrideMemory|MinMemAlloc|MaxMemAlloc)=' "$cfg"; then exit 79; fi
        '''
        saved = check + r'''
            grep -Fxq 'OverrideMemory=true' "$cfg" && grep -Fxq 'MinMemAlloc=384' "$cfg" &&
                grep -Fxq 'MaxMemAlloc=1536' "$cfg" || exit 80
        '''
        ax = select_instance(ui, app)
        enable_sidebar_actions(ax, "memory")
        open_memory = ax.get_by_id("sidebar-memory", name="Java Memory")
        dialog = ax.get_by_id("quick-memory-dialog", name="Java Memory: WoolSource")
        scope = ax.within("quick-memory-dialog")
        override = scope.get_by_id("quick-memory-override", name="Override Java memory")
        minimum = scope.get_by_id("quick-memory-minimum", name="Minimum memory (MiB)")
        maximum = scope.get_by_id("quick-memory-maximum", name="Maximum memory (MiB)")
        submit = scope.get_by_id("quick-memory-submit", name="Save Memory")
        cancel = scope.get_by_id("quick-memory-cancel", name="Cancel")
        error = scope.get_by_id("quick-memory-error")
        open_memory.click()
        dialog.wait_until_visible()
        minimum.expect_absent()
        maximum.expect_absent()
        override.run("visible", role="AXCheckBox")
        override.click()
        override.expect_checked()
        minimum.run("value", value="512")
        maximum.run("value", value="4096")
        minimum.fill("text")
        submit.click()
        scope.get_by_id("quick-memory-error", name="Enter memory limits in whole megabytes.").wait_until_visible()
        minimum.fill("2048")
        maximum.fill("1024")
        submit.click()
        scope.get_by_id("quick-memory-error", name="Memory limits must be positive integers, with the minimum at or below the maximum.").wait_until_visible()
        ui.shell(inherited)
        cancel.click()
        dialog.expect_absent()
        ui.shell(inherited)
        open_memory.click()
        minimum.expect_absent()
        override.click()
        minimum.fill("384")
        maximum.fill("1536")
        with held_engine(ui):
            submit.click()
            scope.get_by_id("quick-memory-working").wait_until_visible()
            for control in (minimum, maximum, override, cancel, submit):
                control.expect_disabled()
            error.expect_absent()
            ui.shell(inherited)
        dialog.expect_absent(30)
        ui.stop(app, menu=False)
        ui.shell(saved)
        select_instance(ui, app)
        ax.get_by_id("open-command-palette").click()
        ax.get_by_id("palette-command-search").fill("Set Instance Memory")
        ax.get_by_id("palette-instance-memory").click()
        picker = ax.get_by_id("palette-memory-instance-search", name="Search instances")
        picker.run("visible", role="AXTextField")
        seed = ax.get_by_id("palette-instance/Seed")
        seed.wait_until_visible()
        picker.fill("WoolSource")
        seed.expect_absent()
        ax.get_by_id("palette-instance/WoolSource").click()
        dialog.wait_until_visible()
        override.expect_checked()
        minimum.run("value", value="384")
        maximum.run("value", value="1536")
        override.click()
        minimum.expect_absent()
        maximum.expect_absent()
        submit.click()
        dialog.expect_absent(30)
        ui.stop(app, menu=False)
        ui.shell(inherited)
        select_instance(ui, app)
        open_memory.click()
        dialog.wait_until_visible()
        minimum.expect_absent()
        maximum.expect_absent()
        cancel.click()
        dialog.expect_absent()
        ui.stop(app, menu=False)
        ui.shell(inherited)


def add_external(ui, root):
    ui.shell(root + r"""
        test ! -e "$target" && test ! -L "$target" || exit 61
        mkdir WoolSource/staged
        touch "WoolSource/staged/$tag"
        cp Seed/mmc-pack.json WoolSource/staged/
        printf 'InstanceType=OneSix\nname=%s\n' "$target" > WoolSource/staged/instance.cfg
        mv WoolSource/staged "$target"
    """)


def remove_external(ui, root):
    ui.shell(root + r"""
        test -f "$target/$tag" && test ! -L "$target" && test ! -e WoolSource/staged || exit 62
        mv "$target" WoolSource/staged
    """)


def refresh_active(ui, app):
    """Discover grouped additions and removals in place, preserving only valid selections."""
    with group_icon.groups(ui, app) as (root, _):
        name = destination(root)
        root += f"target={name}\n"
        # The watcher observes directory entries. Supply group membership before startup.
        ui.shell(root + r"""
            plutil -insert groups.WoolPeer.instances.1 -string "$target" "$groups"
            test ! -e "$target-incomplete" && test ! -L "$target-incomplete" || exit 63
        """)
        ax = select_instance(ui, app)
        card = ax.get_by_id("instance/" + name, name=name)
        card.expect_absent()
        ui.shell(root + r"""
            mkdir "$target-incomplete"
            touch "$target-incomplete/$tag"
        """)
        add_external(ui, root)
        try:
            card.wait_until_visible(15)
        except AXError as error:
            if error.reason != "missing":
                raise
            ax.get_by_id("instance/WoolSource").wait_until_visible()
            ax.get_by_id("new-tab").click()
            card.wait_until_visible(15)
            raise AssertionError("External addition appeared only after opening another library tab") from None
        ax.get_by_id("instance/" + name + "-incomplete").expect_absent()
        restore_selection.selected(ax, "WoolSource", "WoolSource")
        restore_selection.persisted(ui, root, "WoolSource")
        print("Active library preserved selection and skipped an incomplete folder", flush=True)
        peer = ax.get_by_id("pane/0/group/WoolPeer")
        peer.click()
        card.expect_absent()
        peer.click()
        card.wait_until_actionable()

        # A live refresh must not discard an unrelated dialog or its draft.
        ax.get_by_id("sidebar-copy").click()
        field = ax.get_by_name("Instance name")
        field.run("value", value="WoolSource - Copy")
        ui.key("end")
        for _ in "WoolSource - Copy":
            ui.screen.keyPress("bsp")
        ui.type("draft")
        field.run("value", value="draft")
        card.wait_until_visible()
        remove_external(ui, root)
        card.expect_absent(15)
        field.run("value", value="draft")
        ui.shell(root + r"""
            test -f "WoolSource/staged/$tag" && test ! -e "$target" || exit 64
            mv WoolSource/staged "$target"
        """)
        card.wait_until_visible(15)
        field.run("value", value="draft")
        ui.key("esc")
        print("Active library updated behind the intact copy draft", flush=True)
        restore_selection.selected(ax, name, name, click=True)
        restore_selection.persisted(ui, root, name)
        remove_external(ui, root)
        card.expect_absent(15)
        ax.get_by_id("instance-sidebar", name="Selected instance: " + name).expect_absent()
        ax.get_by_id("instance/WoolSource").wait_until_actionable()
        restore_selection.persisted(ui, root, None)
        ui.stop(app, menu=False)
        ui.launch(app)
        ax.get_by_id("instance/WoolSource").wait_until_visible(45)
        card.expect_absent()
        restore_selection.persisted(ui, root, None)
        ui.stop(app, menu=False)
        ui.shell(root + 'test -f "WoolSource/staged/$tag" && test ! -e "$target"')


def refresh(ui, app):
    """Rediscover an external addition and removal on library tab changes."""
    with fixture(ui, app, "refresh", unique=True) as root:
        ax = select_instance(ui, app)
        name = destination(root)
        card = ax.get_by_id("instance/" + name, name=name)
        card.expect_absent()
        root += f"target={name}\n"
        add_external(ui, root)
        time.sleep(2)
        ax.get_by_id("new-tab").click()
        card.wait_until_visible(20)
        remove_external(ui, root)
        time.sleep(2)
        ax.get_by_id("previous-tab").click()
        ax.get_by_id("instance/WoolSource").wait_until_visible()
        card.expect_absent(15)
        ui.stop(app, menu=False)


@contextmanager
def rename_fixture(ui, app, *, physical):
    # Neither the backup path nor the restore checks may rely on the old ID.
    with fixture(ui, app, "rename", unique=True) as base:
        # Link metadata refers to directory IDs, which can outlive a prior fixture.
        source = "origin" + destination(base)
        base += f"source={source}\n"
        base += "rename_mode=" + ("PhysicalDir" if physical else "MetadataOnly") + "\n"
        base += r"""
            guard="../.$tag"
            groups=../instgroups.json
            settings="$HOME/Library/Application Support/SheepLauncher/workspace/launcher-settings.json"
            cfg="${settings%/*}/library/launcher.cfg"
            test ! -L "$guard" && test ! -L "$groups" && test ! -L "$settings" || exit 60
            test -f "$cfg" && test ! -L "$cfg" || exit 61
        """
        ui.shell(base + r"""
            test -f "WoolSource/$tag"
            mkdir -m 700 "$guard"
            cp -p "$cfg" "$guard/local"
            if test -f "$groups"; then cp -p "$groups" "$guard/groups"; fi
            if test -f "$settings"; then cp -p "$settings" "$guard/settings"; fi
            touch "$guard/ready"
        """)
        try:
            ui.shell(base + r"""
                test ! -e "$source" && test ! -L "$source" && test -f "WoolSource/$tag" || exit 65
                mv WoolSource "$source"
                printf '{"formatVersion":"1","groups":{"WoolGroup":{"hidden":false,"instances":["%s"]}}}\n' "$source" > "$groups"
                sed -E -i '' '/^(InstRenamingMode|RestoreWorkspace)=/d' "$cfg"
                printf '\nInstRenamingMode=%s\nRestoreWorkspace=true\n' "$rename_mode" >> "$cfg"
            """)
            yield base, source
        finally:
            if ui.process and ui.process.poll() is None:
                ui.stop(app, menu=False)
            ui.shell(base + r"""
                test -f "$guard/ready" && test -f "$guard/local" || exit 64
                restore() {
                    if test -f "$1"; then
                        cp -p "$1" "$2"
                        cmp -s "$1" "$2"
                    else
                        rm -f -- "$2"
                        test ! -e "$2"
                    fi
                }
                restore "$guard/local" "$cfg"
                restore "$guard/groups" "$groups"
                restore "$guard/settings" "$settings"
                rm -rf -- "$guard"
            """)


def rename_folder(ui, app, *, physical=True):
    """Cancel then physically rename, keeping group, UUID and save after restart."""
    with rename_fixture(ui, app, physical=physical) as (base, source):
        name = destination(base)
        base += f"target={name}\n"
        ui.shell(base + 'test ! -e "$target" && test ! -L "$target"')
        if physical:
            ui.shell(base + r"""
                missing="$(cd "$guard" && pwd -P)/Removed.app"
                test ! -e "$missing" && test ! -L "$missing" || exit 1
                test -f "$source/$tag" && test ! -L "$source/instance.cfg" || exit 1
                printf '%s\n' 'ConfigVersion=1.3' \
                    'shortcuts="[{\"filePath\":\"'"$missing"'\",\"name\":\"Removed\",\"target\":2}]"' \
                    >> "$source/instance.cfg"
            """)
        ui.launch(app)
        ax = ui.ax(app)
        if physical:
            ax.get_by_id("instance/Seed").click(45)
            ax.get_by_id("new-tab").click()
            tab_count(ui, 2)
        ax.get_by_id("instance/" + source, name="WoolSource").click(45)
        ax.get_by_id("instance-sidebar", name="Selected instance: WoolSource").wait_until_visible()
        ui.shell(base + r'''grep '^uuid=.' "$source/instance.cfg" > "$guard/uuid"''')
        expected_id = name if physical else source
        for cancel in (True, False):
            ax.get_by_id("sidebar-rename").click()
            ax.get_by_id("confirm-dialog").expect_absent()
            field = ax.get_by_id("rename-instance-name", name="Name").wait_until_visible()
            if field.inspect()[:2] != ["AXTextField", "id"]:
                raise AssertionError("Rename must expose an identified text field")
            field.run("value", value="WoolSource")
            checkbox = ax.get_by_id("rename-instance-folder", name="Rename instance folder")
            if physical:
                checkbox.expect_checked()
            else:
                from .creation_flow import expect_unchecked
                expect_unchecked(checkbox)
            field.fill(name)
            ax.get_by_id("rename-instance-submit").expect_absent()
            ax.get_by_id("rename-instance-cancel").expect_absent()
            if cancel:
                ui.key("esc")
                field.run("value", value="WoolSource")
            else:
                with held_engine(ui):
                    ui.key("enter")
                    field.expect_disabled()
                    field.run("value", value=name)
                    ui.shell(base + 'test -f "$source/$tag" && test ! -e "$target"')
                try:
                    ui.shell(base + f"expected={expected_id}\n" + r'''
                        for i in {1..100}; do
                            if test -f "$expected/$tag" && grep -qx "name=$target" "$expected/instance.cfg"; then
                                grep '^uuid=.' "$expected/instance.cfg" | cmp -s - "$guard/uuid" || exit 65
                                exit 0
                            fi
                            sleep .2
                        done
                        exit 66
                    ''', timeout=25)
                except subprocess.CalledProcessError:
                    raise AssertionError("The editor did not commit the rename with the original identity") from None
                field.run("value", value=name)
                ax.get_by_id("rename-instance-notification").expect_absent()
                # Text fields use writable AXValue. A same-value edit also
                # checks that the disabled placeholder has been replaced.
                field.fill(name, timeout=20)
            ui.key("alt-w")
            try:
                field.expect_absent(15)
            except AssertionError:
                action = "cancelling" if cancel else "saving"
                raise AssertionError(f"Rename editor stayed open after {action} and pressing Command-W") from None
            if cancel:
                ax.get_by_id("instance/" + source, name="WoolSource").wait_until_visible()
                ui.shell(base + 'test -f "$source/$tag" && test ! -e "$target"')
        old_id = source if physical else name
        restore_selection.selected(ax, expected_id, name)
        restore_selection.persisted(ui, base, expected_id)
        ui.stop(app, menu=False)
        restore_selection.persisted(ui, base, expected_id)
        try:
            ui.shell(base + f"pane={int(physical)}\nexpected={expected_id}\n" + r"""
                session=../workspace-session-v1.json
                test -f "$session" && test ! -L "$session" || exit 70
                test "$(plutil -extract selected raw "$session")" = "$pane" || exit 71
                test "$(plutil -extract "tabs.$pane.root.instance" raw "$session")" = "$expected" || exit 72
                if test "$pane" = 1; then
                    test "$(plutil -extract tabs.0.root.instance raw "$session")" = Seed || exit 73
                fi
            """)
        except subprocess.CalledProcessError as error:
            raise AssertionError(f"Rename did not retain the focused pane and its selection after quit (check {error.returncode}).") from None
        ui.launch(app)
        restore_selection.selected(ax, expected_id, name)
        restore_selection.persisted(ui, base, expected_id)
        tab_count(ui, 2 if physical else 1)
        if physical:
            ax.get_by_id("previous-tab").click()
            restore_selection.selected(ax, "Seed", "WoolTest")
            ax.get_by_id("next-tab").click()
            restore_selection.selected(ax, expected_id, name)
        print("Rename checking previous ID after restart", flush=True)
        ax.get_by_id("instance/" + old_id).expect_absent()
        ui.stop(app, menu=False)
        try:
            ui.shell(base + f"expected={expected_id}\nabsent={old_id}\n" + r'''
                test ! -e "$absent" && test -f "$expected/$tag" || exit 63
                grep -qx "name=$target" "$expected/instance.cfg"
                grep '^uuid=.' "$expected/instance.cfg" | cmp -s - "$guard/uuid"
                grep -qx original "$expected/.minecraft/saves/Example/check"
                test "$(plutil -extract groups.WoolGroup.instances.0 raw "$groups")" = "$expected"
            ''')
        except subprocess.CalledProcessError:
            raise AssertionError("Rename lost the identity, group or save") from None


def change_icon(ui, app):
    """Ignore a retired icon, preserve it on cancel and reset an upload to grass."""
    from .creation_icon import creation_fixture
    with fixture(ui, app, "icon", unique=True) as root, creation_fixture(ui) as (_, _, key):
        cfg = "WoolSource/instance.cfg"
        ui.shell(root + f"sed -i '' 's/^iconKey=grass$/iconKey=stone/' {cfg}")
        control = custom_icon.picker(ui, app)
        control("instance-icon-built-in/grass", name="Sheep · Default, selected").wait_until_visible()
        control("instance-icon-built-in/stone").expect_absent()
        row = control("general-instance-icon-strip").frame()
        first = control("instance-icon-built-in/grass").frame()
        last = control("instance-icon-built-in/sheep-gradient:gofun").frame()
        if first[1] != last[1] or last[0] + last[2] <= row[0] + row[2]:
            raise AssertionError("Built-in artwork must occupy one horizontally scrolling row")
        control("instance-icon-done").click()
        ui.stop(app, menu=False)
        ui.shell(root + f"grep -qx iconKey=stone {cfg} && sed -i '' 's/^iconKey=stone$/iconKey={key}/' {cfg}")
        control = custom_icon.picker(ui, app)
        ui.ax(app).get_by_role("AXRadioButton", name=key).expect_checked()
        control("instance-icon-built-in/sheep-gradient:asagi", name="Asagi").click()
        control("instance-icon-built-in/sheep-gradient:asagi", name="Asagi, selected").wait_until_visible()
        ui.shell(root + f'grep -Fxq "iconKey={key}" {cfg}')
        control("instance-icon-done").click()
        ui.ax(app).get_by_id("instance-icon-dialog").expect_absent()
        ui.stop(app, menu=False)
        ui.shell(root + f'grep -qx iconKey=sheep-gradient:asagi {cfg}')
        control = custom_icon.picker(ui, app)
        control("instance-icon-built-in/sheep-gradient:asagi", name="Asagi, selected").wait_until_visible()
        control("instance-icon-built-in/grass", name="Sheep · Default").click()
        control("instance-icon-built-in/grass", name="Sheep · Default, selected").wait_until_visible()
        control("instance-icon-done").click()
        ui.ax(app).get_by_id("instance-icon-dialog").expect_absent()
        ui.stop(app, menu=False)
        ui.shell(root + f'grep -qx iconKey=grass {cfg}')
        control = custom_icon.picker(ui, app)
        control("instance-icon-built-in/grass", name="Sheep · Default, selected").wait_until_visible()
        control("instance-icon-done").click()
        ui.stop(app, menu=False)


def trash(ui, app):
    """Cancel deletion, move to Trash and prove recoverability of the tagged save."""
    with fixture(ui, app, "trash", unique=True) as root:
        ident = uuid.uuid4().hex
        root += f'id={ident}\ncfg=WoolSource/instance.cfg\n'
        ui.shell(root + r'''test -f "WoolSource/$tag" && test ! -L "$cfg" || exit 55
            printf 'uuid=%s\n' "$id" >> "$cfg"
        ''')
        root, display = undo_trash.isolate(ui, root, ident)
        ui.launch(app)
        ax = ui.ax(app)
        item = ax.get_by_id("instance/" + display)
        item.click(45)
        ax.get_by_id("instance-sidebar", name="Selected instance: " + display).wait_until_visible()
        dialog = ax.get_by_id("delete-instance-dialog", name="Remove Instance: " + display)
        check = root + r'''
            test -f "$display/$tag" && test ! -L "$display" || exit 55
            grep -Fxq "uuid=$id" "$cfg"
            grep -qx original "$display/.minecraft/saves/Example/check"
        '''
        replacement = uuid.uuid4().hex
        changed = root + f'replacement={replacement}\n' + r'''
            test -f "$display/$tag" && test ! -L "$display" && test ! -L "$cfg" || exit 55
            grep -Fxq "uuid=$replacement" "$cfg"
            grep -qx original "$display/.minecraft/saves/Example/check"
        '''
        ui.shell(check)
        ax.get_by_id("sidebar-delete").click()
        dialog.wait_until_visible()
        ui.shell(check + f'replacement={replacement}\n' + r'''
            test ! -L "$cfg" && test ! -e "$display/original-$tag" && test ! -L "$display/original-$tag" || exit 55
            cp -p "$cfg" "$display/original-$tag"
            sed -i '' "s/^uuid=$id$/uuid=$replacement/" "$cfg"
            grep -Fxq "uuid=$replacement" "$cfg"
        ''')
        scope = ax.within("delete-instance-dialog")
        scope.get_by_id("delete-instance-confirm").click()
        scope.get_by_id("delete-instance-error", name="The requested instance has changed. Reopen the editor.").wait_until_visible()
        ui.shell(changed)
        scope.get_by_id("delete-instance-cancel").click()
        dialog.expect_absent()
        ui.stop(app, menu=False)
        ui.shell(changed + r'''
            test -f "$display/original-$tag" && test ! -L "$display/original-$tag" || exit 55
            grep -Fxq "uuid=$id" "$display/original-$tag"
            mv "$display/original-$tag" "$cfg"
        ''')
        ui.launch(app)
        item.click(45)
        ax.get_by_id("instance-sidebar", name="Selected instance: " + display).wait_until_visible()
        for cancel in (True, False):
            ui.shell(check)
            ax.get_by_id("sidebar-delete").click()
            dialog.wait_until_visible()
            ax.within("delete-instance-dialog").get_by_id(
                "delete-instance-cancel" if cancel else "delete-instance-confirm").click()
            dialog.expect_absent()
        item.expect_absent()
        ui.shell(root + 'test ! -e "$display" && test -f Seed/instance.cfg')
        undo_trash.restore(ax)
        item.wait_until_visible(25)
        ui.stop(app, menu=False)
        ui.shell(check)
        ui.launch(app)
        item.click(45)
        ax.get_by_id("instance-sidebar", name="Selected instance: " + display).wait_until_visible()
        ui.stop(app, menu=False)
        ui.shell(check)


def protect_running(ui, app):
    """Observe Delete before, during and after a real signed-in client session."""
    from ..launching.console_lifecycle import quit_from_title
    from ..modpacks.archives import single_pane

    with single_pane(ui, app), preserve_workspace(ui, app) as root:
        base = root + 'log=WoolSource/.minecraft/logs/latest.log\n'
        ui.shell(base + r'''printf 'OverrideConsole=true\nShowConsole=false\n' >> WoolSource/instance.cfg''')
        ax = select_instance(ui, app)
        delete = ax.get_by_id("sidebar-delete")
        delete.wait_until_actionable()
        enable_sidebar_actions(ax, "stop")
        shortcut_game.mark_launch(ui, base)
        ax.get_by_id("sidebar-launch").click()
        shortcut_game.wait_for(ui, base, r'''grep -q 'Setting user: ' "$log" &&
            /usr/sbin/lsof -a -c java -t "$log" >/dev/null 2>&1''', "No signed-in client", 600, starting=True)
        shortcut_game.wait_title(ui)
        try:
            ax.get_by_id("toggle-instance-sidebar", name="Show Instance Sidebar").click(15)
            ax.get_by_id("sidebar-stop", name="Stop Game").wait_until_actionable(20)
            delete.expect_absent()
            ax.get_by_id("delete-instance-dialog").expect_absent()
            ui.shell(base + 'test -f "WoolSource/$tag" && /usr/sbin/lsof -a -c java -t "$log" >/dev/null')
            print("Running client has Stop Game and no Delete action or confirmation.", flush=True)
            ax.get_by_id("toggle-instance-sidebar", name="Hide Instance Sidebar").click()
            ax.get_by_id("toggle-instance-sidebar", name="Show Instance Sidebar").wait_until_visible()
            shortcut_game.wait_title(ui)
        finally:
            print("Running protection cleanup used", quit_from_title(ui, base), flush=True)
        ax.get_by_id("instance/WoolSource").click(30)
        delete.wait_until_actionable()
        ui.stop(app, menu=False)
        ui.shell(base + 'test -f "WoolSource/$tag" && test -f WoolSource/instance.cfg')
