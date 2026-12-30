# SPDX-License-Identifier: GPL-3.0-only
"""Exercise group operations with two isolated members and a restored group file."""
from functools import partial
import subprocess
import time

from ax import AXError
from . import group_icon
from ..engine import held_engine
from ..workspace import enable_sidebar_actions, library_menu


ACTIONS = {
    "edit": "Reveal the More button on title hover and keyboard focus and dismiss its menu",
    "display": "Check flat and grouped libraries and isolate members by folding each section",
    "create": "Create a group from the selected instance and verify its member",
    "assign": "Move the tagged card into an existing group with the picker",
    "unassign": "Remove membership without removing the instance",
    "drag": "Check the floating icon and title beside the pointer, then drop and verify membership after restart",
    "collapse": "Remember both folded and expanded states on restart",
    "rename": "Cancel, reject duplicates and rename a folded group, preserving members, icon and fold state",
    "remove": "Cancel and confirm deletion of a folded group and reuse its name without hiding members",
    "create_instance": "Open creation from the group, check the selected group and cancel",
    "empty": "Create an empty group and verify it after restart",
}


def cases(scenario):
    yield scenario("instance_management.group_migration", "Migrate primary legacy groups once and preserve edits",
                   migration, manages_app=True)
    yield scenario("instance_management.group_recovery", "Load valid members and preserve damaged group files on edit",
                   recovery, manages_app=True)
    for key, description in ACTIONS.items():
        yield scenario("instance_management.group_" + key, description,
                       partial(exercise, action=key), manages_app=True)


def reject_new_group(ax):
    library_menu(ax, "new-group", "New Group")
    dialog = ax.within("new-group-dialog")
    dialog.get_by_id("new-group-name").fill("WoolAttempt")
    submit = dialog.get_by_id("new-group-submit").wait_until_actionable()
    submit.click()
    dialog.get_by_id("new-group-error", name="Invalid instance group file.").wait_until_visible()
    submit.wait_until_actionable()
    dialog.get_by_id("new-group-cancel", name="Cancel").click()
    ax.get_by_id("new-group-dialog").expect_absent()
    ax.get_by_id("pane/0/group/WoolAttempt").expect_absent()


