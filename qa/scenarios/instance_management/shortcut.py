# SPDX-License-Identifier: GPL-3.0-only
"""Create actual app bundles on the guest desktop. Never copy launcher data out."""
from contextlib import contextmanager
import subprocess
import uuid
from .copy import SOURCE, fixture, preserve_settings
from ..workspace import enable_sidebar_actions
from . import shortcut_delete, shortcut_game


@contextmanager
def shortcut_fixture(ui, app, *, playable):
    from ..modpacks.archives import single_pane

    with single_pane(ui, app), fixture(ui, app, "shortcut_game" if playable else "shortcut") as root:
        with preserve_settings(ui, app, root) as guarded:
            yield guarded
        print("Restored and verified the pre-test shortcut settings.", flush=True)


def open_dialog(ui):
    ax = ui.ax("sheep")
    ax.get_by_id("instance/WoolSource").click(timeout=45)
    ax.get_by_id("instance-sidebar", name="Selected instance: WoolSource").wait_until_visible()
    enable_sidebar_actions(ax, "create-shortcut")
    ax.get_by_id("sidebar-create-shortcut").click()
    ax.get_by_id("shortcut-dialog").wait_until_visible()
    dialog = ax.within("shortcut-dialog")
    control = dialog.get_by_id
    control("shortcut-desktop").expect_checked()
    return dialog


def create_sheep(ui, mode, row, name=None):
    control = open_dialog(ui).get_by_id
    if mode == "desktop":
        control("shortcut-icon").click()
        picker = ui.ax("sheep").within("instance-icon-dialog").get_by_id
        picker("instance-icon-built-in/grass", name="Sheep · Default, selected").wait_until_visible()
        picker("instance-icon-built-in/stone").expect_absent()
        picker("instance-icon-add").wait_until_actionable()
        picker("instance-icon-built-in/sheep-gradient:benibana").click()
        picker("instance-icon-done").click()
        control("shortcut-icon").click()
        picker("instance-icon-built-in/sheep-gradient:benibana", name="Benibana, selected").wait_until_visible()
        picker("shortcut-instance-icon").wait_until_actionable().click()
        picker("instance-icon-built-in/grass", name="Sheep · Default, selected").wait_until_visible()
        picker("instance-icon-done").click()
        control("shortcut-desktop").expect_checked()
    if name:
        print("Sheep shortcut dialog ready for independent fixture name", flush=True)
        control("shortcut-name").fill(name)
        print("Sheep shortcut name readback passed", flush=True)
    if mode == "target":
        control("shortcut-quick-play-server").click()
        control("shortcut-quick-play-server").expect_checked()
        control("shortcut-submit").expect_disabled()
        control("shortcut-server-address").fill("example.invalid")
    elif mode == "world":
        control("shortcut-quick-play-world").click()
        control("shortcut-quick-play-world").expect_checked()
        # The only save was verified inside the guest. Validate the actual
        # folder in the generated command and the running game separately.
        control("shortcut-world/0").expect_checked()
    elif mode in ("options", "secondary"):
        ax = ui.ax("sheep")
        account = control("shortcut-account")

        def geometry():
            return ax.get_by_id("shortcut-dialog").frame(), account.frame(), control("shortcut-submit").frame()

        initial = geometry()
        account.click()
        ax.get_by_id("shortcut-profile/0", name="Default Account").expect_checked()
        if geometry() != initial:
            raise AssertionError("Opening the account menu moved the shortcut form")
        ui.key("esc")
        ax.get_by_id("shortcut-accounts").expect_absent()
        account.click()
        selected = ax.get_by_id(f"shortcut-profile/{row + 1}")
        selected.click()
        ax.get_by_id("shortcut-accounts").expect_absent()
        if geometry() != initial:
            raise AssertionError("Selecting an account moved the shortcut form")
        account.click()
        selected.expect_checked()
        ui.key("enter")
        ax.get_by_id("shortcut-accounts").expect_absent()
        control("shortcut-submit").wait_until_actionable()
    control("shortcut-submit").click()
    control("shortcut-created").wait_until_visible()
    control("shortcut-close").click()


