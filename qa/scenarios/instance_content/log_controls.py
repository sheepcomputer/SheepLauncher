# SPDX-License-Identifier: GPL-3.0-only
"""Exercise live and archived log controls with only disposable synthetic output."""

from contextlib import contextmanager
from io import BytesIO
import shlex
import time
import uuid

from ax import AXError

from .online_resource_common import confirm_prompt
from .world_refresh import guest_check
from ..accounts.instance_profile import select_instance
from ..instance_management import shortcut_game as game
from ..instance_management.copy import fixture
from ..launcher_settings.console_settings import (
    assert_disk, open_console, saved_console_preferences, search_console,
)
from ..launching.console_lifecycle import console_setup
from ..launching.restart import command_fixture, release_command, wait_for_marker
from ..modpacks.archives import action, checked, single_pane
from ..workspace.launcher_logs import error_ink

WRAP = "ConsoleWrapLines", "Wrap lines"
COLORS = "ConsoleColors", "Colors"
ARCHIVE = "fixture.log"
SAMPLE = "First Wool row\nBetween the rows\nSecond wool ROW\n"
LONG_LINE = "Wool " * 58 + "End of swatch\n"
SEVERITIES = "1.100 Warning: Amber beacon\n1.200 Critical: Crimson beacon\n"
TOP = "Wool Summit"
BOTTOM = "Wool Valley"


@contextmanager
def _preferences(ui, app):
    with saved_console_preferences(ui, app) as settings:
        guest_check(ui, settings + r'''
            sed -E -i '' '/^(ConsoleAsPane|ConsoleWrapLines|ConsoleColors|ConsoleFont|ConsoleFontSize|ConsoleMaxLines|ConsoleOverflowStop)=/d' "$local_cfg"
            printf '%s\n' ConsoleAsPane=false ConsoleWrapLines=true ConsoleColors=true \
                ConsoleFont=Menlo ConsoleFontSize=14 ConsoleMaxLines=10000 ConsoleOverflowStop=false >> "$local_cfg"
        ''', "Could not configure the disposable inline console")
        yield settings


def _toggle(ui, app, settings, field, enabled):
    ui.launch(app)
    ax = open_console(ui, app)
    key, label = field
    switch = action(ax, "preferences-toggle/" + key, label, "AXCheckBox")
    checked(switch, not enabled)
    switch.click()
    checked(switch, enabled)
    assert_disk(ui, settings, field, str(enabled).lower())
    ui.stop(app, menu=False)


@contextmanager
def _archive(ui, app, text=SAMPLE, *, name=ARCHIVE):
    with fixture(ui, app, "archived_log_controls", unique=True) as root:
        base = root + f'''
            test ! -L WoolSource && test -f "WoolSource/$tag" || exit 71
            cd WoolSource/.minecraft
            test ! -L logs || exit 72
            set -o pipefail
            log=logs/{name}
        '''
        guest_check(ui, base + f'''
            mkdir logs
            printf %s {shlex.quote(text)} > expected
            cp expected "$log"
        ''', "Could not create a synthetic archive")
        yield base


def _list(ui, app):
    ax = select_instance(ui, app)
    ax.get_by_id("sidebar-overview").click()
    ax.get_by_id("editor-nav-Other Logs", name="Other Logs").click()
    ax.get_by_id("editor-nav-Other Logs", name="Other Logs, selected").wait_until_visible()
    return ax


def _pause(ax, paused):
    pause = action(ax, "console-follow", "Pause", "AXCheckBox")
    checked(pause, paused)
    return pause


def _disabled(ax, key, label):
    control = ax.get_by_id(key, name=label).wait_until_visible()
    if not {"AXButton", "id"}.issubset(control.inspect()):
        raise AssertionError(f"Expected an identified button for {key}")
    control.expect_disabled()
    return control


def _loaded(ax):
    ax.get_by_id("archived-log-reload", name="Reload").wait_until_actionable()
    action(ax, "archived-log-reload", "Reload")


def _view(ui, app):
    ax = _list(ui, app)
    action(ax, "logs-view/0", "View " + ARCHIVE).click()
    _loaded(ax)
    _pause(ax, True)
    action(ax, "console-copy", "Copy Log").wait_until_actionable()
    return ax


