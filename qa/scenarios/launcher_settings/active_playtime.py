# SPDX-License-Identifier: GPL-3.0-only
"""Compare running and saved playtime with a bounded, synthetic Java client."""
import time

from ..instance_management import shortcut_game as game
from ..modpacks.archives import single_pane
from .playtime import guest, library, title_time, timed_instances
from .sorting import preferences


def prepare(ui, base):
    base += r"""
        views=WoolSource/views
        probe="$views/WoolSource"
        for dir in "$views" "$probe" "$views/WoolHidden" "$views/WoolExcluded"; do
            test -d "$dir" && test ! -L "$dir" || exit 61
        done
        test -f "$probe/$tag" && test ! -L "$probe/$tag" || exit 62
        log="$probe/ready"
        current="$probe/instance.cfg"
        test ! -L "$current" || exit 62
    """
    guest(ui, base + r"""
        test ! -e "$current" || exit 62
        test -f WoolSource/host-config && test ! -L WoolSource/host-config || exit 62
        for peer in WoolHidden WoolExcluded; do
            other="$views/$peer"
            test -f "$other/$tag" && test ! -L "$other/$tag" || exit 62
            test ! -e "$other/instance.cfg" && test ! -L "$other/instance.cfg" || exit 62
        done
        sed -i '' '/^InstSortMode=/d' "$cfg" "$localcfg"
        sed -i '' '1a\
InstSortMode=Playtime
' "$cfg"
        set -C
        for peer in WoolHidden WoolExcluded; do
            other="$views/$peer"
            seconds=0
            if test "$peer" = WoolHidden; then seconds=3600; fi
            printf 'InstanceType=OneSix\nname=%s\niconKey=grass\ntotalTimePlayed=%s\nOverrideGameTime=true\nCountGameTime=false\n' \
                "$peer" "$seconds" > "$other/instance.cfg"
        done
        case "$PWD" in *[!A-Za-z0-9_./-]*) exit 63 ;; esac
        sed '/^totalTimePlayed=/d' WoolSource/host-config > "$current"
        printf '%s\n' 'ConfigVersion=1.3' 'OverrideGameTime=true' 'RecordGameTime=true' 'CountGameTime=true' \
            'totalTimePlayed=3599' 'lastTimePlayed=777' 'OverrideConsole=true' 'ShowConsole=false' 'ShowConsoleOnError=false' \
            'OverrideCommands=true' >> "$current"
        printf 'WrapperCommand=/bin/sh %s/%s/client.sh %s/%s %s\n' "$PWD" "$probe" "$PWD" "$probe" "$tag" >> "$current"
        cat > "$probe/client.sh" <<'SH'
set -eu
cd "$1"
test -f "$2" && test ! -L "$2" || exit 64
test "$(/usr/bin/tail -n 1)" = launch || exit 65
exec "$3" ClockProbe.java </dev/null >/dev/null 2>&1
SH
        cat > "$probe/ClockProbe.java" <<'JAVA'
import java.nio.file.*;
class ClockProbe {
    public static void main(String[] args) throws Exception {
        Thread.sleep(3000);
        Files.writeString(Path.of("ready"), Long.toString(ProcessHandle.current().pid()));
        for (int i = 0; i < 900; ++i) {
            if (Files.exists(Path.of("release"))) {
                Files.createFile(Path.of("finished"));
                return;
            }
            Thread.sleep(100);
        }
        System.exit(1);
    }
}
JAVA
    """)
    return base


def check_order(ax, *, running_first):
    expected = ("WoolSource", "WoolHidden") if running_first else ("WoolHidden", "WoolSource")
    expected += ("WoolExcluded",)
    deadline = time.monotonic() + 12
    while True:
        positions = []
        for name in expected:
            x, y, _, _ = ax.get_by_id("instance/" + name, name=name).frame()
            positions.append((y, x))
        if positions == sorted(set(positions)):
            return
        if time.monotonic() >= deadline:
            raise AssertionError("Unexpected playtime sort order in the synthetic library")
        time.sleep(.2)


def exercise(ui, app):
    game.wait_before_launch(ui)
    with single_pane(ui, app), timed_instances(ui, app, playable=True) as root, preferences(ui, app, root) as prefs:
        base = prepare(ui, prefs)
        ax = library(ui, app, "59min 59s")
        check_order(ax, running_first=False)
        ax.get_by_id("instance/WoolSource").click()
        game.mark_launch(ui, base)
        try:
            ax.get_by_id("sidebar-launch", name="Launch").click()
            game.wait_for(ui, base, 'test -s "$log"', "The synthetic JVM did not start", 160, starting=True)
            ax.get_by_id("new-tab", name="New Tab").click()
            check_order(ax, running_first=True)
            title_time(ui, ax, "1h 0min")
            guest(ui, base + r"""
                pid=$(cat "$log")
                [[ "$pid" =~ ^[1-9][0-9]*$ ]] && kill -0 "$pid" || exit 65
                grep -Fxq totalTimePlayed=3599 "$current"
                grep -Fxq lastTimePlayed=777 "$current"
                grep -Eq '^lastLaunchTime=[1-9][0-9]+$' "$current"
            """)
        finally:
            guest(ui, base + 'set -C; : > "$probe/release"')
        game.wait_for(ui, base, r'''test -f "$probe/finished" && ! grep -Fxq totalTimePlayed=3599 "$current"''',
                      "Ending the session did not save elapsed playtime", 25)
        ui.stop(app, menu=False)
        guest(ui, base + r"""
            if kill -0 "$(cat "$log")" 2>/dev/null; then exit 66; fi
            last=$(sed -n 's/^lastTimePlayed=//p' "$current")
            total=$(sed -n 's/^totalTimePlayed=//p' "$current")
            test "$last" -ge 3 && test "$total" -eq "$((3599+last))" || exit 67
            grep -E '^(lastTimePlayed|totalTimePlayed)=' "$current" > "$probe/before-restart"
        """)
        ax = library(ui, app, "1h 0min")
        check_order(ax, running_first=True)
        ui.stop(app, menu=False)
        guest(ui, base + r"""
            grep -E '^(lastTimePlayed|totalTimePlayed)=' "$current" | cmp -s - "$probe/before-restart"
        """)
        print("Refresh included active playtime. A single increment persisted after exit and restart.", flush=True)
