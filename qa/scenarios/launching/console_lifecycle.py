# SPDX-License-Identifier: GPL-3.0-only
"""Verify when a signed-in instance's Logs window opens, stays open, and closes."""

import time

from ax import AXError

from . import expect_console_diagnostic
from .restart import command_fixture, release_command, wait_for_marker
from .stop import preserve_workspace
from ..accounts.instance_profile import select_instance
from ..instance_management import shortcut_game as game
from ..instance_settings.window_layout_guards import fixture_paths, launch
from ..instance_settings.window_size import guest_check
from ..launcher_settings.console_settings import search_console
from ..modpacks.archives import checked, single_pane


FAILURE = "Pre-Launch command failed with code 72."


def expect_stays_closed(console):
    # Opening the editor window is asynchronous, including after the launch
    # button becomes actionable again. Sample throughout that transition.
    deadline = time.monotonic() + 3
    while True:
        console.expect_absent(timeout=0)
        if time.monotonic() >= deadline:
            return
        time.sleep(.25)


def console_setup(show_launch, show_error, auto_close, *, capture=True):
    # command_fixture supplies both console flags as false. Replace those lines
    # in the tagged fixture before Sheep starts so duplicate keys cannot mask a case.
    return f'''
        mkfifo .minecraft/qa-gate
        sed -i '' -e 's/^ShowConsole=false$/ShowConsole={str(show_launch).lower()}/' \\
            -e 's/^ShowConsoleOnError=false$/ShowConsoleOnError={str(show_error).lower()}/' instance.cfg
        printf '%s\\n' 'AutoCloseConsole={str(auto_close).lower()}' 'LogPrePostOutput={str(capture).lower()}' >> instance.cfg
        mkdir patches
        cat > patches/net.minecraft.json <<'JSON'
{{"formatVersion":1,"uid":"net.minecraft","name":"Minecraft","version":"1.20.1","compatibleJavaMajors":[17]}}
JSON
    '''


def held_failure(ui, app, *, show_launch, show_error):
    script = '''
IFS= read -r release < qa-gate
touch qa-console-failed
exit 72
'''
    setup = console_setup(show_launch, show_error, True)
    with command_fixture(ui, app, script, extra_setup=setup) as (base, ax):
        console = ax.get_by_id("console-search")
        console.expect_absent()
        launch_button = ax.get_by_id("sidebar-launch", name="Launch")
        game.mark_launch(ui, base + "\ncd ..\n")
        launch_button.click()
        wait_for_marker(ui, base,
                        'test -s .minecraft/qa-attempts && kill -0 "$(head -1 .minecraft/qa-attempts)" 2>/dev/null',
                        "The signed-in launch did not reach the held pre-launch command.")
        try:
            if show_launch:
                console.wait_until_visible(30)
            else:
                expect_stays_closed(console)
        finally:
            release_command(ui, base)
        wait_for_marker(ui, base, '''test -f .minecraft/qa-console-failed &&
            ! kill -0 "$(head -1 .minecraft/qa-attempts)" 2>/dev/null''',
                        "The released pre-launch command did not complete and exit.", timeout=60)
        guest_check(ui, base + '''
            test "$(wc -l < .minecraft/qa-attempts)" -eq 1
            test ! -e .minecraft/logs/latest.log
        ''', "The fixture did not complete one failed command without starting Minecraft")
        if show_launch or show_error:
            console.wait_until_visible(30)
            search_console(ax, "[Launcher] " + FAILURE, True)
        else:
            launch_button.wait_until_actionable(60)
            expect_stays_closed(console)
            expect_console_diagnostic(ax, FAILURE)
        print(f"Held launch and command failure verified with ShowConsole={show_launch}, "
              f"ShowConsoleOnError={show_error}, AutoCloseConsole=True", flush=True)


def show_on_launch(ui, app):
    for enabled in (False, True):
        held_failure(ui, app, show_launch=enabled, show_error=False)


def show_on_error(ui, app):
    for enabled in (False, True):
        held_failure(ui, app, show_launch=False, show_error=enabled)