def migration(ui, app):
    from ..instance_content.world_refresh import guest_check
    from .creation_root import isolated_roots

    with isolated_roots(ui, app, empty_groups=True) as (base, _):
        base += r'''
            current=instgroups.json
            legacy="$first/$current"
            second="$other/$current"
            for folder in "$first" "$other"; do
                [[ -d "$folder" && ! -L "$folder" ]] || exit 85
            done
            unchanged() {
                [[ -f "$1" && ! -L "$1" ]] || return 86
                stat -f '%d:%i' "$1" | cmp -s - "$label/$2-id" || return 87
                cmp -s "$1" "$label/$2"
            }
            remember() {
                cp -p "$1" "$label/$2"
                stat -f '%d:%i' "$1" > "$label/$2-id"
            }
        '''
        absent = '[[ ! -e "$current" && ! -L "$current" ]] || exit 88\n'
        guest_check(ui, base + absent + r'''
            set -C
            printf '%s\n' '{"formatVersion":1,"groups":{"WoolSecondary":{"instances":["Shared"]}}}' > "$second"
            remember "$second" other-file
        ''', "Could not isolate the secondary group file")
        base += 'unchanged "$second" other-file\n'

        def open_library(*, grouped):
            ui.launch(app)
            ax = ui.ax(app)
            home = ax.get_by_id("instance/Home", name="Home").wait_until_actionable(45)
            shared = ax.get_by_id("instance/Shared", name="First").wait_until_actionable()
            ax.get_by_id("pane/0/group/WoolSecondary").expect_absent()
            ax.get_by_id("pane/0/group/WoolBroken").expect_absent()
            group = ax.get_by_id("pane/0/group/WoolLegacy", name="WoolLegacy")
            if grouped:
                group.click()
                home.expect_absent()
                shared.wait_until_visible()
                group.click()
                home.wait_until_visible()
            else:
                group.expect_absent()
            return ax

        def add_group(ax):
            library_menu(ax, "new-group", "New Group")
            ax.get_by_id("new-group-name").fill("WoolAdded")
            submit_group(ui, ax, "new-group")
            ax.get_by_id("pane/0/group/WoolAdded", name="WoolAdded").wait_until_visible()

        ax = open_library(grouped=False)
        guest_check(ui, base + absent + r'''
            set -C
            printf '%s\n' '{"formatVersion":1,"groups":{"WoolLate":{"instances":["Home"]}}}' > "$legacy"
            remember "$legacy" late
        ''', "A secondary root supplied groups or the late fixture failed")
        add_group(ax)
        ui.stop(app, menu=False)
        guest_check(ui, base + r'''
            unchanged "$legacy" late
            [[ -f "$current" && ! -L "$current" && ! "$current" -ef "$legacy" ]] || exit 89
            test "$(plutil -extract groups.WoolLate.instances.0 raw "$current")" = Home
            test "$(plutil -extract groups.WoolAdded.instances json -o - "$current")" = '[]'
            mv -n "$current" "$label/late-result"
            mv -n "$legacy" "$label/late-source"
            [[ ! -e "$current" && ! -L "$current" ]] || exit 88
            set -C
            printf '%s\n' '{"formatVersion":1,"groups":{"WoolLegacy":{"instances":["Home"]},"WoolBroken":{}}}' > "$legacy"
            remember "$legacy" mixed
        ''', "The first group edit lost a legacy source added after startup")
        reject_new_group(open_library(grouped=True))
        ui.stop(app, menu=False)
        guest_check(ui, base + absent + r'''
            unchanged "$legacy" mixed
            printf '%s\n' '{"formatVersion":"1","groups":{"WoolLegacy":{"instances":["Home"],"icon":"grass","hidden":false,"extra":19}},"ungrouped":{"hidden":false}}' > "$legacy"
            remember "$legacy" original
        ''', "An edit replaced damaged legacy groups or wrote a new file")
        base += 'unchanged "$legacy" original\n'
        ax = open_library(grouped=True)
        guest_check(ui, base + r'''
            [[ -f "$current" && ! -L "$current" && ! "$current" -ef "$legacy" ]] || exit 89
            cmp -s "$current" "$legacy"
        ''', "Migration did not create a separate identical group file")
        add_group(ax)
        ui.stop(app, menu=False)
        guest_check(ui, base + r'''
            [[ -f "$current" && ! -L "$current" ]] || exit 90
            test "$(plutil -extract groups.WoolLegacy.instances.0 raw "$current")" = Home
            test "$(plutil -extract groups.WoolLegacy.icon raw "$current")" = grass
            test "$(plutil -extract groups.WoolLegacy.extra raw "$current")" = 19
            test "$(plutil -extract groups.WoolAdded.instances json -o - "$current")" = '[]'
            remember "$current" edited
        ''', "The group edit lost legacy membership or metadata")
        ax = open_library(grouped=True)
        ax.get_by_id("pane/0/group/WoolAdded", name="WoolAdded").wait_until_visible()
        ui.stop(app, menu=False)
        guest_check(ui, base + 'unchanged "$current" edited',
                    "Restart replaced the edited groups or changed a legacy source")
        print("Verified late and startup group migration, damage protection and restart precedence.", flush=True)


