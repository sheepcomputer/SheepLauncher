# SPDX-License-Identifier: GPL-3.0-only
"""Check game-only fullscreen, persistence, input and legacy fallback."""

import json
import shlex
import time

from ..accounts.instance_profile import select_instance
from ..launching.stop import preserve_workspace
from .window_layout_guards import fixture_paths, launch, quit_game, screen_bounds, set_dimensions, wait_bounds
from .window_size import guest_check, initial_bounds, launcher_bounds, open_settings, wait_for_saved_settings, window_fixture


def maximized(ax):
    control = ax.get_by_id("instance-window-maximized", name="Start Minecraft maximized")
    control.wait_until_actionable()
    if not {"AXCheckBox", "id", "AXPress"}.issubset(control.inspect()):
        raise AssertionError("Expected an identified, actionable maximized switch.")
    return control


def exercise(ui, app):
    with window_fixture(ui, app) as root:
        base = fixture_paths(root)
        set_dimensions(ui, base, 700, 440)
        ax = select_instance(ui, app)
        override, width, height = open_settings(ax)
        override.expect_checked()
        control = maximized(ax)
        warning = ax.get_by_id("instance-window-maximized-warning")
        warning.expect_absent()
        control.click()
        control.expect_checked()
        warning.expect_absent()
        control.click()
        warning.expect_absent()
        control.wait_until_actionable()
        control.click()
        wait_for_saved_settings(ui, base, 'grep -iqx LaunchMaximized=true "$cfg"')
        control.expect_checked()
        width.run("value", value="700")
        height.run("value", value="440")
        ui.stop(app, menu=False)

        guest_check(ui, base + r'''
            grep -iqx LaunchMaximized=true "$cfg"
            grep -qx MinecraftWinWidth=700 "$cfg"
            grep -qx MinecraftWinHeight=440 "$cfg"
        ''', "Maximization did not persist alongside the explicit dimensions")
        ax = select_instance(ui, app)
        open_settings(ax)
        maximized(ax).expect_checked()
        ax.get_by_id("instance-window-maximized-warning").expect_absent()
        ui.stop(app, menu=False)

        verify_fullscreen(ui, app, base, exit_fullscreen=True)
        ui.stop(app, menu=False)

        guest_check(ui, base + r'''
            test ! -e WoolSource/patches && test ! -L WoolSource/patches || exit 1
            mkdir WoolSource/patches
            printf '%s\n' '{"formatVersion":1,"uid":"net.minecraft","name":"Synthetic legacy trait","version":"1.20.1","+traits":["legacyLaunch"]}' \
                > WoolSource/patches/net.minecraft.json
        ''', "Could not set the tagged fixture's synthetic Prism legacy trait")
        ax = select_instance(ui, app)
        open_settings(ax)
        maximized(ax).expect_checked()
        ax.get_by_id("instance-window-maximized-warning").expect_absent()
        ui.stop(app, menu=False)
        print("Legacy clients also omit the subtitle.", flush=True)

    with window_fixture(ui, app, defaults={"LaunchMaximized": "true"}) as root:
        base = fixture_paths(root)
        guest_check(ui, base + r"""
            sed -i '' -E '/^(OverrideWindow|OverrideMiscellaneous|LaunchMaximized)=/d' "$cfg"
        """, "Could not prepare inherited maximization")
        verify_fullscreen(ui, app, base)


