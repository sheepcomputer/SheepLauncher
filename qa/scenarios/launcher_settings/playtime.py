# SPDX-License-Identifier: GPL-3.0-only
"""Check automatic playtime tracking and display in a temporary library."""

from contextlib import contextmanager
import re
import subprocess
import time

from ..fixture_files import preserve_workspace
from ..instance_management.copy import fixture


PLAYTIME_OPTIONS = (
    "^(OverrideGameTime|CountGameTime|ShowGameTime|ShowGlobalGameTime|"
    "RecordGameTime|ShowGameTimeWithoutDays)="
)


def guest(ui, command):
    try:
        return ui.shell(command)
    except subprocess.CalledProcessError as error:
        raise AssertionError(f"Playtime fixture check failed ({error.returncode})") from None


def check_settings_absence(ax, *, instance):
    if instance:
        search = ax.get_by_id("editor-settings-search")
        navigation = ax.get_by_id("editor-nav-Minecraft")
        anchor = "instance-window-override"
        controls = ("OverrideGameTime", "ShowGameTime", "RecordGameTime", "CountGameTime")
        labels = ("Include in total play time",)
    else:
        search = ax.get_by_id("launcher-settings-search")
        navigation = ax.get_by_id("preferences-navigation/Minecraft")
        anchor = "preferences-toggle/LaunchMaximized"
        controls = ("preferences-toggle/ShowGameTime", "preferences-toggle/RecordGameTime",
                    "playtime-show-total", "playtime-hours")
        labels = ("Show total time played across instances", "Always show durations in hours")

    # Anchor the absence checks to a loaded Minecraft page before filtering.
    ax.get_by_id(anchor).wait_until_actionable()
    for identifier in controls:
        ax.get_by_id(identifier).expect_absent(0)
    for label in ("Game Time", "Show time spent playing instances", "Record time spent playing instances", *labels):
        ax.get_by_name(label).expect_absent(0)
        search.fill(label)
        navigation.expect_absent()
        search.fill("")
        navigation.wait_until_visible()


@contextmanager
def clean_playtime_settings(ui, app, base):
    # A persistent test guest can contain preferences from a previous run.
    # Start from a known state and restore the exact guest file on exit.
    with preserve_workspace(ui, app, config=True):
        previous = guest(ui, base + f"options='{PLAYTIME_OPTIONS}'\n" + r"""
            test -f ../sheeplauncher.cfg && test ! -L ../sheeplauncher.cfg || exit 81
            if grep -Eq "$options" ../sheeplauncher.cfg; then
                echo present
                sed -E -i '' "/$options/d" ../sheeplauncher.cfg
            fi
            awk -v keys="$options" '$0 ~ keys { exit 82 }' ../sheeplauncher.cfg
        """)
        if previous == "present":
            print("Isolated pre-existing guest playtime preferences before startup.", flush=True)
        yield


def check_saved_playtime(ui, base, instance, seconds):
    guest(ui, base + f"instance={instance}\nseconds={seconds}\noptions='{PLAYTIME_OPTIONS}'\n" + r"""
        test -f "$instance" && test ! -L "$instance" && test -f ../sheeplauncher.cfg || exit 81
        grep -Fxq "totalTimePlayed=$seconds" "$instance"
        awk -v keys="$options" '$0 ~ keys { exit 83 }' ../sheeplauncher.cfg
        awk -v keys="$options" '$0 ~ keys { exit 84 }' "$instance"
    """)


@contextmanager
def timed_instances(ui, app, *, playable=False):
    with fixture(ui, app, "shortcut_game" if playable else "playtime", unique=True) as root:
        base = root + r"""
            test -f "WoolSource/$tag"
            cfg=../sheeplauncher.cfg
            test -f "$cfg" && test ! -L "$cfg" && test "$(head -1 "$cfg")" = '[General]' || exit 1
            keys='^(InstanceDir|AdditionalInstanceDirs)='
            settings="$HOME/Library/Application Support/SheepLauncher/workspace/launcher-settings.json"
            test ! -L "$settings"
            backup=WoolSource/time-prefs
            test ! -L "$backup"
        """
        guest(ui, base + r"""
            sed -En "/$keys/p" "$cfg" > "$backup"
            if test -f "$settings"; then cp -p "$settings" WoolSource/workspace-before; fi
            mv WoolSource/instance.cfg WoolSource/host-config
            mkdir WoolSource/views
            cp WoolSource/mmc-pack.json WoolSource/pack
            cd WoolSource/views
            for x in WoolSource WoolHidden WoolExcluded; do
                mkdir "$x"
                touch "$x/$tag"
                cp ../pack "$x/mmc-pack.json"
                mkdir "$x/.minecraft"
            done
        """)
        try:
            guest(ui, base + r"""
                sed -Ei '' "/$keys/d" "$cfg"
                printf 'InstanceDir=instances/WoolSource/views\n' > WoolSource/time-initial
                sed -i '' '1r WoolSource/time-initial' "$cfg"
            """)
            yield base
        finally:
            if ui.process and ui.process.poll() is None:
                ui.stop(app, menu=False)
            guest(ui, base + r"""
                test -f "$backup"
                if test -f WoolSource/workspace-before; then
                    cp -p WoolSource/workspace-before "$settings"
                    cmp -s WoolSource/workspace-before "$settings" || exit 89
                else
                    rm -f -- "$settings"
                fi
                sed -Ei '' "/$keys/d" "$cfg"
                sed -i '' "1r $backup" "$cfg"
                sed -En "/$keys/p" "$cfg" | cmp -s - "$backup" || exit 88
            """)


