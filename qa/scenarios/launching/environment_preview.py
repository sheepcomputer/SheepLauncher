# SPDX-License-Identifier: GPL-3.0-only
"""Compare preview geometry with tabs.rs arrange_environment, using synthetic labels."""
import time

from ax import AXError


LABELS = {
    "grid": "Grid",
    "primary-with-sidebar": "Primary with sidebar",
    "side-by-side": "Side by side",
    "stacked": "Stacked",
    "tabs": "Tabs",
}


def group_frame(locator):
    if not {"AXGroup", "id"}.issubset(locator.wait_until_visible().inspect()):
        raise AssertionError("Expected an accessible group for the layout preview")
    frame = locator.frame()
    if min(frame[2:]) <= 0:
        raise AssertionError("Expected visible preview geometry")
    return frame


def slots(ax, key, labels):
    left, top, width, height = group_frame(ax.get_by_id("environment-preview", name=LABELS[key]))
    title = ax.get_by_id("environment-preview-title", name="Layout preview").frame()
    layout = ax.get_by_id("environment-preview-layout", name=LABELS[key]).frame()
    if not 0 <= layout[0] - (title[0] + title[2]) <= 10:
        raise AssertionError("Expected the active layout directly beside the preview title")
    frames = []
    for index, label in enumerate(labels):
        item = ax.within("environment-preview").get_by_id(f"environment-preview-{index}", name=label)
        if label is None:
            item.expect_absent()
            continue
        x, y, w, h = group_frame(item)
        if not (left-1 <= x and top-1 <= y and x+w <= left+width+1 and y+h <= top+height+1):
            raise AssertionError(f"Preview outside {key} bounds")
        frames.append((x, y, w, h))
    empty = ax.get_by_id("environment-preview-empty")
    if frames:
        empty.expect_absent()
        _, card_top, _, card_height = group_frame(ax.get_by_id("environment-preview-card"))
        first = min(y for _, y, _, _ in frames)
        bottom = max(y + h for _, y, _, h in frames)
        if not (8 <= first - card_top <= 12 and 8 <= card_top + card_height - bottom <= 12):
            raise AssertionError("Expected even vertical padding inside the preview card")
    else:
        ax.get_by_id("environment-preview-empty", name="Enable an account to preview the layout.").wait_until_visible()
    return frames


def geometry(ax, key):
    frames = slots(ax, key, ("First", "Second", "Third"))
    (x, y, w, h), (u, v, a, b), (r, s, c, d) = frames

    def equal(*values):
        return max(values) - min(values) <= 2

    if key == "grid":
        correct = (x+w <= u and y+h <= s and equal(y, v) and equal(w, a)
                   and equal(h, b, d) and equal(x, r) and equal(r+c, u+a))
    elif key == "primary-with-sidebar":
        correct = (x+w <= u and .61 <= w/(w+a) <= .69 and equal(u, r) and equal(a, c)
                   and equal(y, v) and v+b <= s and equal(b, d) and equal(y+h, s+d))
    elif key == "stacked":
        correct = (y+h <= v and v+b <= s and equal(x, u, r) and equal(w, a, c) and equal(h, b, d))
    else:
        correct = (x+w <= u and u+a <= r and equal(y, v, s) and equal(h, b, d) and equal(w, a, c))
    if not correct:
        raise AssertionError(f"Wrong order or sizing for {key}: {frames}")
    print("Accounts preview", key, frames, flush=True)
    if key in ("stacked", "tabs"):
        check_alignment(ax.ui, frames, key)
    return h


def toggle(ax, index, enabled):
    control = ax.get_by_id(f"environment-player-{index}-enabled").wait_until_actionable()
    control.click()
    if enabled:
        control.expect_checked()
    else:
        try:
            control.expect_checked(0)
        except AXError as error:
            if error.reason != "unchecked":
                raise
        else:
            raise AssertionError("Disabled player remained checked")


