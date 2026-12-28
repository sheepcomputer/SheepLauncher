# SPDX-License-Identifier: GPL-3.0-only
"""Check saved instance dimensions and the resulting embedded Minecraft window."""

import subprocess
import time

from ax import AXError

from ..accounts.instance_profile import select_instance
from ..instance_management import shortcut_game as game
from ..launching.stop import preserve_workspace


WIDTH = "700"
HEIGHT = "440"


def guest_check(ui, command, failure):
    try:
        return ui.shell(command)
    except subprocess.CalledProcessError as error:
        raise AssertionError(f"{failure} (guest status {error.returncode}).") from None


def open_settings(ax):
    ax.get_by_id("sidebar-overview").click()
    ax.get_by_id("editor-nav-Minecraft").click()
    override = ax.get_by_id("instance-window-override")
    override.wait_until_actionable()
    if not {"AXCheckBox", "id", "AXPress"}.issubset(override.inspect()):
        raise AssertionError("Expected an identified, actionable window override switch.")
    return override, ax.get_by_id("instance-window-width"), ax.get_by_id("instance-window-height")


def expect_inherited(override, width, height):
    try:
        override.run("checked", 0)
    except AXError as error:
        if error.reason != "unchecked":
            raise
    else:
        raise AssertionError("The instance window override should be unchecked.")
    for field in (width, height):
        field.wait_until_visible().expect_disabled()


def expect_saved_values(width, height):
    width.run("value", value=WIDTH)
    height.run("value", value=HEIGHT)


def wait_for_saved_settings(ui, base, condition):
    deadline = time.monotonic() + 10
    while time.monotonic() < deadline:
        if ui.shell(base + "\nif (\n" + condition + "\n); then echo saved; fi") == "saved":
            return
        time.sleep(.15)
    raise AssertionError("The instance did not autosave the expected settings.")


def verify_persisted(ui, base, overridden):
    condition = f'''
        grep -iqx 'OverrideWindow=true' "$cfg" || exit 61
        grep -ixq 'OverrideMiscellaneous=true' "$cfg" || exit 62
        grep -qx 'MinecraftWinWidth={WIDTH}' "$cfg" || exit 63
        grep -qx 'MinecraftWinHeight={HEIGHT}' "$cfg" || exit 64
    ''' if overridden else r'''
        if grep -iEq '^(OverrideWindow|OverrideMiscellaneous)=true$' "$cfg"; then exit 61; fi
        if grep -Eq '^(MinecraftWinWidth|MinecraftWinHeight)=' "$cfg"; then exit 62; fi
    '''
    wait_for_saved_settings(ui, base, condition)


def verify_live_size(ui, base):
    # Identify Java by its open fixture log. Compare WindowServer metadata in
    # the guest and return only the two numeric dimensions.
    command = base + r'''
        test -f "$log" && test ! -L "$log" || exit 65
        pid=$(/usr/sbin/lsof -a -c java -t "$log" 2>/dev/null | sort -u)
        [[ "$pid" =~ ^[0-9]+$ ]] || exit 65
        "$HOME/SheepQA/runtime/window-bounds" "$pid"
    '''
    deadline = time.monotonic() + 20
    while time.monotonic() < deadline:
        bounds = guest_check(ui, command, "Could not query the synthetic game window inside the guest")
        if bounds == f"{WIDTH} {HEIGHT}":
            return
        time.sleep(0.75)
    if len(bounds.split()) == 2 and all(part.isdigit() for part in bounds.split()):
        print("Synthetic game size " + bounds, flush=True)
    raise AssertionError("The visible Minecraft window did not reach both saved dimensions.")


def launcher_bounds(ui, base):
    result = guest_check(ui, base + r"""
        "$HOME/SheepQA/runtime/window-bounds" sheep
    """, "Could not identify the Sheep test window")
    if len(result.split()) != 2 or not all(n.isdigit() and int(n) > 0 for n in result.split()):
        raise AssertionError("Expected a visible Sheep window")
    return result


