# SPDX-License-Identifier: GPL-3.0-only
"""Exercise the Library's saved-environment and group actions."""
import time

from .environments import SAVED, OWNERS, card_id, control, leave_editor, environment_fixture, library_groups, new_pair, overview, page
from ..accounts.instance_profile import select_instance
from ..workspace import library_menu, pointer_scale


def rows(ax, menu, actions):
    result = {}
    previous = -1
    for key, label in actions:
        item = ax.get_by_id(f"pane/0/{menu}/{key}", name=label).wait_until_actionable()
        if not {"AXMenuItem", "id", "AXPress"}.issubset(item.inspect()):
            raise AssertionError(f"Missing action semantics for {key}")
        y = item.frame()[1]
        if y <= previous:
            raise AssertionError(f"Unexpected menu order at {key}")
        previous = y
        result[key] = item
    return result


def group_action(ax, action, group="WoolGroup"):
    ax.get_by_role("AXButton", "Group options for " + group).click()
    rows(ax, "group-context-menu", (
        ("add", "Add Instance"), ("add-environment", "Add Environment"),
        ("rename", "Rename Group"), ("remove", "Remove Group"),
    ))[action].click()


def card_action(ax, action, *, index=0, keyboard=False):
    ui = ax.ui
    card = ax.get_by_id(card_id(ax, index)).wait_until_actionable(45)
    info = card.inspect()
    if not {"AXButton", "AXPress", "id"}.issubset(info):
        raise AssertionError("The environment card needs a labeled activation control")
    if "AXShowMenu" not in info and not getattr(ui, "reported_menu_gap", False):
        print("AXShowMenu unavailable in AccessKit macOS. Checking pointer and keyboard menus.", flush=True)
        ui.reported_menu_gap = True
    x, y, width, height = visible_card(ax, card)
    scale = pointer_scale(ui)
    ui.screen.mouseMove((x + width//2)*scale, (y + height//2)*scale)
    time.sleep(.2)
    ui.screen.mousePress(1 if keyboard else 3)
    if keyboard:
        time.sleep(.6)
        ui.key("shift-f10")
    actions = rows(ax, "environment-menu", (
        ("launch", "Launch"), ("edit", "Edit Environment"), ("rename", "Rename"),
        ("duplicate", "Duplicate"), ("export", "Export"), ("delete", "Delete"),
    ))
    if action:
        actions[action].click()
    else:
        ui.key("esc")
    actions["launch"].expect_absent()


def rename(ax, *, cancel):
    card_action(ax, "rename", keyboard=cancel)
    key, label, value = "environment-rename", "Environment name", "Wool QA"
    dialog = ax.get_by_id(key + "-dialog").wait_until_visible()
    name = ax.get_by_id(key, name=label)
    name.run("value", value=value)
    name.fill("")
    submit = ax.get_by_id(key + "-confirm", name="Rename")
    submit.expect_disabled()
    name.fill("Wool QA Edited")
    submit.wait_until_actionable()
    if cancel:
        ax.get_by_id(key + "-cancel", name="Cancel").click()
    else:
        submit.click()
    dialog.expect_absent()


def visible_card(ax, card):
    ui = ax.ui
    scale = pointer_scale(ui)
    left, top, w, h = ax.get_by_id("pane/0/library").frame()
    downward = 5
    for _ in range(10):
        x, y, width, height = card.frame()
        if top <= y and y+height <= top+h:
            return x, y, width, height
        ui.screen.mouseMove((left+w//2)*scale, (top+h//2)*scale)
        direction = downward if y + height > top + h else 9 - downward
        ui.screen.mousePress(direction)
        time.sleep(.3)
        moved = y - card.frame()[1]
        if not moved or (moved > 0) != (direction == downward):
            downward = 9 - downward
    raise RuntimeError(f"Card {card.frame()} outside Library {(left, top, w, h)}")


def workflow_icon(ax, card):
    from io import BytesIO
    from PIL import Image

    ui = ax.ui
    scale = pointer_scale(ui)
    x, y, width, _ = visible_card(ax, card)
    # Library uses eight-point padding, square artwork and a four-point title gap.
    top = y + 8 + min(width-16, 120) + 4
    ui.screen.mouseMove(2, 2)
    time.sleep(.5)
    ui.words()
    with Image.open(BytesIO(ui.frame)) as frame:
        row = frame.crop(((x+8)*scale, top*scale, (x+75)*scale, (top+18)*scale)).convert("L")
    bg = row.getpixel((0, 0))
    mask = row.point(lambda value: 255 if abs(value-bg) > 18 else 0)
    icon = mask.crop((0, 0, 15*scale, row.height)).getbbox()
    title = mask.crop((17*scale, 0, row.width, row.height)).getbbox()
    if not icon or not title or not 9*scale <= icon[2]-icon[0] <= 15*scale:
        raise AssertionError(f"Expected workflow marker before title, got {icon}, {title}, card {card.frame()}")
    print("Environment marker width in points", (icon[2]-icon[0])/scale, flush=True)


def move_card(ui, card, destination):
    from ..workspace.pane_regression import drag

    scale = pointer_scale(ui)

    def center(target):
        x, y, w, h = target.wait_until_visible().frame()
        return (x+w//2)*scale, (y+h//2)*scale

    drag(ui, center(card), center(destination))


def exercise(ui, app):
    with environment_fixture(ui, app) as base, library_groups(ui, app, base, named=True):
        mixed(ui, app, base)


def failed_group_save(ui, app):
    """A failed environment write must not publish an empty group or an orphaned card."""
    with environment_fixture(ui, app) as base, library_groups(ui, app, base):
        ax = select_instance(ui, app)
        library_menu(ax, "new-environment", "New Environment")
        submit = new_pair(ax, direct=True, create_group=True, submit=False)
        guard = base + r'''
            test -d "$envs" && test ! -L "$envs" && test -f "$envs/$tag" || exit 85
            test -f ../instgroups.json && test ! -L ../instgroups.json || exit 86
            old=WoolSource/previous-groups
            mode=WoolSource/previous-access
        '''
        ui.shell(guard + r'''
            test ! -e "$old" && test ! -L "$old" && test ! -e "$mode" && test ! -L "$mode" || exit 1
            cp ../instgroups.json "$old"
            stat -f %Lp "$envs" > "$mode"
        ''')
        unchanged = guard + r'''
            cmp -s ../instgroups.json "$old" || exit 87
            test -z "$(find "$envs" -name '*.json')" || exit 88
        '''
        try:
            ui.shell(guard + 'chmod a-w "$envs" && test ! -w "$envs"')
            submit.click()
            dialog = ax.get_by_id("environment-error-dialog", name="Environment error").wait_until_visible(25)
            error = ax.within("environment-error-dialog")
            if "AXGroup" not in error.get_by_id("environment-error").inspect():
                raise AssertionError("A failed definition write must expose its error")
            ui.shell(unchanged)
            control(error, "environment-error-close", "Dismiss status").click()
            dialog.expect_absent()
            submit.wait_until_actionable()
        finally:
            ui.shell(guard + r'''
                test -f "$mode" && test ! -L "$mode" && grep -Eq '^[0-7]{3,4}$' "$mode" || exit 89
                chmod "$(cat "$mode")" "$envs"
                test "$(stat -f %Lp "$envs")" = "$(cat "$mode")" || exit 90
            ''')
        control(ax, "environment-create-cancel", "Cancel").click()
        ax.get_by_id("environment-new").wait_until_actionable()
        ui.key("alt-w")
        ax.get_by_id("pane/0/library").wait_until_visible()
        for restart in (False, True):
            if restart:
                ui.launch(app)
                ax.get_by_id("instance/WoolSource").wait_until_visible(45)
            ax.get_by_id("pane/0/group/WoolHill").expect_absent()
            ax.get_by_name("Launch Wool QA").expect_absent()
            ui.stop(app, menu=False)
            ui.shell(unchanged)


def new_groups(ui, app):
    with environment_fixture(ui, app) as base, library_groups(ui, app, base):
        ax = select_instance(ui, app)
        library_menu(ax, "new-environment", "New Environment")
        new_pair(ax, direct=True, create_group=True)
        first = ax.get_by_id("pane/0/group/WoolHill", name="WoolHill")
        second = ax.get_by_id("pane/0/group/WoolVale", name="WoolVale")
        card = control(ax, card_id(ax), "Launch Wool QA")
        first.wait_until_actionable()
        second.expect_absent()
        initial = base + SAVED + r'''
            test "$(plutil -extract groups.WoolHill.instances json -o - ../instgroups.json)" = '[]'
            test "$(plutil -extract groups.ZOther.instances json -o - ../instgroups.json)" != '[]'
        '''
        ui.shell(initial + 'test "$(get group)" = WoolHill')
        card_action(ax, "edit")
        overview(ax)
        control(ax, "environment-group", "Group").click()
        ax.get_by_role("AXRadioButton", "WoolHill").expect_checked()
        control(ax, "environment-group-new", "New Group…").click()
        ax.get_by_id("environment-new-group-name").fill("WoolVale")
        control(ax, "environment-new-group-create", "Create").click()
        control(ax, "environment-group", "Group").click()
        ax.get_by_role("AXRadioButton", "WoolVale").expect_checked()
        ui.key("esc")
        leave_editor(ax)
        saved = initial + r'''
            test "$(get group)" = WoolVale
            test "$(plutil -extract groups.WoolVale.instances json -o - ../instgroups.json)" = '[]'
        '''
        ui.shell(saved)
        ui.stop(app, menu=False)
        ui.launch(app)
        first.wait_until_actionable(45)
        second.wait_until_actionable()
        card.wait_until_visible()
        first.click()
        card.wait_until_visible()
        second.click()
        card.expect_absent()
        ax.get_by_id("instance/WoolSource").wait_until_visible()
        second.click()
        card.wait_until_visible()
        ui.stop(app, menu=False)
        ui.shell(saved)
        ui.launch(app)
        ax.get_by_id("instance/WoolSource").wait_until_actionable(45)
        card.wait_until_actionable(45)
        card_action(ax, "edit")
        overview(ax, group="WoolVale")
        control(ax, "environment-group", "Group").click()
        hill = ax.get_by_role("AXRadioButton", "WoolHill").wait_until_actionable()
        ui.shell(saved + r'''
            plutil -replace environment.players.0.name -string "Wool External" "$doc"
            plutil -convert json "$doc"
            test "$(get players.0.name)" = 'Wool External'
            cp "$doc" "WoolSource/external-$tag"
        ''')
        hill.click()
        error = ax.within("environment-error-dialog")
        error.get_by_id("environment-error", name="The environment changed on disk. Reopen it and try again.").wait_until_visible()
        control(error, "environment-error-close", "Dismiss status").click()
        protected = base + r'''
            set -- "$envs"/*.json
            test "$#" = 1 && test -f "$1" && test ! -L "$1" || exit 80
            cmp -s "$1" "WoolSource/external-$tag"
            test "$(plutil -extract environment.group raw -o - "$1")" = WoolVale
            test "$(plutil -extract environment.players.0.name raw -o - "$1")" = 'Wool External'
        '''
        ui.shell(protected)
        page(ax, "General")
        field = ax.get_by_id("environment-name")
        field.fill("Wool QA Stale")
        error.get_by_id("environment-error", name="The environment changed on disk. Reopen it and try again.").wait_until_visible()
        control(error, "environment-error-close", "Dismiss status").click()
        ui.shell(protected)
        field.fill("Wool QA")
        time.sleep(.6)
        ax.get_by_id("environment-error-dialog").expect_absent()
        leave_editor(ax)
        ui.stop(app, menu=False)
        ui.launch(app)
        ax.get_by_id("instance/WoolSource").wait_until_actionable(45)
        card.wait_until_actionable(45)
        ui.stop(app, menu=False)
        ui.shell(protected)


def mixed(ui, app, base):
    ax = select_instance(ui, app)
    group_action(ax, "add-environment")
    new_pair(ax, direct=True)
    card = control(ax, card_id(ax), "Launch Wool QA")
    ui.shell(base + SAVED + 'test "$(get group)" = WoolGroup')
    header = ax.get_by_id("pane/0/group/WoolGroup")
    source = ax.get_by_id("instance/WoolSource")
    workflow_icon(ax, card)
    header.click()
    source.expect_absent()
    card.expect_absent()
    header.click()
    move_card(ui, card, ax.get_by_id("pane/0/group/"))
    ungrouped = 'test -z "$(get group 2>/dev/null || true)"'
    ui.shell(base + SAVED + ungrouped)
    move_card(ui, card, header)
    ui.shell(base + SAVED + 'test "$(get group)" = WoolGroup')
    group_action(ax, "rename")
    ax.get_by_id("rename-group-cancel", name="Cancel").wait_until_actionable()
    ui.key("esc")
    ax.get_by_id("rename-group-dialog").expect_absent()
    ui.shell(base + SAVED + 'test "$(get group)" = WoolGroup')
    from ..instance_management.groups import unchanged_rename
    group_action(ax, "rename")
    unchanged_rename(ui, ax, base + SAVED, environment=True)
    group_action(ax, "rename")
    name = ax.get_by_id("rename-group-name", name="Group name")
    name.run("value", value="WoolGroup")
    name.fill("meadow")
    ax.get_by_id("rename-group-submit", name="Rename Group").wait_until_actionable()
    ui.key("enter")
    ax.get_by_id("rename-group-dialog").expect_absent(25)
    renamed = ax.get_by_id("pane/0/group/meadow").wait_until_visible()
    ui.shell(base + SAVED + 'test "$(get group)" = meadow')
    card_action(ax, None)
    ui.shell(base + SAVED + 'test ! -e "$clients/$(get id)"')
    card_action(ax, "edit")
    overview(ax, group="meadow", detailed=True)
    page(ax, "General")
    ax.get_by_id("environment-name").run("value", value="Wool QA")
    leave_editor(ax)
    card.wait_until_visible()
    rename(ax, cancel=True)
    ui.shell(base + SAVED + 'cp "$doc" "WoolSource/original-$tag"')
    card_action(ax, "edit")
    overview(ax)
    page(ax, "General")
    ui.key("alt-`")  # Tart maps Alt to Command. Cycle between Sheep windows.
    card.wait_until_actionable()
    rename(ax, cancel=False)
    edited = ax.get_by_id(card_id(ax), name="Launch Wool QA Edited").wait_until_visible()
    ui.key("alt-`")
    ax.get_by_id("environment-name").run("value", value="Wool QA Edited")
    leave_editor(ax)
    edited.wait_until_actionable()
    print("Open editor reflected card rename", flush=True)
    saved = base + SAVED.replace("'Wool QA'", "'Wool QA Edited'") + r"""
        test "$(get id)" = "$(plutil -extract environment.id raw -o - "WoolSource/original-$tag")"
        test "$(get group)" = meadow
    """
    ui.stop(app, menu=False)
    ui.shell(saved)
    ui.launch(app)
    renamed.wait_until_visible(45)
    edited.wait_until_actionable()
    group_action(ax, "remove", "meadow")
    ax.get_by_id("remove-group-submit", name="Remove Group").wait_until_actionable().click()
    ax.get_by_id("remove-group-dialog").expect_absent(25)
    renamed.expect_absent()
    source.wait_until_visible()
    edited.wait_until_visible()
    saved = saved.replace('test "$(get group)" = meadow', ungrouped)
    ui.shell(saved)
    card_action(ax, "duplicate")
    copy = ax.get_by_id(card_id(ax, 1), name="Launch Wool QA Edited Copy").wait_until_visible()
    pair = base + r"""
        set -- "$envs"/*.json
        test "$#" = 2 || exit 83
        get() { plutil -extract "environment.$1" raw -o - "$doc"; }
        doc="WoolSource/original-$tag"
        original=$(get id)
        for doc in "$@"; do
            if test "$(get id)" = "$original"; then
                test "$(get name)" = "Wool QA Edited"
            else
                test "$(get name)" = "Wool QA Edited Copy"
                copy=$doc
            fi
        done
        doc="$copy"
        test "$(get layout)" = primary-with-sidebar
        test "$(get players.0.name)" = First && test "$(get players.1.name)" = Second
        ids() { get id; get players.0.id; get players.1.id; }
        test "$( { ids; doc="WoolSource/original-$tag"; ids; } | sort -u | wc -l)" -eq 6
    """
    ui.shell(pair)
    card_action(ax, "delete", index=1)
    dialog = ax.get_by_id("environment-delete-dialog", name="Delete Environment").wait_until_visible()
    ax.get_by_id("environment-delete-cancel", name="Cancel").click()
    dialog.expect_absent()
    copy.wait_until_visible()
    ui.shell(pair)
    card_action(ax, "delete", index=1)
    ax.get_by_id("environment-delete-confirm", name="Delete").click()
    copy.expect_absent()
    ui.shell(saved)
    # Keep the sentinel path after deletion, when the definition no longer exists.
    marker = saved + OWNERS + r"""
        test ! -e "$clients/$id" && test ! -L "$clients/$id" && test ! -L "$clients" || exit 89
        mkdir -p "$a"
        touch "$a/$tag"
        printf '%s' "$id" > "WoolSource/id-$tag"
    """
    ui.shell(marker)
    retained = base + r"""
        id=$(cat "WoolSource/id-$tag")
        [[ "$id" =~ ^[a-f0-9-]{36}$ && ! -L "$clients/$id" ]] || exit 90
        test -n "$(find "$clients/$id" -type f -name "$tag")" || exit 91
    """
    try:
        card_action(ax, "edit")
        overview(ax, name="Wool QA Edited")
        page(ax, "General")
        ui.key("alt-`")
        edited.wait_until_actionable()
        card_action(ax, "delete")
        ax.get_by_id("environment-delete-confirm", name="Delete").click()
        edited.expect_absent()
        ui.key("alt-`")
        ax.get_by_id("environment-new").wait_until_visible()
        ax.get_by_id("environment-name").expect_absent()
        print("Open editor cleared deleted environment", flush=True)
        ui.stop(app, menu=False)
        ui.shell(retained + 'test -z "$(find "$envs" -name \'*.json\')"')
    finally:
        ui.shell(retained + 'rm -rf -- "$clients/$id"')


def file_guards(ui, app):
    from .environments import open_environments, popup

    changed = "The environment changed on disk. Reopen it and try again."

    def alert(key):
        message = ax.get_by_id(key, name=changed).wait_until_visible(25)
        if not {"id", "AXGroup"}.issubset(message.inspect()):
            raise AssertionError("The stale environment error needs an accessible alert")

    with environment_fixture(ui, app) as base, library_groups(ui, app, base):
        ui.shell(base + r"""
            plutil -insert groups.WoolCheck -json '{"hidden":false,"instances":[]}' ../instgroups.json
        """)
        ax = open_environments(ui, app)
        new_pair(ax)
        guard = base + SAVED + r"""
            test -f "$envs/$tag" && test ! -L "$envs" || exit 83
            test -z "$(get group 2>/dev/null || true)"
            test ! -e "$clients/$(get id)"
            signature() {
                stat -f '%d %i' "$doc"
                /usr/bin/shasum -a 256 < "$doc"
            }
            record="WoolSource/reviewed-$tag"
        """
        replacement = guard + r"""
            temp="$envs/.replacement-$tag"
            test ! -e "$temp" && test ! -L "$temp" || exit 81
            cp "$doc" "$temp"
            mv "$temp" "$doc"
            signature > "$record"
        """
        intact = guard + 'signature | cmp -s - "$record"'
        ui.shell(guard + 'signature > "$record"')
        remove = control(ax, "environment-0-delete", "Delete")
        remove.click()
        control(ax, "environment-cancel", "Cancel").click()
        ax.get_by_id("environment-confirm-delete").expect_absent()
        ui.shell(intact)
        remove.click()
        confirm = control(ax, "environment-confirm-delete", "Delete")
        ui.shell(replacement)
        confirm.click()
        popup(ax, changed, dismiss=True)
        remove.wait_until_actionable()
        ui.shell(intact)
        print("Environment manager refused a replacement with identical contents", flush=True)

        ui.key("alt-w")
        control(ax, card_id(ax), "Launch Wool QA")
        for action, label in (("rename", "Rename"), ("delete", "Delete")):
            card_action(ax, action)
            key = "environment-" + action
            dialog = ax.get_by_id(key + "-dialog").wait_until_visible()
            if action == "rename":
                ax.get_by_id(key, name="Environment name").fill("Wool QA Stale")
            confirm = control(ax, key + "-confirm", label)
            ui.shell(replacement)
            confirm.click()
            alert(key + "-error")
            ui.shell(intact)
            control(ax, key + "-cancel", "Cancel").click()
            dialog.expect_absent()
            control(ax, card_id(ax), "Launch Wool QA")
        print("Library rename and delete preserved externally replaced definitions", flush=True)

        group_action(ax, "remove", "WoolCheck")
        submit = control(ax, "remove-group-submit", "Remove Group")
        ui.shell(guard + r"""
            cp ../instgroups.json "WoolSource/check-group-$tag"
            plutil -insert environment.group -string WoolCheck "$doc"
            plutil -convert json "$doc"
            signature > "$record"
        """)
        submit.click()
        alert("remove-group-error")
        control(ax, "remove-group-cancel", "Cancel").click()
        ax.get_by_id("remove-group-dialog").expect_absent()
        retained = intact.replace('test -z "$(get group 2>/dev/null || true)"', 'test "$(get group)" = WoolCheck') + r"""
            cmp -s ../instgroups.json "WoolSource/check-group-$tag"
        """
        ui.shell(retained)
        ui.stop(app, menu=False)
        ui.launch(app)
        ax.get_by_id("instance/WoolSource").wait_until_actionable(45)
        control(ax, card_id(ax), "Launch Wool QA")
        group = ax.get_by_id("pane/0/group/WoolCheck", name="WoolCheck").wait_until_actionable()
        group.click()
        ax.get_by_id(card_id(ax)).expect_absent()
        group.click()
        control(ax, card_id(ax), "Launch Wool QA")
        ui.stop(app, menu=False)
        ui.shell(retained)
        print("A new group member prevented removal and both files survived restart", flush=True)


def export_guard(ui, app):
    from uuid import uuid4
    from ax import AXError
    from .environments import launcher_active, open_environments, popup

    def visible(item):
        try:
            item.wait_until_visible(1)
            return True
        except AXError as error:
            if error.reason != "missing":
                raise
            return False

    with environment_fixture(ui, app) as base:
        ax = open_environments(ui, app)
        new_pair(ax)
        guard = base + SAVED + r"""
            test -f "$envs/$tag" && test ! -L "$envs" || exit 83
            saved="$(dirname "$envs")/Wool QA.json"
            test ! -e "$saved" && test ! -L "$saved" || exit 84
            record="WoolSource/export-$tag"
            signature() {
                stat -f '%d %i' "$doc"
                /usr/bin/shasum -a 256 < "$doc"
            }
        """
        intact = guard + 'signature | cmp -s - "$record"'
        alias = "/private/tmp/sheepenv" + uuid4().hex[:12]
        guarded = guard + f'\nalias_path="{alias}"\n'
        ui.shell(guarded + r"""
            test ! -e "$alias_path" && test ! -L "$alias_path" || exit 85
            test ! -e "$envs/Wool QA.json" && test ! -L "$envs/Wool QA.json" || exit 86
            signature > "$record"
            ln -s "$envs" "$alias_path"
            test "$envs" -ef "$alias_path"
        """)
        try:
            control(ax, "environment-0-export", "Export").click()
            save = ax.get_by_role("AXButton", name="Save").wait_until_actionable(20)

            def roles():
                tree = [row.split(",")[1] for row in ax.tree() if "," in row]
                return tuple(tree.count(role) for role in ("AXSheet", "AXTextField", "AXComboBox", "AXButton"))

            def chooser():
                if not launcher_active(ui):
                    raise AssertionError("The native panel lost focus")
                words = [word.casefold().strip() for word, _, _ in ui.words() + ui.enlarged_words()]
                fixed = ("go", "folder", "cancel", "save", "replace", "environments")
                present = {key for key in fixed if key in words}
                picker = roles()
                print("Native panel roles", picker, "controls", sorted(present), flush=True)
                return picker, present

            def original_filename():
                return any(visible(ax.get_by_role("AXTextField", name=label))
                           for label in ("Wool QA.json", "Wool QA"))

            before, initial_labels = chooser()
            if not original_filename():
                ui.key("esc")
                raise AssertionError("Could not confirm the initial Save As filename")
            ui.command_key("shift-g")
            time.sleep(.6)
            current, labels = chooser()
            if current == before and not ({"go", "folder"} & (labels - initial_labels)):
                ui.key("esc")
                raise AssertionError("Could not confirm that Go to Folder opened")
            ui.command_key("a")
            ui.type(alias + "/")
            time.sleep(1)
            if not launcher_active(ui):
                raise AssertionError("The native panel lost focus")
            path_in_panel = visible(ax.get_by_name(alias + "/"))
            rendered_path = any("sheepenv" in word.casefold() for word, _, _ in ui.words() + ui.enlarged_words())
            if not (path_in_panel or rendered_path):
                ui.key("esc")
                raise AssertionError("Could not identify the synthetic path in Go to Folder")
            print("Verified Go to Folder path by", "AX" if path_in_panel else "panel appearance", flush=True)
            ui.key("enter")
            time.sleep(.8)
            save.wait_until_actionable(10)
            if not launcher_active(ui) or not original_filename():
                ui.key("esc")
                raise AssertionError("Go to Folder changed the original Save As filename")
            save.click()
            save.expect_absent()
            popup(ax, "Choose a folder outside the saved environments.", dismiss=True)
            ui.shell(intact + r"""
                test ! -e "$envs/Wool QA.json" && test ! -L "$envs/Wool QA.json" || exit 1
                test "$(find "$envs" -mindepth 1 -maxdepth 1 -name '*.json' | wc -l)" -eq 1
            """)
            print("Native Save panel used Go to Folder. A live folder alias was rejected.", flush=True)
        finally:
            ui.shell(base + f'\nalias_path="{alias}"\n' + r"""
                test -L "$alias_path" && test "$(readlink "$alias_path")" = "$envs" || exit 87
                unlink "$alias_path"
            """)
