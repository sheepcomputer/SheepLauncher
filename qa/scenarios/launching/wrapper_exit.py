# SPDX-License-Identifier: GPL-3.0-only
"""Check a closed launcher pipe with and without a synthetic Java client."""

import json
import shlex
import subprocess

from . import expect_console_diagnostic, expect_process_exit
from .runtime_arguments import empty_asset_index
from .stop import preserve_workspace
from ..accounts.instance_profile import select_instance
from ..engine import instance_flag
from ..instance_management import shortcut_game as game
from ..instance_settings.command_variables import guest_check
from ..instance_settings.window_size import launcher_bounds
from ..launcher_settings.console_settings import search_console
from ..modpacks.archives import single_pane


def prepare(ui, root, index):
    metadata = {
        "formatVersion": 1, "uid": "net.minecraft", "name": "Synthetic client",
        "version": "1.20.1", "compatibleJavaMajors": [17], "mainClass": "fixture.Main",
        "mainJar": {"name": "qa:client:1", "MMC-hint": "local", "MMC-filename": "client.jar"},
        "assetIndex": index, "+traits": ["FirstThreadOnMacOS"],
        "minecraftArguments": (
            "--username ${auth_player_name} --uuid ${auth_uuid} "
            "--accessToken ${auth_access_token} --qa-private hidden-argument"
        ),
    }
    guest_check(ui, root + f"metadata={shlex.quote(json.dumps(metadata))}\n" + r'''
        test -f "WoolSource/$tag" && test ! -L WoolSource && test ! -L "WoolSource/$tag" || exit 61
        cd WoolSource
        test ! -L instance.cfg && test ! -L .minecraft || exit 62
        set -C
        mkdir patches libraries
        zip -qX libraries/client.jar "$tag"
        # Generate the payload inside the guest. Its size exceeds the pipe
        # capacity but stays below the 4 MiB local override limit.
        /usr/bin/perl -MJSON::PP -e '
            my $patch = decode_json($ARGV[0]);
            $patch->{minecraftArguments} .= " " . ("x" x 1048576);
            print encode_json($patch);
        ' "$metadata" > patches/net.minecraft.json
        # This fixture uses a quoted JSON environment, so select the matching INI format.
        printf '%s\n' ConfigVersion=1.3 OverrideCommands=true 'WrapperCommand=/bin/sh qa-wrapper.sh' \
            'PostExitCommand=/bin/sh qa-post.sh' OverrideConsole=true ShowConsole=false \
            ShowConsoleOnError=false LogPrePostOutput=false OverrideMiscellaneous=true \
            CloseAfterLaunch=false QuitAfterGameStop=false \
            OverrideWindow=true LaunchMaximized=false \
            MinecraftWinWidth=740 MinecraftWinHeight=420 OverrideEnv=true \
            'Env="{\"QA_WRAPPER_VALUE\":\"hidden-environment\"}"' >> instance.cfg
        cat > .minecraft/qa-wrapper.sh <<'SCRIPT'
set -eu
exec 0<&-
test "$1" -ef "$HOME/SheepQA/runtime/java17/bin/java"
test "${QA_WRAPPER_VALUE-}" = hidden-environment
trial=$(cat qa-code)
case "$trial" in 0|71) code=$trial ;; quit|client) code=0 ;; *) exit 82 ;; esac
test ! -L qa-wrapper-$trial
printf '%s\n' "$$" >> qa-wrapper-$trial
if test "$trial" = client; then
    exec "$1" WrapperProbe.java </dev/null
fi
# Keep the process alive after closing stdin so the writer observes EPIPE
# before it can reap the wrapper.
/bin/sleep 0.2
printf '%s\n' 'Synthetic wrapper closed its input.'
exit "$code"
SCRIPT
        cat > .minecraft/WrapperProbe.java <<'JAVA'
import java.nio.file.*;
class WrapperProbe {
    public static void main(String[] args) throws Exception {
        Files.writeString(Path.of("qa-running"), Long.toString(ProcessHandle.current().pid()),
                          StandardOpenOption.CREATE_NEW);
        Thread.sleep(2500);
    }
}
JAVA
        cat > .minecraft/qa-post.sh <<'SCRIPT'
set -eu
trial=$(cat qa-code)
test -f "qa-wrapper-$trial" && test ! -L qa-post || exit 83
if test "$trial" = quit; then
    touch qa-pending
    attempt=0
    while test "$attempt" -lt 60; do
        attempt=$((attempt+1))
        test ! -f qa-release || break
        /bin/sleep 1
    done
    test -f qa-release || exit 84
fi
printf '%s\n' "$trial" >> qa-post
SCRIPT
    ''', "Could not prepare the local launcher and closed-input wrapper")


