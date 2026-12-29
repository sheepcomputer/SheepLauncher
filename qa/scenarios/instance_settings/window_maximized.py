# SPDX-License-Identifier: GPL-3.0-only
"""Check maximized launch, persistence, and Prism's version-dependent warning."""

import json
import shlex

from ..accounts.instance_profile import select_instance
from ..launching.stop import preserve_workspace
from .window_layout_guards import fixture_paths, launch, quit_game, screen_bounds, set_dimensions, wait_display_fit
from .window_size import guest_check, launcher_bounds, open_settings, wait_for_saved_settings


WARNING = "This Minecraft version approximates maximized mode using the available screen size."


def maximized(ax):
    control = ax.get_by_id("instance-window-maximized", name="Start Minecraft maximized")
    control.wait_until_actionable()
    if not {"AXCheckBox", "id", "AXPress"}.issubset(control.inspect()):
        raise AssertionError("Expected an identified, actionable maximized switch.")
    return control


def exercise(ui, app):
    with preserve_workspace(ui, app) as root:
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
        ax.get_by_id("instance-window-maximized-warning", name=WARNING).wait_until_visible()
        if warning.inspect() != ["AXGroup", "id"]:
            raise AssertionError("Expected a read-only maximized compatibility warning.")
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
        ax.get_by_id("instance-window-maximized-warning", name=WARNING).wait_until_visible()
        ui.stop(app, menu=False)

        ax = select_instance(ui, app)
        expected = screen_bounds(ui, base)
        if launcher_bounds(ui, base) == expected:
            raise AssertionError("The maximized fixture could not observe a resize.")
        launch(ui, ax, base)
        try:
            if not wait_display_fit(ui, base, expected):
                raise AssertionError("The live maximized launch did not use the visible screen bounds.")
            guest_check(ui, base + r'''
                pid=$(/usr/sbin/lsof -a -c java -t "$log" 2>/dev/null | sort -u)
                [[ "$pid" =~ ^[1-9][0-9]*$ ]] || exit 70
                "$HOME/SheepQA/runtime/window-bounds" "$pid" |
                    awk 'NF==2 && $1>700 && $2>440 {found=1} END {exit !found}'
            ''', "The maximized launch did not enlarge both dimensions of the live game pane")
            print("Maximized launch took precedence over the saved dimensions on a signed-in client.", flush=True)
        finally:
            quit_game(ui, base)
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
        print("Prism's synthetic legacy trait suppresses the compatibility warning.", flush=True)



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
    # Share the modern launch, synthetic compatibility warning and legacy probe.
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
