# SPDX-License-Identifier: GPL-3.0-only
"""Cancel and confirm a force stop at the disposable game's title screen."""
import time
from contextlib import contextmanager
from . import check_exit_log, expect_process_exit, expect_quiet_abort
from .restart import show_sidebar
from ..workspace import enable_sidebar_actions
from ..instance_management.copy import fixture, preserve_settings
from ..instance_settings.command_variables import guest_check
from ..instance_management import shortcut_game as game


@contextmanager
def preserve_workspace(ui, app, *, playable=True):
    with fixture(ui, app, "shortcut_game" if playable else "shortcut") as root:
        with preserve_settings(ui, app, root) as guarded:
            yield guarded


def restart_running(ui, app):
    exercise(ui, app, restart=True)


def check_attempts(ui, base, expected):
    guest_check(ui, base + f"expected={expected}\n" + r"""
        test -f "$attempts" && test ! -L "$attempts" || exit 1
        test "$(wc -l < "$attempts")" -eq "$expected" || exit 1
        while read -r pid; do
            [[ "$pid" =~ ^[1-9][0-9]*$ ]] && ! kill -0 "$pid" 2>/dev/null || exit 1
        done < "$attempts"
    """, "Unexpected number of launch attempts or a pre-launch command was still running")


def check_restart_console(ui, ax, base, *, opened=False):
    from ax import AXError
    from .console_lifecycle import editor_window_state
    from ..instance_settings.window_size import guest_check as guest_state
    from ..launcher_settings.console_settings import search_console

    # The AX driver sees only the focused window. Also check the native
    # editor list so an unexpected background Logs window cannot pass.
    state = editor_window_state(base)
    failure = "Could not inspect the tagged instance editor"
    console = ax.get_by_id("console-search")
    if not opened:
        console.expect_absent(0)
        if guest_state(ui, state, failure) != "closed":
            raise AssertionError("The Logs editor opened during a running restart")
        return

    try:
        console.wait_until_visible(8)
    except AXError as error:
        if error.reason != "missing" or guest_state(ui, state, failure) != "open":
            raise
        ui.command_key("`")
        console.wait_until_visible(15)
    if guest_state(ui, state, failure) != "open":
        raise AssertionError("Stopping the replacement did not open the Logs editor")
    check_exit_log(ax, killed=False)
    search_console(ax, "[Launcher] WoolSource stopped. Aborted", True)
    ui.command_key("`")