def check_launch_info(ui, ax):
    # Both the regular and native library headings match this search.
    ax.get_by_id("console-search").fill("Libraries:")
    ax.get_by_id("console-next").click()
    ax.get_by_id("console-search-status", name="Match 1 of 2").wait_until_visible()
    system = ui.shell('printf "OS: macOS %s | %s | %s" "$(sw_vers -productVersion)" "$(uname -s)" "$(uname -r)"')
    cpu = ui.shell('sysctl -n machdep.cpu.brand_string').strip()
    search_console(ax, system, True)
    search_console(ax, "CPU: " + cpu, True)
    search_console(ax, "Memory pressure level: Green", True)
    # The guest may not have a Metal device. Check its advertised count
    # without copying device identifiers or the console out of the VM.
    count = int(ui.shell("""/usr/bin/osascript -l JavaScript -e '
        ObjC.import("Metal")
        ObjC.bindFunction("MTLCopyAllDevices", ["id", []])
        $.MTLCopyAllDevices().count
    '""").strip())
    if count > 1:
        ax.get_by_id("console-search").fill("GPU: ")
        ax.get_by_id("console-next").click()
        ax.get_by_id("console-search-status", name=f"Match 1 of {count}").wait_until_visible()
    else:
        search_console(ax, "GPU: ", count == 1)
    for text in (
        "Launcher: standard", "Main class: fixture.Main", "Traits:", "FirstThreadOnMacOS",
        "client.jar", "Native libraries:", "Natives path:", "natives/",
        "Minecraft arguments:", "Window size: 740 x 420",
        "--username ${auth_player_name} --uuid ${auth_uuid} --accessToken ${auth_access_token} "
        "[redacted] [redacted] [redacted]",
    ):
        search_console(ax, text, True)
    for text in ("hidden-argument", "hidden-environment", "QA_WRAPPER_VALUE", "Custom environment variables:"):
        search_console(ax, text, False)


def finish_and_quit(ui, root):
    game.wait_for(ui, root + "\nlog=WoolSource/.minecraft/qa-pending\n",
                  'test -f "$log"', "The post-exit command did not start", 30, starting=True)
    guest_check(ui, root + r"""
        test -f "WoolSource/$tag" && test ! -L WoolSource && test ! -L "WoolSource/$tag" || exit 61
        test ! -L WoolSource/.minecraft || exit 62
        cd WoolSource/.minecraft
        pgrep -x SheepLauncher >/dev/null || exit 63
        test ! -e qa-release && test ! -L qa-release || exit 64
        set -C
        : > qa-release
    """, "Sheep quit before the post-exit command finished")
    try:
        result = ui.process.wait(timeout=40)
    except subprocess.TimeoutExpired:
        # Distinguish a held post command, a live launcher and a stalled
        # transport. Only fixed state labels leave the synthetic guest.
        try:
            state = ui.shell(root + r"""
                test -f "WoolSource/$tag" && test ! -L WoolSource && test ! -L WoolSource/.minecraft || exit 61
                if printf '0\nquit\n' | cmp -s - WoolSource/.minecraft/qa-post; then echo posted; fi
                if grep -Fxq QuitAfterGameStop=true WoolSource/instance.cfg; then echo enabled; fi
                if grep -Eq '^(lastLaunchTime|lastTimePlayed)=' WoolSource/instance.cfg; then echo timed; fi
                if pgrep -x SheepLauncher >/dev/null; then echo running; fi
                if /usr/sbin/lsof -a -c SheepLauncher -t ../.sheep-frontend.lock >/dev/null 2>&1; then echo owned; fi
                report=../logs/SheepLauncher-0.log
                if grep -q '] Launch finished$' "$report"; then echo finished; fi
                if grep -q '] Launch failed$' "$report"; then echo failed; fi
                if grep -q '] SheepLauncher stopped$' "$report"; then echo stopped; fi
            """)
        except subprocess.SubprocessError:
            state = "unavailable"
        raise AssertionError(f"Sheep did not quit after the successful wrapper exit ({', '.join(state.splitlines())}).") from None
    if result != 0:
        raise AssertionError("Sheep quit abnormally after the successful wrapper exit.")
    ui.process = None