def exercise(ui, ax, saved, page):
    page(ax, "Accounts")
    primary = "primary-with-sidebar"
    slots(ax, primary, ("First", "Second"))
    field = ax.get_by_id("environment-player-0-name")
    field.fill("Renamed")
    slots(ax, primary, ("Renamed", "Second"))
    field.fill("First")
    toggle(ax, 0, False)
    slots(ax, primary, (None, "Second"))
    ui.shell(saved + 'test "$(get players.0.enabled)" = false && test "$(get players.1.enabled)" = true')
    toggle(ax, 1, False)
    slots(ax, primary, (None, None))
    from .environments import popup
    popup(ax, "Enable at least one player.", dismiss=True)
    ui.shell(saved + 'test "$(get players.0.enabled)" = false && test "$(get players.1.enabled)" = true')
    page(ax, "Overview")
    ax.get_by_id("environment-overview-accounts", name="Accounts 0 of 2").wait_until_visible()
    ax.get_by_id("environment-overview-instances", name="Instances 0").wait_until_visible()
    ax.get_by_id("environment-overview-launch", name="Launch").expect_disabled()
    page(ax, "Accounts")
    for i in range(2):
        toggle(ax, i, True)
    slots(ax, primary, ("First", "Second"))
    ui.shell(saved + 'test "$(get players.0.enabled)" = true && test "$(get players.1.enabled)" = true')
    from ..workspace import pointer_scale
    scale = pointer_scale(ui)
    x, y, w, h = field.frame()
    ui.screen.mouseMove((x + w//2)*scale, (y + h//2)*scale)
    for _ in range(12):
        ui.screen.mousePress(5)
    time.sleep(.5)
    x, y, w, h = ax.get_by_id("environment-add-player", name="Add Player").frame()
    left, top = map(int, ui.shell('"$HOME/SheepQA/runtime/window-bounds" editor-close').split())
    if not (left < x < left+886 and top < y and y+h < top+606):
        raise AssertionError("Add Player did not scroll into the editor")
    ui.screen.mouseMove((x + w//2)*scale, (y + h//2)*scale)
    time.sleep(.2)
    ui.screen.mousePress(1)
    ax.get_by_id("environment-player-2-name").fill("Third")
    time.sleep(.6)
    ui.shell(saved + 'test "$(get players.2.name)" = Third')
    page(ax, "General")


def account_pixels(ui, ax):
    from io import BytesIO
    from PIL import Image
    from ..workspace import pointer_scale

    scale = pointer_scale(ui)
    x, y, w, h = group_frame(ax.get_by_id("environment-preview-0", name="First"))
    time.sleep(.4)
    ui.words()
    with Image.open(BytesIO(ui.frame)) as image:
        return image.crop((x*scale, y*scale, (x+w)*scale, (y+h)*scale)).convert("RGB")


def dropdown(ax, kind):
    key = f"environment-player-0-{kind}"
    label = kind.title()
    trigger = ax.get_by_id(key, name=label).wait_until_actionable()
    if trigger.frame()[3] != 30:
        raise AssertionError(f"Incorrect {label} trigger height")
    trigger.click()
    group = ax.get_by_id(key + "-options", name=label).wait_until_visible()
    if not {"AXRadioGroup", "id"}.issubset(group.inspect()):
        raise AssertionError(f"Expected a {label} options radio group")
    x, y, width, height = group.frame()
    rows = [ax.within(key + "-options").get_by_id(f"{key}-{i}") for i in range(2)]
    frames = [row.frame() for row in rows]
    print(label, "options", width, height, "first rows", frames, flush=True)
    # Shared popup uses a one-point border and p_1 inset on each side.
    if not 214 <= width <= 217 or not 64 <= height <= 240:
        raise AssertionError(f"Incorrect {label} popup interior")
    for i, (row, bounds) in enumerate(zip(rows, frames)):
        if not {"AXRadioButton", "id", "AXPress"}.issubset(row.inspect()):
            raise AssertionError(f"Invalid {label} option semantics")
        if bounds != (x, y+i*34, width, 30):
            raise AssertionError(f"Wrong {label} row width, height or gap")
    return group


def switch_instance(ui, ax, saved, peer):
    group = dropdown(ax, "instance")
    choices = ax.within("environment-player-0-instance-options")
    # Other fixtures may share this display name. Match the checked stable
    # row before changing the selection, then use that ID to restore it.
    count = sum("AXRadioButton" in row for row in choices.tree())
    for index in range(count):
        source = choices.get_by_id(f"environment-player-0-instance-{index}", name="WoolSource")
        try:
            source.expect_checked(0)
            break
        except AXError as error:
            if error.reason not in ("missing", "unchecked"):
                raise
    else:
        raise AssertionError("Missing the checked synthetic source instance")
    destination = choices.get_by_role("AXRadioButton", name=peer)
    source.expect_checked()
    destination.click()
    group.expect_absent()
    ui.shell(saved.split('    uuid=')[0] + r"""
        seed=$(sed -n 's/^uuid=//p' "$peer/instance.cfg" | tr -d '\r')
        source=$(sed -n 's/^uuid=//p' WoolSource/instance.cfg | tr -d '\r')
        test -n "$seed" && test "$source" != "$seed" || exit 90
        test "$(get players.0.instance_uuid)" = "$seed" || exit 91
        test "$(get players.1.instance_uuid)" = "$source" || exit 92
    """)
    dropdown(ax, "instance")
    destination.expect_checked()
    source.click()
    group.expect_absent()
    ui.shell(saved)


def switch_profile(ui, ax, saved, peer):
    from PIL import ImageChops

    switch_instance(ui, ax, saved, peer)
    picker = ax.get_by_id("environment-player-0-account")
    group = dropdown(ax, "account")
    ax.get_by_id("environment-player-0-account-0").expect_checked()
    first = ax.get_by_id("environment-player-0-account-1")
    second = ax.get_by_id("environment-player-0-account-2")
    first.click()
    group.expect_absent()
    before = account_pixels(ui, ax)
    ui.shell(saved + 'shasum -a 256 "$doc" | cut -d" " -f1 > "WoolSource/match-$tag"')
    picker.click()
    first.expect_checked()
    try:
        second.wait_until_visible(1)
    except AXError as error:
        if error.reason != "missing":
            raise
        ui.key("esc")
        print("Only one account choice. No distinct profile comparison.", flush=True)
        return
    second.click()
    after = account_pixels(ui, ax)
    ui.shell(saved + 'test "$(shasum -a 256 "$doc" | cut -d" " -f1)" != "$(cat "WoolSource/match-$tag")"')
    if not ImageChops.difference(before, after).convert("L").point(lambda p: 255 if p > 16 else 0).getbbox():
        raise AssertionError("Account selection did not change the live preview")
    picker.click()
    second.expect_checked()
    first.click()
    ui.shell(saved + 'test "$(shasum -a 256 "$doc" | cut -d" " -f1)" = "$(cat "WoolSource/match-$tag")"')
    print("Distinct profile selection changed the visible slot and persisted. Selection restored.", flush=True)


def check_alignment(ui, frames, key):
    """Measure ink against the interior fill without reading or storing any labels."""
    from io import BytesIO
    from PIL import Image, ImageChops
    from ..workspace import pointer_scale

    scale = pointer_scale(ui)
    with Image.open(BytesIO(ui.frame)) as screen:
        for x, y, w, h in frames:
            cell = screen.crop((x*scale, y*scale, (x+w)*scale, (y+h)*scale)).convert("RGB")
            if scale != 1:
                cell = cell.resize((w, h))
            background = Image.new("RGB", cell.size, cell.getpixel((5, h//2)))
            r, g, b = ImageChops.difference(cell, background).split()
            mask = ImageChops.lighter(r, ImageChops.lighter(g, b)).point(lambda v: 255 if v > 18 else 0)
            interior = mask.crop((5, 4, w-5, h-4))
            bounds = interior.getbbox()
            if not bounds:
                raise AssertionError("Expected visible account preview")
            left = bounds[0]
            face = interior.crop((left, 0, left+39, h-8)).getbbox()
            text = interior.crop((left+39, 0, w-10, h-8))
            ink = text.getbbox()
            if not face or not ink:
                raise AssertionError("Missing face or text in account preview")
            width, height = face[2]-face[0], face[3]-face[1]
            gap = 39 + ink[0] - face[2]
            center = (face[1]+face[3])/2 + 4
            rows = [i+4 for i, value in enumerate(text.getprojection()[1]) if value]
            first = [i for i in rows if i < center+1]
            second = [i for i in rows if i >= center+1]
            if not first or not second:
                raise AssertionError("Expected both lines in account preview")
            offsets = tuple(round((line[0]+line[-1]+1)/2-center, 1) for line in (first, second))
            print(key, "face", width, height, "gap", gap, "line centers", offsets, flush=True)
            if not (33 <= width <= 35 and 33 <= height <= 35 and abs(center-h/2) <= 1.5
                    and 9 <= gap <= 14 and -11 <= offsets[0] <= -5 and 6 <= offsets[1] <= 12
                    and first[-1]+1 < second[0] and first[0] > 4 and second[-1] < h-5):
                raise AssertionError("Uncentered or clipped account preview")


def remove_third(ui, ax):
    from ..workspace import pointer_scale

    scale = pointer_scale(ui)
    controls = []
    for index in range(3):
        button = ax.get_by_id(f"environment-player-{index}-remove", name="Remove").wait_until_actionable()
        if not {"AXButton", "id", "AXPress"}.issubset(button.inspect()) or button.frame()[2:] != (28, 29):
            raise AssertionError("Expected a compact, accessible Remove icon button")
        controls.append(button)
    x, y, w, h = controls[0].frame()
    ui.screen.mouseMove((x+w//2)*scale, (y+h//2)*scale)
    area = ((x-46)*scale, (y+h)*scale, (x+w+46)*scale, (y+h+56)*scale)
    deadline = time.monotonic() + 7
    while time.monotonic() < deadline:
        time.sleep(.35)
        labels = ui.words() + ui.enlarged_words(area)
        if any(word.strip() == "Remove" and area[0] < a < area[2] and area[1] <= b < area[3]
               for word, a, b in labels):
            break
    else:
        raise AssertionError("Remove tooltip missing below the hovered icon")
    ui.screen.mouseMove((x-72)*scale, (y+h//2)*scale)
    time.sleep(.4)
    controls[2].click()
    controls[2].expect_absent()
    for button in controls[:2]:
        button.wait_until_actionable()
    print("Three 28x29 Remove buttons, tooltip below icon and third slot removed", flush=True)
