# SPDX-License-Identifier: GPL-3.0-only
"""Saved environment definitions and signed-in isolated players."""
from contextlib import contextmanager
import time
import traceback

from ax import AXError
from .stop import preserve_workspace
from ..accounts.instance_profile import select_instance
from ..fixture_files import preserve_workspace as preserve_files
from ..instance_management.shortcut_game import mark_launch
from ..modpacks.archives import checked
from ..workspace import library_menu

@contextmanager
def environment_fixture(ui, app, *, playable=False):
    with preserve_workspace(ui, app, playable=playable) as root:
        base = root + r'''
            test -f "WoolSource/$tag" && test ! -L WoolSource || exit 71
            envs="${settings%/*}/environments"
            test ! -L "$envs" || exit 72
            clients="../.environment-players"
            test ! -L "$clients" || exit 72
        '''
        ui.shell(base + r'''
            mkdir -p "$envs"
            test -z "$(find "$envs" -mindepth 1 -maxdepth 1)" || exit 73
            touch "$envs/$tag"
            printf '\nOverrideConsole=true\nShowConsole=false\nShowConsoleOnError=false\n' >> WoolSource/instance.cfg
        ''')
        try:
            ui.environment_base = base
            yield base
        except Exception as error:
            steps = [(frame.f_code.co_name, line) for frame, line in traceback.walk_tb(error.__traceback__)
                     if "scenarios/launching/" in frame.f_code.co_filename]
            print("Environment check interrupted", type(error).__name__, steps[-4:], flush=True)
            if ui.process and ui.process.poll() is None and launcher_active(ui):
                try:
                    ui.ax(app).get_by_id("environment-nav-overview").wait_until_visible(0)
                except AXError:
                    pass
                else:
                    ui.key("esc")
            raise
        finally:
            quit_failure = None
            if ui.process and ui.process.poll() is None:
                try:
                    ui.stop(app, menu=False, timeout=35)
                except RuntimeError as error:
                    if ui.process.poll() is None:
                        if launcher_active(ui):
                            ui.key("esc")
                        ui.stop(app, menu=False, timeout=35)
                    quit_failure = error
            ui.shell(base + r'''
                if pgrep -x SheepLauncher >/dev/null; then exit 71; fi
                test -f "$envs/$tag" || exit 72
                for doc in "$envs"/*.json; do
                    test -f "$doc" && test ! -L "$doc" || continue
                    name=$(plutil -extract environment.name raw -o - "$doc")
                    [[ "$name" == "Wool QA"* ]] || exit 74
                    id=$(plutil -extract environment.id raw -o - "$doc")
                    [[ "$id" =~ ^[a-f0-9-]{36}$ && "$doc" == "$envs/$id.json" ]] || exit 75
                    if test -d "$clients/$id"; then
                        test ! -L "$clients/$id" || exit 76
                        test -n "$(find "$clients/$id" -type f -name "$tag")" || exit 77
                        if /usr/sbin/lsof -t +D "$clients/$id" >/dev/null 2>&1; then exit 78; fi
                        rm -rf -- "$clients/$id"
                    fi
                    rm -f -- "$doc"
                done
                rm -f -- "$envs/$tag"
                sync
            ''')
            if quit_failure:
                raise quit_failure


@contextmanager
def library_groups(ui, app, base, *, named=False, pin_seed=False):
    # Keep synthetic targets in view even when the VM has many other QA fixtures.
    with preserve_files(ui, app):
        ui.shell(base + f"pin_seed={int(pin_seed)}\n" + """
            [[ -f "WoolSource/$tag" && ! -L WoolSource ]] || exit 82
            file="WoolSource/groups-$tag.json"
            [[ ! -e "$file" && ! -L "$file" ]] || exit 82
            printf '%s' '{"formatVersion":"1","groups":{"ZOther":{"hidden":false,"instances":[]}}}' > "$file"
            for item in */instance.cfg; do
                [[ "$item" != WoolSource/instance.cfg && -f "$item" ]] || continue
                if [[ $pin_seed == 1 && "$item" == Seed/instance.cfg ]]; then continue; fi
                plutil -insert groups.ZOther.instances.0 -string "${item%/*}" "$file"
            done
        """ + ("""
            plutil -insert groups.WoolGroup -json '{"hidden":false,"instances":["WoolSource"]}' "$file"
        """ if named else "") + """
            test ! -L ../instgroups.json
            mv -fh "$file" ../instgroups.json
        """)
        yield


def control(ax, key, label):
    button = ax.get_by_id(key, name=label).wait_until_actionable()
    if not {"id", "AXButton", "AXPress"}.issubset(button.inspect()):
        raise AssertionError(f"Missing Environments button semantics for {key}")
    return button


def quiet(ax):
    for key in ("environment-message", "environment-error-dialog", "environment-error"):
        ax.get_by_id(key).expect_absent()


def popup(ax, text, *, dismiss):
    key = "environment-error-dialog"
    panel = ax.get_by_id(key, name="Environment error").wait_until_visible()
    scope = ax.within(key)
    alert = scope.get_by_id("environment-error", name=text).wait_until_visible()
    ax.get_by_id("environment-message").expect_absent()
    close = control(scope, "environment-error-close", "Dismiss status")
    if "AXWindow" not in panel.inspect() or "AXGroup" not in alert.inspect():
        raise AssertionError("Expected a native accessibility dialog and alert")
    if dismiss:
        close.click()
        quiet(ax)


def page(ax, title, *, default=False):
    key = "environment-nav-" + title.lower()
    if not default:
        control(ax, key, title).click()
    control(ax, key, title + ", selected")
    ax.get_by_id("environment-save").expect_absent()
    ax.get_by_id("environment-cancel").expect_absent()
    ax.get_by_id("environment-nav-players").expect_absent()
    ax.get_by_id("environment-nav-server").expect_absent()
    if title != "Overview":
        ax.get_by_id("environment-overview-launch").expect_absent()
    if title != "Accounts":
        ax.get_by_id("environment-preview").expect_absent()
    if title in ("Overview", "General"):
        ax.get_by_id("environment-name").wait_until_visible()
    else:
        ax.get_by_id("environment-name").expect_absent()
    for section, key in (("Overview", "environment-overview-name"), ("Accounts", "environment-player-0-name")):
        item = ax.get_by_id(key)
        if section == title:
            item.wait_until_visible()
        else:
            item.expect_absent()