def exercise(ui, app, *, restart=False):
    with preserve_workspace(ui, app) as root:
        base = root + r'''
            test -f "WoolSource/$tag" && test ! -L "WoolSource/$tag" && test ! -L WoolSource || exit 1
            log=WoolSource/.minecraft/logs/latest.log
            owner="WoolSource/owner-$tag"
            attempts=WoolSource/.minecraft/qa-restart-attempts
        '''
        guest_check(ui, base + f"restart={str(restart).lower()}\n" + r"""
            test ! -L WoolSource/instance.cfg && test ! -L WoolSource/.minecraft || exit 1
            printf '%s\n' 'OverrideConsole=true' 'ShowConsole=false' "ShowConsoleOnError=$restart" >> WoolSource/instance.cfg
            if [[ "$restart" == true ]]; then
                test ! -e "$attempts" && test ! -L "$attempts" || exit 1
                set -C
                cat > WoolSource/.minecraft/qa-restart.sh <<'SCRIPT'
#!/bin/sh
set -eu
printf '%s\n' "$$" >> qa-restart-attempts
SCRIPT
                printf '%s\n' 'OverrideCommands=true' 'LogPrePostOutput=false' 'PreLaunchCommand=/bin/sh qa-restart.sh' >> WoolSource/instance.cfg
            fi
        """, "Could not set up the tagged stop and restart fixture")
        ui.launch(app)
        print("Sheep opening tagged launch fixture", flush=True)
        ax = ui.ax(app)
        ax.get_by_id("instance/WoolSource").click(45)
        ax.get_by_id("instance-sidebar", name="Selected instance: WoolSource").wait_until_visible()
        enable_sidebar_actions(ax, "stop", "restart")
        game.mark_launch(ui, base)
        ax.get_by_id("sidebar-launch").click()
        print("Sheep client launch submitted", flush=True)
        game.wait_for(ui, base, r'''grep -q 'Setting user: ' "$log" && /usr/sbin/lsof -a -c java -t "$log" 2>/dev/null | grep -q .''',
                      "No signed-in game startup", 600, starting=True)
        game.wait_title(ui)
        ui.shell(base + r'''
            set -C
            /usr/sbin/lsof -a -c java -t "$log" > "$owner"
            test "$(wc -l < "$owner")" -eq 1
        ''')
        try:
            print("Sheep title screen and one Java owner confirmed", flush=True)
            stop = ax.get_by_id("sidebar-stop", name="Stop Game")
            ax.get_by_id("toggle-instance-sidebar", name="Show Instance Sidebar").click(15)
            print("Sheep game sidebar opened", flush=True)
            time.sleep(2)
            stop.wait_until_actionable(20)
            print("Sheep stop button actionable", flush=True)
            if restart:
                check_attempts(ui, base, 1)
                check_restart_console(ui, ax, base)
                again = ax.get_by_id("sidebar-restart", name="Restart Game")
                confirm = ax.within("restart-game-dialog")
                again.click()
                confirm.get_by_id("restart-game-cancel").click()
                ax.get_by_id("restart-game-dialog").expect_absent()
                ui.shell(base + r'''test "$(cat "$owner")" = "$(/usr/sbin/lsof -a -c java -t "$log")"''')
                check_attempts(ui, base, 1)
                check_restart_console(ui, ax, base)
                again.click()
                game.mark_launch(ui, base)
                confirm.get_by_id("restart-game-confirm").click()
                game.wait_for(ui, base, r'''! kill -0 "$(cat "$owner")" 2>/dev/null &&
                    grep -q 'Setting user: ' "$log" &&
                    /usr/sbin/lsof -a -c java -t "$log" 2>/dev/null | grep -q .''',
                              "Replacement client did not take over after restart", 600, starting=True)
                game.wait_title(ui)
                ui.shell(base + r'''
                    replacement="$(/usr/sbin/lsof -a -c java -t "$log")"
                    test -n "$replacement" && test "$replacement" != "$(cat "$owner")" || exit 1
                    test "$(echo "$replacement" | wc -l)" -eq 1 || exit 1
                    echo "$replacement" > "$owner"
                ''')
                check_attempts(ui, base, 2)
                check_restart_console(ui, ax, base)
                print("Restart cancellation retained the owner and confirmation replaced it once", flush=True)
                show_sidebar(ax)
                stop.wait_until_actionable(20)
            dialog = ax.within("stop-game-dialog")
            def request_stop():
                try:
                    stop.click(20)
                except RuntimeError as exc:
                    if "helper failed or timed out" not in str(exc):
                        raise
                    print("Sheep AX press response lost; checking dialog without repeating press", flush=True)
                ax.get_by_id("stop-game-dialog", name="Force Stop Minecraft? WoolSource. Unsaved progress and world data may be lost.").wait_until_visible()
            request_stop()
            print("Sheep stop dialog requested", flush=True)
            dialog.get_by_id("stop-game-cancel").click()
            ax.get_by_id("stop-game-dialog").expect_absent()
            stop.wait_until_actionable()
            ui.shell(base + r'''test "$(cat "$owner")" = "$(/usr/sbin/lsof -a -c java -t "$log")"''')
            if restart:
                check_attempts(ui, base, 2)
                check_restart_console(ui, ax, base)
            print("Cancellation retained the same running client", flush=True)
            request_stop()
            dialog.get_by_id("stop-game-confirm").click()
            game.wait_for(ui, base, r'''! /usr/sbin/lsof -a -c java -t "$log" >/dev/null 2>&1 &&
                ! kill -0 "$(head -1 "$owner")" 2>/dev/null''',
                          "The confirmed client was still running", 60)
            guest_check(ui, base + """grep -q 'Stopping!' "$log" """,
                        "The client did not record a normal Minecraft shutdown.")
            if restart:
                check_attempts(ui, base, 2)
                # A confirmed Stop cancels the launch even when the game exits
                # normally. The launcher's console-on-error policy still applies.
                check_restart_console(ui, ax, base, opened=True)
            ax.get_by_id("instance/WoolSource").wait_until_visible(30)
            ax.get_by_id("stop-game-dialog").expect_absent()
            ax.get_by_id("sidebar-stop").expect_absent()
            if restart:
                ax.get_by_id("sidebar-launch", name="Launch").wait_until_actionable(60)
                expect_quiet_abort(ax)
            else:
                expect_process_exit(ax, killed=False)
            print("Sheep confirmed stop released Java process and control", flush=True)
        except Exception:
            if ui.shell(base + r'''if /usr/sbin/lsof -a -c java -t "$log" >/dev/null 2>&1; then echo alive; fi''') == "alive":
                ui.key("esc")
                ui.click("Quit Game", timeout=15)
            raise
        ui.stop(app, menu=False)
        if restart:
            check_attempts(ui, base, 2)