def recovery(ui, app):
    from ..instance_content.world_refresh import guest_check
    from ..modpacks.archives import single_pane

    with single_pane(ui, app), group_icon.groups(ui, app) as (base, _):
        saved = base + r'''
            test -f "$groups" && test ! -L "$groups" && test -f "$guard/image" || exit 81
        '''
        guest_check(ui, saved + r'''
            cp -p "$groups" "$guard/valid-groups"
            printf '%s\n' '{"formatVersion":"1","groups":{"WoolBroken":{"hidden":false},"WoolGroup":{"instances":["WoolSource"]},"WoolPeer":{"instances":[17,"Seed"]}}}' > "$groups"
            cp -p "$groups" "$guard/mixed-groups"
        ''', "Could not prepare mixed group data")

        def open_cards():
            ui.launch(app)
            ax = ui.ax(app)
            for instance in ("WoolSource", "Seed"):
                ax.get_by_id("instance/" + instance).wait_until_actionable(45)
            ax.get_by_id("pane/0/group/WoolBroken").expect_absent()
            return ax

        def check_membership(ax):
            for group, member, other in (("WoolGroup", "WoolSource", "Seed"), ("WoolPeer", "Seed", "WoolSource")):
                header = ax.get_by_id("pane/0/group/" + group, name=group).wait_until_actionable()
                header.click()
                ax.get_by_id("instance/" + member).expect_absent()
                ax.get_by_id("instance/" + other).wait_until_visible()
                header.click()
                ax.get_by_id("instance/" + member).wait_until_visible()

        ax = open_cards()
        check_membership(ax)
        reject_new_group(ax)
        ui.stop(app, menu=False)
        guest_check(ui, saved + r'''
            cmp -s "$groups" "$guard/mixed-groups"
            printf '%s' '{"formatVersion":"1","groups":' > "$groups"
            cp -p "$groups" "$guard/incomplete-groups"
        ''', "A rejected group edit changed the original file")

        def check_flat():
            ax = open_cards()
            for group in ("WoolGroup", "WoolPeer"):
                ax.get_by_id("pane/0/group/" + group).expect_absent()
            ui.stop(app, menu=False)

        check_flat()
        guest_check(ui, saved + r'''
            cmp -s "$groups" "$guard/incomplete-groups"
            cp -p "$guard/valid-groups" "$groups"
            set -o pipefail
            dd if=/dev/zero bs=1m count=16 2>/dev/null | tr '\000' ' ' >> "$groups"
            test "$(stat -f %z "$groups")" -gt 16777216
            cp -p "$groups" "$guard/oversized-groups"
        ''', "Opening the damaged group file rewrote its contents or the size fixture failed")
        check_flat()
        guest_check(ui, saved + r'''
            cmp -s "$groups" "$guard/oversized-groups"
            cp -p "$guard/valid-groups" "$groups"
        ''', "Opening the oversized group file rewrote its contents")
        check_membership(open_cards())
        ui.stop(app, menu=False)
        guest_check(ui, saved + 'cmp -s "$groups" "$guard/valid-groups"',
                    "Reopening the repaired groups changed them")
        print("Valid memberships survived a malformed group. Rejected edits and discovery preserved all files.", flush=True)


def menu(ui, ax, label):
    group_icon.options(ax).click()
    item = ax.get_by_role("AXMenuItem", label)
    try:
        item.wait_until_actionable(1)
    except AXError as error:
        if error.reason not in ("window", "missing", "unsupported"):
            raise
        print("Native group menu requires in-memory visual input", flush=True)
        ui.click(label, exact=True)
    else:
        item.click()


def check_flat_library(ui, app, base):
    ui.shell(base + r'''
        cp -p "$groups" "$guard/named"
        printf '%s\n' '{"formatVersion":"1","groups":{}}' > "$groups"
    ''')
    ui.launch(app)
    by_id = ui.ax(app).get_by_id
    for instance in ("WoolSource", "Seed"):
        by_id("instance/" + instance).wait_until_actionable(45)
    for item in ("group/", "group/WoolGroup", "group/WoolPeer", "group-options/0", "group-caret/0"):
        by_id("pane/0/" + item).expect_absent()
    ui.stop(app, menu=False)
    ui.shell(base + r'''
        test "$(plutil -extract groups json -o - "$groups")" = '{}'
        cp -p "$guard/named" "$groups"
    ''')


def check_fold(ui, base, expected):
    ui.shell(base + f'expected="{expected}"\n' + r'''
        names=$(plutil -extract collapsed_groups json -o - "$settings")
        for group in WoolGroup meadow; do
            if [[ "$expected" == "$group" ]]; then
                grep -Fq "\"$group\"" <<<"$names" || exit 86
            elif grep -Fq "\"$group\"" <<<"$names"; then
                exit 87
            fi
        done
    ''')


def submit_group(ui, ax, prefix, *, keyboard=False):
    dialog = ax.within(prefix + "-dialog")
    submit = dialog.get_by_id(prefix + "-submit").wait_until_actionable()
    cancel = dialog.get_by_id(prefix + "-cancel", name="Cancel").wait_until_actionable()
    for control in (submit, cancel):
        if not {"AXButton", "id", "AXPress"}.issubset(control.inspect()):
            raise AssertionError("Expected a group dialog button with a press action")
    position = (submit.frame(), cancel.frame())
    with held_engine(ui):
        if keyboard:
            ui.key("enter")
        else:
            submit.click()
        dialog.get_by_id(prefix + "-working", name="Working…").wait_until_visible()
        submit.expect_disabled()
        cancel.expect_disabled()
        if (submit.frame(), cancel.frame()) != position:
            raise AssertionError("Saving the group moved its controls")
    ax.get_by_id(prefix + "-dialog").expect_absent(25)


