# SPDX-License-Identifier: GPL-3.0-only
"""Exercise the Library's saved-environment and group actions."""
import time

from .environments import SAVED, OWNERS, card_id, control, leave_editor, environment_fixture, library_groups, new_pair, overview, page
from ..accounts.instance_profile import select_instance
from ..workspace import pointer_scale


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
        ("add", "Add Instance…"), ("add-environment", "Add Environment…"),
        ("rename", "Rename Group…"), ("remove", "Remove Group…"),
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
    for _ in range(10):
        x, y, width, height = card.frame()
        if top <= y and y+height <= top+h:
            return x, y, width, height
        ui.screen.mouseMove((left+w//2)*scale, (top+h//2)*scale)
        ui.screen.mousePress(5 if y+height > top+h else 4)
        time.sleep(.3)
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


def mixed(ui, app, base):
    from ..instance_management.groups import enter_name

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
    ax.get_by_id("close-dialog").wait_until_visible()
    ui.key("esc")
    ui.shell(base + SAVED + 'test "$(get group)" = WoolGroup')
    group_action(ax, "rename")
    enter_name(ui, ax, "Group name")
    ui.key("enter")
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
    ax.get_by_id("confirm-dialog").wait_until_visible()
    ui.key("enter")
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
