# SPDX-License-Identifier: GPL-3.0-only
"""Test profiler launch orchestration with trusted guest-local stand-ins."""
from contextlib import contextmanager
from ..engine import held_engine
import time

from ax import AXError

from . import expect_console_diagnostic
from ..instance_management import shortcut_game as game
from ..launcher_settings.profilers import guest
from .stop import preserve_workspace
from ..workspace import enable_sidebar_actions


@contextmanager
def profiler_fixture(ui, app, tool):
    with preserve_workspace(ui, app) as root:
        base = root + f"\ntool={tool}\n" + r'''
            test -f "WoolSource/$tag"
            cfg=../sheeplauncher.cfg
            test -f "$cfg" && test ! -L "$cfg" || exit 1
            test "$(head -1 "$cfg")" = '[General]'
            probe="$PWD/WoolSource/profiler-fixture"
            instance=WoolSource/instance.cfg
            log=WoolSource/.minecraft/logs/latest.log
            key=JVisualVMPath
            executable="$probe/visualvm"
            if [[ "$tool" == jprofiler ]]; then
                key=JProfilerPath
                executable="$probe/bin/jpenable"
            fi
            keys="$key|JProfilerPort"
            saved="$probe/settings"
        '''
        guest(ui, base + r'''
            umask 077
            mkdir -p "$probe/bin"
            sed -n -E "/^($keys)=/p" "$cfg" > "$saved"
        ''')
        try:
            guest(ui, base + r'''
                printf 'OverrideConsole=true\nShowConsole=false\nShowConsoleOnError=false\n' >> "$instance"
                touch "$probe/bin/jprofiler" "$probe/bin/agent.jar"
                printf '#!/bin/bash\nprobe=%q\n' "$probe" > "$executable"
                cat >> "$executable" <<'SCRIPT'
set -eu
set -C
printf '%s\n' "$$" "$@" > "$probe/invocation"
exec /bin/sleep 90
SCRIPT
                chmod u+x "$executable"
                path="$executable"
                if [[ "$tool" == jprofiler ]]; then path="$probe"; fi
                sed -i '' -E "/^($keys)=/d" "$cfg"
                sed -i '' "1a\\
$key=$path\\
JProfilerPort=43172
" "$cfg"
            ''')
            yield base
        finally:
            if ui.process and ui.process.poll() is None:
                ui.stop(app, menu=False)
            guest(ui, base + r'''
                test -f "$saved" && test ! -L "$saved" || exit 1
                sed -i '' -E "/^($keys)=/d" "$cfg"
                sed -i '' "1r $saved" "$cfg"
                sed -n -E "/^($keys)=/p" "$cfg" | cmp -s - "$saved"
            ''')


def select_instance(ui, app):
    ui.launch(app)
    ax = ui.ax(app)
    ax.get_by_id("instance/WoolSource").click(45)
    ax.get_by_id("instance-sidebar", name="Selected instance: WoolSource").wait_until_visible()
    return ax


def choose(ax, choice, *, apply=False):
    enable_sidebar_actions(ax, "profiler")
    ax.get_by_id("sidebar-profiler").click()
    dialog = ax.within("instance-profiler-dialog")
    option = dialog.get_by_id("instance-profiler-" + choice)
    option.wait_until_visible()
    if apply:
        if "AXPress" not in option.inspect():
            raise AssertionError("Profiler choice did not expose AXPress")
        option.click()
        option.expect_checked()
        dialog.get_by_id("instance-profiler-apply").click()
    else:
        option.expect_checked()
        dialog.get_by_id("instance-profiler-apply").expect_disabled()
        dialog.get_by_id("instance-profiler-cancel").click()
    ax.get_by_id("instance-profiler-dialog").expect_absent()