def destinations(ui, app):
    from .creation_icon import creation_fixture
    from ..launcher_settings.engine_preferences import _pick
    from ..modpacks.archives import action

    with shortcut_fixture(ui, app, playable=False) as root, creation_fixture(ui) as (_, _, icon_key):
        ident = uuid.uuid4().hex
        name = "WoolLocal" + ident[:12]
        base = root + f'''
            cfg=WoolSource/instance.cfg
            id={ident}
            apps="$HOME/Applications/Sheep Launcher Instances"
            folder="$PWD/WoolSource/destination"
            bundle="$folder/{name}.app"
            script="$bundle/Contents/MacOS/Run.command"
            test ! -L "$HOME/Applications" && test ! -L "$apps" || exit 71
        '''
        applications = base + f'''
            bundle="$apps/{name}.app"
            script="$bundle/Contents/MacOS/Run.command"
        '''
        ui.shell(applications + r'''
            test ! -e "$bundle" && test ! -L "$bundle" || exit 72
            if test ! -e "$HOME/Applications"; then touch WoolSource/no-applications; fi
            if test ! -e "$apps"; then touch WoolSource/no-subfolder; fi
            printf 'uuid=%s\n' "$id" >> "$cfg"
            mkdir "$folder"
            printf '%s' "$id" > "$folder/Occupied.app"
        ''')
        try:
            ui.launch(app)
            ax = ui.ax(app)
            dialog = open_dialog(ui)
            control = dialog.get_by_id
            other = action(dialog, "shortcut-other", "Other Folder…", "AXRadioButton")
            _pick(ui, ax, other)
            other.expect_checked()
            control("shortcut-directory").expect_absent()
            control("shortcut-submit").expect_disabled()
            browse = action(dialog, "shortcut-choose-folder", "Choose Folder…")
            _pick(ui, ax, browse, "~/SheepQA/sheep/instances/WoolSource/destination")
            location = control("shortcut-directory").wait_until_visible(20)
            if not {"AXStaticText", "id"}.issubset(location.inspect()):
                raise AssertionError("Missing accessible shortcut destination")
            control("shortcut-name").fill("Occupied")
            control("shortcut-submit").click()
            error = control("shortcut-error", name="An item with this shortcut's name already exists in the destination directory.")
            if "AXGroup" not in error.wait_until_visible(25).inspect():
                raise AssertionError("Missing duplicate shortcut alert")
            control("shortcut-created").expect_absent()
            ui.shell(base + r'''
                test "$(cat "$folder/Occupied.app")" = "$id"
                if grep -q '^shortcuts=' "$cfg"; then exit 73; fi
            ''')
            control("shortcut-name").fill(name)
            control("shortcut-submit").click()
            control("shortcut-created").wait_until_visible(25)
            error.expect_absent()
            control("shortcut-close").click()
            verify(ui, base, app, "other")
            dialog = open_dialog(ui)
            target = action(dialog, "shortcut-applications", "Applications", "AXRadioButton")
            target.click()
            target.expect_checked()
            dialog.get_by_id("shortcut-name").fill(name)
            dialog.get_by_id("shortcut-icon").click()
            picker = ax.within("instance-icon-dialog")
            picker.get_by_role("AXRadioButton", name=icon_key).wait_until_actionable().click()
            picker.get_by_id("instance-icon-done").click()
            target.expect_checked()
            dialog.get_by_id("shortcut-submit").click()
            dialog.get_by_id("shortcut-created").wait_until_visible(25)
            dialog.get_by_id("shortcut-close").click()
            ui.stop(app, menu=False)
            ui.launch(app)
            ax.get_by_id("instance/WoolSource").wait_until_visible(45)
            ui.stop(app, menu=False)
            for destination in (base, applications):
                verify(ui, destination, app, "other")
                ui.shell(destination + r'''
                    test -x "$script" && test ! -L "$bundle" || exit 74
                    test "$(cat "$folder/Occupied.app")" = "$id"
                ''')
            ui.shell(applications + r'''
                grep -Fxq 'iconKey=grass' "$cfg" || exit 76
                original="$folder/$(basename "$bundle")/Contents/Resources/Icon.icns"
                chosen="$bundle/Contents/Resources/Icon.icns"
                test -s "$original" && test -s "$chosen" || exit 77
                status=0
                cmp -s "$original" "$chosen" || status=$?
                test "$status" -eq 1 || exit 78
            ''')
        finally:
            if ui.process and ui.process.poll() is None:
                ui.stop(app, menu=False)
            ui.shell(applications + r'''
                if test -d "$bundle" && test ! -L "$bundle" && test -f "$script" && grep -Fq "$id" "$script"; then
                    rm -rf -- "$bundle"
                fi
                test ! -e "$bundle" && test ! -L "$bundle" || exit 75
                if test -f WoolSource/no-subfolder && test -d "$apps"; then rmdir "$apps"; fi
                if test -f WoolSource/no-applications && test -d "$HOME/Applications"; then rmdir "$HOME/Applications"; fi
            ''')