def post_exit(ui, app, *, signal_shutdown=False):
    from ..accounts.instance_profile import select_instance
    from ..instance_settings.window_size import wait_for_saved_settings

    with preserve_workspace(ui, app) as root:
        base = root + r'''
            test -f "WoolSource/$tag" && test ! -L "WoolSource/$tag" && test ! -L WoolSource || exit 1
            instance=WoolSource/instance.cfg
            log=WoolSource/.minecraft/logs/latest.log
            marker=WoolSource/post-exit-count
            owner=WoolSource/game-owner
            test ! -L "$marker" && test ! -L "$owner" && test ! -L "$instance" || exit 1
        '''
        ui.shell(base + r'''
            printf 'OverrideCommands=true\nOverrideConsole=true\nShowConsole=false\n' >> "$instance"
            test ! -e "$marker" && test ! -e "$log" || exit 1
            mkdir WoolSource/.minecraft/config
            sed -i '' 's/^fullscreen:false$/fullscreen:true/' WoolSource/.minecraft/options.txt
            grep -Fxq 'fullscreen:true' WoolSource/.minecraft/options.txt
            printf 'startInFullscreen=true\n' > WoolSource/.minecraft/config/fullscreenfix.properties
            set -C
            cat > WoolSource/after-game.sh <<'SCRIPT'
set -eu
grep -q 'Stopping!' logs/latest.log
test ! -L ../post-exit-count
grep -Fxq 'fullscreen:false' options.txt
grep -Fxq 'startInFullscreen=false' config/fullscreenfix.properties
printf 'otherSetting=retained\n' >> config/fullscreenfix.properties
printf 'clean\n' >> ../post-exit-count
SCRIPT
        ''')
        if signal_shutdown:
            from . import signals
            signals.prepare_game(ui, base)
        command = "/bin/sh ../after-game.sh"
        for first in (True, False):
            ax = select_instance(ui, app)
            ax.get_by_id("sidebar-overview").click()
            ax.get_by_id("editor-settings-search").fill("Post-exit command")
            ax.get_by_id("editor-nav-Minecraft").click()
            field = ax.get_by_id("instance-post-exit-command", name="Post-exit command")
            field.wait_until_visible()
            if field.inspect()[:2] != ["AXTextField", "id"]:
                raise AssertionError("Expected an identified post-exit command field.")
            if first:
                field.fill(command)
                wait_for_saved_settings(ui, base, f'grep -Fqx "PostExitCommand={command}" "$instance"')
            field.run("value", value=command)
            ui.stop(app, menu=False)
        ax = select_instance(ui, app)
        game.mark_launch(ui, base)
        ax.get_by_id("sidebar-launch").click()
        game.wait_for(ui, base, r'''grep -q 'Setting user: ' "$log" &&
            /usr/sbin/lsof -a -c java -t "$log" 2>/dev/null | grep -q .''',
                      "The signed-in game did not start", 600, starting=True)
        game.wait_title(ui)
        ui.shell(base + r'''
            set -C
            /usr/sbin/lsof -a -c java -t "$log" > "$owner"
            test "$(wc -l < "$owner")" -eq 1 && test ! -e "$marker" || exit 1
        ''')
        if signal_shutdown:
            signals.shutdown_game(ui, app, base)
        else:
            ui.stop(app, menu=False, timeout=32)
        game.wait_for(ui, base, r'''grep -q 'Stopping!' "$log" &&
            ! kill -0 "$(head -1 "$owner")" 2>/dev/null &&
            ! /usr/sbin/lsof -a -c java -t "$log" >/dev/null 2>&1 &&
            test -f "$marker" && printf 'clean\n' | cmp -s - "$marker"''',
                      "Launcher quit did not close the game cleanly and run the post-exit command exactly once", 15)
        ui.shell(base + r'''
            grep -Fxq 'fullscreen:true' WoolSource/.minecraft/options.txt
            printf 'startInFullscreen=true\notherSetting=retained\n' |
                cmp -s - WoolSource/.minecraft/config/fullscreenfix.properties
        ''')
        print("The saved post-exit command ran once before fullscreen restoration and its other edits survived.", flush=True)