def verify_fullscreen(ui, app, base, *, exit_fullscreen=False):
    # Avoid the HotSpot 17 C2 compiler crash in Tart during display changes.
    guest_check(ui, base + r"""
        printf '\nOverrideJavaArgs=true\nJvmArgs=-XX:TieredStopAtLevel=1\n' >> "$cfg"
    """, "Could not configure the disposable fullscreen client")
    ax = select_instance(ui, app)
    expected = screen_bounds(ui, base, fullscreen=True)
    initial_bounds(ui, base)
    before = launcher_bounds(ui, base)
    try:
        launch(ui, ax, base)
    except TimeoutError:
        from ..modpacks.import_launch import labels, request_client_quit

        words = labels(ui)
        visible = [name for name in ("singleplayer", "single player", "multiplayer", "quit game")
                   if any(name in text for text, _, _ in words)]
        print("Title timeout. Host", launcher_bounds(ui, base), "screen", expected,
              "recognized menu labels", visible, flush=True)
        request_client_quit(ui, base)
        raise
    try:
        client = base + r"""
            pid=$(/usr/sbin/lsof -a -c java -t "$log" 2>/dev/null | sort -u)
            [[ "$pid" =~ ^[1-9][0-9]*$ ]] || exit 70
            bounds="$HOME/SheepQA/runtime/window-bounds"
        """
        probe = client + r"""
            test "$pid" = "$("$bounds" frontmost)" || exit 71
            "$bounds" "$pid"
        """
        if guest_check(ui, probe, "Minecraft did not receive focus") != expected:
            raise AssertionError("Minecraft itself did not fill the display")
        if launcher_bounds(ui, base) != before:
            raise AssertionError("Sheep resized during full-screen gameplay.")
        ui.click("Options")
        ui.wait("Video Settings")
        ui.key("esc")
        ui.wait("Singleplayer")
        print("Minecraft owns the display and accepts input while Sheep stays windowed.", flush=True)
        if exit_fullscreen:
            # macOS reserves global F11 for Show Desktop. Target only this fixture.
            guest_check(ui, client + r"""
                test "$pid" = "$("$bounds" frontmost)" || exit 71
                /usr/bin/osascript -l JavaScript - "$pid" <<'JS'
ObjC.import("CoreGraphics")
function run(args) {
    for (const down of [true, false]) {
        const event = $.CGEventCreateKeyboardEvent(null, 103, down)
        $.CGEventPostToPid(Number(args[0]), event)
    }
}
JS
            """, "Could not send F11 to Minecraft")
            deadline = time.monotonic() + 15
            frames = client + r"""
                "$bounds" sheep frame
                "$bounds" "$pid" frame
            """
            while time.monotonic() < deadline:
                hx, hy, hw, hh, x, y, w, h = map(int, guest_check(
                    ui, frames, "Could not locate the returning game pane").split())
                if (x >= hx and y > hy and w > 0 and h > 0
                        and x + w <= hx + hw + 1 and y + h <= hy + hh + 1):
                    break
                time.sleep(.4)
            else:
                raise AssertionError("F11 did not return Minecraft to the launcher pane.")
            ui.wait("Singleplayer")
            print("F11 returned the client to the windowed workspace.", flush=True)
    finally:
        quit_game(ui, base, require_click=True)
    if not wait_bounds(ui, base, before):
        raise AssertionError("The launch changed the launcher window size.")


def legacy_dimensions(ui, app):
    from ..launching.runtime_arguments import empty_asset_index, fixture, run_probe

    with preserve_workspace(ui, app) as base, empty_asset_index(ui, app, base) as index:
        set_dimensions(ui, fixture_paths(base), 700, 440)
        fixture(ui, base)
        metadata = {
            "formatVersion": 1, "uid": "net.minecraft", "name": "Synthetic legacy client",
            "version": "1.20.1", "compatibleJavaMajors": [17], "mainClass": "fixture.Client",
            "mainJar": {"name": "qa:client:1", "MMC-hint": "local"}, "+traits": ["legacyLaunch"],
            "assetIndex": index,
        }
        # Read only the synthetic prefix of the bootstrap, stopping before any
        # game arguments or session fields. Never start the placeholder JAR.
        guest_check(ui, base + f"metadata={shlex.quote(json.dumps(metadata))}\n" + r'''
            cd WoolSource
            sed -i '' 's/^LaunchMaximized=false$/LaunchMaximized=true/' instance.cfg
            grep -qx LaunchMaximized=true instance.cfg
            mkdir patches libraries
            printf 'fixture' > libraries/client-1.jar
            printf '%s\n' "$metadata" > patches/net.minecraft.json
            cat > qa-wrapper.sh <<'PROBE'
set -eu
cd "$1"
test "$2" = --
test -f "$3"
touch runtime-invoked
case "$*" in *NewLaunchLegacy.jar*client-1.jar*) ;; *) exit 74 ;; esac
IFS= read -r entry && test "$entry" = "mainClass fixture.Client" || exit 75
IFS= read -r title && test "$title" = "windowTitle Sheep Launcher: WoolSource" || exit 76
IFS= read -r size || exit 77
if printf '%s\n' "$size" | grep -Eq '^windowParams [1-9][0-9]*x[1-9][0-9]*$'; then
    printf 'dimensions\n' > runtime-markers
else
    printf 'unexpected\n' > runtime-markers
fi
exit 71
PROBE
        ''', "Could not prepare the legacy window-size probe")
        run_probe(ui, app, base, {"dimensions"})
        print("The synthetic legacy launcher received explicit pane dimensions with maximization enabled.", flush=True)


def combined(ui, app):
    # Share the modern launch, synthetic legacy check and legacy probe.
    if not hasattr(ui, "maximized_result"):
        try:
            exercise(ui, app)
            legacy_dimensions(ui, app)
        except (RuntimeError, AssertionError, TimeoutError) as error:
            ui.maximized_result = error
            raise
        ui.maximized_result = True
    elif ui.maximized_result is not True:
        raise ui.maximized_result