def command_output(ui, app):
    script = r"""
test "$1" = WoolSource
printf '%s\n' 'Wool plain prefix' 'Wool <log4j:Eventually' '<log4j:Event' \
    ' logger="Fixture" thread="main" level="WARN">' \
    '<log4j:Message><![CDATA[Amber </log4j:Event>]]> &amp; gold</log4j:Message></log4j:Event>'
printf 'Wool final note' >&2
touch qa-output-ready
IFS= read -r release < qa-gate
exit 72
"""
    for capture in (False, True):
        setup = console_setup(True, False, False, capture=capture) + r"""
            sed -i '' 's|^PreLaunchCommand=.*|PreLaunchCommand=/bin/sh qa-prelaunch.sh $INST_ID|' instance.cfg
        """
        with command_fixture(ui, app, script, extra_setup=setup) as (base, ax):
            root = base + "\ncd ..\n"
            game.mark_launch(ui, root)
            ax.get_by_id("sidebar-launch", name="Launch").click()
            ax.get_by_id("console-search").wait_until_visible(60)
            game.wait_for(ui, root + "\nlog=WoolSource/.minecraft/qa-output-ready\n",
                          'test -f "WoolSource/$tag"',
                          "The signed-in command did not receive the instance ID.", 180, starting=True)
            release_command(ui, base)
            wait_for_marker(ui, base, '! kill -0 "$(head -1 .minecraft/qa-attempts)" 2>/dev/null',
                            "The held command did not exit.", timeout=60)
            search_console(ax, "[Launcher] " + FAILURE, True)
            search_console(ax, "Running Pre-Launch command: /bin/sh qa-prelaunch.sh WoolSource", True)
            for text in ("Wool plain prefix", "Wool <log4j:Eventually", "Wool final note",
                         "[main/WARN] [Fixture]: Amber </log4j:Event> & gold", "Process exited with code 72."):
                search_console(ax, text, capture)
            for text in ("<log4j:Message>", "Log4j Parse Error", "qa-prelaunch.sh $INST_ID"):
                search_console(ax, text, False)
            guest_check(ui, base + f"""
                test "$(wc -l < .minecraft/qa-attempts)" -eq 1
                grep -Fxq 'LogPrePostOutput={str(capture).lower()}' instance.cfg
                grep -Fxq 'PreLaunchCommand=/bin/sh qa-prelaunch.sh $INST_ID' instance.cfg
                test ! -e .minecraft/logs/latest.log
            """, "The console launch retried, changed settings or ran a game")
        print("Verified command expansion, failure and console capture", capture, flush=True)


def hook_start(ui, app):
    with single_pane(ui, app):
        for capture, command, reason in (
            (True, "./qa-missing", "No such file or directory"),
            (True, "./qa-prelaunch.sh", "Permission denied"),
            (False, "./qa-missing", None),
        ):
            setup = console_setup(True, False, False, capture=capture) + f"""
                test ! -e .minecraft/qa-missing && test ! -L .minecraft/qa-missing || exit 75
                test -f .minecraft/qa-prelaunch.sh && test ! -L .minecraft/qa-prelaunch.sh || exit 76
                chmod 600 .minecraft/qa-prelaunch.sh
                sed -i '' 's|^PreLaunchCommand=.*|PreLaunchCommand={command}|' instance.cfg
            """
            with command_fixture(ui, app, "exit 74", extra_setup=setup) as (base, ax):
                game.mark_launch(ui, base + "\ncd ..\n")
                ax.get_by_id("sidebar-launch", name="Launch").click()
                ax.get_by_id("console-search").wait_until_visible(60)
                search_console(ax, "[Launcher] Pre-Launch command failed with code -1.", True)
                search_console(ax, "Running Pre-Launch command: " + command, True)
                search_console(ax, "The process failed to start:", capture)
                if reason:
                    search_console(ax, "The process failed to start: " + reason, True)
                search_console(ax, "Process exited with code", False)
                guest_check(ui, base + f"""
                    test ! -e .minecraft/qa-attempts
                    test ! -e .minecraft/logs/latest.log
                    test ! -x .minecraft/qa-prelaunch.sh
                    grep -Fxq 'PreLaunchCommand={command}' instance.cfg
                    grep -Fxq 'LogPrePostOutput={str(capture).lower()}' instance.cfg
                """, "A failed command ran, started Minecraft or changed its saved settings.")
            print("Verified command startup failure", command, "capture", capture, flush=True)


