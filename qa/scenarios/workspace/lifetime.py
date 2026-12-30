# SPDX-License-Identifier: GPL-3.0-only
"""Keep the same launcher and engine while auxiliary windows are still open."""
from subprocess import TimeoutExpired
import time

from ax import AXError

from . import native_control_position, pointer_scale, tab_count
from .single_instance import remember, same_process, send
from ..accounts.instance_profile import select_instance
from ..instance_management.copy import fixture
from ..java.instance_download import editor_close_position
from ..launcher_settings import open_page
from ..launcher_settings.environment_routing import windows
from ..launcher_settings.sorting import preferences
from ..modpacks.archives import check
from .pane_regression import configure


def wait_for_windows(ui, count, foreground=None):
    deadline = time.monotonic() + 12
    while time.monotonic() < deadline:
        visible = windows(ui)
        if len(visible) == count and (foreground is None or next(iter(visible)) == foreground):
            return visible
        time.sleep(.25)
    raise AssertionError("Sheep did not present the expected launcher and auxiliary windows.")


def expect_exit(ui, app):
    try:
        ui.process.wait(timeout=20)
    except TimeoutExpired:
        raise AssertionError("Sheep stayed open after closing its final window.") from None
    ui.stop(app, menu=False)


def describe_fullscreen(ui, ax, scale):
    from io import BytesIO
    from PIL import Image

    distance = ui.shell('"$HOME/SheepQA/runtime/window-bounds" top-edge')
    print(f"Fullscreen pointer distance from top in pixels {distance}.", flush=True)
    for control in ("fullscreen-close", "fullscreen-minimize", "fullscreen-exit",
                    "workspace-tabs", "pane/0/library", "launcher-settings-search"):
        try:
            state = ax.get_by_id(control).wait_until_visible(0).inspect()
        except AXError as error:
            state = error.reason
        print(f"Fullscreen AX {control} {state}", flush=True)
    ui.words()
    with Image.open(BytesIO(ui.frame)) as frame:
        region = frame.crop((0, 0, 110 * scale, 95 * scale)).convert("RGB")
    counts = [0, 0, 0]
    for r, g, b in region.getdata():
        if r > 175 and r > g + 60 and r > b + 60:
            counts[0] += 1
        if r > 175 and g > 125 and b < 98:
            counts[1] += 1
        if g > 130 and g > r + 50 and g > b + 30:
            counts[2] += 1
    print("Fullscreen corner button colors", [c > 12 * scale * scale for c in counts], flush=True)


def enter_fullscreen(ui, ax, home, frame):
    scale = pointer_scale(ui)
    x, y, _, _ = frame
    position = native_control_position(ui, x, y, fullscreen=True)
    ui.screen.mouseMove(*position)
    time.sleep(.08)
    ui.screen.mousePress(1)
    ui.screen.mouseMove(200 * scale, 150 * scale)
    screen = list(map(int, ui.shell('"$HOME/SheepQA/runtime/window-bounds" screen').split()))
    deadline = time.monotonic() + 15
    while time.monotonic() < deadline:
        if windows(ui).get(home, [])[2:] == screen:
            break
        time.sleep(.25)
    else:
        raise AssertionError(
            f"The native fullscreen action did not fill the screen. Before {frame}, "
            f"pointer {position}, scale {scale}, after {list(windows(ui).values())}, screen {screen}."
        )
    time.sleep(1)
    close = ax.get_by_id("fullscreen-close", name="Close Window")
    for attempt in range(3):
        ui.screen.mouseMove(200 * scale, 150 * scale)
        time.sleep(.25)
        ui.screen.mouseMove(200 * scale, 0)
        try:
            close.wait_until_actionable(4)
            break
        except AXError as error:
            if error.reason != "missing" or attempt == 2:
                describe_fullscreen(ui, ax, scale)
                raise
    if not {"AXButton", "id", "AXPress"}.issubset(close.inspect()):
        raise AssertionError("Fullscreen Close Window lacks an accessible button action.")
    return close


def press_fullscreen_close(ui, ax, home, frame):
    enter_fullscreen(ui, ax, home, frame).click()