def replaced_folder(ui, app):
    with profiler_fixture(ui, app, "jvisualvm") as base:
        ax = select_instance(ui, app)
        enable_sidebar_actions(ax, "profiler")
        ax.get_by_id("sidebar-profiler").click()
        dialog = ax.within("instance-profiler-dialog")
        option = dialog.get_by_id("instance-profiler-visualvm")
        option.wait_until_actionable().click()
        option.expect_checked()
        submit = dialog.get_by_id("instance-profiler-apply").wait_until_actionable()
        # Keep the old folder and an identical, independent copy, both tagged.
        guest(ui, base + r"""
            test ! -L WoolSource && test ! -L "$instance" || exit 1
            grep -Eq '^uuid=[a-fA-F0-9]{32}$' "$instance"
            stage="../swap-$tag"
            mkdir "$stage"
            cp -R WoolSource "$stage/replacement"
            test -f "$stage/replacement/$tag"
            mv WoolSource "$stage/old"
            mv "$stage/replacement" WoolSource || { mv "$stage/old" WoolSource; exit 76; }
            mv "$stage/old" "$probe/old"
            rmdir "$stage"
            test "$(stat -f %i WoolSource)" != "$(stat -f %i "$probe/old")"
            cmp -s "$instance" "$probe/old/instance.cfg"
        """)
        submit.click()
        error = dialog.get_by_id("instance-profiler-error",
                                 name="The requested instance has changed. Reopen the editor.")
        error.wait_until_visible()
        dialog.get_by_id("instance-profiler-cancel").click()
        ax.get_by_id("instance-profiler-dialog").expect_absent()
        ui.stop(app, menu=False)
        guest(ui, base + r"""
            cmp -s "$instance" "$probe/old/instance.cfg"
            test ! -f "$probe/invocation"
        """)
        ax = select_instance(ui, app)
        choose(ax, "none")
        choose(ax, "visualvm", apply=True)
        ui.stop(app, menu=False)
        guest(ui, base + r"""
            grep -Fqx 'Profiler=jvisualvm' "$instance"
            ! grep -q '^Profiler=' "$probe/old/instance.cfg" || exit 1
            test ! -f "$probe/invocation"
        """)
        print("Stale profiler rejected and reopened selection saved only in the replacement", flush=True)


def wait_for_ax(ui, base, poll, description):
    deadline = time.monotonic() + 600
    while time.monotonic() < deadline:
        try:
            poll(4)
            return
        except AXError as error:
            if error.reason not in ("missing", "starting", "window"):
                raise
            if game.rate_limit(ui, base) == "terminal":
                ui.qa_rate_limited = True
                raise RuntimeError("The launcher reported a terminal service rate limit.") from None
    raise TimeoutError(description)


def wait_for_profiler(ui, ax, base, title):
    game.mark_launch(ui, base)
    ax.get_by_id("sidebar-launch").click()
    wait = ax.within("profiler-wait")
    wait_for_ax(ui, base, wait.get_by_id("profiler-wait-launch").wait_until_actionable,
                "No profiler confirmation during launch.")
    detail = "JProfiler port: 43172" if title == "JProfiler" else "VisualVM started"
    ax.get_by_id("profiler-wait", name=f"Waiting for {title}. {detail}").wait_until_visible()
    for identifier in ("profiler-wait-launch", "profiler-wait-cancel"):
        if not {"AXButton", "AXPress"}.issubset(wait.get_by_id(identifier).inspect()):
            raise AssertionError("Profiler wait action did not expose an accessible button")
    # Confirm the game is still suspended after the prompt has been available.
    time.sleep(2)
    guest(ui, base + r'''
        test -s "$probe/invocation" && test ! -L "$probe/invocation" || exit 1
        helper=$(head -1 "$probe/invocation")
        pid=$(sed -n '3p' "$probe/invocation")
        [[ "$pid" =~ ^[1-9][0-9]*$ && "$helper" =~ ^[1-9][0-9]*$ ]] || exit 70
        kill -0 "$pid" && kill -0 "$helper"
        /usr/sbin/lsof -a -p "$pid" -d cwd -t "$PWD/WoolSource/.minecraft" | grep -qx "$pid"
        if [[ "$tool" == jprofiler ]]; then
            printf '%s\n' -d "$pid" --gui -p 43172 > "$probe/expected"
        else
            printf '%s\n' --openpid "$pid" > "$probe/expected"
        fi
        tail -n +2 "$probe/invocation" | cmp -s - "$probe/expected"
        test ! -e "$log"
    ''')
    return wait