def _field(ax, archived=True):
    key = "archived-log-filter" if archived else "console-search"
    field = ax.get_by_id(key, name="Find in console").wait_until_visible()
    if not {"AXTextField", "id"}.issubset(field.inspect()):
        raise AssertionError("Expected an identified console search field")
    return field


def _find(ax, query, result):
    _field(ax).fill(query)
    action(ax, "console-next", "Find Next").click()
    ax.get_by_id("console-search-status", name=result).wait_until_visible()


def _unchanged(ui, base):
    guest_check(ui, base + 'cmp -s expected "$log"', "The archived log changed unexpectedly")


@contextmanager
def _live(ui, app, text):
    script = f'''
printf '%s\\n' 'Wool first checkpoint'
IFS= read -r release < qa-gate
printf %s {shlex.quote(text)}
touch qa-drained
IFS= read -r release < qa-gate
exit 72
'''
    with command_fixture(ui, app, script, extra_setup=console_setup(True, False, False)) as (base, ax):
        root = base + "cd ..\n"
        game.mark_launch(ui, root)
        ax.get_by_id("sidebar-launch", name="Launch").wait_until_actionable(30).click()
        ax.get_by_id("console-search").wait_until_visible(60)
        deadline = time.monotonic() + 180
        while ui.shell(base + "if test -s .minecraft/qa-attempts; then echo ready; fi") != "ready":
            phase = game.rate_limit(ui, root)
            if phase == "terminal":
                ui.qa_rate_limited = True
                raise RuntimeError("The launcher reported a terminal service rate limit.")
            if phase.startswith("failed-"):
                raise AssertionError(f"The held console command failed before startup during {phase[7:]}.")
            if time.monotonic() >= deadline:
                if phase == "waiting":
                    ui.qa_rate_limited = True
                raise TimeoutError(f"The held console command did not start ({phase or 'no launch phase'}).")
            time.sleep(1)
        search_console(ax, "Wool first checkpoint", True)
        action(ax, "console-clear", "Clear").click()
        ax.get_by_id("console-empty", name="No console output available.").wait_until_visible()
        _field(ax, archived=False).fill("")
        copy = _disabled(ax, "console-copy", "Copy Log")
        release_command(ui, base)
        wait_for_marker(ui, base, "test -f .minecraft/qa-drained", "The sample was not emitted.", timeout=30)
        try:
            copy.wait_until_actionable(30)
            action(ax, "console-copy", "Copy Log")
            _pause(ax, False)
            yield ax
        finally:
            release_command(ui, base)
        wait_for_marker(ui, base, '! kill -0 "$(head -1 .minecraft/qa-attempts)" 2>/dev/null',
                        "The held command did not exit.", timeout=60)
        guest_check(ui, base + '''
            test "$(wc -l < .minecraft/qa-attempts)" -eq 1
            test ! -e .minecraft/logs/latest.log
        ''', "The command retried or reached Minecraft")


def _sample(ui, ax, condition, failure):
    # The AX region exposes the viewport but omits individual rendered rows.
    # Measure only that crop in memory, with no screenshots or OCR of other windows.
    from PIL import Image

    output = ax.get_by_id("console-output", name="Console output").wait_until_visible()
    if not {"AXGroup", "id"}.issubset(output.inspect()):
        raise AssertionError("Expected an identified console output region")
    width, height = map(int, ui.shell('"$HOME/SheepQA/runtime/window-bounds" screen').split())
    deadline = time.monotonic() + 15
    while time.monotonic() < deadline:
        x, y, w, h = output.frame()
        buffer = BytesIO()
        buffer.name = "frame.png"
        try:
            ui.screen.captureScreen(buffer)
        except TimeoutError:
            ui.screen.disconnect()
            ui.screen = ui.connect()
            continue
        with Image.open(buffer) as frame:
            scale = frame.width // width
            if scale not in (1, 2) or frame.size != (width * scale, height * scale):
                raise AssertionError("Unexpected guest display scale")
            if min(x, y) < 0 or x + w > width or y + h > height or min(w, h) < 80:
                raise AssertionError("The console region is not fully visible")
            box = (x + 6, y + 2, x + w - 18, y + h - 2)
            crop = frame.crop(tuple(p * scale for p in box)).convert("RGB")
        if condition(crop, scale):
            return
        time.sleep(.25)
    raise AssertionError(failure)