def exercise(ui, app, mode):
    _exercise(ui, app, mode)
    if mode == "delete":
        _exercise(ui, app, mode, replace=True)


def _exercise(ui, app, mode, *, replace=False):
    game = mode in ("world", "launch", "secondary")
    with shortcut_fixture(ui, app, playable=game) as root:
        if mode == "delete" and not replace:
            shortcut_delete.recover_interrupted_delete(ui, root)
        ident = uuid.uuid4().hex
        name = SOURCE + (" - Server example.invalid" if mode == "target" else "")
        if mode == "delete":
            name = "WoolDelete" + ident[:12]
        custom = mode == "delete"
        if not custom and ui.shell(root + f'if test -e "$HOME/Desktop/{name}.app" || test -L "$HOME/Desktop/{name}.app"; then echo occupied; fi') == "occupied":
            print("Target QA occupied default path, using unique fixture", flush=True)
            name = "WoolRoute-" + ident[:12]
            custom = True
        base = root + f'''
            bundle="$HOME/Desktop/{name}.app"
            script="$bundle/Contents/MacOS/Run.command"
            id={ident}
            cfg=WoolSource/instance.cfg
        '''
        world_name = "WoolSource - New World"
        if mode == "world":
            ui.shell(base + f'''
                world_bundle="$HOME/Desktop/{world_name}.app"
                test ! -e "$world_bundle" && test ! -L "$world_bundle" || exit 30
            ''')
        world_base = base + f'''
            bundle="$HOME/Desktop/{world_name}.app"
            script="$bundle/Contents/MacOS/Run.command"
        '''
        ui.shell(base + '''
            test ! -e "$bundle" && test ! -L "$bundle" || exit 30
            printf 'uuid=%s\\n' "$id" >> "$cfg"
        ''')
        removed = base + r"""
            bundle="$HOME/Desktop/WoolRemoved-$id.app"
            script="$bundle/Contents/MacOS/Run.command"
        """
        moved = base + r"""
            bundle="$HOME/Desktop/WoolMoved-$id.app"
            script="$bundle/Contents/MacOS/Run.command"
        """
        replacement = base + r"""
            bundle="$HOME/Desktop/WoolLate-$id.app"
            script="$bundle/Contents/MacOS/Run.command"
        """
        prior = base + r"""
            bundle="$HOME/Desktop/WoolBefore-$id.app"
            script="$bundle/Contents/MacOS/Run.command"
        """
        if replace:
            for target in (replacement, prior):
                ui.shell(target + 'test ! -e "$bundle" && test ! -L "$bundle"')
        try:
            row = shortcut_game.account_row(ui, base, mode == "secondary") if mode in ("options", "secondary") else 0
            if mode == "world":
                # A normal first launch prepares the client and creates the
                # only world. The second, distinct shortcut must open it directly.
                create(ui, base, app, "launch", name=name if custom else None)
                shortcut_game.run_game(ui, app, base, "create_world")
                ui.shell(base + '''
                    cd WoolSource/.minecraft/saves
                    test -s "New World/level.dat" && test ! -L "New World" || exit 55
                    set -- */level.dat
                    test "$#" = 1 && test "$1" = "New World/level.dat" || exit 55
                ''')
                create(ui, world_base, app, "world")
                shortcut_game.run_game(ui, app, world_base, "world")
            else:
                create(ui, base, app, mode, row, name=name if custom else None)
                if mode == "desktop":
                    check_activation(ui, base)
                elif mode == "delete":
                    ui.shell(removed + 'test ! -e "$bundle" && test ! -L "$bundle"')
                    create(ui, removed, app, mode, name="WoolRemoved-" + ident)
                    if replace:
                        create(ui, replacement, app, mode, name="WoolLate-" + ident)
                    shortcut_delete.exercise(ui, app, base, name, replace=replace)
                elif game:
                    shortcut_game.run_game(ui, app, base, mode)
        finally:
            bundles = {"world": [base, world_base], "delete": [base, removed, moved]}
            if replace:
                bundles["delete"].extend([replacement, prior])
            for owned in bundles.get(mode, [base]):
                ui.shell(owned + '''
                    if test -d "$bundle" && test ! -L "$bundle" && test -f "$script" && grep -Fq "$id" "$script"; then
                        rm -rf -- "$bundle"
                    fi
                ''')