def quit_after_game(ui, app, *, forwarded=False):
    import subprocess

    from .restart import wait_for_marker
    from ..accounts.instance_profile import select_instance
    from ..engine import held_engine
    from ..workspace.single_instance import send
    from ..instance_settings.window_layout_guards import fixture_paths, launch, quit_game
    from ..modpacks.archives import single_pane

    with single_pane(ui, app), preserve_workspace(ui, app) as root:
        base = fixture_paths(root) + r'''
            post=WoolSource/qa-post
            test ! -L "$post" && test ! -L "$log" || exit 70
        '''
        ui.shell(base + r'''
            mkdir "$post"
            printf '%s\n' 'notes=Last game forwarding fixture' >> "$cfg"
            mkdir WoolSource/.minecraft/config
            printf 'startInFullscreen=true\n' > WoolSource/.minecraft/config/fullscreenfix.properties
            printf '%s\n' 'OverrideMiscellaneous=true' 'CloseAfterLaunch=false' 'QuitAfterGameStop=true' \
                'OverrideConsole=true' 'ShowConsole=false' 'ShowConsoleOnError=false' \
                'OverrideCommands=true' 'PostExitCommand=/bin/sh ../qa-post/check.sh' >> "$cfg"
            cat > "$post/check.sh" <<'CHECK'
#!/bin/sh
set -eu
grep -q 'Stopping!' logs/latest.log
! /usr/sbin/lsof -a -c java -t logs/latest.log >/dev/null 2>&1 || exit 71
grep -Fxq 'startInFullscreen=false' config/fullscreenfix.properties
cd ../qa-post
test ! -e entered && test ! -e done || exit 72
touch entered
attempt=0
while test "$attempt" -lt 90; do
    attempt=$((attempt + 1))
    if test -f release; then
        printf 'clean\n' >> done
        exit 0
    fi
    sleep 1
done
exit 73
CHECK
        ''')
        ax = select_instance(ui, app)
        launch(ui, ax, base)
        ui.shell(base + r'''
            test ! -e "$post/entered" && test ! -e "$post/done" || exit 74
            pgrep -x SheepLauncher > "$post/owner"
            test "$(wc -l < "$post/owner")" -eq 1
        ''')
        release = base + r"""
            test -d "$post" && test ! -L "$post" && test ! -L "$post/release" || exit 77
            set -C
            : > "$post/release"
        """
        released = False
        try:
            quit_game(ui, base)
            wait_for_marker(ui, base, 'test -f "$post/entered"', "The post-exit command did not start.", 45)
            ui.shell(base + r'''
                pgrep -x SheepLauncher | cmp -s - "$post/owner"
                grep -Fxq 'startInFullscreen=false' WoolSource/.minecraft/config/fullscreenfix.properties
                test ! -e "$post/done"
            ''')
            if ui.process.poll() is not None:
                raise AssertionError("Sheep quit before the post-exit command finished")
            if forwarded:
                # Hold the library refresh, not the game's exit. The forwarded
                # request has been accepted but cannot yet open the editor.
                with held_engine(ui):
                    send(ui, base, "--show WoolSource")
                    ui.shell(base + 'test ! -e "$post/done"')
                    ui.shell(release)
                    released = True
                    wait_for_marker(ui, base, 'test -s "$post/done"', "The command failed to finish.", 30)
                    ax.get_by_id("sidebar-launch", name="Launch").wait_until_visible(40)
                    ax.get_by_id("editor-nav-Notes").expect_absent()
                    ui.shell(base + r"""
                        pgrep -x SheepLauncher | cmp -s - "$post/owner"
                        grep -Fxq 'startInFullscreen=true' WoolSource/.minecraft/config/fullscreenfix.properties
                    """)
                ax.get_by_id("editor-nav-Notes", name="Notes").click(45)
                ax.get_by_id("instance-notes-field").run("value", timeout=20, value="Last game forwarding fixture")
                ui.shell(base + 'pgrep -x SheepLauncher | cmp -s - "$post/owner"')
                ui.stop(app, menu=False)
        finally:
            if not released:
                ui.shell(release)
        if not forwarded:
            try:
                result = ui.process.wait(timeout=40)
            except subprocess.TimeoutExpired:
                raise AssertionError("Sheep stayed open after the final successful game and command.") from None
            if result != 0:
                raise AssertionError("Sheep exited abnormally after game shutdown.")
            ui.process = None
        ui.shell(base + r'''
            printf 'clean\n' | cmp -s - "$post/done"
            ! pgrep -x SheepLauncher >/dev/null || exit 75
            grep -Fxq 'QuitAfterGameStop=true' "$cfg"
            grep -Fxq 'startInFullscreen=true' WoolSource/.minecraft/config/fullscreenfix.properties
            grep -q 'Stopping!' "$log"
            ! /usr/sbin/lsof -a -c java -t "$log" >/dev/null 2>&1 || exit 76
        ''')
        ax = select_instance(ui, app)
        ax.get_by_id("sidebar-launch", name="Launch").wait_until_actionable()
        ui.stop(app, menu=False)
        ui.shell(base + r'''printf 'clean\n' | cmp -s - "$post/done"''')
        if forwarded:
            print("The original launcher honored the editor request across final game exit and reopened cleanly.", flush=True)
        else:
            print("Final game exit ran post-exit once before Sheep quit and relaunched cleanly.", flush=True)