def duplicate_group(ui, ax, prefix, *, keyboard=False):
    by_id = ax.within(prefix + "-dialog").get_by_id
    name = by_id(prefix + "-name", name="Group name")
    submit = by_id(prefix + "-submit").wait_until_actionable()
    position = (name.frame(), submit.frame())
    if keyboard:
        ui.key("enter")
    else:
        submit.click()
    by_id(prefix + "-error", name="A group with this name already exists.").wait_until_visible()
    submit.wait_until_actionable()
    if (name.frame(), submit.frame()) != position:
        raise AssertionError("Duplicate-name feedback moved the group dialog controls")


def unchanged_rename(ui, ax, base, *, environment=False):
    snapshot = base + r"""
        test -f "WoolSource/$tag" && test ! -L WoolSource || exit 81
        set -o pipefail
        signature() {
            for file in ../instgroups.json ${doc:+"$doc"}; do
                test -f "$file" && test ! -L "$file" || exit 82
                stat -f '%d:%i:%m:%z' "$file"
                /usr/bin/shasum -a 256 < "$file"
            done
        }
    """
    name = ax.get_by_id("rename-group-name", name="Group name")
    name.run("value", value="WoolGroup")
    if not environment:
        name.fill("  WoolGroup  ")
    button = ax.get_by_id("rename-group-submit", name="Rename Group").wait_until_actionable()
    ui.shell(snapshot + 'signature > "WoolSource/group-before-$tag"')
    button.click()
    ax.get_by_id("rename-group-dialog").expect_absent(20)
    ui.shell(snapshot + 'signature | cmp -s - "WoolSource/group-before-$tag"')


def check_members(ui, base, action):
    target = {"create": "meadow", "rename": "meadow", "drag": "WoolPeer",
              "assign": "WoolPeer", "unassign": "", "remove": ""}.get(action, "WoolGroup")
    # Read the actual group file in the guest. Only a pass/fail leaves it.
    check = base + f'expected="{target}"\n' + r'''
        test -f "WoolSource/$tag" && test -f Seed/instance.cfg || exit 81
        grep -qx original WoolSource/.minecraft/saves/Example/check
        member() {
            plutil -extract "groups.$1.instances" json -o - "$groups" 2>/dev/null | grep -Fq "\"$2\""
        }
        member WoolPeer Seed || exit 82
        for group in WoolGroup WoolPeer meadow; do
            if [[ "$group" == "$expected" ]]; then
                member "$group" WoolSource || exit 83
            elif member "$group" WoolSource; then exit 84; fi
        done
    '''
    if action in ("rename", "remove"):
        check += 'if plutil -extract groups.WoolGroup json -o - "$groups" >/dev/null 2>&1; then exit 85; fi'
    if action == "empty":
        check += 'test "$(plutil -extract groups.meadow.instances json -o - "$groups")" = "[]"'
    try:
        ui.shell(check)
    except subprocess.CalledProcessError as error:
        raise AssertionError(f"Group {action} did not preserve the expected membership ({error.returncode})") from None


def display_scale(ui):
    return int(ui.shell("""osascript -l JavaScript -e 'ObjC.import("AppKit"); $.NSScreen.mainScreen.backingScaleFactor'"""))


