# SPDX-License-Identifier: GPL-3.0-only
"""Saved environment definitions and signed-in isolated players."""
from contextlib import contextmanager
import time

from .stop import preserve_workspace
from ..accounts.instance_profile import select_instance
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
        finally:
            if ui.process and ui.process.poll() is None:
                ui.stop(app, menu=False)
            ui.shell(base + r'''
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


@contextmanager
def library_groups(ui, app, base, *, named=False):
    # Keep synthetic targets in view even when the VM has many other QA fixtures.
    groups = base + """
        file=../instgroups.json
        original=WoolSource/groups-$tag
        test ! -L "$file" || exit 82
    """
    ui.shell(groups + """
        if test -f "$file"; then cp -p "$file" "$original"; fi
    """)
    try:
        ui.shell(groups + """
            printf '%s' '{"formatVersion":"1","groups":{"ZOther":{"hidden":false,"instances":[]}}}' > "$file"
            for item in */instance.cfg; do
                [[ "$item" != WoolSource/instance.cfg && -f "$item" ]] || continue
                plutil -insert groups.ZOther.instances.0 -string "${item%/*}" "$file"
            done
        """ + ("""
            plutil -insert groups.WoolGroup -json '{"hidden":false,"instances":["WoolSource"]}' "$file"
        """ if named else ""))
        yield
    finally:
        if ui.process and ui.process.poll() is None:
            ui.stop(app, menu=False)
        ui.shell(groups + """
            if test -f "$original"; then cp -p "$original" "$file"; cmp -s "$file" "$original"
            else rm -f -- "$file"; fi
        """)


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


def overview(ax, *, name="Wool QA", group="Ungrouped", running=False, detailed=False):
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
    area = tuple(value*scale for value in (x, y, x+w, y+h))
    status = "Running" if running else "Stopped"
    ax.get_by_id("environment-nav-overview", name=status).wait_until_visible(3)
    for _ in range(4):
        ax.ui.words()
        if any(status.casefold() in word.casefold() for word, _, _ in ax.ui.enlarged_words(area)):
            break
        time.sleep(.35)
    else:
        raise AssertionError("Wrong Overview status subtitle")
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
            card.wait_until_actionable(45)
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
                ui.screen.mouseMove(*point)
                ui.screen.mousePress(1)
                time.sleep(.08)
                ui.screen.mousePress(1)
            elif activation == "keyboard":
                ui.screen.mouseMove(*point)
                ui.screen.mousePress(1)
                time.sleep(.8)
                ax.get_by_id("environment-status").expect_absent()
                ui.key("enter")
            elif activation == "Overview":
                ax.get_by_id("instance/WoolSource").wait_until_actionable(45)
                card_action(ax, "edit")
                launch = overview(ax)
                editor_x = position_editor(ui, scale)
                launch.click()
            elif activation == "context menu":
                ax.get_by_id("instance/WoolSource").wait_until_actionable(45)
                card_action(ax, "launch")
            else:
                ax.get_by_id("instance/WoolSource").wait_until_actionable(45)
                time.sleep(1)
                card.click()
            ax.get_by_id("environment-status", name="Wool QA").wait_until_visible(30)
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


def new_pair(ax, *, direct=False):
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
    ax.get_by_id("environment-layout-primary-with-sidebar").click()
    page(ax, "Accounts")
    ax.get_by_id("environment-player-0-name").fill("First")
    ax.get_by_id("environment-add-player").click()
    ax.get_by_id("environment-player-1-name").fill("Second")
    create = control(ax, "environment-create", "Create Environment")
    ax.get_by_id("environment-nav-overview").expect_absent(0)
    ax.ui.shell(ax.ui.environment_base + """test -z "$(find "$envs" -name '*.json')" """)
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
            if key in seen or x < left - 1 or x + 95 >= left + width:
                continue
            def sample(a, b):
                return image.getpixel(((x + a)*scale, (y + b)*scale))
            reference = sample(24, 25)
            cells = [sample(a, b) for a, b in ((24, 25), (95, 25), (24, 53), (95, 53), (68, 25))]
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


def close_editor(ui, name, *, keyboard, value="Wool QA Renamed"):
    from io import BytesIO
    from PIL import Image
    from ..workspace import pointer_scale

    scale = pointer_scale(ui)
    if keyboard:
        x, y, _, h = name.frame()
        ui.screen.mouseMove((x + 18) * scale, (y + h//2) * scale)
        time.sleep(.25)
        ui.screen.mousePress(1)
        time.sleep(.3)
        # Tart VNC maps Alt to Command.
        ui.key("alt-w")
        name.expect_absent()
        return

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
        ui.key("alt-right")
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
            ui.key("alt-w")
        elif mode == "native":
            close_editor(ui, name, keyboard=False, value="")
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
                ui.key("alt-w")
                popup(ax, None, dismiss=True)
                name.run("value", value="Wool QA Recovered")
                ui.shell(unchanged)
            finally:
                ui.shell(lock + 'chflags nouchg "$doc"')
            ui.key("alt-w")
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
    with environment_fixture(ui, app) as base:
        ax = open_environments(ui, app)
        new_pair(ax)
        ui.shell(base + SAVED)
        ax.get_by_id("environment-0-edit").click()
        overview(ax, detailed=True)
        page(ax, "General")
        ax.get_by_id("history-back").click()
        overview(ax)
        ax.get_by_id("history-forward").click()
        page(ax, "General", default=True)
        navigation(ax)
        layout_options(ui, ax, base)
        name = ax.get_by_id("environment-name")
        close_editor(ui, name, keyboard=True)
        ax.get_by_id("pane/0/library").wait_until_visible()
        manager(ax)
        ax.get_by_id("environment-0-edit").click()
        overview(ax)
        page(ax, "General")
        name.run("value", value="Wool QA")
        close_editor(ui, name, keyboard=False)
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
        ui.stop(app, menu=False)
        ui.shell(valid)
        ax = open_environments(ui, app)
        ax.get_by_id("environment-0-edit").click()
        overview(ax, detailed=True)
        page(ax, "General")
        ax.get_by_id("environment-layout-primary-with-sidebar").expect_selected()
        page(ax, "Overview")
        overview(ax, detailed=True)
        ui.key("esc")
        ax.get_by_id("environment-0-duplicate").click()
        page(ax, "General", default=True)
        ax.get_by_id("environment-name").run("value", value="Wool QA Copy")
        ui.shell(base + 'set -- "$envs"/*.json; test "$#" = 2')
        ui.key("esc")
        ax.get_by_id("environment-1-delete").click()
        ax.get_by_id("environment-confirm-delete").click()
        ax.get_by_id("environment-1-edit").expect_absent()
        ui.shell(base + SAVED)
        ax.get_by_id("environment-0-delete").click()
        ax.get_by_id("environment-cancel").click()
        ui.shell(base + SAVED)
        ax.get_by_id("environment-0-delete").click()
        ax.get_by_id("environment-confirm-delete").click()
        ax.get_by_id("environment-0-edit").expect_absent()
        ui.shell(base + r'''test -z "$(find "$envs" -name '*.json')" && test -f "WoolSource/$tag"''')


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
    initial = live_frames(ui, pair)
    handle = divider(ax, 0).wait_until_visible()
    scale = pointer_scale(ui)
    x, y = center(handle.frame())
    drag(ui, (x * scale, y * scale), ((x - 75) * scale, y * scale))
    wait_frames(ui, pair, lambda frames: frames[0][2] < initial[0][2] - 40 and frames[1][2] > initial[1][2] + 40)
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
    ui.key("esc")
    print("Only the crashed game was replaced", flush=True)


def pair(ui, app):
    with environment_fixture(ui, app, playable=True) as base:
        # Avoid a HotSpot 17 C2 compiler crash under Tart during the recovery test.
        ui.shell(base + r'''printf '\nOverrideJavaArgs=true\nJvmArgs=-XX:TieredStopAtLevel=1\nJoinServerOnLaunch=false\nJoinWorldOnLaunch=MissingFixtureWorld\n' >> WoolSource/instance.cfg''')
        ax = open_environments(ui, app)
        new_pair(ax)
        ui.shell(base + SAVED + 'cp WoolSource/.minecraft/options.txt "WoolSource/original-$tag"')
        ax.get_by_id("environment-0-launch").click()
        ax.get_by_id("environment-status", name="Wool QA").wait_until_visible(30)
        wait_pair(ui, base)
        wait_titles(ui, base, 2)
        for player in ("First", "Second"):
            ax.get_by_role("AXButton", name=f"{player} · Running").wait_until_visible(90)
        ui.shell(base + SAVED + OWNERS + r'''
            test -f "$a/../$tag" && test -f "$b/../$tag"
            test ! "$a/options.txt" -ef "$b/options.txt"
            test ! "$a/options.txt" -ef WoolSource/.minecraft/options.txt
            test ! "$b/options.txt" -ef WoolSource/.minecraft/options.txt
            test ! -e WoolSource/.minecraft/logs/latest.log
            cmp -s WoolSource/.minecraft/options.txt "WoolSource/original-$tag"
        ''')
        environment_commands(ax)
        ax.get_by_id("palette-environment-reconnect-all").expect_absent(0)
        ax.get_by_id("palette-environment-restart-crashed").expect_absent(0)
        ui.shell(base + SAVED + OWNERS + r'''
            owners "$a" > "$a/qa-owner"
            owners "$b" > "$b/qa-owner"
            test -s "$a/qa-owner" && test -s "$b/qa-owner"
        ''')
        ui.key("esc")
        recover_player(ui, ax, base)
        environment_commands(ax)
        ax.get_by_id("palette-environment-restart-all").click()
        ax.get_by_role("AXButton", name="Continue").click()
        wait_pair(ui, base, restarted=True)
        wait_titles(ui, base, 2)
        for player in ("First", "Second"):
            ax.get_by_role("AXButton", name=f"{player} · Running").wait_until_visible(90)
        environment_commands(ax)
        ui.shell(base + SAVED + 'cp "$doc" "WoolSource/definition-$tag"')
        ax.get_by_id("palette-environment-add-player").click()
        ax.get_by_id("environment-player-0-name").fill("Third")
        ax.get_by_id("environment-save", name="Launch Player").click()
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
        ax.get_by_id("environment-0-launch").click()
        ax.get_by_id("environment-status", name="Wool QA Remote").wait_until_visible(30)
        command = base + r'''
            set -- "$envs"/*.json
            test "$#" = 1 && test -f "$1" && test ! -L "$1"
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