def live_output(ui, app, *, action):
    # Bound each stage with a pipe so checks are independent of rendering speed.
    # The last diagnostic has no newline and must survive the process exiting.
    marker = " (Session ID is WoolFixture)" if action == "console_copy" else ""
    script = rf'''
printf '%s\n' 'Wool first checkpoint'
IFS= read -r release < qa-gate
printf '%s\n' '!![INFO]!Wool row one' 'Wool row two{marker}'
IFS= read -r release < qa-gate
''' + r'''
printf '%s\n' 'Wool paused checkpoint'
/usr/bin/awk 'BEGIN { for (i=0; i<4000; i++) print "fixture padding to drain the pipe before the next gate" }'
touch qa-drained
IFS= read -r release < qa-gate
/usr/bin/awk 'BEGIN { printf "Wool oversized head"; for (i=0; i<110000; i++) printf "1234567890"; print "Wool oversized tail" }'
printf '!![CRITICAL]!Wool final diagnostic' >&2
exit 72
'''
    with command_fixture(ui, app, script, extra_setup=console_setup(True, False, False)) as (base, ax):
        game.mark_launch(ui, base + "\ncd ..\n")
        ax.get_by_id("sidebar-launch", name="Launch").click()
        ax.get_by_id("console-search").wait_until_visible(60)
        wait_for_marker(ui, base, "test -s .minecraft/qa-attempts", "The live console command did not start.")
        search_console(ax, "Wool first checkpoint", True)
        clear = ax.get_by_id("console-clear", name="Clear")
        copy = ax.get_by_id("console-copy", name="Copy Log")
        pause = ax.get_by_id("console-follow", name="Pause")
        clear.click()
        ax.get_by_id("console-empty", name="No console output available.").wait_until_visible()
        for button in (clear, copy, pause):
            button.expect_disabled()
        release_command(ui, base)
        copy.wait_until_actionable(30)
        search_console(ax, "Wool row two", True)
        search_console(ax, "Wool first checkpoint", False)
        if action == "console_copy":
            # Startup output was cleared. Compare only the two controlled lines
            # in the guest, never return clipboard contents to the host.
            copy.click()
            guest_check(ui, base + r'''
                printf '%s\n' 'Wool row one' 'Wool row two (Session ID is <SESSION_TOKEN>)' > expected-clipboard
                /usr/bin/pbpaste | cmp -s - expected-clipboard
            ''', "Copy Log did not mask the session in the two synthetic console lines")
            search_console(ax, "Session ID is WoolFixture", True)
        if action == "console_search":
            ax.get_by_id("console-search").fill("WOOL row")
            for button, index in (("next", 1), ("next", 2), ("next", 1), ("previous", 2)):
                ax.get_by_id("console-" + button).click()
                ax.get_by_id("console-search-status", name=f"Match {index} of 2").wait_until_visible()
        if action == "console_follow":
            checked(pause, False)
            pause.click()
            checked(pause, True)
        release_command(ui, base)
        wait_for_marker(ui, base, "test -f .minecraft/qa-drained", "The command did not drain its output.")
        if action == "console_follow":
            search_console(ax, "Wool paused checkpoint", False)
            pause.click()
            checked(pause, False)
        release_command(ui, base)
        wait_for_marker(ui, base, '! kill -0 "$(head -1 .minecraft/qa-attempts)" 2>/dev/null',
                        "The console command did not exit.", timeout=60)
        search_console(ax, "[Launcher] " + FAILURE, True)
        search_console(ax, "Wool final diagnostic", True)
        search_console(ax, "Process exited with code 72.", True)
        search_console(ax, "Wool paused checkpoint", action != "console_follow")
        search_console(ax, "[An overlong console line was omitted.]", True)
        search_console(ax, "Wool oversized", False)
        search_console(ax, "!![CRITICAL]!", False)
        guest_check(ui, base + '''
            test "$(wc -l < .minecraft/qa-attempts)" -eq 1
            test ! -e .minecraft/logs/latest.log
        ''', "The console fixture retried or ran a game")
        print(f"Verified {action}, complete final diagnostics and intact oversized-line omission.", flush=True)