def wait_for_processes(ui, base):
    deadline = time.monotonic() + 45
    while time.monotonic() < deadline:
        if guest(ui, base + r'''
            helper=$(head -1 "$probe/invocation")
            pid=$(sed -n '3p' "$probe/invocation")
            [[ "$pid" =~ ^[1-9][0-9]*$ && "$helper" =~ ^[1-9][0-9]*$ ]] || exit 70
            if ! kill -0 "$pid" 2>/dev/null && ! kill -0 "$helper" 2>/dev/null; then
                echo released
            fi
        ''') == "released":
            return
        time.sleep(.5)
    raise TimeoutError("The game bootstrap or profiler remained running.")


def configure_waiting_wrapper(ui, app, base, nested):
    from ..instance_settings.window_size import wait_for_saved_settings

    command = "/bin/bash ../profiler-fixture/wrapper.sh"
    if nested:
        command += " nested"
    guest(ui, base + r'''
        set -C
        cat > "$probe/wrapper.sh" <<'SCRIPT'
set -euC
dir=../profiler-fixture
if test "$1" = nested; then
    shift
    echo "$$" > "$dir/outer-pid"
    sleep 2
    exec 3<&0
    /bin/bash "$0" "$@" <&3 3<&- &
    wait "$!"
    exit
fi
echo "$$" > "$dir/wrapper-pid"
exec 3<&0
"$@" <&3 3<&- &
pid=$!
echo "$pid" > "$dir/java-pid"
wait "$pid"
SCRIPT
        printf 'OverrideCommands=true\n' >> "$instance"
    ''')
    for first in (True, False):
        ax = select_instance(ui, app)
        ax.get_by_id("sidebar-overview").click()
        ax.get_by_id("editor-settings-search").fill("Wrapper command")
        ax.get_by_id("editor-nav-Minecraft").click()
        field = ax.get_by_id("instance-wrapper-command", name="Wrapper command")
        field.wait_until_visible()
        if field.inspect()[:2] != ["AXTextField", "id"]:
            raise AssertionError("The instance wrapper must expose an identified text field")
        if first:
            field.fill(command)
            wait_for_saved_settings(ui, base, f'grep -Fqx "WrapperCommand={command}" "$instance"')
        field.run("value", value=command)
        ui.stop(app, menu=False)


def wrappers(ui, app):
    exercise(ui, app, tool="jvisualvm", wrapped=True)
    exercise(ui, app, tool="jvisualvm", wrapped=True, nested=True)
    exercise(ui, app, tool="jvisualvm", wrapped=True, nested=True, shim=True)


