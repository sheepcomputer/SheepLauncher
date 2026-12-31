# SPDX-License-Identifier: GPL-3.0-only
"""Observe window fitting and guard cases using a real signed-in Minecraft client."""

import time

from ..accounts.instance_profile import select_instance
from ..instance_management import shortcut_game as game
from ..workspace import tab_count
from .window_size import guest_check, initial_bounds, launcher_bounds, window_fixture


def fixture_paths(root):
    return root + r'''
        cfg=WoolSource/instance.cfg
        log=WoolSource/.minecraft/logs/latest.log
        test -f "WoolSource/$tag" && test ! -L "WoolSource/$tag" && test -f "$cfg" && test ! -L "$cfg" || exit 1
    '''


def set_dimensions(ui, base, width, height):
    guest_check(ui, base + f"""
        printf '%s\\n' 'OverrideWindow=true' 'OverrideMiscellaneous=true' \\
            'MinecraftWinWidth={width}' 'MinecraftWinHeight={height}' 'LaunchMaximized=false' \\
            'CloseAfterLaunch=false' 'QuitAfterGameStop=false' \\
            'OverrideConsole=true' 'ShowConsole=false' 'ShowConsoleOnError=false' >> "$cfg"
    """, "Could not prepare the synthetic game configuration")


def screen_bounds(ui, base, *, fullscreen=False):
    mode = "screen" if fullscreen else "visible"
    result = guest_check(ui, base + '"$HOME/SheepQA/runtime/window-bounds" ' + mode,
                         "Could not measure the fixed guest display")
    if len(result.split()) != 2 or not all(v.isdigit() and int(v) > 0 for v in result.split()):
        raise AssertionError("Expected a positive synthetic display width and height.")
    return result


def wait_bounds(ui, base, expected):
    deadline = time.monotonic() + 6
    while time.monotonic() < deadline:
        actual = launcher_bounds(ui, base)
        if actual == expected:
            return True
        time.sleep(.4)
    print("Synthetic host dimensions expected", expected, "measured", actual, flush=True)
    return False


def wait_display_fit(ui, base, expected):
    # Finder/Dock can change the usable space as a new client appears.
    # Never accept an approximate or oversized result.
    current = screen_bounds(ui, base)
    observed = launcher_bounds(ui, base)
    print("Synthetic host dimensions before launch", expected, "available during play", current,
          "measured", observed, flush=True)
    return wait_bounds(ui, base, current)


def wait_game(ui, base):
    game.wait_for(ui, base, r"""grep -q 'Setting user: ' "$log" &&
        /usr/sbin/lsof -a -c java -t "$log" 2>/dev/null | grep -q .""",
        "The signed-in Minecraft client did not reach startup.", 600, starting=True)
    ui.wait("Singleplayer", timeout=180)
    ui.wait("Quit Game")
    game.check_player(ui, base, False)


def launch(ui, ax, base):
    guest_check(ui, base + 'test ! -e "$log" && test ! -L "$log"', "The fixture game log was not fresh")
    game.mark_launch(ui, base)
    ax.get_by_id("sidebar-launch").click()
    wait_game(ui, base)


def quit_game(ui, base, *, require_click=False):
    # After a pane resizes, the first click can just focus the resized client.
    from ..modpacks.import_launch import click, labels, menu, request_client_quit

    deadline = time.monotonic() + 75
    retry = 0
    while time.monotonic() < deadline:
        state = ui.shell(base + r"""
            test -f "$log" && test ! -L "$log" || exit 84
            if grep -q 'Stopping!' "$log"; then
                if ! /usr/sbin/lsof -t "$log" >/dev/null 2>&1; then echo stopped; fi
            elif /usr/sbin/lsof -a -c java -t "$log" 2>/dev/null | grep -q .; then
                echo playing
            fi
        """)
        if state == "stopped":
            if require_click and not retry:
                raise AssertionError("Minecraft stopped before the Quit Game click.")
            return
        if state == "playing" and time.monotonic() >= retry:
            point = menu(labels(ui))
            if point:
                if retry and time.monotonic() > deadline - 56:
                    request_client_quit(ui, base)
                    if require_click:
                        raise AssertionError("The game required a macOS Quit fallback.")
                    continue
                click(ui, point)
                retry = time.monotonic() + 6
                print("Pressed Quit Game on the current title screen.", flush=True)
        time.sleep(.5)
    raise TimeoutError("Minecraft did not exit cleanly after the layout change.")


def exercise(ui, app, mode):
    if mode not in {"fullscreen", "clamp", "multiple_tabs"}:
        raise ValueError("Unknown window-layout scenario")
    with window_fixture(ui, app) as root:
        base = fixture_paths(root)
        dimensions = (1600, 1000) if mode == "clamp" else (700, 440)
        set_dimensions(ui, base, *dimensions)
        print(f"Selecting the synthetic instance for {mode}.", flush=True)
        ax = select_instance(ui, app)
        available = initial_bounds(ui, base)
        if mode == "fullscreen":
            previous = launcher_bounds(ui, base)
            from ..workspace import native_control_position, pointer_scale
            from ..workspace.pane_regression import native_frame
            x, y, _, _ = native_frame(ui)
            scale = pointer_scale(ui)
            position = native_control_position(ui, x, y, fullscreen=True)
            ui.screen.mouseMove(*position)
            print("Entering native fullscreen.", flush=True)
            time.sleep(.08)
            ui.screen.mousePress(1)
            ui.screen.mouseMove(200 * scale, 150 * scale)
            expected = screen_bounds(ui, base, fullscreen=True)
            if previous == expected:
                raise AssertionError("The fixture must begin outside fullscreen.")
            deadline = time.monotonic() + 15
            while time.monotonic() < deadline and launcher_bounds(ui, base) != expected:
                time.sleep(0.3)
            if launcher_bounds(ui, base) != expected:
                print("Synthetic host dimensions expected", expected, "measured", launcher_bounds(ui, base), flush=True)
                raise RuntimeError("Could not enter native fullscreen in the guest.")
            # WindowServer can expose the final bounds before the Space transition ends.
            time.sleep(1)
            if launcher_bounds(ui, base) != expected:
                raise RuntimeError("Native fullscreen did not settle before game launch.")
        elif mode == "multiple_tabs":
            ax.get_by_id("new-tab", name="New Tab").click()
            tab_count(ui, 2)
            ax.get_by_id("instance/WoolSource").click()
            ax.get_by_id("instance-sidebar", name="Selected instance: WoolSource").wait_until_visible()
            expected = launcher_bounds(ui, base)
        else:
            expected = available
            if any(request <= int(limit) for request, limit in zip(dimensions, available.split(), strict=True)):
                raise AssertionError("Clamp requires a request larger than the available display.")

        print("The window is ready for game launch.", flush=True)
        launch(ui, ax, base)
        print("Game launched, checking pane geometry.", flush=True)
        try:
            compare = wait_display_fit if mode == "clamp" else wait_bounds
            if not compare(ui, base, expected):
                raise AssertionError("The live game's host window did not retain the expected geometry.")
            print(f"Live pane geometry verified during {mode.replace('_', ' ')}.", flush=True)
        finally:
            quit_game(ui, base)
        ui.stop(app, menu=False)