def _severity(image, scale):
    warning = error = 0
    for red, green, blue in image.getdata():
        if red > green + 20 and green > blue + 18:
            warning += 1
        elif error_ink((red, green, blue)):
            error += 1
    return warning // (scale * scale), error // (scale * scale)


def _marker(ui, ax, *, bottom):
    def visible(image, scale):
        warning, error = _severity(image, scale)
        return (error > 40 and warning < 10) if bottom else (warning > 40 and error < 10)

    _sample(ui, ax, visible, "The expected synthetic end of the log was not visible")


def _long_log(archived):
    warning, error = ("Warning: ", "Critical: ") if archived else ("!![WARN]!", "!![ERROR]!")
    return warning + TOP + " " + "A" * 24 + "\n" + "Wool padding\n" * 100 + error + BOTTOM + " " + "B" * 24 + "\n"


def console_bottom(ui, app):
    with single_pane(ui, app), _preferences(ui, app), _live(ui, app, _long_log(False)) as ax:
        _marker(ui, ax, bottom=True)
        search_console(ax, TOP, True)
        follow = action(ax, "console-resume-following", "Follow")
        _marker(ui, ax, bottom=False)
        follow.click()
        follow.expect_absent()
        _pause(ax, False)
        _marker(ui, ax, bottom=True)
        print("Follow returned the live viewport to its synthetic final line.", flush=True)


def archived_log_bottom(ui, app):
    with single_pane(ui, app), _preferences(ui, app), _archive(ui, app, _long_log(True)) as base:
        ax = _view(ui, app)
        _find(ax, TOP, "Match 1 of 1")
        _marker(ui, ax, bottom=False)
        action(ax, "archived-log-bottom", "Bottom").click()
        _marker(ui, ax, bottom=True)
        _pause(ax, True)
        ax.get_by_id("console-search-status", name="Match 1 of 1").wait_until_visible()
        _unchanged(ui, base)
        print("Bottom moved the archived viewport without resuming polling or clearing Find.", flush=True)


def _display(ui, app, field, *, archived):
    def measure(image, scale):
        # Require visible text even when severity colors are disabled.
        # Count ink only in the left text margin, clear of the scrollbars.
        sample = image.crop((0, 0, 140 * scale, min(image.height, 120 * scale))).convert("L")
        background = max(range(256), key=sample.histogram().__getitem__)
        rows = [y for y in range(sample.height)
                if sum(abs(sample.getpixel((x, y)) - background) > 45 for x in range(sample.width)) > 8 * scale]
        if not rows:
            return False
        span = (rows[-1] - rows[0]) / scale
        if field == COLORS:
            warning, error = _severity(image, scale)
            return span > 26 and (min(warning, error) > 24 if enabled else max(warning, error) < 10)
        return span > 26 if enabled else span < 20

    text = LONG_LINE if field == WRAP else SEVERITIES
    if field == COLORS and not archived:
        text = "!![WARN]!Amber beacon\n!![ERROR]!Crimson beacon\n"
    with single_pane(ui, app), _preferences(ui, app) as settings:
        for enabled in (False, True):
            _toggle(ui, app, settings, field, enabled)
            if archived:
                with _archive(ui, app, text) as base:
                    ax = _view(ui, app)
                    _sample(ui, ax, measure, "The archived display did not reflect the saved preference")
                    _unchanged(ui, base)
            else:
                with _live(ui, app, text) as ax:
                    _sample(ui, ax, measure, "The live display did not reflect the saved preference")
                if field == COLORS and enabled:
                    inferred = "123.4 WARN: Amber beacon\n123.5 CRITICAL: Crimson beacon\n"
                    with _live(ui, app, inferred) as ax:
                        _sample(ui, ax, measure, "Missing inferred warning or error colors in live output")
            assert_disk(ui, settings, field, str(enabled).lower())
        print(f"Verified {field[1]} off and on after restart using synthetic console ink.", flush=True)


def console_wrap(ui, app):
    _display(ui, app, WRAP, archived=False)