def fullscreen_action(ax, key, label):
    control = ax.get_by_id("fullscreen-" + key, name=label)
    if not {"AXButton", "id", "AXPress"}.issubset(control.wait_until_actionable().inspect()):
        raise AssertionError(f"{label} lacks an accessible button action.")
    return control


def fullscreen_tabs(ui, app):
    with fixture(ui, app, "shortcut") as base, preferences(ui, app, base) as config:
        configure(ui, config, "comfortable", "always")
        ax = select_instance(ui, app)
        remember(ui, base)
        (home, before), = wait_for_windows(ui, 1).items()
        close = enter_fullscreen(ui, ax, home, before)
        tab_count(ui, 1)
        fullscreen_action(ax, "minimize", "Minimize Window")
        exit_button = fullscreen_action(ax, "exit", "Exit Full Screen")
        scale = pointer_scale(ui)
        ui.screen.mouseMove(200 * scale, 150 * scale)
        close.expect_absent()
        exit_button.expect_absent()
        ui.screen.mouseMove(200 * scale, 0)
        exit_button.wait_until_actionable().click()
        close.expect_absent()
        deadline = time.monotonic() + 15
        while time.monotonic() < deadline:
            actual = windows(ui).get(home)
            if actual and all(abs(a - b) <= 1 for a, b in zip(actual, before)):
                break
            time.sleep(.25)
        else:
            raise AssertionError("Leaving fullscreen did not restore the original windowed frame.")
        tab_count(ui, 1)
        same_process(ui, base)
        ui.stop(app, menu=False)


def minimize(ui, app):
    with fixture(ui, app, "shortcut") as base, preferences(ui, app, base) as config:
        configure(ui, config, "comfortable", "always")
        ax = select_instance(ui, app)
        remember(ui, base)
        (home, before), = wait_for_windows(ui, 1).items()
        red = native_control_position(ui, *before[:2])
        green = native_control_position(ui, *before[:2], fullscreen=True)
        delta = tuple(round((g - r) / 2) for r, g in zip(red, green))
        for fullscreen in (False, True):
            if fullscreen:
                enter_fullscreen(ui, ax, home, before)
                fullscreen_action(ax, "minimize", "Minimize Window").click()
            else:
                ui.screen.mouseMove(*(a + b for a, b in zip(red, delta)))
                time.sleep(.12)
                ui.screen.mousePress(1)
            wait_for_windows(ui, 0)
            same_process(ui, base)
            send(ui, base, "")
            ax.get_by_id("pane/0/library").wait_until_visible()
            actual = wait_for_windows(ui, 1, home)[home]
            if any(abs(a - b) > 1 for a, b in zip(actual, before)):
                raise AssertionError("Restoring the minimized library did not keep its windowed frame.")
        open_page(ui, app, "General")
        visible = wait_for_windows(ui, 2)
        prefs, = set(visible) - {home}
        close = native_control_position(ui, *visible[prefs][:2])
        ui.screen.mouseMove(*(a + b for a, b in zip(close, delta)))
        time.sleep(.12)
        ui.screen.mousePress(1)
        time.sleep(.9)
        if set(windows(ui)) != {home, prefs}:
            raise AssertionError("Settings accepted a native minimize request.")
        search = ax.get_by_id("launcher-settings-search", name="Search launcher settings")
        if "AXTextField" not in search.wait_until_visible().inspect():
            raise AssertionError("Expected the settings search field to remain accessible.")
        search.fill("General")
        search.run("value", value="General")
        same_process(ui, base)
        ui.stop(app, menu=False)
        print("Windowed and Settings minimize used native titlebar positions. Fullscreen used AXPress.", flush=True)


def close_fullscreen(ui, app):
    ax = select_instance(ui, app)
    (home, frame), = wait_for_windows(ui, 1).items()
    press_fullscreen_close(ui, ax, home, frame)
    expect_exit(ui, app)
    print("Entered fullscreen via native controls and quit with AX Close Window.", flush=True)