def seed(ui, base, seconds, second=0, third=0):
    guest(ui, base + f'seconds={seconds}\nsecond={second}\nthird={third}\n' + r"""
        cd WoolSource/views
        for x in WoolSource WoolHidden WoolExcluded; do
            test -f "$x/$tag" && test ! -L "$x/instance.cfg" || exit 80
            case "$x" in
                WoolSource) value=$seconds ;;
                WoolHidden) value=$second ;;
                WoolExcluded) value=$third ;;
            esac
            printf 'InstanceType=OneSix\nname=%s\niconKey=grass\ntotalTimePlayed=%s\n' "$x" "$value" > "$x/instance.cfg"
        done
    """)


def status(ax, identifier, label):
    print("Playtime waiting for", identifier, label, flush=True)
    try:
        ax.get_by_id(identifier).wait_until_visible()
        control = ax.get_by_id(identifier, name=label).wait_until_visible(3)
    except RuntimeError:
        # Restrict diagnostics to an exact playtime label from the synthetic library.
        for word, _, _ in ax.ui.words() + ax.ui.enlarged_words():
            if re.fullmatch(r"Total play time [·.] [0-9dhmsin ]+", word):
                print("Playtime observed", word, flush=True)
        raise
    if control.inspect() != ["AXGroup", "id"]:
        raise AssertionError("Expected an identified, noninteractive playtime label")


def library(ui, app, duration):
    ui.launch(app)
    ax = ui.ax(app)
    print("Playtime waiting for three tagged instances", flush=True)
    for x in ("WoolSource", "WoolHidden", "WoolExcluded"):
        ax.get_by_id("instance/" + x).wait_until_visible(45)
    title_time(ui, ax, duration)
    return ax


def title_time(ui, ax, duration):
    from ..workspace import pointer_scale, window_controls
    scale = pointer_scale(ui)
    ui.screen.mouseMove(3, 3)
    ax.get_by_id("library-total-playtime").expect_absent()
    x, y = window_controls(ui)
    ui.screen.mouseMove((x + 20) * scale, (y + 42) * scale)
    time.sleep(1.1)
    if duration is None:
        ax.get_by_id("library-total-playtime").expect_absent()
    else:
        status(ax, "library-total-playtime", "Total play time · " + duration)
    ui.screen.mouseMove(3, 3)
    print("Playtime title tooltip checked", flush=True)


def aggregate(ui, app):
    with timed_instances(ui, app) as base:
        seed(ui, base, 3600, 123, 172800)
        library(ui, app, "2d 1h 2min")
        ui.stop(app, menu=False)
        library(ui, app, "2d 1h 2min")
        ui.stop(app, menu=False)
        seed(ui, base, 0)
        library(ui, app, None)
        ui.stop(app, menu=False)


def details(ui, ax, duration, *, name="WoolSource"):
    ui.screen.mouseMove(3, 3)
    x, y = ui.wait(name, exact=True, leftmost=True)
    ui.screen.mouseMove(x, y)
    time.sleep(1.1)
    ax.get_by_id("tooltip-playtime").expect_absent()
    ui.screen.mouseMove(3, 3)
    ax.get_by_id("instance/" + name).click()
    ax.get_by_id("instance-sidebar", name="Selected instance: " + name).wait_until_visible()
    ax.get_by_id("sidebar-playtime").expect_absent(0)
    ax.get_by_id("sidebar-overview").click()
    # Edit opens Minecraft. Select Overview to see the instance duration.
    ax.get_by_id("editor-nav-Minecraft").wait_until_visible()
    ax.get_by_id("editor-nav-Overview").click()
    status(ax, "overview-playtime", "Time played " + duration)
    print("Verified playtime in Overview and its absence from the card tooltip and sidebar", flush=True)


def formatting(ui, app):
    with timed_instances(ui, app) as base:
        for seconds, label in [(17, "0min 17s"), (62, "1min 2s"), (3721, "1h 2min"),
                               (86400, "1d 0h 0min"), (90181, "1d 1h 3min"), (0, "0min 0s")]:
            seed(ui, base, seconds)
            ax = library(ui, app, label if seconds else None)
            details(ui, ax, label)
            ui.stop(app, menu=False)
        seed(ui, base, 0, 17)
        ax = library(ui, app, "0min 17s")
        details(ui, ax, "0min 17s", name="WoolHidden")
        ui.stop(app, menu=False)