def exercise(ui, app, *, tool, wrapped=False, nested=False, shim=False):
    title = "JProfiler" if tool == "jprofiler" else "VisualVM"
    choice = "jprofiler" if tool == "jprofiler" else "visualvm"
    with profiler_fixture(ui, app, tool) as base:
        if shim:
            guest(ui, base + r'''
                set -C
                cat > "$probe/java shim" <<'SHIM'
#!/bin/sh
set -eu
dir=$(dirname "$0")
if test "$1" = -jar; then
    touch "$dir/checked"
else
    printf '%s\n' "$$" > "$dir/forwarded"
fi
exec "$HOME/SheepQA/runtime/java17/bin/java" "$@"
SHIM
                chmod u+x "$probe/java shim"
                sed -i '' '/^JavaPath=/d' "$instance"
                printf 'JavaPath=%s\n' "$probe/java shim" >> "$instance"
            ''')
        if wrapped:
            configure_waiting_wrapper(ui, app, base, nested)
        ax = select_instance(ui, app)
        choose(ax, "none")
        choose(ax, choice, apply=True)
        ui.stop(app, menu=False)
        guest(ui, base + f'grep -qx "Profiler={tool}" "$instance"')
        ax = select_instance(ui, app)
        if nested:
            enable_sidebar_actions(ax, "stop")
        choose(ax, choice)

        wait = wait_for_profiler(ui, ax, base, title)
        if shim:
            guest(ui, base + r'''
                test -f "$probe/checked"
                cmp -s "$probe/forwarded" "$probe/java-pid"
                grep -Fxq "JavaPath=$probe/java shim" "$instance"
            ''')
        if wrapped:
            guest(ui, base + r'''
                child=$(cat "$probe/java-pid")
                parent=$(cat "$probe/wrapper-pid")
                [[ "$child" =~ ^[1-9][0-9]*$ && "$parent" =~ ^[1-9][0-9]*$ ]] || exit 88
                test "$child" != "$parent"
                test "$(sed -n '3p' "$probe/invocation")" = "$child"
                test "$(ps -p "$child" -o ppid= | tr -d ' ')" = "$parent"
            ''')
            if nested:
                guest(ui, base + r'''
                    outer=$(cat "$probe/outer-pid")
                    [[ "$outer" =~ ^[1-9][0-9]*$ ]] || exit 88
                    test "$(ps -p "$(cat "$probe/wrapper-pid")" -o ppid= | tr -d ' ')" = "$outer"
                    test "$(ps -p "$(cat "$probe/java-pid")" -o pgid= | tr -d ' ')" = "$outer"
                ''')
        disable = wait.get_by_id("profiler-wait-disable")
        disable.click()
        disable.expect_checked()
        if tool == "jprofiler":
            with held_engine(ui):
                wait.get_by_id("profiler-wait-cancel").click()
                wait.get_by_id("profiler-wait-progress", name="Responding…").wait_until_visible(5)
                for identifier in ("profiler-wait-cancel", "profiler-wait-launch", "profiler-wait-disable"):
                    wait.get_by_id(identifier).expect_disabled()
            ax.get_by_id("profiler-wait").expect_absent()
            ax.get_by_id("sidebar-launch").wait_until_actionable(45)
            wait_for_processes(ui, base)
            guest(ui, base + 'test ! -e "$log" && grep -qx "Profiler=jprofiler" "$instance"')
            choose(ax, choice)
            print("JProfiler received the expected PID and port, waited, and cancelled with its preference intact.", flush=True)
        else:
            wait.get_by_id("profiler-wait-launch").click()
            game.wait_for(ui, base, r'''grep -q 'Setting user: ' "$log" && /usr/sbin/lsof -a -c java -t "$log" 2>/dev/null | grep -q .''',
                          "No game startup after profiler confirmation", 600, starting=True)
            game.check_player(ui, base, False)
            ui.wait("Singleplayer", timeout=180)
            if wrapped:
                guest(ui, base + r'''
                    test "$(/usr/sbin/lsof -a -c java -t "$log")" = "$(cat "$probe/java-pid")"
                ''')
            if nested:
                ax.get_by_id("toggle-instance-sidebar", name="Show Instance Sidebar").click(20)
                ax.get_by_id("sidebar-stop", name="Stop Game").click(20)
                ax.within("stop-game-dialog").get_by_id("stop-game-confirm").click()
                ax.get_by_id("instance/WoolSource").wait_until_visible(45)
                guest(ui, base + r'''
                    grep -q 'Stopping!' "$log"
                    if kill -0 "$(cat "$probe/outer-pid")" 2>/dev/null; then exit 89; fi
                ''')
                print("The delayed nested wrapper released its process group and Minecraft logged shutdown after Stop.", flush=True)
            else:
                from ..instance_settings.window_layout_guards import quit_game
                quit_game(ui, base)
            wait_for_processes(ui, base)
            if wrapped:
                guest(ui, base + 'if kill -0 "$(cat "$probe/wrapper-pid")" 2>/dev/null; then exit 89; fi')
                print("The profiler targeted the child JVM and the waiting wrapper exited", flush=True)
            ui.stop(app, menu=False)
            guest(ui, base + r'''! grep -q '^Profiler=jvisualvm$' "$instance"''')
            ax = select_instance(ui, app)
            choose(ax, "none")
            print("VisualVM received the expected PID; confirmation started the signed-in game and cleared the preference.", flush=True)
        ui.stop(app, menu=False)


