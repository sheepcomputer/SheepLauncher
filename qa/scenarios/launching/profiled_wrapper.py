# SPDX-License-Identifier: GPL-3.0-only
"""A successful wrapper exit cannot satisfy a request to profile a Java client."""

from . import expect_console_diagnostic
from .profiler import choose, profiler_fixture, select_instance, wait_for_ax
from .runtime_arguments import empty_asset_index
from .wrapper_exit import prepare
from ..instance_management import shortcut_game as game
from ..instance_settings.window_size import wait_for_saved_settings
from ..launcher_settings.console_settings import search_console
from ..launcher_settings.profilers import guest
from ..modpacks.archives import single_pane


def verify_saved(ui, base):
    guest(ui, base + r'''
        test -f "WoolSource/$tag" && test ! -L WoolSource && test ! -L "$instance" || exit 61
        cmp -s "$probe/initial.cfg" "$instance"
        grep -Fxq Profiler=jvisualvm "$instance"
        grep -Fxq QuitAfterGameStop=true "$instance"
        grep -Fxq OverrideGameTime=true "$instance"
        grep -Fxq RecordGameTime=true "$instance"
        grep -Fxq totalTimePlayed=123 "$instance"
        ! grep -Ei '^(lastLaunchTime|lastTimePlayed)=' "$instance" >/dev/null || exit 62
        test ! -e "$probe/invocation" && test ! -e "$log" || exit 63
        cd WoolSource/.minecraft
        test ! -e qa-post && test ! -e qa-pending || exit 64
        test -f qa-wrapper-0 && test ! -L qa-wrapper-0 || exit 65
        test "$(wc -l < qa-wrapper-0)" -eq 1
        pid=$(cat qa-wrapper-0)
        [[ "$pid" =~ ^[1-9][0-9]*$ ]] && ! kill -0 "$pid" 2>/dev/null || exit 66
    ''')


def exercise(ui, app):
    with single_pane(ui, app), profiler_fixture(ui, app, "jvisualvm") as base, \
            empty_asset_index(ui, app, base) as index:
        # The shared wrapper fixture supplies its own console settings.
        guest(ui, base + r'''
            sed -i '' -E '/^(OverrideConsole|ShowConsole|ShowConsoleOnError)=/d' "$instance"
        ''')
        prepare(ui, base, index)
        guest(ui, base + r'''
            sed -i '' 's/^QuitAfterGameStop=false$/QuitAfterGameStop=true/' "$instance"
            grep -Fxq QuitAfterGameStop=true "$instance"
            test -x "$executable" && test ! -L "$executable" || exit 67
            # Only record an unexpected invocation, never the helper arguments.
            printf '#!/bin/bash\nset -euC\n: > %q\nexit 77\n' "$probe/invocation" > "$executable"
            set -C
            printf '0\n' > WoolSource/.minecraft/qa-code
        ''')
        ax = select_instance(ui, app)
        choose(ax, "none")
        choose(ax, "visualvm", apply=True)
        wait_for_saved_settings(ui, base, 'grep -Fxq Profiler=jvisualvm "$instance"')
        ui.stop(app, menu=False)
        guest(ui, base + 'cp "$instance" "$probe/initial.cfg"')

        for delayed in (True, False):
            game.wait_before_launch(ui)
            ax = select_instance(ui, app)
            choose(ax, "visualvm")
            launch = ax.get_by_id("sidebar-launch", name="Launch").wait_until_actionable()
            game.mark_launch(ui, base)
            launch.click()
            game.wait_for(ui, base + "\nlog=WoolSource/.minecraft/qa-wrapper-0\n",
                          'test -s "$log"', "The profiled wrapper did not start", 180, starting=True)
            wait_for_ax(ui, base, launch.wait_until_actionable, "The profiled wrapper did not release the launch.")
            if game.rate_limit(ui, base) != "failed-spawn":
                raise AssertionError("The profiled wrapper reported success or started a game")
            ax.get_by_id("profiler-wait").expect_absent()
            expect_console_diagnostic(ax, "The wrapper exited before starting Java for the profiler.")
            for text in ("Minecraft process ID:", "Running Post-Launch command:", "[Launcher] WoolSource closed."):
                search_console(ax, text, False)
            if delayed:
                search_console(ax, "Synthetic wrapper closed its input.", True)
            if ui.process.poll() is not None:
                raise AssertionError("Sheep quit after the failed profiled launch")
            ui.stop(app, menu=False)
            verify_saved(ui, base)

            if delayed:
                # Keep the same profile and command. This time exit immediately
                # with stdin still open, without reading any of the launch script.
                guest(ui, base + r'''
                    cd WoolSource/.minecraft
                    test ! -L qa-wrapper.sh && test ! -e qa-wrapper-delayed || exit 68
                    mv qa-wrapper-0 qa-wrapper-delayed
                    cat > qa-wrapper.sh <<'SCRIPT'
set -euC
test "$1" -ef "$HOME/SheepQA/runtime/java17/bin/java"
printf '%s\n' "$$" > qa-wrapper-0
exit 0
SCRIPT
                ''')

        ax = select_instance(ui, app)
        choose(ax, "visualvm")
        ax.get_by_id("sidebar-launch", name="Launch").wait_until_actionable()
        ui.stop(app, menu=False)
        verify_saved(ui, base)
        print("Both profiled wrappers failed before Java started. Sheep stayed open and kept VisualVM selected.", flush=True)