def check_wrapped_client(ui, app, root):
    game.wait_before_launch(ui)
    base = root + r"""
        test -f "WoolSource/$tag" && test ! -L WoolSource && test ! -L "WoolSource/$tag" || exit 61
        cd WoolSource
        test -d .minecraft && test ! -L .minecraft && test ! -L instance.cfg || exit 62
        test -f .minecraft/qa-code && test ! -L .minecraft/qa-code || exit 63
        log=.minecraft/qa-running
    """
    guest_check(ui, base + r"""
        test ! -e "$log" && test ! -L "$log" || exit 64
        sed -i '' 's/^QuitAfterGameStop=true$/QuitAfterGameStop=false/' instance.cfg
        printf '%s\n' client > .minecraft/qa-code
    """, "Could not prepare the self-starting wrapper")
    ax = select_instance(ui, app)
    game.mark_launch(ui, root)
    ax.get_by_id("sidebar-launch", name="Launch").click()
    game.wait_for(ui, root + "\nlog=WoolSource/.minecraft/qa-running\n",
                  'test -s "$log"', "The closed-input wrapper did not start Java", 180, starting=True)
    expect_process_exit(ax, killed=False)
    search_console(ax, "Minecraft process ID:", True)
    search_console(ax, "Post-Launch command ran successfully.", True)
    ui.stop(app, menu=False)
    if game.rate_limit(ui, root) != "phase-game":
        raise AssertionError("The selected Java process did not reach the game phase")
    guest_check(ui, base + r"""
        grep -Fxq QuitAfterGameStop=false instance.cfg
        grep -Eq '^lastLaunchTime=[1-9][0-9]+$' instance.cfg
        last=$(sed -n 's/^lastTimePlayed=//p' instance.cfg)
        total=$(sed -n 's/^totalTimePlayed=//p' instance.cfg)
        test "$last" -ge 2 && test "$total" -eq "$((123+last))" || exit 65
        pid=$(cat "$log")
        cd .minecraft
        test ! -L qa-wrapper-client && test ! -L qa-post || exit 66
        [[ "$pid" =~ ^[1-9][0-9]*$ ]] && ! kill -0 "$pid" 2>/dev/null || exit 67
        test "$(cat qa-wrapper-client)" = "$pid"
        printf '0\nquit\nclient\n' | cmp -s - qa-post
    """, "The wrapped client lost its playtime, retried or ran the wrong post-exit command")