def refocus_overview(ax, nav, scale):
    from ..launcher_settings.environment_routing import windows

    ui = ax.ui
    x, y, w, h = nav.frame()
    bounds = windows(ui)
    targets = [key for key, (left, top, width, height) in bounds.items()
               if width == 900 and left <= x and top <= y
               and x + w <= left + width and y + h <= top + height]
    if not launcher_active(ui) or len(targets) != 1:
        raise AssertionError("The Overview row is outside the active settings window.")
    target, = targets
    print("Overview window depth", list(bounds).index(target), "display scale", scale, flush=True)
    for _ in bounds:
        if next(iter(windows(ui)), None) == target:
            break
        ui.command_key("`")
        time.sleep(.3)
    if next(iter(windows(ui)), None) != target:
        raise AssertionError("The environment settings window stayed behind the workspace.")
    nav.wait_until_actionable()
    ui.screen.disconnect()
    ui.screen = ui.connect()
    # AX focus alone does not raise a covered window. Hit-test the real
    # title bar and the selected Overview row before clicking in either.
    left, top, width, _ = bounds[target]
    print("Overview window origin", (left, top), "row", (x, y, w, h),
          "General", ax.get_by_id("environment-nav-general").frame(), flush=True)
    for step, points in (
        ("title bar", [(left + width * part // 4, top + 10) for part in (3, 2, 1)]),
        ("Overview row", [(x + w // 2, y + h // 2)]),
    ):
        for attempt in range(5):
            a, b = points[attempt % len(points)]
            ui.screen.mouseMove(a * scale, b * scale)
            time.sleep(.25)
            px, py, pressed, window, hit, visible = ui.shell(
                '"$HOME/SheepQA/runtime/window-bounds" sheep-pointer'
            ).split()
            offset = (int(px) - a, int(py) - b)
            if max(map(abs, offset)) <= 2 and pressed == "0" and int(window) == target:
                break
            print("Overview", step, "offset", offset, "button", pressed, "hit", hit,
                  "top layer", visible, "other Sheep window", int(window) in bounds, flush=True)
            if pressed != "0" or next(iter(windows(ui)), None) != target:
                raise AssertionError("The environment editor lost focus before the pointer check")
            if hit == "sheep-overlay" and ui.shell('"$HOME/SheepQA/runtime/window-bounds" app-menu'):
                ui.key("esc")
            time.sleep(.25)
        else:
            raise AssertionError(f"The visible editor did not receive the pointer on its {step}")
        ui.screen.mousePress(1)
        time.sleep(.35)
    ui.screen.mouseMove((x + w + 12) * scale, (y + h + 12) * scale)
    page(ax, "Overview", default=True)
    time.sleep(.35)


def overview_text(frame, bounds, scale):
    """Read only the label and subtitle beside the synthetic environment icon."""
    from io import BytesIO
    from PIL import Image, ImageStat

    left, top, right, bottom = bounds
    if bottom - top != 48 * scale or right - left < 144 * scale:
        raise AssertionError("Unexpected Overview navigation geometry")
    with Image.open(BytesIO(frame)) as image:
        labels = image.crop((left + 44*scale, top + 8*scale, right - 8*scale, bottom - 8*scale)).convert("L")
    lines = []
    for y in (0, 16 * scale):
        line = labels.crop((0, y, labels.width, y + 16 * scale))
        background = ImageStat.Stat(line).median[0]
        contrast = line.point(lambda value: abs(value - background))
        cutoff = max(18, contrast.getextrema()[1] // 3)
        mask = contrast.point(lambda value: 255 if value >= cutoff else 0)
        lines.append(mask)
    return lines


def matching_overview_text(before, after, scale):
    """Require the same visible glyphs in both lines with at most one point of rounding."""
    from PIL import ImageChops

    for expected, observed in zip(before, after, strict=True):
        if expected.size != observed.size:
            return False
        for line in (expected, observed):
            box = line.getbbox()
            if not box:
                return False
            x, y, right, bottom = box
            if not (20*scale <= right - x <= 105*scale and bottom - y >= 5*scale):
                return False
        ink = expected.histogram()[255] + observed.histogram()[255]
        if not any(
            ImageChops.difference(expected, ImageChops.offset(observed, dx, dy)).histogram()[255] <= .09 * ink
            for dx in range(-scale, scale + 1) for dy in range(-scale, scale + 1)
        ):
            return False
    return True


def overview(ax, *, name="Wool QA", group="Ungrouped", running=False, detailed=False, reference=None):
    page(ax, "Overview", default=True)
    nav = ax.get_by_id("environment-nav-overview")
    x, y, w, h = nav.frame()
    if h != 48 or y+h > ax.get_by_id("environment-nav-general").frame()[1]:
        raise AssertionError("Overview must be the first 48-point navigation row")
    action = control(ax, "environment-overview-launch", "Show Games" if running else "Launch")
    title = ax.get_by_id("environment-overview-name", name=name).wait_until_visible()
    field = ax.get_by_id("environment-name", name="Environment name").wait_until_visible()
    field.run("value", value=name)
    field.fill(name)
    if not {"AXTextField", "id"}.issubset(field.inspect()):
        raise AssertionError("Expected an editable Overview title")
    if not detailed:
        return action
    from ..workspace import pointer_scale
    scale = pointer_scale(ax.ui)
    status = "Running" if running else "Stopped"
    ax.get_by_id("environment-nav-overview", name=status).wait_until_visible(3)
    for attempt in range(6):
        if attempt == 2:
            refocus_overview(ax, nav, scale)
        x, y, w, h = nav.frame()
        left, top, right, bottom = (v * scale for v in (x, y, x + w, y + h))
        margin = (0, 3, 6)[attempt % 3] * scale
        region = (left - margin, top - margin, right + margin, bottom + margin)
        words = ax.ui.words() + ax.ui.enlarged_words(region)
        if attempt >= 2:
            subtitle = (left + 36*scale, top + h*scale//2, right, bottom)
            words += ax.ui.enlarged_words(subtitle)
        in_row = [word.casefold() for word, u, v in words if left <= u <= right and top <= v <= bottom]
        if any(status.casefold() in word for word in in_row):
            if reference is not None and status not in reference:
                reference[status] = overview_text(ax.ui.frame, (left, top, right, bottom), scale)
            break
        if attempt >= 2 and reference and status in reference:
            observed = overview_text(ax.ui.frame, (left, top, right, bottom), scale)
            if matching_overview_text(reference[status], observed, scale):
                print("Visible Overview title and status matched the OCR-verified rows before restart.", flush=True)
                break
        time.sleep(.35)
    else:
        if reference and status in reference:
            print("Overview text bounds before and after restart",
                  [line.getbbox() for line in reference[status]], [line.getbbox() for line in observed],
                  "static navigation label positions",
                  [(u, v) for word, u, v in words if word.casefold() in ("overview", "general", "accounts")][:12], flush=True)
        print("Overview subtitle not visible. Launcher active", launcher_active(ax.ui),
              "row bounds", (x, y, w, h), "detected labels", len(ax.ui.labels),
              "heading in row", any("overview" in item for item in in_row),
              "editor headings", any(word.casefold() in ("overview", "general", "accounts") for word, _, _ in words),
              "status elsewhere", any(status.casefold() in word.casefold() for word, _, _ in words),
              "native sheet", any(",AXSheet," in item for item in ax.tree()), flush=True)
        raise AssertionError("Wrong Overview status subtitle")
    x, y, w, h = nav.frame()
    facts = (("accounts", "Accounts 2 of 2"), ("instances", "Instances 1"),
             ("layout", "Layout Primary with sidebar"))
    ax.get_by_id("environment-group", name="Group").click()
    ax.get_by_role("AXRadioButton", name=group).expect_checked()
    ax.ui.key("esc")
    ax.get_by_id("environment-overview-server").expect_absent()
    ax.get_by_id("environment-overview-auto-connect").expect_absent()
    ax.get_by_id("environment-overview-quick-play-heading").wait_until_visible()
    for index, player in enumerate(("First", "Second")):
        ax.get_by_id(f"environment-overview-quick-play-{index}", name=f"{player} Off").wait_until_visible()
    frames = []
    for key, text in facts:
        row = ax.get_by_id("environment-overview-" + key, name=text).wait_until_visible()
        if not {"AXGroup", "id"}.issubset(row.inspect()):
            raise AssertionError(f"Expected a status row for {key}")
        frames.append(row.frame())
    for index, player in enumerate(("First", "Second")):
        row = ax.get_by_id(f"environment-overview-player-{index}", name=player).wait_until_visible()
        if not {"AXGroup", "id"}.issubset(row.inspect()):
            raise AssertionError("Expected an accessible account status row")
        frames.append(row.frame())
    info_y = ax.get_by_id("environment-overview-information").frame()[1]
    accounts_y = ax.get_by_id("environment-overview-accounts-heading").frame()[1]
    if not (title.frame()[1] < info_y < frames[0][1] and frames[2][1] < accounts_y < frames[3][1]):
        raise AssertionError("Missing or misplaced Overview section titles")
    if not (action.frame()[1] < title.frame()[1] < frames[0][1] and
            all(a[1]+a[3] <= b[1]+1 for a, b in zip(frames, frames[1:])) and
            all(a[0] >= x+w and a[2] > 0 and a[3] > 0 for a in frames)):
        raise AssertionError("Overview content overlaps or rows are out of order")
    print("Overview status, three summaries and two player rows verified:", status, flush=True)
    return action


def card_id(ax, index=0):
    # The fixture starts with an empty environment store. Resolve only its tagged definitions.
    ids = ax.ui.shell(ax.ui.environment_base + r"""
        for f in "$envs"/*.json; do
            test -f "$f" && test ! -L "$f" || exit 74
            name=$(plutil -extract environment.name raw -o - "$f")
            id=$(plutil -extract environment.id raw -o - "$f")
            [[ "$name" == "Wool QA"* && "$id" =~ ^[a-f0-9-]{36}$ ]] || exit 75
            printf '%s\t%s\n' "$name" "$id"
        done | LC_ALL=C sort | cut -f2
    """).splitlines()
    return "pane/0/environment/" + ids[index]


def manager(ax):
    from ..launcher_settings import open_settings

    open_settings(ax.ui, ax)
    general = ax.get_by_id("preferences-navigation/General").wait_until_visible()
    item = ax.get_by_id("preferences-navigation/Environments", name="Environments").wait_until_actionable()
    if general.frame()[1] >= item.frame()[1]:
        raise AssertionError("Expected Environments below General")
    item.click()
    ax.get_by_id("launcher-settings-page", name="Environments").wait_until_visible()
    ax.get_by_id("environment-new").wait_until_actionable()


def leave_editor(ax):
    ax.ui.key("esc")
    ax.get_by_id("environment-new").wait_until_actionable()
    ax.ui.key("alt-w")
    ax.get_by_id("pane/0/library").wait_until_visible()


def environment_commands(ax):
    ax.get_by_id("environment-actions").expect_absent(0)
    ax.get_by_id("open-command-palette").click()
    ax.get_by_id("palette-command-search").fill("environment")
    ax.get_by_id("palette-environment-stop").wait_until_actionable()


def close_environment_commands(ui, ax):
    search = ax.get_by_id("palette-command-search")
    search.run("value", value="environment")
    try:
        ax.get_by_id("open-command-palette").click(timeout=2)
    except AXError as error:
        if error.reason not in {"missing", "disabled", "unsupported"}:
            raise
        from ..workspace import pointer_scale
        x, y, width, height = search.frame()
        scale = pointer_scale(ui)
        ui.screen.mouseMove((x + width//2)*scale, (y + height//2)*scale)
        ui.screen.mousePress(1)
        time.sleep(.3)
        ui.key("esc")
        print("Used the Command Palette search frame and Escape while the toolbar was unavailable", flush=True)
    search.expect_absent()


def wait_for_environment(ui, ax, base, activation, name="Wool QA"):
    try:
        ax.get_by_id("environment-status", name=name).wait_until_visible(30)
    except AXError as error:
        def visible(identifier, **fields):
            try:
                ax.get_by_id(identifier, **fields).run("visible", 0)
                return True
            except AXError:
                return False

        state = ui.shell(base + r'''
            set -- "$envs"/*.json
            test "$#" = 1 && test -f "$1" && test ! -L "$1" || exit 91
            id=$(plutil -extract environment.id raw -o - "$1")
            [[ "$id" =~ ^[a-f0-9-]{36}$ && "$1" == "$envs/$id.json" ]] || exit 92
            if test -d "$clients/$id"; then echo staged; else echo absent; fi
        ''')
        issue = "unknown" if visible("launcher-error-dialog") or visible("launcher-error") else "none"
        if issue == "unknown":
            for message, reason in [
                ("Choose an available instance for First.", "instance unavailable"),
                ("Choose an eligible account for First.", "account unavailable"),
                ("Choose an available instance for Second.", "second instance unavailable"),
                ("Choose an eligible account for Second.", "second account unavailable"),
                ("The launcher is busy or unavailable.", "library busy"),
            ]:
                if visible("launcher-error", name=message):
                    issue = reason
                    break
        status = visible("environment-status")
        raise AssertionError(f"Environment status missing after {activation} ({error.reason}), "
                             f"status by ID={status}, launcher error={issue}, player copies={state}") from None


def library(ui, app):
    from ..workspace import pointer_scale
    from .environment_menus import card_action, visible_card

    with environment_fixture(ui, app, playable=True) as base, library_groups(ui, app, base):
        ui.shell(base + r'''printf '\nOverrideJavaArgs=true\nJvmArgs=-XX:TieredStopAtLevel=1\n' >> WoolSource/instance.cfg''')
        ax = select_instance(ui, app)
        scale = pointer_scale(ui)
        ax.get_by_id("pane/0/environments-toggle").expect_absent()
        ax.get_by_id("library-environments").expect_absent()
        toggle = ax.get_by_id("pane/0/group/", name="Ungrouped")
        source = ax.get_by_id("instance/WoolSource")
        library_menu(ax, "new-environment", "New Environment")
        page(ax, "General", default=True)
        ax.get_by_id("environment-name").run("value", value="Environment")
        control(ax, "environment-group", "Group").click()
        control(ax, "environment-group-new", "New Group…").click()
        ax.get_by_id("environment-create").expect_disabled()
        ax.get_by_id("environment-new-group-create").expect_disabled()
        ax.get_by_id("environment-new-group-name").fill("Wool QA Cancelled")
        control(ax, "environment-new-group-cancel", "Cancel").click()
        control(ax, "environment-group", "Group").click()
        control(ax, "environment-group-new", "New Group…").click()
        ax.get_by_id("environment-new-group-name").fill("Wool QA Cancelled")
        control(ax, "environment-new-group-create", "Create").click()
        control(ax, "environment-icon-open", "Environment icon: Sheep").click()
        ax.get_by_id("environment-icon-built-in/sheep-gradient:benibana").click()
        control(ax, "environment-icon-use", "Use Icon").click()
        ax.get_by_id("environment-name").fill("Wool QA Cancelled")
        control(ax, "environment-create", "Create Environment")
        time.sleep(.5)
        ui.shell(base + """test -z "$(find "$envs" -name '*.json')" """)
        control(ax, "environment-create-cancel", "Cancel").click()
        ax.get_by_id("environment-new").wait_until_actionable()
        ui.key("alt-w")
        ax.get_by_id("pane/0/library").wait_until_visible()
        ui.shell(base + """test -z "$(find "$envs" -name '*.json')" """)
        ax.get_by_id("pane/0/group/Wool QA Cancelled").expect_absent()
        library_menu(ax, "new-environment", "New Environment")
        new_pair(ax, direct=True)
        ui.shell(base + SAVED)
        card = control(ax, card_id(ax), "Launch Wool QA")
        source.wait_until_visible()
        toggle.click()
        card.expect_absent()
        source.expect_absent()
        ui.stop(app, menu=False)
        ui.launch(app)
        toggle.wait_until_actionable(45)
        card.expect_absent()
        source.expect_absent()
        toggle.click()
        card.wait_until_visible()
        source.wait_until_visible()
        ui.stop(app, menu=False)
        ui.launch(app)
        from io import BytesIO
        from PIL import Image, ImageChops

        for activation in ("double click", "keyboard", "AXPress", "context menu", "Overview"):
            if activation != "double click":
                ui.stop(app, menu=False)
                ui.launch(app)
            source.wait_until_actionable(45)
            card.wait_until_actionable(45)
            mark_launch(ui, base)
            x, y, w, h = visible_card(ax, card)
            point = ((x + w//2)*scale, (y + h//2)*scale)

            def title():
                ui.screen.mouseMove((x + w + 12)*scale, point[1])
                time.sleep(.6)
                ui.words()
                with Image.open(BytesIO(ui.frame)) as frame:
                    return frame.crop((x*scale, (y+h-48)*scale, (x+w)*scale, (y+h)*scale)).convert("RGB")

            if activation == "double click":
                before = title()
                ui.screen.mouseMove(*point)
                ui.screen.mousePress(1)
                after = title()
                time.sleep(.6)
                ax.get_by_id("environment-status").expect_absent()
                ui.shell(base + SAVED + 'test ! -e "$clients/$(get id)" && test ! -e WoolSource/.minecraft/logs/latest.log')
                if not ImageChops.difference(before, after).convert("L").point(lambda p: 255 if p > 12 else 0).getbbox():
                    raise AssertionError("Single click did not visibly focus the environment title")
                print("Single click focused the title without player data or running status", flush=True)
                interval = float(ui.shell("""osascript -l JavaScript -e '
                    ObjC.import("AppKit")
                    Number($.NSEvent.doubleClickInterval).toFixed(3)
                '"""))
                if not 0 < interval <= 5:
                    raise AssertionError("The guest did not report a valid double-click interval")
                x, y, w, h = visible_card(ax, card)
                point = ((x + w//2)*scale, (y + h//2)*scale)
                ui.screen.mouseMove(*point)
                time.sleep(.2)
                started = time.monotonic()
                ui.screen.mousePress(1)
                time.sleep(min(interval / 5, .06))
                ui.screen.mousePress(1)
                print(f"Double click sent in {time.monotonic()-started:.3f}s, guest interval {interval:.3f}s", flush=True)
            elif activation == "keyboard":
                ui.screen.mouseMove(*point)
                ui.screen.mousePress(1)
                time.sleep(.8)
                ax.get_by_id("environment-status").expect_absent()
                ui.key("enter")
            elif activation == "Overview":
                card_action(ax, "edit")
                launch = overview(ax)
                editor_x = position_editor(ui, scale)
                launch.click()
            elif activation == "context menu":
                card_action(ax, "launch")
            else:
                time.sleep(1)
                card.click()
            wait_for_environment(ui, ax, base, activation)
            wait_pair(ui, base)
            wait_titles(ui, base, 2)
            if activation == "Overview":
                show_games(ui, ax, base)
            environment_commands(ax)
            ax.get_by_id("palette-environment-stop").click()
            ax.get_by_role("AXButton", name="Continue").click()
            wait_pair(ui, base, stopped=True)
            ax.get_by_id("environment-status").expect_absent(60)
            if activation == "Overview":
                focus_editor(ui, ax, scale)
                overview(ax, detailed=True)
                position_editor(ui, scale, editor_x)
                ui.key("alt-w")
                ax.get_by_id("environment-nav-overview").expect_absent()
            ui.shell(base + SAVED + "test ! -e WoolSource/.minecraft/logs/latest.log")
            print("Environment card launch and stop via " + activation, flush=True)


def position_editor(ui, scale, target=None):
    from ..workspace.pane_regression import drag

    # Leave a strip of the same editor exposed behind the game tab.
    command = '"$HOME/SheepQA/runtime/window-bounds" editor-close'
    x, y = map(int, ui.shell(command).split())
    if target is None:
        target = max(36, x-185)
    drag(ui, ((x+550)*scale, (y+8)*scale), ((target+550)*scale, (y+8)*scale))
    return x


def focus_editor(ui, ax, scale):
    command = '"$HOME/SheepQA/runtime/window-bounds" '
    x, y = map(int, ui.shell(command + "editor-close").split())
    left, _, _, _ = map(int, ui.shell(command + "sheep frame").split())
    if x+15 < left:
        ui.screen.mouseMove((x+15)*scale, (y+39)*scale)
        ui.screen.mousePress(1)
    else:
        ui.key("alt-`")
    ax.get_by_id("environment-nav-overview").wait_until_visible()


def show_games(ui, ax, base):
    owners = base + SAVED + OWNERS + 'owners "$a"; owners "$b"'
    before = ui.shell(owners).split()
    if len(set(before)) != 2:
        raise AssertionError("Expected distinct owners before Show Games")
    from ..workspace import pointer_scale
    scale = pointer_scale(ui)
    x, y, w, h = ax.get_by_id("new-tab", name="New Tab").frame()
    ui.screen.mouseMove((x+w//2)*scale, (y+h//2)*scale)
    ui.screen.mousePress(1)
    ax.get_by_id("pane/1/library").wait_until_visible()
    focus_editor(ui, ax, scale)
    overview(ax, running=True, detailed=True).click()
    ax.get_by_id("environment-status", name="Wool QA").wait_until_visible(20)
    wait_titles(ui, base, 2)
    if ui.shell(owners).split() != before:
        raise AssertionError("Show Games must return to the existing clients")
    print("Show Games selected the original running clients", flush=True)


def open_environments(ui, app):
    ax = select_instance(ui, app)
    manager(ax)
    ax.get_by_id("environment-new").wait_until_visible()
    return ax


def new_pair(ax, *, direct=False, third=False, create_group=False, submit=True):
    if not direct:
        ax.get_by_id("environment-new").click()
    page(ax, "General", default=True)
    ax.get_by_id("environment-nav-overview").expect_absent()
    ax.get_by_id("environment-name").run("value", value="Environment")
    control(ax, "environment-icon-open", "Environment icon: Sheep").click()
    ax.get_by_id("environment-icon-built-in/sheep-gradient:benibana").click()
    control(ax, "environment-icon-use", "Use Icon").click()
    control(ax, "environment-icon-open", "Environment icon: Benibana")
    ax.get_by_id("environment-name").fill("Wool QA")
    if create_group:
        control(ax, "environment-group", "Group").click()
        control(ax, "environment-group-new", "New Group…").click()
        ax.get_by_id("environment-new-group-name").fill("WoolHill")
        control(ax, "environment-new-group-create", "Create").click()
        ax.get_by_id("environment-new-group-name").expect_absent()
        ax.ui.shell(ax.ui.environment_base + r'''
            if plutil -extract groups.WoolHill json -o - ../instgroups.json >/dev/null 2>&1; then exit 84; fi
        ''')
    ax.get_by_id("environment-layout-primary-with-sidebar").click()
    page(ax, "Accounts")
    ax.get_by_id("environment-player-0-name").fill("First")
    ax.get_by_id("environment-add-player").click()
    ax.get_by_id("environment-player-1-name").fill("Second")
    if third:
        ax.get_by_id("environment-add-player").click()
        ax.get_by_id("environment-player-2-name").fill("Third")
    create = control(ax, "environment-create", "Create Environment")
    ax.get_by_id("environment-nav-overview").expect_absent(0)
    ax.ui.shell(ax.ui.environment_base + """test -z "$(find "$envs" -name '*.json')" """)
    if not submit:
        return create
    create.click()
    ax.get_by_id("pane/0/library").wait_until_visible()
    ax.get_by_id("environment-new").expect_absent()
    ax.get_by_id("environment-create").expect_absent()
    control(ax, card_id(ax), "Launch Wool QA")
    if not direct:
        manager(ax)
        ax.get_by_id("environment-0-edit").wait_until_visible()


SAVED = r'''
    set -- "$envs"/*.json
    test "$#" = 1 && test -f "$1" && test ! -L "$1" || exit 79
    doc=$1
    get() { plutil -extract "environment.$1" raw -o - "$doc"; }
    test "$(get name)" = 'Wool QA'
    test "$(get icon_key)" = sheep-gradient:benibana
    if get server >/dev/null 2>&1 || get auto_connect >/dev/null 2>&1; then exit 87; fi
    test "$(get layout)" = primary-with-sidebar
    test "$(get players.0.name)" = First && test "$(get players.1.name)" = Second
    test "$(get players.0.id)" != "$(get players.1.id)"
    uuid=$(sed -n 's/^uuid=//p' WoolSource/instance.cfg | tr -d '\r')
    test -n "$uuid" && test "$(get players.0.instance_uuid)" = "$uuid" && test "$(get players.1.instance_uuid)" = "$uuid"
'''


def navigation(ax):
    search = ax.get_by_id("environment-search", name="Search environment settings")
    search.fill("memory")
    ax.get_by_id("environment-nav-general").expect_absent()
    page(ax, "Accounts")
    search.fill("")
    back = ax.get_by_id("history-back")
    forward = ax.get_by_id("history-forward")
    back.click()
    page(ax, "General", default=True)
    forward.click()
    page(ax, "Accounts", default=True)
    page(ax, "Overview")
    forward.expect_disabled()
    page(ax, "General")


def visible_previews(ui, ax, options):
    from io import BytesIO
    from PIL import Image
    from ..workspace import pointer_scale

    scale = pointer_scale(ui)
    left, top, width, _ = ax.get_by_id("environment-layout").frame()
    close = ui.shell('"$HOME/SheepQA/runtime/window-bounds" editor-close')
    win_x, win_y = (int(i)-14 for i in close.split())
    win_h = 620
    search_x, search_y, _, _ = ax.get_by_id("environment-search").frame()
    if not (win_x < search_x < left and win_y < search_y < top):
        raise AssertionError("Expected the search field in the editor sidebar")
    ui.words()
    image = Image.open(BytesIO(ui.frame)).convert("RGB")
    # Test the right-hand border near the top and bottom, away from header controls.
    for y in (win_y + 22, win_y + win_h - 22):
        band = image.crop(((win_x + 211)*scale, y*scale, (win_x + 220)*scale, (y+1)*scale))
        if not any(high - low > 3 for low, high in band.getextrema()):
            raise AssertionError("Settings sidebar edge did not span the editor")
    seen = set()
    for attempt in range(3):
        ui.words()
        image = Image.open(BytesIO(ui.frame)).convert("RGB")
        for key, option in options.items():
            x, y, w, _ = option.frame()
            if key in seen or x < left - 1 or x + w - 20 >= left + width:
                continue
            def sample(a, b):
                return image.getpixel(((x + a)*scale, (y + b)*scale))
            reference = sample(24, 25)
            right = w - 20
            cells = [sample(a, b) for a, b in ((24, 25), (right, 25), (24, 51), (right, 51), (62, 25))]
            active = tuple(max(abs(c-d) for c, d in zip(rgb, reference)) < 12 for rgb in cells)
            expected = {"grid": (1, 0, 0, 0, 0), "side-by-side": (1, 0, 1, 0, 0),
                        "stacked": (1, 1, 0, 0, 1), "primary-with-sidebar": (1, 0, 1, 0, 1),
                        "tabs": (1, 1, 1, 1, 1)}
            if active != expected[key]:
                raise AssertionError(f"Unexpected preview for {key}: {active}")
            seen.add(key)
        if len(seen) == len(options):
            break
        ui.screen.mouseMove((left + width//2)*scale, (top+30)*scale)
        ui.screen.keyDown("shift")
        try:
            for _ in range(6):
                ui.screen.mousePress(5)
        finally:
            ui.screen.keyUp("shift")
        time.sleep(.4)
    print("In-memory layout previews checked:", sorted(seen), flush=True)
    if len(seen) != len(options):
        raise AssertionError("Expected all five visible layout previews")


def layout_options(ui, ax, base):
    from . import environment_preview

    keys = ("grid", "side-by-side", "stacked", "tabs", "primary-with-sidebar")
    ax.get_by_id("environment-layout").wait_until_visible()
    options = [ax.within("environment-layout").get_by_id("environment-layout-" + key)
               for key in keys]
    frames = []
    for option in options:
        if not {"id", "AXPress"}.issubset(option.wait_until_actionable().inspect()):
            raise AssertionError("Layout option lacks an identifier or press action")
        frames.append(option.frame())
    if len(set(frames)) != 5 or any(min(w, h) < 24 for _, _, w, h in frames):
        raise AssertionError("Expected five separate layout previews")
    left, _, width, _ = ax.get_by_id("environment-layout").frame()
    start = min(x for x, _, _, _ in frames)
    end = max(x + w for x, _, w, _ in frames)
    if start < left or end > left + width or abs((start - left) - (left + width - end)) > 2:
        raise AssertionError("Expected the layout previews to be centered")
    options[-1].expect_selected()
    visible_previews(ui, ax, dict(zip(keys, options)))
    environment_preview.exercise(ui, ax, base + SAVED, page)
    heights = {}
    for key, option in zip(keys, options):
        option.click()
        option.expect_selected()
        ui.shell(base + SAVED.replace("primary-with-sidebar", key))
        page(ax, "Accounts")
        heights[key] = environment_preview.geometry(ax, key)
        if key == "primary-with-sidebar":
            environment_preview.remove_third(ui, ax)
            ax.get_by_id("environment-preview-2").expect_absent()
            ui.shell(base + SAVED + 'if get players.2.name >/dev/null 2>&1; then exit 83; fi')
        page(ax, "General")
    if heights["tabs"] >= heights["side-by-side"]:
        raise AssertionError("Tabs should form a shorter strip than the side-by-side panes")
    print("Verified all five layout selections and saved values", flush=True)


def keyboard_close(ui, name, base):
    from ..launcher_settings.environment_routing import windows
    from ..workspace import pointer_scale

    scale = pointer_scale(ui)
    name.wait_until_visible()
    name.run("value", value="Wool QA")
    x, y, w, h = name.frame()
    bounds = windows(ui)
    editor = next(iter(bounds), None)
    if editor is None or not launcher_active(ui):
        raise AssertionError("Sheep must be active before closing the environment editor")
    left, top, width, height = bounds[editor]
    if width != 900 or w < 80 or not (left <= x < x+w <= left+width and top <= y < y+h <= top+height):
        raise AssertionError("The environment name is outside the frontmost settings window")

    # As in the library grid, only ignore a screen-sized Dock layer when
    # the subsequent input can be proved to reach this particular control.
    a, b = x + w - 18, y + h//2
    for attempt in range(4):
        if attempt == 2:
            ui.screen.disconnect()
            ui.screen = ui.connect()
        ui.screen.mouseMove(a * scale, b * scale)
        time.sleep(.25)
        px, py, pressed, hit, owner, visible = ui.shell(
            '"$HOME/SheepQA/runtime/window-bounds" sheep-grid-pointer'
        ).split()
        if pressed != "0":
            raise AssertionError("The mouse button was already pressed before keyboard close")
        aligned = max(abs(int(px)-a), abs(int(py)-b)) <= 2
        if aligned and int(hit) == editor:
            break
        if next(iter(windows(ui)), None) != editor:
            raise AssertionError("The environment editor lost focus before the click")
    else:
        raise AssertionError(f"Environment pointer aligned={aligned}, hit={owner}, visible={visible}")
    ui.screen.mousePress(1)
    time.sleep(.3)
    if not launcher_active(ui) or next(iter(windows(ui)), None) != editor:
        raise AssertionError("The environment editor lost focus before keyboard close")
    ui.command_key("right")
    for key, expected in (("7", "Wool QA7"), ("bsp", "Wool QA")):
        ui.key(key)
        name.run("value", value=expected)
        time.sleep(.5)
        ui.shell(base + SAVED.replace("'Wool QA'", f"'{expected}'"))
    print("Verified typed name and restoration before Command-W, pointer hit:", owner, flush=True)
    ui.command_key("w")
    name.expect_absent(15)
    if editor in windows(ui):
        raise AssertionError("Command-W left the environment editor open")
    ui.shell(base + SAVED)


def native_close(ui, name, value="Wool QA Renamed"):
    from io import BytesIO
    from PIL import Image
    from ..workspace import pointer_scale

    scale = pointer_scale(ui)
    x, y = map(int, ui.shell('"$HOME/SheepQA/runtime/window-bounds" editor-close').split())
    ui.words()
    image = Image.open(BytesIO(ui.frame)).convert("RGB")
    red = []
    for i in range(x-9, x+18):
        for j in range(y-7, y+19):
            r, g, b = image.getpixel((i*scale, j*scale))
            if r > 175 and r > g+60 and r > b+60:
                red.append((i, j))
    if len(red) < 12:
        raise AssertionError("Expected a native close button on the editor")
    if value:
        # Use VNC for both final events: a guest AX round trip can outlast
        # the 300 ms debounce even when the driver sends a click immediately.
        name.fill(value[:-1])
        x, y, w, h = name.frame()
        ui.screen.mouseMove((x+w-18)*scale, (y+h//2)*scale)
        ui.screen.mousePress(1)
        ui.command_key("right")
        name.run("value", value=value[:-1])
        time.sleep(.15)
    else:
        name.fill("")
    ui.screen.mouseMove(*(round(sum(a)*scale/len(a)) for a in zip(*red)))
    start = time.monotonic()
    if value:
        ui.screen.keyPress(value[-1])
        # Deliver the VNC keystroke in a separate frame, still before the debounce.
        time.sleep(.065)
    ui.screen.mousePress(1)
    elapsed = time.monotonic() - start
    if value:
        print("Final key to native close (ms)", round(1000*elapsed), flush=True)
        if elapsed >= .3:
            raise RuntimeError("Gesture exceeded the autosave debounce")


def close_checks(ui, ax, base, valid):
    unchanged = valid + 'cmp -s "$doc" "WoolSource/last-valid-$tag"'
    name = ax.get_by_id("environment-name")
    for mode in ("shortcut", "native", "write failure"):
        ax.get_by_id("environment-0-edit").click()
        overview(ax)
        page(ax, "General")
        if mode == "shortcut":
            name.fill("")
            ui.command_key("w")
        elif mode == "native":
            native_close(ui, name, value="")
        else:
            # Lock only the disposable definition. A valid edit now reaches
            # atomic replacement, unlike a rejected empty name.
            lock = valid + r"""
                id=$(get id)
                [[ "$id" =~ ^[a-f0-9-]{36}$ && "$doc" == "$envs/$id.json" && -f "$envs/$tag" ]] || exit 86
                cmp -s "$doc" "WoolSource/last-valid-$tag"
            """
            ui.shell(lock + 'chflags uchg "$doc"')
            try:
                name.fill("Wool QA Recovered")
                time.sleep(.6)
                popup(ax, None, dismiss=True)
                ui.command_key("w")
                popup(ax, None, dismiss=True)
                name.run("value", value="Wool QA Recovered")
                ui.shell(unchanged)
            finally:
                ui.shell(lock + 'chflags nouchg "$doc"')
            ui.command_key("w")
        name.expect_absent()
        ax.get_by_id("pane/0/library").wait_until_visible()
        if mode == "write failure":
            ui.shell(valid.replace("'Wool QA'", "'Wool QA Recovered'"))
        else:
            ui.shell(unchanged)
        manager(ax)
    ax.get_by_id("environment-0-edit").click()
    overview(ax, name="Wool QA Recovered")
    page(ax, "General")
    name.fill("Wool QA")
    ui.key("esc")
    ax.get_by_id("environment-0-edit").wait_until_visible()
    ui.shell(valid)
    print("Invalid shortcut/native close retained last valid save. Write failure vetoed close and retry persisted.", flush=True)


def definitions(ui, app):
    from ..workspace import pointer_scale

    reference = {}
    with environment_fixture(ui, app) as base:
        ax = open_environments(ui, app)
        new_pair(ax)
        ui.shell(base + SAVED)
        ax.get_by_id("environment-0-edit").click()
        overview(ax, detailed=True, reference=reference)
        page(ax, "General")
        ax.get_by_id("history-back").click()
        overview(ax)
        ax.get_by_id("history-forward").click()
        page(ax, "General", default=True)
        navigation(ax)
        layout_options(ui, ax, base)
        name = ax.get_by_id("environment-name")
        keyboard_close(ui, name, base)
        ax.get_by_id("pane/0/library").wait_until_visible()
        manager(ax)
        ax.get_by_id("environment-0-edit").click()
        overview(ax)
        page(ax, "General")
        name.run("value", value="Wool QA")
        native_close(ui, name)
        ax.get_by_id("environment-name").expect_absent()
        ax.get_by_id("pane/0/library").wait_until_visible()
        state = ui.shell(base + """
            set -- "$envs"/*.json
            case "$(plutil -extract environment.name raw -o - "$1")" in
                "Wool QA Renamed") echo complete ;;
                "Wool QA Rename") echo truncated ;;
                "Wool QA") echo unchanged ;;
                *) echo unexpected ;;
            esac
        """)
        if state != "complete":
            raise AssertionError("Final edit on close was " + state)
        ui.shell(base + SAVED.replace("'Wool QA'", "'Wool QA Renamed'"))
        manager(ax)
        ax.get_by_id("environment-0-edit").click()
        overview(ax, name="Wool QA Renamed")
        page(ax, "General")
        ax.get_by_id("environment-name").run("value", value="Wool QA Renamed")
        ax.get_by_id("environment-name").fill("Wool QA")
        time.sleep(.7)
        ui.shell(base + SAVED)
        valid = base + SAVED
        ui.shell(valid + 'cp "$doc" "WoolSource/last-valid-$tag"')
        ui.key("esc")
        ax.get_by_id("environment-0-edit").wait_until_visible()
        close_checks(ui, ax, base, valid)
        # Leave the pointer clear of the native window controls during restart.
        scale = pointer_scale(ui)
        ui.screen.mouseMove(460 * scale, 320 * scale)
        ui.stop(app, menu=False)
        ui.shell(valid)
        ax = open_environments(ui, app)
        ax.get_by_id("environment-0-edit").click()
        overview(ax, detailed=True, reference=reference)
        page(ax, "General")
        ax.get_by_id("environment-layout-primary-with-sidebar").expect_selected()
        page(ax, "Overview")
        overview(ax, detailed=True, reference=reference)
        ui.key("esc")
        print("Reopened the definition and checked its saved players, layout and overview.", flush=True)
        ax.get_by_id("environment-0-duplicate").click()
        page(ax, "General", default=True)
        ax.get_by_id("environment-name").run("value", value="Wool QA Copy")
        ui.shell(base + 'set -- "$envs"/*.json; test "$#" = 2')
        ui.key("esc")
        ax.get_by_id("environment-1-delete").click()
        ax.get_by_id("environment-confirm-delete").click()
        ax.get_by_id("environment-1-edit").expect_absent()
        ui.shell(base + SAVED)
        print("Removed the copy and verified the original definition.", flush=True)
        ax.get_by_id("environment-0-delete").click()
        ax.get_by_id("environment-cancel").click()
        ui.shell(base + SAVED)
        ax.get_by_id("environment-0-delete").click()
        ax.get_by_id("environment-confirm-delete").click()
        ax.get_by_id("environment-0-edit").expect_absent()
        ui.shell(base + r'''test -z "$(find "$envs" -name '*.json')" && test -f "WoolSource/$tag"''')
        print("Confirmed the final deletion and empty environment store.", flush=True)
        ui.stop(app, menu=False, timeout=35)
        print("Quit from the empty environment manager.", flush=True)


OWNERS = r'''
    id=$(get id)
    [[ "$id" =~ ^[a-f0-9-]{36}$ && "$doc" == "$envs/$id.json" ]] || exit 80
    player_game() {
        local p=$(get "players.$1.id")
        [[ "$p" =~ ^[a-f0-9-]{36}$ && "$uuid" =~ ^[a-f0-9]{32}$ ]] || exit 81
        printf '%s' "$clients/$id/$p/$uuid/.minecraft"
    }
    a=$(player_game 0)
    b=$(player_game 1)
    owners() { /usr/sbin/lsof -a -c java -d cwd -t "$1" 2>/dev/null | sort -u; }
'''


def wait_pair(ui, base, *, stopped=False, restarted=False):
    check = r'''
        first=$(owners "$a")
        second=$(owners "$b")
        [[ "$first" =~ ^[0-9]+$ && "$second" =~ ^[0-9]+$ && "$first" != "$second" ]] || exit 0
        grep -q 'Setting user: ' "$a/logs/latest.log" || exit 0
        grep -q 'Setting user: ' "$b/logs/latest.log" || exit 0
    '''
    if restarted:
        check += r'''
            test -s "$a/qa-owner" && test -s "$b/qa-owner" || exit 86
            test "$first" != "$(cat "$a/qa-owner")" && test "$second" != "$(cat "$b/qa-owner")" || exit 0
        '''
    check += "echo ready"
    if stopped:
        check = r'''
            test -f "$a/../$tag" && test -f "$b/../$tag" || exit 82
            for g in "$clients/$id"/*/"$uuid"/.minecraft; do
                test -f "$g/../$tag" || exit 83
                test -z "$(owners "$g")" || exit 0
            done
            echo ready
        '''
    deadline = time.monotonic() + (60 if stopped else 240)
    while time.monotonic() < deadline:
        if ui.shell(base + SAVED + OWNERS + check) == "ready":
            return
        time.sleep(1)
    raise AssertionError("Expected both isolated game owners to " + ("exit" if stopped else "start"))


def wait_titles(ui, base, count):
    from ..workspace import pointer_scale
    scale = pointer_scale(ui)
    deadline = time.monotonic() + 90
    sizes = []
    while time.monotonic() < deadline:
        output = ui.shell(base + SAVED + OWNERS + r'''
            for g in "$clients/$id"/*/"$uuid"/.minecraft; do
                test -f "$g/../$tag" || exit 83
                pid=$(owners "$g")
                [[ "$pid" =~ ^[0-9]+$ ]] || continue
                grep -q 'Setting user: ' "$g/logs/latest.log" || continue
                args=$(ps -p "$pid" -o command=) || continue
                case "$args" in *MissingFixtureWorld*|*quickPlaySingleplayer*) exit 84;; esac
                "$HOME/SheepQA/runtime/window-bounds" "$pid" frame || true
            done
        ''')
        frames = [tuple(map(int, row.split())) for row in output.splitlines()]
        sizes = [(w, h) for _, _, w, h in frames]
        if len(set(frames)) == count and all(w > 0 and h > 0 for w, h in sizes):
            words = ui.words()
            for x, y, w, h in frames:
                left, top, right, bottom = (i * scale for i in (x, y, x + w, y + h))
                labels = [s for s, u, v in words if left < u < right and top < v < bottom]
                if not any("singleplayer" in s.casefold() for s in labels):
                    labels = [s for s, _, _ in ui.enlarged_words((left, top, right, bottom))]
                    if not any("singleplayer" in s.casefold() for s in labels):
                        break
            else:
                print("Isolated title screens verified", sizes, flush=True)
                return
        time.sleep(1)
    raise AssertionError(f"Expected {count} independent title screens, last window sizes {sizes}")


def recover_player(ui, ax, base):
    from ..workspace import pointer_scale
    from ..workspace.pane_regression import center, divider, drag, live_frames, wait_frames

    check = base + SAVED + OWNERS
    pair = ui.shell(check + 'owners "$a"; owners "$b"').split()
    if len(pair) != 2 or not all(p.isdigit() for p in pair) or pair[0] == pair[1]:
        raise AssertionError("Expected two tagged game owners")
    ax.get_by_id("palette-command-search").expect_absent()
    initial = live_frames(ui, pair)
    handle = divider(ax, 0).wait_until_visible()
    handle.run("visible", role="AXSlider")
    scale = pointer_scale(ui)
    x, y = center(handle.frame())
    left, right = initial
    if not (left[0] + left[2] <= x < right[0]
            and all(top <= y < top + height for _, top, _, height in initial)):
        raise AssertionError(f"Divider {(x, y)} does not separate the two live game frames {initial}")
    ui.screen.mouseMove(x * scale, y * scale)
    time.sleep(.3)
    drag(ui, (x * scale, y * scale), ((x - 75) * scale, y * scale))
    try:
        wait_frames(ui, pair, lambda frames: frames[0][2] < initial[0][2] - 40 and frames[1][2] > initial[1][2] + 40)
    except AssertionError as error:
        raise AssertionError(f"Divider {(x, y)} moved to {center(handle.frame())} at {scale}x, "
                             f"initial frames {initial}. {error}") from error
    environment_commands(ax)
    ax.get_by_id("palette-environment-restore-layout").click()
    wait_frames(ui, pair, lambda frames: frames == initial)
    print("Restored both original game frames", flush=True)

    # Simulate an abrupt exit only for the second synthetic local client at its title screen.
    ui.shell(check + r'''
        test -f "$b/../$tag" && test ! -L "$b" || exit 93
        test "$(owners "$b")" = "$(cat "$b/qa-owner")" || exit 94
        pid=$(owners "$b")
        [[ "$pid" =~ ^[0-9]+$ && "$pid" != "$(owners "$a")" ]] || exit 95
        /usr/sbin/lsof -a -p "$pid" -t "$b/logs/latest.log" | grep -qx "$pid" || exit 96
        kill -KILL "$pid"
    ''')
    ax.get_by_role("AXButton", name="Second · Running").expect_absent(45)
    ax.get_by_role("AXButton", name="First · Running").wait_until_visible()
    environment_commands(ax)
    ax.get_by_id("palette-environment-restart-crashed").click()
    wait_pair(ui, base)
    wait_titles(ui, base, 2)
    ui.shell(check + r'''
        test -s "$a/qa-owner" && test -s "$b/qa-owner" || exit 97
        test "$(owners "$a")" = "$(cat "$a/qa-owner")" || exit 98
        test "$(owners "$b")" != "$(cat "$b/qa-owner")" || exit 99
        owners "$b" > "$b/qa-owner"
    ''')
    ax.get_by_role("AXButton", name="Second · Running").wait_until_visible()
    environment_commands(ax)
    ax.get_by_id("palette-environment-restart-crashed").expect_absent(0)
    close_environment_commands(ui, ax)
    print("Only the crashed game was replaced", flush=True)


def reopen_player_copy(ui, app, base):
    # Sheep saves the pending two-client tab as two Library panes.
    focus = ui.shell(base + r'''
        session=../workspace-session-v1.json
        test -f "$session" && test ! -L "$session" || exit 87
        read_field() { plutil -extract "$1" raw -o - "$session"; }
        test "$(read_field selected)" = 1
        test "$(read_field tabs.0.root.kind)" = library
        test "$(read_field tabs.1.root.kind)" = split
        for child in first second; do
            test "$(read_field "tabs.1.root.$child.kind")" = library
            test "$(read_field "tabs.1.root.$child.instance")" = WoolSource
        done
        read_field tabs.1.focused
    ''')
    if focus not in ("0", "1"):
        raise AssertionError("Invalid saved player pane selection")
    print("Reopening the interrupted player split as two library panes.", flush=True)
    ui.launch(app)
    ax = ui.ax(app)
    ax.get_by_id("workspace-tab/1").wait_until_visible(45).expect_checked()
    for pane in (1, 2):
        ax.get_by_id(f"pane/{pane}/library", name="Installed instances").wait_until_visible()
        ax.get_by_id(f"pane/{pane}/instance/WoolSource", name="WoolSource").wait_until_actionable()
    ax.get_by_id(f"pane/{1 + int(focus)}/instance/WoolSource", name="WoolSource").click()
    ax.get_by_id("instance-sidebar", name="Selected instance: WoolSource").wait_until_visible()
    manager(ax)
    ax.get_by_id("environment-new").wait_until_visible()
    return ax


def snapshot_quit(ui, app):
    from ..launcher_settings.sorting import preferences

    with (environment_fixture(ui, app, playable=True) as base, library_groups(ui, app, base),
          preferences(ui, app, base) as local):
        ui.shell(local + r'''
            sed -i '' '/^RestoreWorkspace=/d' "$localcfg"
            printf '\nRestoreWorkspace=true\n' >> "$localcfg"
            printf '%s\n' OverrideCommands=true PreLoadCommand=/usr/bin/false >> WoolSource/instance.cfg
            mkdir WoolSource/.minecraft/copy-check
            cd WoolSource/.minecraft/copy-check
            /usr/bin/perl -e '
                use strict;
                for my $dir (1..150) {
                    mkdir $dir or die;
                    for my $index (1..160) {
                        open(my $file, ">", "$dir/entry-$index") or die;
                        print $file "$dir $index" or die;
                        close $file or die;
                    }
                }
            '
        ''', timeout=90)
        print("Opening the source before starting the player copy.", flush=True)
        ax = open_environments(ui, app)
        new_pair(ax)
        source = base + SAVED + OWNERS
        ui.shell(source + r'''
            test ! -e "$clients/$id" && test ! -L "$clients/$id" || exit 1
            mkdir -p "$clients"
            mkdir "$clients/$id"
            touch "$clients/$id/$tag"
            cp "$doc" "WoolSource/doc-$tag"
            cp WoolSource/instance.cfg "WoolSource/source-$tag"
        ''')
        ax.get_by_id("environment-0-launch").click()
        ui.shell(source + r'''
            for i in {1..100}; do
                for stage in "$clients/$id"/*/.snapshot-*; do
                    if test -d "$stage/.minecraft/copy-check" && test ! -L "$stage"; then exit 0; fi
                done
                sleep .05
            done
            exit 84
        ''')
        ui.stop(app, menu=False, timeout=35)
        intact = source + r'''
            cmp -s "$doc" "WoolSource/doc-$tag"
            cmp -s WoolSource/instance.cfg "WoolSource/source-$tag"
            test -f "$clients/$id/$tag" && test ! -L "$clients/$id" || exit 1
            test -z "$(find "$clients/$id" -mindepth 2 -maxdepth 2 -print)"
            test -z "$(find "$clients/$id" -name '.snapshot-*' -print)"
            test ! -e WoolSource/.minecraft/logs/latest.log
            tree=WoolSource/.minecraft/copy-check
            test -d "$tree" && test ! -L "$tree" || exit 86
            cd "$tree"
            test "$(find . -mindepth 1 | wc -l)" -eq 24150
            /usr/bin/perl -e '
                use strict;
                local $/;
                for my $dir (1..150) {
                    die unless -d $dir && !-l $dir;
                    for my $index (1..160) {
                        my $path = "$dir/entry-$index";
                        die unless -f $path && !-l $path && (stat $path)[3] == 1;
                        open(my $file, "<", $path) or die;
                        die unless <$file> eq "$dir $index";
                        close $file or die;
                    }
                }
            '
        '''
        ui.shell(intact, timeout=90)
        print("Quit discarded both pending players and preserved every source entry.", flush=True)
        ax = reopen_player_copy(ui, app, base)
        control(ax, "environment-0-launch", "Launch")
        ax.get_by_id("environment-status").expect_absent()
        ui.stop(app, menu=False)
        ui.shell(intact, timeout=90)
        print("Quit mid-copy left no staged or published players, including after reopening.", flush=True)


def launcher_active(ui):
    from ..workspace.pane_regression import WINDOW_BOUNDS
    return ui.shell(f"{WINDOW_BOUNDS} launcher-active") == "yes"


def add_player(ui, ax, name, *, keep=True, number=3):
    environment_commands(ax)
    ax.get_by_id("palette-environment-add-player").click()
    launch = control(ax, "environment-save", "Launch Player")
    field = ax.get_by_id("environment-player-0-name", name="Player name").wait_until_visible(20)
    if not {"AXTextField", "id"}.issubset(field.inspect()):
        raise AssertionError("Add Player needs an identified, editable player name.")
    field.run("value", value=f"Player {number}", timeout=15)
    # Game windows can retry activation briefly after a Command Palette action.
    time.sleep(.6)
    if not launcher_active(ui):
        raise AssertionError("Closing the palette gave focus back to a game instead of Add Player")
    field.fill(name)
    time.sleep(.5)
    if not launcher_active(ui):
        raise AssertionError("Add Player lost focus during editing")
    field.run("value", value=name)
    switch = ax.get_by_id("environment-player-keep", name="Keep player for future launches")
    if not {"AXCheckBox", "id", "AXPress"}.issubset(switch.wait_until_actionable().inspect()):
        raise AssertionError("Missing accessible player persistence switch")
    switch.expect_checked()
    if not keep:
        switch.click()
        checked(switch, False)
    return launch


def reopen_saved_player(ui, app, ax, base):
    """Keep the new copy, then prove that a cold launch reuses its save and identity."""
    manager(ax)
    mark_launch(ui, base)
    ax.get_by_id("environment-0-launch").click()
    wait_pair(ui, base)
    wait_titles(ui, base, 2)
    add_player(ui, ax, "Saved Third").click()
    ax.get_by_role("AXButton", name="Saved Third · Running").wait_until_visible(120)
    wait_titles(ui, base, 3)
    saved = base + SAVED + OWNERS + r'''
        test "$(get players.2.name)" = 'Saved Third' && test "$(get players.2.instance_uuid)" = "$uuid" || exit 87
        c=$(player_game 2)
        test -f "$c/../$tag" && test ! -L "$c" || exit 88
        identity() { get players.2.id; grep '^uuid=' "$c/../instance.cfg"; }
    '''
    ui.shell(saved + r'''
        identity > "WoolSource/third-$tag"
        mkdir -p "$c/saves"
        printf kept > "$c/saves/$tag"
        cp "$doc" "WoolSource/updated-$tag"
    ''')
    environment_commands(ax)
    ax.get_by_id("palette-environment-stop").click()
    ax.get_by_role("AXButton", name="Continue").click()
    wait_pair(ui, base, stopped=True)
    ax.get_by_id("environment-status").expect_absent(30)
    ui.stop(app, menu=False)
    # A fresh player would exceed the guest's memory limit. All three snapshots
    # have their own overrides and should still be admitted.
    ui.shell(saved + r'''
        memory=$(($(sysctl -n hw.memsize) / 1048576 + 1))
        test "$memory" -le 1048576 || exit 89
        sed -Ei '' '/^(MinMemAlloc|MaxMemAlloc)=/d' WoolSource/instance.cfg
        printf 'MinMemAlloc=%s\nMaxMemAlloc=%s\n' "$memory" "$memory" >> WoolSource/instance.cfg
    ''')
    ax = open_environments(ui, app)
    mark_launch(ui, base)
    ax.get_by_id("environment-0-launch").click()
    wait_pair(ui, base)
    wait_titles(ui, base, 3)
    ax.get_by_role("AXButton", name="Saved Third · Running").wait_until_visible(120)
    ui.shell(saved + r'''
        set -o pipefail
        identity | cmp -s - "WoolSource/third-$tag"
        cmp -s "$doc" "WoolSource/updated-$tag"
        test "$(cat "$c/saves/$tag")" = kept && test -n "$(owners "$c")" || exit 90
        test ! -e "WoolSource/.minecraft/saves/$tag"
    ''')
    # A new player would inherit the source's oversized minimum. Keep the
    # three running players and their definition intact after the rejection.
    add_player(ui, ax, "Too large", number=4).click()
    total = int(ui.shell("echo $(($(sysctl -n hw.memsize) / 1048576))"))
    minimum = total + 1 + 3 * 256
    popup(ax, f"Running and selected games need at least {minimum} MiB of Java memory. "
          f"This computer has {total} MiB. Reduce the minimum memory or start fewer players.", dismiss=True)
    ui.command_key("w")
    ax.get_by_id("environment-save").expect_absent()
    ui.shell(saved + r'''
        cmp -s "$doc" "WoolSource/updated-$tag" || exit 91
        test "$(find "$clients/$id" -mindepth 1 -maxdepth 1 -type d | wc -l)" -eq 4 || exit 92
    ''')
    wait_titles(ui, base, 3)
    environment_commands(ax)
    ax.get_by_id("palette-environment-stop").click()
    ax.get_by_role("AXButton", name="Continue").click()
    wait_pair(ui, base, stopped=True)
    ax.get_by_id("environment-status").expect_absent(30)
    print("Reopened the saved third player with its own memory settings, identity and save.", flush=True)


def restored_player_source(ui, ax, base, roots, identities):
    saved = identities + r'''
        set -o pipefail
        identities | cmp -s - "WoolSource/players-$tag"
        cmp -s "$doc" "WoolSource/definition-$tag"
        test "$(cat "$a/saves/$tag")" = first && test "$(cat "$b/saves/$tag")" = second || exit 85
        test ! -e "WoolSource/.minecraft/saves/$tag" && test ! -e WoolSource/.minecraft/logs/latest.log || exit 86
        records() {
            /usr/bin/shasum -a 256 "$doc" WoolSource/instance.cfg "$a/../instance.cfg" "$b/../instance.cfg" \
                "$a/options.txt" "$b/options.txt" "$a/saves/$tag" "$b/saves/$tag"
        }
    '''
    ui.shell(saved + r'''
        set -C
        records > "WoolSource/before-duplicate-$tag"
    ''' + roots + r'''
        grep -Fxf "$guard/configured-roots" "$prefs" >/dev/null
        test ! -e "$extra" && test ! -L "$extra" || exit 87
        test -d "$guard/held" && test ! -L "$guard/held" && test -f "$guard/held/$prefix" || exit 88
        copy="$guard/held/$prefix-copy"
        mkdir "$copy"
        cp instances/WoolSource/mmc-pack.json "$copy/"
        printf 'InstanceType=OneSix\nname=Wool Duplicate\nuuid=%s\n' \
            "$(printf %s "$uuid" | tr a-f A-F)" > "$copy/instance.cfg"
        mv "$guard/held" "$extra"
    ''')
    manager(ax)
    ax.get_by_id("environment-0-launch").click()
    wait_for_environment(ui, ax, base, "restored duplicate")
    for name in ("First", "Second"):
        failed = ax.get_by_name(f"{name} · Failed · More than one instance has this ID.").wait_until_visible(30)
        if not {"AXGroup", "id"}.issubset(failed.inspect()):
            raise AssertionError("Missing accessible player failure status.")
    wait_pair(ui, base, stopped=True)
    ui.shell(saved + r'''
        records | cmp -s - "WoolSource/before-duplicate-$tag"
    ''' + roots + r'''
        test -f "$extra/$prefix" && test ! -L "$extra/$prefix-copy" || exit 89
        test ! -e "$guard/copy" && test ! -L "$guard/copy" || exit 90
        mv "$extra/$prefix-copy" "$guard/copy"
    ''')
    environment_commands(ax)
    ax.get_by_id("palette-environment-restart-crashed").click()
    wait_pair(ui, base)
    wait_titles(ui, base, 2)
    ui.shell(saved)
    environment_commands(ax)
    ax.get_by_id("palette-environment-stop").click()
    ax.get_by_role("AXButton", name="Continue").click()
    wait_pair(ui, base, stopped=True)
    ax.get_by_id("environment-status").expect_absent(30)
    ui.shell(saved)
    print("Restored secondary rejected duplicate IDs. Retrying reopened both original players and saves.", flush=True)


def pair(ui, app):
    from ..instance_management.creation_root import configured_root

    with (configured_root(ui, app, "woolplayers") as (roots, _),
          environment_fixture(ui, app, playable=True) as base):
        # Avoid a HotSpot 17 C2 compiler crash under Tart during the recovery test.
        ui.shell(base + r'''
            sed -Ei '' '/^(OverrideMemory|MinMemAlloc|MaxMemAlloc)=/d' WoolSource/instance.cfg
            printf '\nOverrideMemory=true\nMinMemAlloc=256\nMaxMemAlloc=1024\n' >> WoolSource/instance.cfg
            printf 'OverrideJavaArgs=true\nJvmArgs=-XX:TieredStopAtLevel=1\nJoinServerOnLaunch=false\nJoinWorldOnLaunch=MissingFixtureWorld\nshortcuts=[]\nlinkedInstances=[]\n' >> WoolSource/instance.cfg
        ''')
        ax = open_environments(ui, app)
        new_pair(ax)
        ui.shell(base + SAVED + 'cp WoolSource/.minecraft/options.txt "WoolSource/original-$tag"')
        ui.shell(roots + r'''
            test -f "$extra/$prefix" && test ! -L "$extra" || exit 83
            test ! -e "$guard/held" && test ! -L "$guard/held" || exit 84
            mv "$extra" "$guard/held"
        ''')
        mark_launch(ui, base)
        ax.get_by_id("environment-0-launch").click()
        wait_for_environment(ui, ax, base, "pair")
        wait_pair(ui, base)
        wait_titles(ui, base, 2)
        for player in ("First", "Second"):
            ax.get_by_role("AXButton", name=f"{player} · Running").wait_until_visible(90)
        ui.shell(base + SAVED + OWNERS + r'''
            test -f "$a/../$tag" && test -f "$b/../$tag" || exit 1
            test ! "$a/options.txt" -ef "$b/options.txt"
            test ! "$a/options.txt" -ef WoolSource/.minecraft/options.txt
            test ! "$b/options.txt" -ef WoolSource/.minecraft/options.txt
            test ! -e WoolSource/.minecraft/logs/latest.log
            cmp -s WoolSource/.minecraft/options.txt "WoolSource/original-$tag"
        ''')
        identities = base + SAVED + OWNERS + r'''
            grep -Fxq 'shortcuts=[]' WoolSource/instance.cfg
            grep -Fxq 'linkedInstances=[]' WoolSource/instance.cfg
            player_id() {
                cfg="$1/../instance.cfg"
                test -f "$cfg" && test ! -L "$cfg" || exit 88
                if grep -Eq '^(shortcuts|linkedInstances)=' "$cfg"; then exit 88; fi
                sed -n 's/^uuid=//p' "$cfg" | tr -d '\r'
            }
            alpha=$(player_id "$a")
            beta=$(player_id "$b")
            [[ "$alpha" =~ ^[a-f0-9]{32}$ && "$beta" =~ ^[a-f0-9]{32}$ ]] || exit 70
            [[ "$alpha" != "$uuid" && "$beta" != "$uuid" && "$alpha" != "$beta" ]] || exit 70
            identities() { printf '%s\n' "$alpha" "$beta"; }
        '''
        ui.shell(identities + r'''
            identities > "WoolSource/players-$tag"
            mkdir -p "$a/saves" "$b/saves"
            printf first > "$a/saves/$tag"
            printf second > "$b/saves/$tag"
        ''')
        environment_commands(ax)
        ax.get_by_id("palette-environment-reconnect-all").expect_absent(0)
        ax.get_by_id("palette-environment-restart-crashed").expect_absent(0)
        ui.shell(base + SAVED + OWNERS + r'''
            owners "$a" > "$a/qa-owner"
            owners "$b" > "$b/qa-owner"
            test -s "$a/qa-owner" && test -s "$b/qa-owner"
        ''')
        close_environment_commands(ui, ax)
        recover_player(ui, ax, base)
        environment_commands(ax)
        ax.get_by_id("palette-environment-restart-all").click()
        ax.get_by_role("AXButton", name="Continue").click()
        wait_pair(ui, base, restarted=True)
        ui.shell(identities + r'''
            identities | cmp -s - "WoolSource/players-$tag"
            test "$(cat "$a/saves/$tag")" = first && test "$(cat "$b/saves/$tag")" = second || exit 1
            test ! -e "WoolSource/.minecraft/saves/$tag"
        ''')
        print("Reopening preserved independent player IDs and save markers without inheriting links.", flush=True)
        wait_titles(ui, base, 2)
        for player in ("First", "Second"):
            ax.get_by_role("AXButton", name=f"{player} · Running").wait_until_visible(90)
        ui.shell(base + SAVED + 'cp "$doc" "WoolSource/definition-$tag"')
        launch = add_player(ui, ax, "Cancelled")
        ui.command_key("w")
        launch.expect_absent()
        ui.shell(base + SAVED + OWNERS + r"""
            cmp -s "$doc" "WoolSource/definition-$tag" || exit 88
            test -d "$clients/$id" && test ! -L "$clients/$id" || exit 89
            test -f "$a/../$tag" && test -f "$b/../$tag" || exit 89
            test "$(find "$clients/$id" -mindepth 1 -maxdepth 1 -type d | wc -l)" -eq 2 || exit 89
        """)
        print("Add Player kept focus, accepted AX input and discarded the closed draft.", flush=True)
        add_player(ui, ax, "Third", keep=False).click()
        ax.get_by_role("AXButton", name="Third · Running").wait_until_visible(120)
        wait_titles(ui, base, 3)
        ui.shell(base + SAVED + r'''
            cmp -s "$doc" "WoolSource/definition-$tag"
        ''')
        environment_commands(ax)
        ax.get_by_id("palette-environment-stop").click()
        ax.get_by_role("AXButton", name="Continue").click()
        wait_pair(ui, base, stopped=True)
        ax.get_by_id("environment-status").expect_absent(30)
        ui.shell(base + SAVED + 'cmp -s WoolSource/.minecraft/options.txt "WoolSource/original-$tag"')
        restored_player_source(ui, ax, base, roots, identities)
        reopen_saved_player(ui, app, ax, base)


def wrapped_players(ui, app):
    from ..workspace.pane_regression import WINDOW_BOUNDS, live_frames, near

    with environment_fixture(ui, app, playable=True) as base:
        ui.shell(base + r'''
            test -f "$envs/$tag" && test ! -s "$envs/$tag" && test ! -L "$envs/$tag" || exit 83
            set -C
            printf 'ledger=%q\n' "$envs/$tag" > WoolSource/nested.sh
            cat >> WoolSource/nested.sh <<'WRAPPER'
set -euC
exec 3<&0
if test "$1" = outer; then
    shift
    test -f "$ledger" && test ! -L "$ledger" || exit 87
    if test -s "$ledger"; then
        previous=$(tail -1 "$ledger" | cut -f2)
        test -f "$previous" || exit 88
    fi
    copy=${PWD%/*}
    player=${copy%/*}
    printf '%s\t%s\n' "${player##*/}" "$SHEEP_PLAYER_READY" >> "$ledger"
    printf '%s\n' "$$" > qa-outer
    /bin/bash "$0" inner "$@" <&3 3<&- &
else
    test "$1" = inner
    shift
    printf '%s\n' "$$" > qa-inner
    "$@" <&3 3<&- &
fi
wait "$!"
WRAPPER
            printf '%s\n' 'OverrideJavaArgs=true' 'JvmArgs=-XX:TieredStopAtLevel=1' \
                'OverrideCommands=true' 'WrapperCommand=/bin/bash ../nested.sh outer' >> WoolSource/instance.cfg
        ''')
        ax = open_environments(ui, app)
        new_pair(ax, third=True)
        mark_launch(ui, base)
        ax.get_by_id("environment-0-launch").click()
        wait_for_environment(ui, ax, base, "wrapped players")
        controls = [ax.get_by_role("AXButton", name=name + " · Running") for name in ("First", "Second", "Third")]
        for control in controls:
            control.wait_until_actionable(180)
        wait_titles(ui, base, 3)
        check = base + SAVED + OWNERS
        owners = ui.shell(check + r'''
            test "$(wc -l < "$envs/$tag" | tr -d ' ')" = 3 || exit 85
            for i in 0 1 2; do
                test "$(sed -n "$((i+1))p" "$envs/$tag" | cut -f1)" = "$(get players.$i.id)" || exit 86
                g=$(player_game "$i")
                test -f "$g/../$tag" || exit 87
                pid=$(owners "$g")
                [[ "$pid" =~ ^[0-9]+$ ]] || exit 88
                test "$(ps -p "$pid" -o ppid= | tr -d ' ')" = "$(cat "$g/qa-inner")" || exit 89
                test "$(ps -p "$pid" -o pgid= | tr -d ' ')" = "$(cat "$g/qa-outer")" || exit 90
                echo "$pid"
            done
        ''').split()
        if len(owners) != 3 or len(set(owners)) != 3 or not all(pid.isdecimal() for pid in owners):
            raise AssertionError("Expected three independent wrapped Java owners.")
        initial = live_frames(ui, owners)
        for active in (2, 0, 1, 2):
            controls[active].click()
            deadline = time.monotonic() + 12
            while ui.shell(f"{WINDOW_BOUNDS} frontmost") != owners[active]:
                if time.monotonic() >= deadline:
                    raise AssertionError("Switching players did not focus the matching Java window.")
                time.sleep(.2)
        wait_titles(ui, base, 3)
        if not all(near(old, current) for old, current in zip(initial, live_frames(ui, owners))):
            raise AssertionError("Switching players displaced an embedded window.")
        environment_commands(ax)
        ax.get_by_id("palette-environment-stop").click()
        ax.get_by_role("AXButton", name="Continue").click()
        wait_pair(ui, base, stopped=True)
        ax.get_by_id("environment-status").expect_absent(30)
        ui.shell(check + r'''
            for i in 0 1 2; do
                g=$(player_game "$i")
                grep -q 'Stopping!' "$g/logs/latest.log"
                for layer in qa-inner qa-outer; do
                    pid=$(cat "$g/$layer")
                    [[ "$pid" =~ ^[1-9][0-9]*$ ]] || exit 91
                    if kill -0 "$pid" 2>/dev/null; then exit 92; fi
                done
            done
            test ! -e WoolSource/.minecraft/logs/latest.log
        ''')
        print("Three wrapped clients launched in order, switched focus and exited with both wrapper layers.", flush=True)


def players(ui, app):
    pair(ui, app)
    wrapped_players(ui, app)


def remote(ui, app):
    """Only target an unbound guest loopback port. Never join a public server."""
    with environment_fixture(ui, app, playable=True) as base:
        ui.shell(base + r'''
            if /usr/sbin/lsof -nP -iTCP:51983 -sTCP:LISTEN -t >/dev/null; then exit 88; fi
        ''')
        ui.shell(base + r'''
            printf '\nJoinServerOnLaunch=true\nJoinServerOnLaunchAddress=127.0.0.1:51983\n' >> WoolSource/instance.cfg
        ''')
        ax = open_environments(ui, app)
        ax.get_by_id("environment-new").click()
        ax.get_by_id("environment-name").fill("Wool QA Remote")
        control(ax, "environment-create", "Create Environment").click()
        ax.get_by_id("pane/0/library").wait_until_visible()
        ax.get_by_id("environment-new").expect_absent()
        manager(ax)
        ax.get_by_id("environment-0-edit").click()
        overview(ax, name="Wool QA Remote")
        ax.get_by_id("environment-overview-quick-play-0", name="Player 1 Server · 127.0.0.1:51983").wait_until_visible()
        ui.key("esc")
        mark_launch(ui, base)
        ax.get_by_id("environment-0-launch").click()
        ax.get_by_id("environment-status", name="Wool QA Remote").wait_until_visible(30)
        command = base + r'''
            set -- "$envs"/*.json
            test "$#" = 1 && test -f "$1" && test ! -L "$1" || exit 1
            doc=$1
            get() { plutil -extract "environment.$1" raw -o - "$doc"; }
            if get server >/dev/null 2>&1 || get auto_connect >/dev/null 2>&1; then exit 87; fi
            id=$(get id)
            player=$(get players.0.id)
            uuid=$(get players.0.instance_uuid)
            [[ "$id" =~ ^[a-f0-9-]{36}$ && "$player" =~ ^[a-f0-9-]{36}$ && "$uuid" =~ ^[0-9a-f]{32}$ ]] || exit 87
            game="$clients/$id/$player/$uuid/.minecraft"
            owner() { /usr/sbin/lsof -a -c java -d cwd -t "$game" 2>/dev/null | sort -u; }
        '''

        def wait_for_connection_attempt(restart):
            deadline = time.monotonic() + 180
            while time.monotonic() < deadline:
                check = command
                if restart:
                    check += 'test -s "$game/qa-owner" || exit 89\n'
                check += r'''
                    test -f "$game/../$tag" || exit 0
                    pid=$(owner)
                    [[ "$pid" =~ ^[0-9]+$ ]] || exit 0
                    if test -s "$game/qa-owner" && test "$(cat "$game/qa-owner")" = "$pid"; then exit 0; fi
                    log="$game/logs/latest.log"
                    test -f "$log" && grep -q 'Setting user: ' "$log" || exit 0
                    /usr/sbin/lsof -a -p "$pid" -t "$log" 2>/dev/null | grep -q . || exit 0
                    if grep -Eq 'Connecting to 127\.0\.0\.1[, :]+51983' "$log"; then echo ready; fi
                '''
                if ui.shell(check) == "ready":
                    return
                time.sleep(1)
            raise AssertionError("No loopback attempt on " + ("restart" if restart else "launch"))

        wait_for_connection_attempt(False)
        ui.shell(command + 'owner > "$game/qa-owner" && test -s "$game/qa-owner"')
        environment_commands(ax)
        ax.get_by_id("palette-environment-reconnect-all").expect_absent(0)
        ax.get_by_id("palette-environment-restart-all").click()
        ax.get_by_role("AXButton", name="Continue").click()
        wait_for_connection_attempt(True)
        environment_commands(ax)
        ax.get_by_id("palette-environment-stop").click()
        ax.get_by_role("AXButton", name="Continue").click()
        ax.get_by_id("environment-status").expect_absent(60)
        ui.shell(command + 'test -z "$(owner)" && test ! -e WoolSource/.minecraft/logs/latest.log')