def editor_window_state(base):
    # The guest AX driver traverses only the focused window. The existing
    # native bounds helper can detect the fixture editor even behind the library.
    return base + '''
        if "$HOME/SheepQA/runtime/window-bounds" editor-close >/dev/null; then
            echo open
        else
            test "$?" -eq 9 || exit 1
            echo closed
        fi
    '''


def wait_for_editor_close(ui, editor_state):
    deadline = time.monotonic() + 30
    while time.monotonic() < deadline:
        if guest_check(ui, editor_state, "Could not inspect the native editor window") == "closed":
            return
        time.sleep(.25)
    raise TimeoutError("The Logs window remained open after a clean exit.")


def quit_from_title(ui, base):
    from ..modpacks.import_launch import click, labels, menu, request_client_quit

    clean_exit = r'''grep -q 'Stopping!' "$log" && ! /usr/sbin/lsof -t "$log" >/dev/null 2>&1'''
    failure = "Minecraft did not record a clean shutdown and release its fixture log."
    for _ in range(2):
        point = menu(labels(ui))
        if point is None:
            break
        # Re-read the title screen before each click. The first press can
        # focus the embedded game without dispatching the Quit Game action.
        click(ui, point)
        try:
            game.wait_for(ui, base, clean_exit, failure, 8)
            return "visual Quit Game"
        except TimeoutError:
            pass
    # The title and player were already verified. A covered or unfocused game
    # can be asked to quit normally via its confirmed log and cwd owner.
    method = "visual Quit Game"
    if guest_check(ui, base + r'''
        if test -f "$log" && test ! -L "$log" && ! grep -q 'Stopping!' "$log"; then echo playing; fi
    ''', "Could not verify the fixture game shutdown state") == "playing":
        request_client_quit(ui, base)
        method = "normal macOS Quit for the fixture Java client"
    game.wait_for(ui, base, clean_exit, failure, 60)
    return method


def auto_close(ui, app):
    for enabled in (False, True):
        with preserve_workspace(ui, app) as root:
            base = fixture_paths(root)
            guest_check(ui, base + f'''
                printf '%s\\n' 'OverrideConsole=true' 'ShowConsole=true' 'ShowConsoleOnError=false' \\
                    'AutoCloseConsole={str(enabled).lower()}' 'OverrideMiscellaneous=true' \\
                    'CloseAfterLaunch=false' 'QuitAfterGameStop=false' >> "$cfg"
            ''', "Could not configure the tagged console auto-close preference")
            ax = select_instance(ui, app)
            console = ax.get_by_id("console-search")
            console.expect_absent()
            editor_state = editor_window_state(base)
            launch(ui, ax, base)
            try:
                if guest_check(ui, editor_state, "Could not inspect the native editor window") != "open":
                    raise AssertionError("The active fixture Logs editor was missing from the native window list.")
            finally:
                quit_method = quit_from_title(ui, base)

            if enabled:
                wait_for_editor_close(ui, editor_state)
                ax.get_by_id("instance/WoolSource").wait_until_visible(30)
                console.expect_absent(30)
                ax.get_by_id("editor-nav-Minecraft").expect_absent()
                ax.get_by_id("sidebar-overview", name="Edit Instance").click()
                ax.get_by_id("editor-nav-Console", name="Console").click()
                console.wait_until_visible(30)
            else:
                try:
                    console.wait_until_visible(3)
                except AXError as error:
                    if error.reason != "missing":
                        raise
                    # Cycle between existing Sheep windows without opening Logs.
                    ui.command_key("`")
                    console.wait_until_visible(15)
                if guest_check(ui, editor_state, "Could not inspect the native editor window") != "open":
                    raise AssertionError("The fixture Logs editor closed with auto-close disabled.")
            search_console(ax, "Minecraft process ID:", True)
            search_console(ax, "Stopping!", True)
            search_console(ax, "[Launcher] WoolSource closed.", True)
            print(f"Signed-in title screen and clean exit verified with AutoCloseConsole={enabled} "
                  f"using {quit_method}", flush=True)