def console_colors(ui, app):
    _display(ui, app, COLORS, archived=False)


def console_fatal_color(ui, app):
    from ..launcher_settings.appearance_packs import guest, packs

    def fatal_highlight(image, scale):
        green = sum(g > 200 and r < 80 and b < 155 for r, g, b in image.getdata())
        return green > 600 * scale * scale

    with single_pane(ui, app), packs(ui, app, playable=True) as settings:
        guest(ui, settings + r"""
            test -f "themes/WoolPack/$tag" && test ! -L themes/WoolPack || exit 75
            plutil -insert logColors -json '{"Error":"#FF5030","Fatal":"#101010","FatalHighlight":"#00FF55","LauncherHighlight":"#304070"}' themes/WoolPack/theme.json
            sed -E -i '' '/^(DarkTheme|Theme|ConsoleAsPane|ConsoleColors)=/d' "$localcfg"
            printf '%s\n' DarkTheme=WoolPack Theme=WoolPack ConsoleAsPane=false ConsoleColors=true >> "$localcfg"
            cd "$HOME/SheepQA/sheep/instances/WoolSource"
            test -f "$tag" && test ! -L instance.cfg || exit 76
            printf '%s\n' OverrideCommands=true 'PreLoadCommand=/bin/sh qa-fatal.sh' \
                OverrideConsole=true ShowConsole=true ShowConsoleOnError=true AutoCloseConsole=false >> instance.cfg
            mkfifo .minecraft/qa-gate
            printf '%s\n' 'touch qa-running' 'IFS= read -r ready < qa-gate' 'touch qa-failed' 'exit 73' > .minecraft/qa-fatal.sh
        """)
        ax = select_instance(ui, app)
        root = settings + 'cd "$HOME/SheepQA/sheep/instances"\n'
        game.mark_launch(ui, root)
        ax.get_by_id("sidebar-launch", name="Launch").click()
        ax.get_by_id("console-search").wait_until_visible(60)
        game.wait_for(ui, root + "log=WoolSource/.minecraft/qa-running\n", 'test -f "WoolSource/$tag"',
                      "The command for the Fatal highlight did not start.", 120, starting=True)
        release_command(ui, root + "cd WoolSource\n")
        search_console(ax, "[Launcher] Pre-Load command failed with code 73.", True)
        _field(ax, archived=False).fill("")
        _sample(ui, ax, fatal_highlight, "The failed command did not use the custom Fatal highlight.")
        ui.stop(app, menu=False)
        guest(ui, settings + r"""
            grep -Fxq DarkTheme=WoolPack "$localcfg"
            cd "$HOME/SheepQA/sheep/instances/WoolSource"
            test -f "$tag" && test -f .minecraft/qa-failed && test ! -e .minecraft/logs/latest.log || exit 77
        """)
    print("The failed hook used Fatal highlighting and did not start the game.", flush=True)