def create(ui, base, app, mode, row=0, *, name=None):
    ui.launch(app)
    create_sheep(ui, mode, row, name)
    if ui.shell(base + 'if test -x "$script"; then echo created; fi') != 'created':
        raise AssertionError("Sheep reported success without the expected executable")
    ui.stop(app, menu=False)
    verify(ui, base, app, mode)


def verify(ui, base, app, mode):
    check = base + r'''
        test "$(head -c 4 "$bundle/Contents/Resources/Icon.icns")" = icns || exit 31
        plutil -lint "$bundle/Contents/Info.plist" >/dev/null || exit 32
        grep -Fq -- '"--launch" "'"$id"'"' "$script" || exit 33
        grep '^shortcuts=' "$cfg" | grep -Fq -- "$bundle" || exit 34
    '''
    if mode in ("launch", "secondary", "world"):
        check += r'''
            if grep -Fq -- '"--server"' "$script"; then exit 41; fi
        '''
    check += r'''
        grep -Fq '/SheepLauncher.app/Contents/MacOS/SheepLauncher"' "$script" || exit 35
        grep -Fq -- '"--data" "'"$HOME/SheepQA/sheep"'"' "$script" || exit 36
    '''
    if mode == 'target':
        check += """grep -Fq -- '--server' "$script" && grep -Fq 'example.invalid' "$script" || exit 37\n"""
    if mode == "world":
        check += r'''
            grep -Fq -- '"--world" "New World"' "$script" || exit 40
        '''
    if mode in ("options", "secondary"):
        check += shortcut_game.profile_settings(mode == "secondary")
        check += r'''
            grep -Fq -- '"--profile" "'"$profile"'"' "$script" || exit 39
        '''
    try:
        ui.shell(check)
    except subprocess.CalledProcessError as error:
        if error.returncode == 40:
            raise AssertionError("The shortcut did not specify the selected New World save.") from None
        raise AssertionError(f"Bundle or registration check {error.returncode} failed") from None


def check_activation(ui, base):
    # Verify the real saved script on a stale reference. An identically named instance
    # with a different UUID must never start a game. No downloads or network joins.
    ui.shell(base + '''sed -i '' "s/^uuid=$id/uuid=11111111111111111111111111111111/" "$cfg"''')
    command = shortcut_game.launch_command(base)
    ui.process = subprocess.Popen([*ui.remote, command], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    ui.ax("sheep").get_by_id(
        "launcher-error", name="Shortcut instance not found. It may have been removed.").wait_until_visible(40)
    ui.stop('sheep', menu=False)
    ui.launch('sheep')
    ui.ax("sheep").get_by_id("instance/WoolSource").wait_until_visible(40)
    ui.shell(command, timeout=12)
    ui.ax("sheep").get_by_id(
        "launcher-error", name="Shortcut instance not found. It may have been removed.").wait_until_visible(40)
    ui.stop('sheep', menu=False)
    # With the original UUID restored, verify that the same bundle reaches
    # the launch controller after a rename. An invalid synthetic JVM memory
    # argument stops the launch at validation before login or game preparation.
    ui.shell(base + r'''
        sed -i '' "s/^uuid=.*/uuid=$id/;s/^name=.*/name=WoolRenamed/" "$cfg"
        printf 'OverrideConsole=true\nShowConsoleOnError=false\nOverrideJavaArgs=true\nJvmArgs=-Xmx64M\n' >> "$cfg"
        grep -qx 'JvmArgs=-Xmx64M' "$cfg"
    ''')
    ui.launch('sheep')
    ax = ui.ax("sheep")
    ax.get_by_id("instance/WoolSource", name="WoolRenamed").wait_until_actionable(40).click()
    ax.get_by_id("instance-sidebar", name="Selected instance: WoolRenamed").wait_until_visible()
    shortcut_game.mark_launch(ui, base)
    ui.shell(command, timeout=12)
    from ..java.instance_preferences import MEMORY_ERROR, expect_launch_argument_error
    expect_launch_argument_error(ui, ui.ax("sheep"), base, "WoolRenamed", MEMORY_ERROR)
    ui.stop('sheep', menu=False)