def edit_menu(ui, ax):
    # Fold unrelated cards so the lower heading is in the visible viewport.
    ax.get_by_id("pane/0/group/").click()
    button = group_icon.options(ax, 2, "WoolPeer")
    if not {"AXButton", "AXPress", "id"}.issubset(button.wait_until_actionable().inspect()):
        raise AssertionError("Group options needs an accessible button and press action")
    ax.get_by_role("AXButton", "Group options for WoolPeer").wait_until_actionable()
    ax.get_by_role("AXButton", "Edit WoolPeer").expect_absent()
    scale = display_scale(ui)
    # The accessibility tree updates before the folded grid finishes repainting.
    ui.screen.mouseMove(3, 3)
    deadline = time.monotonic() + 12
    previous = None
    while time.monotonic() < deadline:
        x, y = ui.wait("WoolPeer", leftmost=True)
        if previous == (x, y):
            break
        previous = x, y
        time.sleep(.4)
    else:
        raise AssertionError("Group name did not settle after folding the grid")

    # AX exposes the button even while hidden. Measure only the synthetic heading.
    from io import BytesIO
    from PIL import Image, ImageChops, ImageDraw

    def area():
        time.sleep(.4)
        ui.words()
        return Image.open(BytesIO(ui.frame)).convert("RGB").crop((x + 5 * scale, y - 14 * scale, x + 98 * scale, y + 14 * scale))

    def changes(frame):
        diff = ImageChops.difference(hidden, frame).convert("L")
        return diff.point(lambda level: 255 if level > 20 else 0)

    ui.screen.mouseMove(x + 240, y)
    hidden = area()
    blank = hidden.crop((38 * scale, 0, hidden.width, hidden.height))
    if any(high - low > 20 for low, high in blank.getextrema()):
        raise AssertionError("Unexpected group count or visible control after the title")
    ui.screen.mouseMove(x - 8, y)
    ui.screen.mousePress(3)
    ax.get_by_id("pane/0/group-context-menu").expect_absent()
    ax.get_by_id("pane/0/library-menu").expect_absent()
    deadline = time.monotonic() + 5
    text = changes(area())
    while not text.getbbox() and time.monotonic() < deadline:
        text = changes(area())
    left, top, right, bottom = text.getbbox() or (0, 0, 0, 0)
    runs = 0
    last = False
    for column in range(left, right):
        ink = bool(text.crop((column, top, column + 1, bottom)).getbbox())
        runs += ink and not last
        last = ink
    if runs != 3 or not (8 * scale <= right - left <= 16 * scale and 1 <= bottom - top <= 5 * scale):
        raise AssertionError(f"Expected three dots on title hover, measured {runs} marks in {text.getbbox()}")
    print("Three-dot group options revealed on hover without a count", flush=True)
    ui.screen.mouseMove(x + 5 * scale + (left + right) // 2, y)
    # Compare the actual hover fill with a disk, including the corner cutouts.
    hover = ImageChops.difference(area(), hidden).convert("L")
    mask = hover.point(lambda level: 255 if level > 5 else 0)
    bounds = mask.getbbox()
    if not bounds:
        raise AssertionError("Group options did not paint a hover background")
    x0, y0, x1, y1 = bounds
    if any(abs(size - 24 * scale) > scale for size in (x1 - x0, y1 - y0)):
        raise AssertionError(f"Expected 24-point group options circle, got {bounds} at {scale}x")
    circle = Image.new("L", hidden.size)
    ImageDraw.Draw(circle).ellipse((x0, y0, x1 - 1, y1 - 1), fill=255)
    mismatch = ImageChops.difference(mask, circle).histogram()[255]
    if mismatch > circle.histogram()[255] * .08:
        raise AssertionError("Group options hover background is not circular")
    # The last glyph can end slightly before the title's layout box.
    surface = Image.new("RGB", hidden.size, blank.getpixel((0, 0)))
    title = ImageChops.difference(hidden, surface).convert("L").point(lambda level: 255 if level > 30 else 0)
    ink = title.getbbox()
    if not ink or not 5 * scale <= x0 - ink[2] <= 9 * scale:
        raise AssertionError(f"Unexpected gap between group title {ink} and options {bounds}")
    print("Group options diameter, title ink gap and display scale", x1 - x0, x0 - ink[2], scale, flush=True)
    ui.screen.mousePress(1)
    group_icon.menu_without_icons(ax)
    ui.key("esc")
    ax.get_by_role("AXMenuItem", "Add Instance").expect_absent()
    ax.get_by_id("instance/Seed").wait_until_visible()
    ui.screen.mouseMove(x + 240, y)
    if changes(area()).getbbox():
        raise AssertionError("Group options remained visible after pointer exit")
    # Start from a real pointer press. AX focus does not enter keyboard mode.
    ui.screen.mouseMove(x - 8, y)
    ui.screen.mousePress(1)
    ax.get_by_id("instance/Seed").expect_absent()
    ui.screen.mousePress(1)
    ax.get_by_id("instance/Seed").wait_until_visible()
    ui.screen.mouseMove(x + 240, y)

    def keyboard_options():
        # Keyboard focus paints a button background underneath the dots.
        # Compare antialiased ink against the current fill, not the hidden header.
        frame = area()
        background = frame.getpixel((left - 2 * scale, (top + bottom) // 2))
        ink = ImageChops.difference(frame, Image.new("RGB", frame.size, background)).convert("L")
        ink = ink.point(lambda level: 255 if level > 20 else 0)
        overlap = ImageChops.multiply(text, ink).histogram()[255]
        return overlap >= text.histogram()[255] * .85

    ui.key("tab")
    if not keyboard_options():
        raise AssertionError("Tab did not reveal the same More glyph as hover")
    ui.screen.keyDown("shift")
    try:
        ui.key("tab")
    finally:
        ui.screen.keyUp("shift")
    if keyboard_options():
        raise AssertionError("Shift-Tab did not leave the options button")
    ui.key("tab")
    if not keyboard_options():
        raise AssertionError("Tab did not restore group options focus")
    print("Keyboard focus revealed the same More glyph", flush=True)
    ui.key("enter")
    group_icon.menu_without_icons(ax)
    ui.key("esc")
    ax.get_by_role("AXMenuItem", "Add Instance").expect_absent()


def drag_with_preview(ui, start, source_origin, target, scale):
    from io import BytesIO
    from pathlib import Path
    from PIL import Image, ImageChops, ImageStat

    def frame():
        time.sleep(.35)
        ui.words()
        return Image.open(BytesIO(ui.frame)).convert("RGB")

    x, y = target
    expected_left = x - (start[0] - source_origin[0])
    expected_top = y - (start[1] - source_origin[1])
    box = (expected_left - 4 * scale, expected_top - 4 * scale,
           min(expected_left + 245 * scale, x + 130 * scale), max(expected_top + 185 * scale, y + 12 * scale))
    ui.screen.mouseMove(*start)
    ui.screen.mouseDown(1)
    try:
        # Compare two positions in the same section so its drop highlight cancels out.
        for step in range(1, 21):
            ui.screen.mouseMove(round(start[0] + (x + 190 * scale - start[0]) * step / 20),
                                round(start[1] + (y - start[1]) * step / 20))
            time.sleep(.035)
        before = frame()
        ui.screen.mouseMove(x, y)
        after = frame()
        diff = ImageChops.difference(before.crop(box), after.crop(box))
        mask = diff.convert("L").point(lambda value: 255 if value > 10 else 0)
        bounds = mask.getbbox()
        if not bounds:
            raise AssertionError("No visible drag preview")
        left, top, right, bottom = bounds
        origin = box[0] + left, box[1] + top
        if any(abs(actual - expected) > 2 * scale
               for actual, expected in zip(origin, (expected_left, expected_top))):
            raise AssertionError(f"Preview origin {origin} differs from grab point expectation")
        preview = after.crop(box).crop(bounds)
        # Compare the central turf and stone pixels with the actual fixture artwork.
        size = 120 * scale
        asset = Path(__file__).resolve().parents[3] / "launcher/minecraft-workspace/resources/grass.png"
        with Image.open(asset) as original:
            icon = original.convert("RGB").resize((size, size), Image.Resampling.LANCZOS)
        inset = 4 * scale
        errors = []
        for offset in range(7 * scale, 11 * scale + 1):
            part = preview.crop((offset, offset, offset + size, offset + size))
            error = ImageChops.difference(icon, part).crop((inset, inset, size - inset, size - inset))
            errors.append(max(ImageStat.Stat(error).mean))
        if min(errors) > 24:
            raise AssertionError("Drag preview did not show the source icon")
        region = (box[0] + left, box[1] + top + 130 * scale, box[0] + right, box[1] + bottom)
        if not any("meadow" in word.casefold() for word, _, _ in ui.enlarged_words(region)):
            raise AssertionError("Expected the instance name below its preview icon")
        print("Drag preview kept the card’s original grab point, icon, and name", flush=True)
    finally:
        ui.screen.mouseUp(1)


def exercise(ui, app, action):
    icon = "stone" if action == "rename" else ""
    with group_icon.groups(ui, app, icon=icon) as (base, _):
        if action == "display":
            check_flat_library(ui, app, base)
        if action == "drag":
            ui.shell(base + """test -f "WoolSource/$tag" && sed -i '' 's/^name=WoolSource$/name=Meadow/' WoolSource/instance.cfg""")
        ui.launch(app)
        ax = ui.ax(app)
        by_id = ax.get_by_id
        source = by_id("instance/WoolSource")
        peer = by_id("instance/Seed")
        header = by_id("pane/0/group/WoolGroup", name="WoolGroup")
        other = by_id("pane/0/group/WoolPeer", name="WoolPeer")
        source.wait_until_actionable(45)
        peer.wait_until_visible()
        header.wait_until_actionable()
        other.wait_until_actionable()
        prefix = {"empty": "new-group", "rename": "rename-group", "remove": "remove-group"}.get(action)
        confirm = by_id(prefix + "-submit" if prefix else "confirm-dialog")

        def restart():
            ui.stop(app, menu=False)
            ui.launch(app)
            other.wait_until_actionable(45)

        if action == "edit":
            edit_menu(ui, ax)
        elif action in ("display", "collapse"):
            caret = by_id("pane/0/group-caret/1", name="Toggle WoolGroup")
            caret.wait_until_actionable()
            ax.get_by_role("AXButton", "Toggle WoolGroup").wait_until_actionable()
            toggle = caret if action == "collapse" else header
            toggle.click()
            source.expect_absent()
            peer.wait_until_visible()
            if action == "collapse":
                restart()
                source.expect_absent()
                peer.wait_until_visible()
            toggle.click()
            source.wait_until_visible()
            if action == "display":
                other.click()
                peer.expect_absent()
                source.wait_until_visible()
                other.click()
        elif action in ("create", "assign", "unassign"):
            source.click()
            enable_sidebar_actions(ax, "group")
            by_id("sidebar-group").click()
            radio = partial(ax.get_by_role, "AXRadioButton")
            radio("WoolGroup").expect_checked()
            by_id("instance-overview-group", name="Change group").wait_until_visible()
            if action == "create":
                by_id("instance-overview-group/new", name="New Group…").click()
                by_id("instance-overview-new-group-name").fill("meadow")
                by_id("instance-overview-new-group-create").click()
            else:
                radio("WoolPeer" if action == "assign" else "Ungrouped").click()
            by_id("instance-overview-group-choices").expect_absent()
            ui.key("alt-w")
            by_id("instance-overview-group").expect_absent()
        elif action == "empty":
            library_menu(ax, "new-group", "New Group")
            confirm.expect_disabled()
            ui.key("enter")
            confirm.expect_disabled()
            check_members(ui, base, "cancel")
            by_id("new-group-name").fill("meadow")
            submit_group(ui, ax, prefix)
        elif action == "drag":
            print("Using in-memory card and header positions for pointer drag", flush=True)
            # Hide any unrelated cards so both grouped sections fit in the viewport.
            by_id("pane/0/group/").click()
            peer.click()
            start = ui.wait("Meadow", exact=True, leftmost=True)
            ui.screen.mouseMove(*start)
            ui.screen.mousePress(1)
            by_id("instance-sidebar", name="Selected instance: Meadow").wait_until_visible()
            print("Source card hit point verified", flush=True)
            target = ui.wait("WoolPeer", leftmost=True)
            scale = display_scale(ui)
            if not (start[0] < 850 * scale and target[0] < 850 * scale and target[1] > start[1]):
                raise RuntimeError("Could not isolate the card and lower group heading")
            # Aim into the open section next to its first card, away from buttons.
            source_origin = tuple(axis * scale for axis in source.frame()[:2])
            drag_with_preview(ui, start, source_origin,
                              (target[0] + 335 * scale, target[1] + 65 * scale), scale)
            ui.screen.mouseMove(80, 70)
            deadline = time.monotonic() + 8
            while True:
                try:
                    check_members(ui, base, action)
                    break
                except AssertionError:
                    if time.monotonic() >= deadline:
                        raise
                    time.sleep(.3)
            print("Dropped card membership persisted", flush=True)
            deadline = time.monotonic() + 15
            while source.frame()[1] != peer.frame()[1]:
                if time.monotonic() >= deadline:
                    below = source.frame()[1] > other.frame()[1]
                    raise AssertionError(f"Dropped card did not move beside its peer, below destination={below}")
                time.sleep(.2)
            other.click()
            peer.expect_absent()
            print("Destination group folded", flush=True)
            try:
                source.expect_absent()
            except AssertionError:
                below = source.frame()[1] > other.frame()[1]
                visible = any("meadow" in word.casefold() and x < 850 * scale for word, x, _ in ui.words())
                raise AssertionError(f"Folded card still in AX, below destination={below}, visible on grid={visible}") from None
            other.click()
        elif action == "create_instance":
            menu(ui, ax, "Add Instance")
            by_id("creation-dialog").wait_until_visible()
            by_id("add-instance-group").click()
            by_id("creation-group/0", name="WoolGroup").expect_checked()
            by_id("creation-group/0").click()
            by_id("close-dialog").click()
            by_id("creation-dialog").expect_absent()
        elif action in ("rename", "remove"):
            label = "Rename Group" if action == "rename" else "Remove Group"
            header.click()
            source.expect_absent()
            peer.wait_until_visible()
            check_fold(ui, base, "WoolGroup")
            menu(ui, ax, label)
            by_id(prefix + "-dialog", name=label).wait_until_visible()
            by_id(prefix + "-cancel", name="Cancel").wait_until_actionable()
            if action == "rename":
                ui.key("esc")
            else:
                by_id(prefix + "-cancel").click()
            confirm.expect_absent()
            check_members(ui, base, "cancel")
            group_icon.verify(ui, base, icon)
            source.expect_absent()
            check_fold(ui, base, "WoolGroup")
            menu(ui, ax, label)
            if action == "rename":
                unchanged_rename(ui, ax, base)
                check_members(ui, base, "cancel")
                check_fold(ui, base, "WoolGroup")
                menu(ui, ax, label)
                name = by_id("rename-group-name", name="Group name")
                name.run("value", value="WoolGroup")
                name.fill(" ")
                confirm.expect_disabled()
                ui.key("enter")
                confirm.expect_disabled()
                name.fill("WoolPeer")
                duplicate_group(ui, ax, prefix)
                check_members(ui, base, "cancel")
                check_fold(ui, base, "WoolGroup")
                name.fill("meadow")
            submit_group(ui, ax, prefix, keyboard=True)
            header.expect_absent(15)
            check_members(ui, base, action)
            check_fold(ui, base, "meadow" if action == "rename" else "")
            if action == "rename":
                renamed = by_id("pane/0/group/meadow", name="meadow")
                renamed.wait_until_actionable()
                source.expect_absent()
                restart()
                renamed.wait_until_actionable()
                source.expect_absent()
                renamed.click()
                source.wait_until_visible()
                check_fold(ui, base, "")
        confirm.expect_absent()
        source.wait_until_visible()
        peer.wait_until_visible()
        restart()
        source.wait_until_visible()
        peer.wait_until_visible()
        if action in ("empty", "create", "rename"):
            by_id("pane/0/group/meadow", name="meadow").wait_until_visible()
        if action == "empty":
            library_menu(ax, "new-group", "New Group")
            by_id("new-group-name", name="Group name").fill("meadow")
            duplicate_group(ui, ax, prefix, keyboard=True)
            ui.key("esc")
            confirm.expect_absent()
        if action in ("remove", "rename"):
            header.expect_absent()
            check_fold(ui, base, "")
        if action == "remove":
            check_members(ui, base, action)
            source.click()
            enable_sidebar_actions(ax, "group")
            by_id("sidebar-group").click()
            ax.get_by_role("AXRadioButton", "Ungrouped").expect_checked()
            by_id("instance-overview-group/new", name="New Group…").click()
            by_id("instance-overview-new-group-name").fill("WoolGroup")
            by_id("instance-overview-new-group-create").click()
            by_id("instance-overview-group-choices").expect_absent()
            ui.key("alt-w")
            by_id("instance-overview-group").expect_absent()
            header.wait_until_actionable()
            source.wait_until_visible()
            restart()
            header.wait_until_actionable()
            source.wait_until_visible()
            check_fold(ui, base, "")
            group_icon.verify(ui, base, "")
        ui.stop(app, menu=False)
        check_members(ui, base, "cancel" if action == "remove" else action)
        if action == "rename":
            ui.shell(base + r'''
                test "$(plutil -extract groups.meadow.icon raw "$groups")" = stone
                test "$(plutil -extract groups.WoolPeer.icon raw "$groups")" = grass
            ''')