def console_font(ui, app):
    from ..launcher_settings.console_settings import FONT, SIZE, choose_font, set_field

    widths = {}
    text = ("!![ERROR]!Wool " + "l" * 24 + "\n") * 3

    def measure(image, scale):
        sample = image.crop((0, 0, min(image.width, 360 * scale), min(image.height, 125 * scale)))
        points = [(i % sample.width, i // sample.width)
                  for i, pixel in enumerate(sample.getdata()) if error_ink(pixel)]
        if len(points) < 60 * scale:
            return False
        cols, rows = zip(*points)
        starts = [min(rows)]
        last = starts[0]
        for row in rows:
            if row - last > 3 * scale:
                starts.append(row)
            last = row
        if len(starts) != 3:
            return False
        if any(abs((b - a) / scale - (size + 8)) > 1 for a, b in zip(starts, starts[1:])):
            return False
        widths[family, size] = (max(cols) - min(cols) + 1) / scale
        return True

    with single_pane(ui, app), _preferences(ui, app) as settings:
        for family, size in (("Arial", 16), ("Menlo", 16), ("Menlo", 9)):
            ui.launch(app)
            ax = open_console(ui, app)
            if family != "Menlo" or size == 16:
                choose_font(ui, ax, family)
            ax.get_by_id(FONT[0], name="Font style · " + family).wait_until_visible()
            set_field(ui, ax, SIZE, str(size))
            assert_disk(ui, settings, FONT, family)
            assert_disk(ui, settings, SIZE, size)
            ui.stop(app, menu=False)
            with _live(ui, app, text) as ax:
                _sample(ui, ax, measure, "Three live console rows did not adopt the saved line height")
            print(f"Live {family} {size} measured using only synthetic rows in the AX output region.", flush=True)
        if widths["Menlo", 16] <= 1.3 * max(widths["Arial", 16], widths["Menlo", 9]):
            raise AssertionError("Live console glyph widths did not reflect both family and size changes")


def archived_log_wrap(ui, app):
    _display(ui, app, WRAP, archived=True)


def archived_log_colors(ui, app):
    _display(ui, app, COLORS, archived=True)


def launcher_log_severity(ui, app):
    from ..launcher_settings import open_page
    from ..launcher_settings.engine_preferences import ROOT_ERROR
    from ..modpacks.archives import dismiss_launcher_error
    from ..workspace.single_instance import invalidate_instance_root, primary, send

    warning = "[WARN] Could not write the startup marker."
    error = "[ERROR] Cancelled pending instance requests after library load failed."

    def colors(image, scale):
        return min(_severity(image, scale)) > 24

    with single_pane(ui, app), _preferences(ui, app), fixture(ui, app, "log_levels", unique=True) as root:
        base = root + r'''
            marker=../live.check
            test ! -L WoolSource && test -f "WoolSource/$tag" || exit 71
            test -d ../logs && test ! -L ../logs || exit 72
        '''
        guest_check(ui, base + r'''
            test ! -e "$marker" && test ! -L "$marker" || exit 73
            mkdir -m 700 "$marker"
            set -C
            : > "$marker/$tag"
        ''', "Could not isolate the synthetic startup marker")
        try:
            ax = primary(ui, app, base, "--alive")
            ax.get_by_id("instance/WoolSource").wait_until_visible(45)
            release = invalidate_instance_root(ui, base)
            try:
                send(ui, base, "--show WoolSource")
                wait_for_marker(ui, base, 'grep -Fq ' + shlex.quote(error) + ' ../logs/SheepLauncher-0.log',
                                "Missing error severity for the rejected editor request", timeout=30)
                dismiss_launcher_error(ax, ROOT_ERROR)
            finally:
                guest_check(ui, release, "Could not restore the library root")
        finally:
            guest_check(ui, base + r'''
                test -d "$marker" && test ! -L "$marker" || exit 74
                test -f "$marker/$tag" && test ! -L "$marker/$tag" || exit 75
                unlink "$marker/$tag"
                rmdir "$marker"
            ''', "Could not remove the tagged startup marker")

        for index in (0, 1):
            if index:
                ui.launch(app)
                ax = ui.ax(app)
                ax.get_by_id("instance/WoolSource").wait_until_visible(45)
            name = f"SheepLauncher-{index}.log"
            guest_check(ui, base + f'''
                log=../logs/{name}
                test -f "$log" && test ! -L "$log" || exit 76
                test "$(grep -Fc {shlex.quote('] ' + warning)} "$log")" -eq 1
                test "$(grep -Fc {shlex.quote('] ' + error)} "$log")" -eq 1
            ''', "Expected one timestamped warning and one error before and after rotation")
            ax.get_by_id("editor-nav-Notes").expect_absent()
            open_page(ui, app, "Launcher Logs")
            ax.get_by_role("AXButton", name="View " + name).click()
            _loaded(ax)
            _sample(ui, ax, colors, "The launcher warning and error did not have distinct severity colors")
            _find(ax, warning, "Match 1 of 1")
            _find(ax, "missing synthetic entry", "No matching log lines.")
            _find(ax, error, "Match 1 of 1")
            ui.stop(app, menu=False)
        print("Real startup and library diagnostics retained their colors and exact tags after rotation.", flush=True)


def archived_log_follow(ui, app):
    with single_pane(ui, app), _preferences(ui, app), _archive(ui, app) as base:
        ax = _view(ui, app)
        pause = _pause(ax, True)
        pause.click()
        checked(pause, False)
        _loaded(ax)
        miss = "No matching log lines."
        _find(ax, "Wool growth", miss)
        guest_check(ui, base + r'''
            printf 'Wool growth\n' >> "$log"
            printf 'Wool growth\n' >> expected
        ''', "Could not append a synthetic log line")
        ax.get_by_id("console-search-status", name=miss).expect_absent(timeout=12)
        action(ax, "console-next", "Find Next").click()
        ax.get_by_id("console-search-status", name="Match 1 of 1").wait_until_visible()
        action(ax, "console-resume-following", "Follow").click()
        pause.click()
        checked(pause, True)
        guest_check(ui, base + r'''
            printf 'Wool paused\n' >> "$log"
            printf 'Wool paused\n' >> expected
        ''', "Could not append to the paused archive")
        time.sleep(3)
        _find(ax, "Wool paused", miss)
        _unchanged(ui, base)
        guest_check(ui, base + 'mv "$log" parked', "Could not park the synthetic archive")
        pause.click()
        error = ax.get_by_id("archived-log-error", name="Could not read the selected log file.").wait_until_visible()
        if "AXGroup" not in error.inspect():
            raise AssertionError("The missing archive did not expose an accessible error")
        checked(pause, True)
        guest_check(ui, base + 'mv parked "$log"', "Could not restore the synthetic archive")
        pause.click()
        error.expect_absent()
        _loaded(ax)
        _find(ax, "Wool paused", "Match 1 of 1")
        ui.stop(app, menu=False)
        ax = _view(ui, app)
        _find(ax, "Wool paused", "Match 1 of 1")
        _unchanged(ui, base)
        print("Verified automatic polling, paused output, error suspension and recovery after restart.", flush=True)


def archived_log_search(ui, app):
    with single_pane(ui, app), _preferences(ui, app), _archive(ui, app) as base:
        ax = _view(ui, app)
        field = _field(ax)
        _disabled(ax, "console-next", "Find Next")
        _disabled(ax, "console-previous", "Find Previous")
        field.fill("WOOL row")
        forward = action(ax, "console-next", "Find Next")
        backward = action(ax, "console-previous", "Find Previous")
        for button, index in ((forward, 1), (forward, 2), (forward, 1), (backward, 2)):
            button.click()
            ax.get_by_id("console-search-status", name=f"Match {index} of 2").wait_until_visible()
        _find(ax, "Wool missing", "No matching log lines.")
        field.fill("")
        ax.get_by_id("console-search-status").expect_absent()
        for button in forward, backward:
            button.expect_disabled()
        _pause(ax, True)
        _unchanged(ui, base)
        ui.stop(app, menu=False)
        ax = _view(ui, app)
        _field(ax).run("value", value="")
        _find(ax, "WOOL row", "Match 1 of 2")
        _unchanged(ui, base)
        print("Verified case-insensitive search, both wrap directions, misses and clearing.", flush=True)


def archived_log_copy(ui, app):
    clean = SAMPLE + "Synthetic λ swatch " + uuid.uuid4().hex + "\n"
    text = clean + 'new refresh token: "synthetic"\n'
    masked = clean + 'new refresh token: "<TOKEN>"\n'
    with single_pane(ui, app), _preferences(ui, app), _archive(ui, app, text) as base:
        guest_check(ui, base + f"printf %s {shlex.quote(masked)} > expected-copy",
                    "Could not prepare the expected synthetic clipboard")
        ax = _view(ui, app)
        _find(ax, "Between the rows", "Match 1 of 1")
        try:
            action(ax, "console-copy", "Copy Log").click()
            guest_check(ui, base + r'''
                for attempt in {1..30}; do
                    if LC_ALL=en_US.UTF-8 /usr/bin/pbpaste | cmp -s - expected-copy; then exit 0; fi
                    sleep 0.1
                done
                exit 72
            ''', "Copy Log did not preserve the complete archive with the synthetic refresh token masked")
            _unchanged(ui, base)
        finally:
            guest_check(ui, base + r'''
                if LC_ALL=en_US.UTF-8 /usr/bin/pbpaste | cmp -s - expected-copy ||
                   LC_ALL=en_US.UTF-8 /usr/bin/pbpaste | cmp -s - expected; then
                    printf '' | /usr/bin/pbcopy
                fi
            ''', "Could not clear the synthetic clipboard entry")
        ui.stop(app, menu=False)
        ax = _view(ui, app)
        _find(ax, "Between the rows", "Match 1 of 1")
        _unchanged(ui, base)
        print("Copy Log included the full synthetic archive, including text outside the match.", flush=True)


def archived_log_same_name(ui, app):
    name = "wool-" + uuid.uuid4().hex + ".log"
    with single_pane(ui, app), _preferences(ui, app), _archive(ui, app, "Wool in logs\n", name=name) as base:
        neighbors = base + r'''
            cmp -s root-expected "${log##*/}"
            cmp -s crash-expected "crash-reports/${log##*/}"
        '''
        guest_check(ui, base + r'''
            mkdir crash-reports
            printf 'Wool at root\n' > root-expected
            printf 'Wool crash report\n' > crash-expected
            cp root-expected "${log##*/}"
            cp crash-expected "crash-reports/${log##*/}"
            test ! -e "$HOME/.Trash/${log##*/}" && test ! -L "$HOME/.Trash/${log##*/}" || exit 1
        ''', "Could not prepare three synthetic archives with a shared filename")
        try:
            ax = _list(ui, app)
            rows = (("crash-reports/" + name, "Wool crash report"),
                    ("logs/" + name, "Wool in logs"), (name, "Wool at root"))
            for index, (label, text) in enumerate(rows):
                selected = action(ax, f"logs-select/{index}", "Select " + label, "AXCheckBox")
                checked(selected, False)
                action(ax, f"logs-delete/{index}", "Delete " + label).wait_until_actionable()
                action(ax, f"logs-view/{index}", "View " + label).click()
                _loaded(ax)
                _find(ax, text, "Match 1 of 1")
                ax.get_by_id("history-back", name="Back").click()
            delete = action(ax, "logs-delete/1", "Delete logs/" + name)
            delete.click()
            confirm_prompt(ui, ax, "Cancel")
            delete.wait_until_actionable()
            _unchanged(ui, base)
            guest_check(ui, neighbors, "Cancel changed a same-named neighbor")
            delete.click()
            confirm_prompt(ui, ax, "Move to Trash")
            ax.get_by_role("AXButton", name="View logs/" + name).expect_absent(20)
            action(ax, "logs-view/1", "View " + name).wait_until_actionable()
            ui.stop(app, menu=False)
            ax = _list(ui, app)
            action(ax, "logs-view/0", "View crash-reports/" + name).wait_until_actionable()
            action(ax, "logs-view/1", "View " + name).wait_until_actionable()
            ax.get_by_role("AXButton", name="View logs/" + name).expect_absent()
            guest_check(ui, neighbors + r'''
                test ! -e "$log" && test ! -L "$log" || exit 1
                trash="$HOME/.Trash/${log##*/}"
                test -f "$trash" && test ! -L "$trash" && cmp -s "$trash" expected || exit 1
            ''', "Deleting the selected log failed or changed a same-named neighbor")
        finally:
            guest_check(ui, base + r'''
                trash="$HOME/.Trash/${log##*/}"
                if test -f "$trash" && test ! -L "$trash" && cmp -s "$trash" expected; then
                    rm -- "$trash"
                fi
            ''', "Could not remove the disposable archive from Trash")


def archived_log_delete(ui, app):
    name = "archive-" + uuid.uuid4().hex + ".log"
    other = "aa-" + name
    with single_pane(ui, app), _archive(ui, app, name=name) as base:
        base += r'''
            second=logs/aa-${log##*/}
        '''
        guest_check(ui, base + r'''
            for path in "$log" "$second"; do
                test ! -e "$HOME/.Trash/${path##*/}" && test ! -L "$HOME/.Trash/${path##*/}" || exit 73
            done
            printf 'Other synthetic log\n' > sibling
            cp sibling logs/zz-sibling.log
            printf 'Second synthetic log\n' > another
        ''', "Could not prepare the neighboring archives")
        originals = base + r'''
            cmp -s expected "$log" && cmp -s another "$second" && cmp -s sibling logs/zz-sibling.log || exit 75
            test ! -e "$HOME/.Trash/${log##*/}" && test ! -e "$HOME/.Trash/${second##*/}" || exit 1
        '''
        try:
            ax = _list(ui, app)
            delete = action(ax, "logs-delete/0", "Delete " + name)
            _disabled(ax, "archived-logs-delete-selected", "Delete Selected")
            delete.click()
            confirm_prompt(ui, ax, "Cancel")
            delete.wait_until_actionable()
            _unchanged(ui, base)
            check = action(ax, "logs-select/0", "Select " + name, "AXCheckBox")
            checked(check, False)
            check.click()
            checked(check, True)
            guest_check(ui, base + 'test ! -e crash-reports && test ! -L crash-reports && ln -s logs crash-reports',
                        "Could not arrange an unreadable crash report folder")
            invalid = ax.get_by_id("instance-content-error", name="Choose a valid log file.")
            invalid.wait_until_visible(15)
            guest_check(ui, base + 'test -L crash-reports && test "$(readlink crash-reports)" = logs && unlink crash-reports',
                        "Could not restore the original log folders")
            invalid.expect_absent(15)
            checked(check, True)
            guest_check(ui, base + 'cp another "$second"', "Could not add an archive while browsing")
            first = action(ax, "logs-select/0", "Select " + other, "AXCheckBox")
            check = action(ax, "logs-select/1", "Select " + name, "AXCheckBox")
            checked(first, False)
            checked(check, True)
            first.click()
            checked(first, True)
            selected = action(ax, "archived-logs-delete-selected", "Delete Selected")
            selected.click()
            try:
                ax.get_by_role("AXButton", name="Move to Trash").wait_until_visible(4)
            except AXError as error:
                if error.reason not in {"missing", "unsupported"}:
                    raise
                ui.wait("Move to Trash", exact=True)
                print("Confirmed the native Trash prompt visually because AX could not read it.", flush=True)
            guest_check(ui, base + r'''
                cp expected replacement && mv replacement "$log"
            ''', "Could not replace the selected archive during confirmation")
            confirm_prompt(ui, ax, "Move to Trash")
            error = ax.get_by_id("instance-content-error", name="The selected log changed. Refresh the list and try again.")
            error.wait_until_visible()
            guest_check(ui, originals, "A stale confirmation changed one of the selected archives")
            refresh = action(ax, "archived-logs-refresh", "Refresh")
            refresh.click()
            error.expect_absent()
            refresh.wait_until_actionable()
            selected.expect_disabled()
            for checkbox in (first, check):
                checked(checkbox, False)
                checkbox.click()
                checked(checkbox, True)
            selected.click()
            confirm_prompt(ui, ax, "Move to Trash")
            for filename in (other, name):
                ax.get_by_role("AXButton", name="View " + filename).expect_absent(timeout=20)
            action(ax, "logs-view/0", "View zz-sibling.log").wait_until_actionable()
            selected.expect_disabled()
            ui.stop(app, menu=False)
            ax = _list(ui, app)
            action(ax, "logs-view/0", "View zz-sibling.log").wait_until_actionable()
            for filename in (other, name):
                ax.get_by_role("AXButton", name="View " + filename).expect_absent()
            guest_check(ui, base + r'''
                for path in "$log" "$second"; do
                    test ! -e "$path" && test ! -L "$path" || exit 73
                    trash="$HOME/.Trash/${path##*/}"
                    test -f "$trash" && test ! -L "$trash" || exit 74
                done
                cmp -s sibling logs/zz-sibling.log
                cmp -s "$HOME/.Trash/${log##*/}" expected
                cmp -s "$HOME/.Trash/${second##*/}" another
            ''', "Could not verify both archives in Trash and the unselected neighbor after restart")
        finally:
            guest_check(ui, base + r'''
                for path in "$log" "$second"; do
                    trash="$HOME/.Trash/${path##*/}"
                    original=expected
                    if test "$path" = "$second"; then original=another; fi
                    if test -f "$trash" && test ! -L "$trash" && cmp -s "$trash" "$original"; then
                        rm -- "$trash"
                    fi
                done
            ''', "Could not clean up the tagged synthetic archives")
        print("Verified folder updates, cancellation, stale rejection, refresh and two-file Trash across restart.", flush=True)