def failures(ui, app):
    with profiler_fixture(ui, app, "jprofiler") as base:
        ax = select_instance(ui, app)
        choose(ax, "jprofiler", apply=True)
        guest(ui, base + 'rm "$executable"')
        dialog = ax.within("instance-profiler-dialog")
        with held_engine(ui):
            ax.get_by_id("sidebar-profiler").click()
            dialog.get_by_id("instance-profiler-progress", name="Checking installed profilers…").wait_until_visible(5)
            dialog.get_by_id("instance-profiler-apply").expect_disabled()
        dialog.get_by_id("instance-profiler-jprofiler").expect_checked()
        dialog.get_by_id("instance-profiler-jprofiler").expect_disabled()
        dialog.get_by_id("instance-profiler-cancel").click()
        game.mark_launch(ui, base)
        ax.get_by_id("sidebar-launch").click()
        wait_for_ax(ui, base, ax.get_by_id("sidebar-launch", name="Launch").wait_until_actionable,
                    "Profiler failure did not release the instance.")
        ax.get_by_id("profiler-wait").expect_absent()
        expect_console_diagnostic(ax, "Couldn't start JProfiler: JProfiler's attachment helper is missing or is not executable.")
        ui.stop(app, menu=False)
        ax = select_instance(ui, app)
        guest(ui, base + r'''
            test ! -e "$log" && test ! -e "$probe/invocation" || exit 1
            grep -qx "Profiler=jprofiler" "$instance"
            printf '#!%s/absent-interpreter\n' "$probe" > "$executable"
            chmod u+x "$executable"
        ''')
        game.mark_launch(ui, base)
        ax.get_by_id("sidebar-launch").click()
        wait_for_ax(ui, base, ax.get_by_id("sidebar-launch", name="Launch").wait_until_actionable,
                    "Profiler failure did not release the instance.")
        ax.get_by_id("profiler-wait").expect_absent()
        expect_console_diagnostic(ax, "Couldn't start JProfiler: The profiler process could not be started. Check its installation in Settings.")
        ui.stop(app, menu=False)
        ax = select_instance(ui, app)
        guest(ui, base + r'''
            test ! -e "$log" && test ! -e "$probe/invocation" || exit 1
            ! /usr/sbin/lsof -a -c java -d cwd -t "$PWD/WoolSource/.minecraft" >/dev/null 2>&1 || exit 1
            grep -qx "Profiler=jprofiler" "$instance"
        ''')
        guest(ui, base + r'''printf '#!/bin/sh\nexit 7\n' > "$executable"''')
        game.mark_launch(ui, base)
        ax.get_by_id("sidebar-launch").click()
        wait_for_ax(ui, base, ax.get_by_id("sidebar-launch", name="Launch").wait_until_actionable,
                    "Profiler failure did not release the instance.")
        ax.get_by_id("profiler-wait").expect_absent()
        expect_console_diagnostic(ax, "Couldn't start JProfiler: The profiler process exited unsuccessfully.")
        ui.stop(app, menu=False)
        ax = select_instance(ui, app)
        guest(ui, base + r'''
            test ! -e "$log"
            ! /usr/sbin/lsof -a -c java -d cwd -t "$PWD/WoolSource/.minecraft" >/dev/null 2>&1 || exit 1
            grep -qx "Profiler=jprofiler" "$instance"
        ''')
        choose(ax, "none", apply=True)
        ui.stop(app, menu=False)
        guest(ui, base + r'''! grep -q '^Profiler=jprofiler$' "$instance"''')
        print("Missing helper, failed process start and unsuccessful exit all left a reusable instance.", flush=True)