def play(ui, app, base, *, split=False):
    ax = select_instance(ui, app)
    if split:
        ax.get_by_id("split_pane_right", name="Split Right").click()
        print("Split control activated.", flush=True)
        ax.get_by_id("pane/0/instance/WoolSource").wait_until_visible()
        print("Split original library present.", flush=True)
        ax.get_by_id("pane/1/instance/WoolSource").click()
        print("Split second library selected.", flush=True)
        ax.get_by_id("instance-sidebar", name="Selected instance: WoolSource").wait_until_visible()
        original = launcher_bounds(ui, base)
        print("Split workspace ready.", flush=True)
    guest_check(ui, base + 'test ! -e "$log" && test ! -L "$log"', "The fixture game log was not fresh")
    game.mark_launch(ui, base)
    ax.get_by_id("sidebar-launch").click()
    game.wait_for(ui, base, r"""grep -q 'Setting user: ' "$log" &&
        /usr/sbin/lsof -a -c java -t "$log" 2>/dev/null | grep -q .""",
        "The signed-in Minecraft client did not start.", 600, starting=True)
    ui.wait("Singleplayer", timeout=180)
    ui.wait("Quit Game")
    try:
        game.check_player(ui, base, False)
        if split:
            if launcher_bounds(ui, base) != original:
                raise AssertionError("Launching from split view changed the Sheep window size.")
            ax.get_by_id("pane/0/instance/WoolSource").wait_until_visible()
            print("Split workspace retained its outer dimensions during play.", flush=True)
        else:
            verify_live_size(ui, base)
            print("The real embedded Minecraft window used both saved dimensions.", flush=True)
    finally:
        from .window_layout_guards import quit_game
        quit_game(ui, base)
    ui.stop(app, menu=False)


def exercise(ui, app):
    with preserve_workspace(ui, app) as root:
        base = root + r'''
            cfg=WoolSource/instance.cfg
            log=WoolSource/.minecraft/logs/latest.log
            test -d WoolSource && test ! -L WoolSource && test -f "WoolSource/$tag" && test ! -L "WoolSource/$tag" || exit 1
            test -f "$cfg" && test ! -L "$cfg" || exit 1
        '''
        guest_check(ui, base + r'''
            printf 'OverrideWindow=true\nOverrideMiscellaneous=true\n' >> "$cfg"
            printf 'MinecraftWinWidth=854\nMinecraftWinHeight=480\nLaunchMaximized=false\n' >> "$cfg"
            printf 'CloseAfterLaunch=false\nQuitAfterGameStop=false\n' >> "$cfg"
            printf 'OverrideConsole=true\nShowConsole=false\nShowConsoleOnError=false\n' >> "$cfg"
        ''', "Could not prepare the tagged window settings fixture")
        ax = select_instance(ui, app)
        override, width, height = open_settings(ax)
        override.expect_checked()
        for field, previous, value in ((width, "854", WIDTH), (height, "480", HEIGHT)):
            field.wait_until_visible()
            if field.inspect()[:2] != ["AXTextField", "id"]:
                raise AssertionError("Expected an identified accessibility field for a dimension.")
            field.run("value", value=previous)
            field.fill(value)
        verify_persisted(ui, base, True)

        for field, key, bad_value in (
            (width, "MinecraftWinWidth", "0"),
            (height, "MinecraftWinHeight", "65537"),
        ):
            field.fill(bad_value)
            ax.get_by_id(
                "settings-feedback",
                name=f"{key}: Enter a whole number between 1 and 65536 pixels.",
            ).wait_until_visible()
            verify_persisted(ui, base, True)
            field.fill(WIDTH if field is width else HEIGHT)
            expect_saved_values(width, height)
            ax.get_by_id("instance-settings-dismiss").click()
        print("Out-of-range dimensions did not persist.", flush=True)
        ui.stop(app, menu=False)

        ax = select_instance(ui, app)
        override, width, height = open_settings(ax)
        override.expect_checked()
        expect_saved_values(width, height)
        ui.stop(app, menu=False)
        verify_persisted(ui, base, True)
        print("Both dimensions persisted through a fresh Sheep launch.", flush=True)

        play(ui, app, base, split=True)
        guest_check(ui, base + 'mv "$log" "WoolSource/first-$tag.log"', "Could not rotate the disposable game log")
        play(ui, app, base)

        ax = select_instance(ui, app)
        override, width, height = open_settings(ax)
        override.expect_checked()
        override.click()
        expect_inherited(override, width, height)
        ui.stop(app, menu=False)
        verify_persisted(ui, base, False)

        ax = select_instance(ui, app)
        override, width, height = open_settings(ax)
        expect_inherited(override, width, height)
        override.click()
        override.expect_checked()
        width.wait_until_visible()
        height.wait_until_visible()
        override.wait_until_actionable().click()
        expect_inherited(override, width, height)
        verify_persisted(ui, base, False)
        ui.stop(app, menu=False)
        verify_persisted(ui, base, False)
        print("Disabling the override cleared both stored dimensions and survived restart.", flush=True)



def both_dimensions(ui, app):
    # The same live client must meet the simultaneous width and height assertion.
    # Reuse only that combined outcome on this run's Desktop, never across boots.
    if not hasattr(ui, "window_size_outcome"):
        try:
            exercise(ui, app)
        except (AssertionError, RuntimeError, TimeoutError) as error:
            ui.window_size_outcome = error
            raise
        ui.window_size_outcome = True
    elif ui.window_size_outcome is not True:
        raise ui.window_size_outcome