def reopen_during_exit(ui, ax, base, home, prefs):
    before = wait_for_windows(ui, 2, home)
    press_fullscreen_close(ui, ax, home, before[home])
    send(ui, base, "")
    ax.get_by_id("pane/0/library").wait_until_visible()
    ax.get_by_id("fullscreen-close").expect_absent(15)
    visible = wait_for_windows(ui, 2, home)
    if prefs not in visible:
        raise AssertionError("Rapid activation discarded the original settings window.")
    time.sleep(.75)
    if set(windows(ui)) != {home, prefs}:
        raise AssertionError("A deferred fullscreen close hid a reopened window.")
    same_process(ui, base)
    print("Forwarding after fullscreen Close kept both original windows visible.", flush=True)


def dismiss_home(ui, ax, base, home, *, fullscreen=False):
    # Titled AppKit windows expose their native buttons outside the GPUI AX tree.
    send(ui, base, "")
    ax.get_by_id("pane/0/library").wait_until_visible(15)
    visible = wait_for_windows(ui, 2, home)
    other, = set(visible) - {home}
    if fullscreen:
        press_fullscreen_close(ui, ax, home, visible[home])
    else:
        x, y, _, _ = visible[home]
        position = native_control_position(ui, x, y)
        ui.screen.mouseMove(*position)
        time.sleep(.2)
        ui.screen.mousePress(1)
    wait_for_windows(ui, 1, other)
    same_process(ui, base)
    check(ui, base + r'''
        /usr/sbin/lsof -a -c SheepLauncher -t ../.sheep-frontend.lock | cmp -s - "WoolSource/primary-$tag"
    ''', "The launcher released its data lock while an auxiliary window was open.")
    method = "fullscreen AX Close" if fullscreen else "the native close button"
    print(f"Closed the main window via {method} and verified the original owner lock.", flush=True)
    return other


def exercise(ui, app):
    with fixture(ui, app, "shortcut") as base, preferences(ui, app, base) as config:
        configure(ui, config, "comfortable", "always")
        cfg = base + r'''
            test -f "WoolSource/$tag" && test ! -L WoolSource || exit 81
            cfg=WoolSource/instance.cfg
            test -f "$cfg" && test ! -L "$cfg" || exit 82
        '''
        ui.shell(cfg + """printf 'OverrideCommands=true\\n' >> "$cfg" """)
        ax = select_instance(ui, app)
        remember(ui, base)
        home, = wait_for_windows(ui, 1)
        open_page(ui, app, "General")
        prefs, = set(wait_for_windows(ui, 2)) - {home}
        for fullscreen in (False, True):
            if dismiss_home(ui, ax, base, home, fullscreen=fullscreen) != prefs:
                raise AssertionError("Closing the library replaced the settings window.")
            ax.get_by_id("launcher-settings-search").wait_until_visible()
            send(ui, base, "")
            ax.get_by_id("pane/0/library").wait_until_visible()
            if prefs not in wait_for_windows(ui, 2, home):
                raise AssertionError("Reopening the library discarded the settings window.")
            same_process(ui, base)
        reopen_during_exit(ui, ax, base, home, prefs)
        ui.stop(app, menu=False)

        def open_editor():
            ax = select_instance(ui, app)
            home, = wait_for_windows(ui, 1)
            ax.get_by_id("sidebar-overview").click()
            ax.get_by_id("editor-settings-search").fill("Wrapper command")
            ax.get_by_id("editor-nav-Minecraft").click()
            field = ax.get_by_id("instance-wrapper-command", name="Wrapper command")
            field.wait_until_visible()
            if field.inspect()[:2] != ["AXTextField", "id"]:
                raise AssertionError("The wrapper command must be an identified text field.")
            return home, field

        home, field = open_editor()
        ui.shell(base + 'unlink "WoolSource/primary-$tag"')
        remember(ui, base)
        dismiss_home(ui, ax, base, home)
        command = "/usr/bin/env -i"
        field.fill(command)
        position = editor_close_position(ui)
        ui.screen.mouseMove(*position)
        ui.screen.mousePress(1)
        expect_exit(ui, app)
        check(ui, cfg + f'grep -Fqx "WrapperCommand={command}" "$cfg"',
              "A settings edit after closing the library was lost on exit.")
        _, field = open_editor()
        field.run("value", value=command)
        ui.stop(app, menu=False)
        print("Reopening kept Settings alive. Closing the final editor saved edits and quit cleanly.", flush=True)
        close_fullscreen(ui, app)