def exercise(ui, app):
    with single_pane(ui, app), preserve_workspace(ui, app) as root, empty_asset_index(ui, app, root) as index:
        prepare(ui, root, index)
        for trial in ("0", "71", "quit"):
            game.wait_before_launch(ui)
            guest_check(ui, root + f"trial={trial}\n" + r'''
                test -f "WoolSource/$tag" && test ! -L WoolSource && test ! -L "WoolSource/$tag" || exit 61
                cd WoolSource
                test ! -L .minecraft && test ! -L .minecraft/qa-code || exit 62
                test ! -L instance.cfg || exit 63
                if test "$trial" = 71; then
                    sed -i '' 's/^QuitAfterGameStop=false$/QuitAfterGameStop=true/' instance.cfg
                fi
                printf '%s\n' "$trial" > .minecraft/qa-code
            ''', "Could not set the synthetic wrapper status")
            ax = select_instance(ui, app)
            if trial == "0":
                ax.get_by_id("instance/Seed", name="WoolTest").click()
                ax.get_by_id("instance-sidebar", name="Selected instance: WoolTest").wait_until_visible()
                ax.get_by_id("split_pane_right", name="Split Right").click()
                ax.get_by_id("pane/0/instance/Seed", name="WoolTest").wait_until_visible()
                ax.get_by_id("pane/1/instance/WoolSource", name="WoolSource").click()
                ax.get_by_id("instance-sidebar", name="Selected instance: WoolSource").wait_until_visible()
                original_size = launcher_bounds(ui, root)
                instance_flag(ui, root, "pressure", 1)
            game.mark_launch(ui, root)
            ax.get_by_id("sidebar-launch", name="Launch").click()
            game.wait_for(ui, root + f"\nlog=WoolSource/.minecraft/qa-wrapper-{trial}\n",
                          'test -s "$log"', "The wrapper did not close its input", 180, starting=True)
            if trial == "quit":
                finish_and_quit(ui, root)
            elif trial == "0":
                ax.get_by_id("sidebar-launch", name="Launch").wait_until_actionable(60)
                ax.get_by_id("pane/0/instance/Seed", name="WoolTest").wait_until_visible()
                ax.get_by_id("pane/1/instance/WoolSource", name="WoolSource").wait_until_visible()
                ax.get_by_id("instance-sidebar", name="Selected instance: WoolSource").wait_until_visible()
                if launcher_bounds(ui, root) != original_size:
                    raise AssertionError("The early wrapper exit changed the split workspace size")
                ax.get_by_id("close_pane/1", name="Close Pane").click()
                ax.get_by_id("instance-sidebar", name="Selected instance: WoolTest").wait_until_visible()
                ax.get_by_id("instance/WoolSource", name="WoolSource").click()
                expect_process_exit(ax, killed=False)
                search_console(ax, "stopped before its game window opened", False)
                search_console(ax, "Game crashed.", False)
                check_launch_info(ui, ax)
            else:
                expect_console_diagnostic(ax, "Game crashed.")
                search_console(ax, "Process exited with code 71.", True)
                search_console(ax, "Window size: 740 x 420", True)
            if trial != "quit":
                search_console(ax, "Synthetic wrapper closed its input.", True)
                search_console(ax, "Minecraft process ID:", False)
                search_console(ax, "Post-Launch command ran successfully.", trial == "0")
                ui.stop(app, menu=False)
            if game.rate_limit(ui, root) != ("failed-spawn" if trial == "71" else "phase-spawn"):
                raise AssertionError("The wrapper reached the game phase or reported the wrong result")
            guest_check(ui, root + f"trial={trial}\n" + r'''
                test -f "WoolSource/$tag" && test ! -L WoolSource && test ! -L "WoolSource/$tag" || exit 61
                cd WoolSource
                test ! -L .minecraft && test ! -L instance.cfg || exit 62
                grep -Fxq 'WrapperCommand=/bin/sh qa-wrapper.sh' instance.cfg
                grep -Fxq 'PostExitCommand=/bin/sh qa-post.sh' instance.cfg
                grep -Fxq MinecraftWinWidth=740 instance.cfg
                grep -Fxq MinecraftWinHeight=420 instance.cfg
                grep -Fxq LaunchMaximized=false instance.cfg
                grep -Fxq totalTimePlayed=123 instance.cfg
                ! grep -Ei '^(lastLaunchTime|lastTimePlayed)=' instance.cfg >/dev/null || exit 65
                quit=true
                if test "$trial" = 0; then quit=false; fi
                grep -Fxq "QuitAfterGameStop=$quit" instance.cfg
                ! pgrep -x SheepLauncher >/dev/null || exit 64
                cd .minecraft
                test ! -e logs/latest.log && test ! -L qa-wrapper-$trial && test ! -L qa-post || exit 63
                test "$(wc -l < qa-wrapper-$trial)" -eq 1
                pid=$(cat qa-wrapper-$trial)
                [[ "$pid" =~ ^[1-9][0-9]*$ ]] && ! kill -0 "$pid" 2>/dev/null || exit 81
                if test "$trial" = quit; then
                    printf '0\nquit\n' | cmp -s - qa-post
                else
                    printf '0\n' | cmp -s - qa-post
                fi
            ''', "The wrapper retried, started a game, changed settings or ran the wrong post-exit hook")
        ax = select_instance(ui, app)
        ax.get_by_id("sidebar-launch", name="Launch").wait_until_actionable()
        ui.stop(app, menu=False)
        check_wrapped_client(ui, app, root)
        print("Closed input preserved exit codes, automatic quit, client detection and playtime.", flush=True)
