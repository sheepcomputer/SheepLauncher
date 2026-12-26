# SPDX-License-Identifier: GPL-3.0-only
"""Check responsive pane headers, nested recovery and native game presentation."""

from io import BytesIO
import time
import uuid

from PIL import Image, ImageChops, ImageStat

from ax import AXError

from ..instance_management import shortcut_game as game
from ..instance_settings.window_layout_guards import fixture_paths, set_dimensions, wait_game
from ..instance_settings.window_size import guest_check
from ..java.instance_download import editor_close_position
from ..launcher_settings import open_page
from ..launcher_settings.interface import saved
from ..launcher_settings.sorting import preferences
from ..launching.stop import preserve_workspace
from ..modpacks.import_launch import request_client_quit


WINDOW_BOUNDS = '"$HOME/SheepQA/runtime/window-bounds"'
CONTROLS = (
    ("split_pane_right", "Split Right"),
    ("split_pane_down", "Split Down"),
    ("toggle_float_pane", "Float Pane"),
    ("zoom_pane", "Zoom Pane"),
    ("close_pane", "Close Pane"),
)


def configure(ui, base, style, header):
    guest_check(ui, base + r"""
        # Start with the full control set even if Customize View hid a button.
        sed -Ei '' '/^(ShowPaneSplitRight|ShowPaneSplitDown|ShowPaneMove|ShowPaneZoom|ShowPaneClose|ShowNewTab)=/d' "$localcfg"
        sed -Ei '' '/^(PaneStyle|PaneHeaderBehavior|PaneAnimation|PanePaddingX|PanePaddingY|ToolbarLayout|ToolbarBehavior)=/d' "$localcfg"
    """ + f"""
        printf '%s\\n' 'PaneStyle={style}' 'PaneHeaderBehavior={header}' 'PaneAnimation=off' \\
            'PanePaddingX=0' 'PanePaddingY=0' 'ToolbarLayout=above' >> "$localcfg"
    """, "Could not configure the synthetic workspace appearance")


def start(ui, app):
    ui.launch(app)
    ax = ui.ax(app)
    library(ax, 0).wait_until_visible(45)
    return ax


def library(ax, pane):
    return ax.get_by_id(f"pane/{pane}/library", name="Installed instances")


def button(ax, index, key, label):
    return ax.get_by_id(key if index == 0 else f"{key}/{index}", name=label)


def divider(ax, index, *, rows=False):
    return ax.get_by_id(f"pane-divider/{index}", name="Resize rows" if rows else "Resize columns")


def center(rect):
    x, y, width, height = rect
    return x + width // 2, y + height // 2


def right(rect):
    return rect[0] + rect[2]


def bottom(rect):
    return rect[1] + rect[3]


def drag(ui, start, end):
    ui.screen.mouseMove(*start)
    ui.screen.mouseDown(1)
    try:
        # vncdotool mouseDrag calls doPoll, unavailable on macOS SelectReactor.
        steps = max(1, max(abs(a - b) for a, b in zip(start, end)) // 5)
        for step in range(1, steps + 1):
            ui.screen.mouseMove(*(a + (b - a) * step // steps for a, b in zip(start, end)))
            time.sleep(.015)
    finally:
        ui.screen.mouseUp(1)
    time.sleep(.45)


def resize(ui, handle, *, x=None, y=None):
    at = center(handle.frame())
    drag(ui, at, (at[0] if x is None else x, at[1] if y is None else y))


def native_frame(ui, owner="sheep"):
    return tuple(map(int, ui.shell(f"{WINDOW_BOUNDS} {owner} frame").split()))


def window_geometry(ui, app):
    with preserve_workspace(ui, app, playable=False) as root, preferences(ui, app, root) as base:
        configure(ui, base, "comfortable", "always")
        domain = "local.sheeplauncher.SheepLauncher"
        key = "Sheep.OverviewFrame"
        backup = base + f"""
            domain={domain}
            key={key}
            saved="$backup/overview-frame"
        """
        ui.shell(backup + r"""
            if defaults read "$domain" "$key" > "$saved" 2>/dev/null; then
                defaults delete "$domain" "$key"
            fi
            sed -i '' '/^RestoreWorkspace=/d' "$localcfg"
            printf '\nRestoreWorkspace=false\n' >> "$localcfg"
        """)
        try:
            start(ui, app)
            initial = native_frame(ui)
            x, y, width, height = initial
            point = (x + 3 * width // 4, y + 8)
            drag(ui, point, (point[0] + 45, point[1] + 32))
            moved = native_frame(ui)
            if moved[:2] == initial[:2] or moved[2:] != initial[2:]:
                raise AssertionError(f"Expected a move without resizing: {initial} to {moved}")
            x, y, width, height = moved
            corner = (x + width - 2, y + height - 2)
            drag(ui, corner, (corner[0] - 88, corner[1] - 56))
            expected = native_frame(ui)
            if expected[2] == width or expected[3] == height:
                raise AssertionError(f"Resize did not change both dimensions: {moved} to {expected}")
            print("Window frames before, moved, resized", initial, moved, expected, flush=True)
            ui.screen.mouseMove(expected[0] + 20, expected[1] + 15)
            ui.screen.mousePress(1)
            ui.process.wait(timeout=15)
            ui.stop(app)
            for route in ("close", "quit"):
                start(ui, app)
                actual = native_frame(ui)
                print(f"After {route}: {actual}", flush=True)
                if any(abs(a - b) > 1 for a, b in zip(expected, actual)):
                    raise AssertionError(f"Window frame after {route}: expected {expected}, got {actual}")
                if route == "close":
                    x, y, width, _ = actual
                    point = (x + 3 * width // 4, y + 8)
                    drag(ui, point, (point[0] - 36, point[1] - 24))
                    expected = native_frame(ui)
                    if expected[:2] == actual[:2]:
                        raise AssertionError("Window did not move before quitting")
                ui.stop(app, menu=False)
            ui.shell(backup + """defaults write "$domain" "$key" -string '{{50000, 50000}, {8000, 8000}}'""")
            start(ui, app)
            x, y, width, height = native_frame(ui)
            screen_width, screen_height = map(int, ui.shell(f"{WINDOW_BOUNDS} screen").split())
            visible = tuple(map(int, ui.shell(f"{WINDOW_BOUNDS} visible").split()))
            if (width, height) != visible or not (
                0 <= x and 0 <= y and x + width <= screen_width and y + height <= screen_height
            ):
                raise AssertionError("Oversized offscreen frame was not fitted to the screen")
            ui.stop(app, menu=False)
        finally:
            if ui.process and ui.process.poll() is None:
                ui.stop(app, menu=False)
            ui.shell(backup + r"""
                if test -s "$saved"; then
                    defaults write "$domain" "$key" -string "$(cat "$saved")"
                    defaults read "$domain" "$key" | cmp -s - "$saved"
                elif defaults read "$domain" "$key" >/dev/null 2>&1; then
                    defaults delete "$domain" "$key"
                fi
                rm -f -- "$saved"
            """)


def window_drag(ui, app):
    with preserve_workspace(ui, app, playable=False) as root, preferences(ui, app, root) as base:
        configure(ui, base, "comfortable", "always")
        def verify_move(point):
            original = native_frame(ui)
            offset = -36 if original[1] > 70 else 36
            drag(ui, point, (point[0], point[1] + offset))
            moved = native_frame(ui)
            dx, dy = moved[0] - original[0], moved[1] - original[1]
            if abs(dy - offset) > 5 or abs(dx) > 5 or moved[2:] != original[2:]:
                raise AssertionError("Drag did not move the window without resizing it")
            drag(ui, (point[0] + dx, point[1] + dy), point)

        ax = start(ui, app)
        x, y, width, _ = native_frame(ui)
        # AppKit owns the outer resize edge. Start inside the toolbar.
        verify_move((x + 3 * width // 4, y + 8))
        new_tab = ax.get_by_id("new-tab", name="New Tab")
        click_at(ui, new_tab.frame())
        first = ax.get_by_id("workspace-tab/0")
        second = ax.get_by_id("workspace-tab/1").wait_until_visible()
        left, right_tab = first.frame(), second.frame()
        verify_move(((right(left) + right_tab[0]) // 2, center(left)[1]))
        click_at(ui, first.frame())
        first.expect_checked()
        ui.stop(app, menu=False)
        guest_check(ui, base + r"""
            sed -i '' '/^ToolbarLayout=/d' "$localcfg"
            printf '%s\n' 'ToolbarLayout=left' >> "$localcfg"
        """, "Could not set the sidebar toolbar layout")
        ax = start(ui, app)
        new_tab = ax.get_by_id("new-tab", name="New Tab")
        new_tab_frame = new_tab.frame()
        verify_move((center(new_tab_frame)[0], bottom(new_tab_frame) + 40))
        button(ax, 0, *CONTROLS[1]).click()
        library(ax, 1).wait_until_visible()
        button(ax, 0, *CONTROLS[0]).click()
        library(ax, 2).wait_until_visible()

        def blank_header(index):
            title = ax.get_by_id(f"pane-drag-handle/{index}").frame()
            controls = button(ax, index, *CONTROLS[0]).frame()
            if controls[0] - right(title) < 10:
                raise AssertionError("Pane header has no usable blank space")
            return (right(title) + controls[0]) // 2, center(title)[1]

        ordered = sorted(range(3), key=lambda index: blank_header(index)[1])
        for index in ordered[:2]:
            verify_move(blank_header(index))
        lower = blank_header(ordered[-1])
        before = native_frame(ui)
        drag(ui, lower, (lower[0], lower[1] + 36))
        if native_frame(ui) != before:
            raise AssertionError("A lower pane header moved the launcher")


def click_at(ui, rect):
    ui.screen.mouseMove(*center(rect))
    time.sleep(.25)
    ui.screen.mousePress(1)


def overhang(rect, boundary):
    x = max(rect[0], boundary + 2)
    width = right(rect) - x
    if width < 4:
        raise AssertionError("The hover action did not extend across the divider")
    return (x, rect[1], width, rect[3])


def change_appearance(ui, app, ax, base, *, style=None, header=None):
    open_page(ui, app, "Interface")
    if style is not None:
        option = ax.get_by_id(f"preferences-appearance/PaneStyle/{style}")
        option.click()
        option.expect_checked()
        saved(ui, base, "PaneStyle", style)
    if header is not None:
        ax.get_by_id("PaneHeaderBehavior").click()
        ax.get_by_id(f"PaneHeaderBehavior/{header}").click()
        saved(ui, base, "PaneHeaderBehavior", header)
    ui.screen.mouseMove(*editor_close_position(ui, preferences=True))
    time.sleep(.25)
    ui.screen.mousePress(1)
    ax.get_by_id("launcher-settings-search").expect_absent(15)


def button_frames(ax, index, expected, bounds):
    """Verify every surviving action is a whole, named, actionable button."""
    frames = []
    for position, (key, label) in enumerate(CONTROLS):
        control = button(ax, index, key, label)
        if position >= expected:
            control.expect_absent(timeout=0)
            continue
        role = "AXCheckBox" if key in ("toggle_float_pane", "zoom_pane") else "AXButton"
        if not {role, "id", "AXPress"}.issubset(control.inspect()):
            raise AssertionError(f"{label} does not expose an identified AX button action")
        frame = control.frame()
        if (frame[2:] != (24, 24) or frame[0] < bounds[0] or right(frame) > right(bounds)
                or frame[1] < bounds[1] or bottom(frame) > bottom(bounds)
                or (frames and right(frames[-1]) != frame[0])):
            raise AssertionError(f"{label} is clipped, misplaced or overlaps another button")
        frames.append(frame)
    return frames


def title_state(ui, library_x, first_button):
    # Vision handles the full label. Compare a leading glyph and the first
    # letters in memory where the abbreviated label can be too short for OCR.
    _, cy = center(first_button)
    ui.words()
    full = any("sheep launcher" in text.casefold() for text, _, _ in ui.enlarged_words(
        (library_x, cy - 11, first_button[0], cy + 11)))
    frame = Image.open(BytesIO(ui.frame)).convert("RGB")
    return (
        full,
        frame.crop((library_x + 6, cy - 8, library_x + 23, cy + 8)),
        frame.crop((library_x + 31, cy - 6, library_x + 43, cy + 6)),
    )


def pixel_difference(first, second):
    return max(ImageStat.Stat(ImageChops.difference(first, second)).mean)


def header_width(ui, app):
    with preserve_workspace(ui, app, playable=False) as root, preferences(ui, app, root) as base:
        for style in ("comfortable", "compact"):
            configure(ui, base, style, "always")
            ax = start(ui, app)
            button(ax, 0, *CONTROLS[0]).click()
            library(ax, 1).wait_until_visible()
            left = library(ax, 0).frame()[0]
            handle = divider(ax, 0)
            title_states = []
            for width, count in ((300, 5), (210, 5), (170, 5), (110, 3 if style == "comfortable" else 4)):
                resize(ui, handle, x=left + width)
                pane = library(ax, 0).frame()
                native = native_frame(ui)
                span = (native[0], native[1], center(handle.frame())[0] - native[0], native[3])
                ui.screen.mouseMove(*center(pane))
                time.sleep(.2)
                frames = button_frames(ax, 0, count, span)
                if count == 5:
                    title_states.append(title_state(ui, left, frames[0]))
            full, truncated, icon = title_states
            if (not full[0] or truncated[0] or icon[0]
                    or pixel_difference(full[1], icon[1]) > 8
                    or pixel_difference(full[2], truncated[2]) > 12
                    or pixel_difference(full[2], icon[2]) < 6):
                raise AssertionError("The header did not pass through full, truncated and icon-only titles")

            header_y = center(frames[0])[1]
            change_appearance(ui, app, ax, base, header="hover")
            resize(ui, handle, x=left + 88)
            pane = library(ax, 0).frame()
            ui.screen.mouseMove(pane[0] + 25, header_y)
            time.sleep(.5)
            frames = button_frames(ax, 0, 5, native_frame(ui))
            click_at(ui, overhang(frames[3], center(handle.frame())[0]))
            library(ax, 1).expect_absent()
            library(ax, 0).wait_until_visible()
            button(ax, 0, "zoom_pane", "Restore Pane Layout").click()
            library(ax, 1).wait_until_visible()
            print(f"{style}: header thresholds and across-divider click target verified", flush=True)
            ui.stop(app, menu=False)


def near(first, second, *, tolerance=3):
    return len(first) == len(second) and all(abs(a - b) <= tolerance for a, b in zip(first, second))


def toggle_float(ax, index, *, dock=False):
    key, label = CONTROLS[2]
    control = button(ax, index, key, "Dock Pane" if dock else label)
    # AccessKit maps buttons with aria_toggled to AXCheckBox on macOS.
    if not {"AXCheckBox", "id", "AXPress"}.issubset(control.wait_until_actionable().inspect()):
        raise AssertionError("Float/Dock must be an identified, actionable toggle")
    control.click()
    updated = button(ax, index, key, label if dock else "Dock Pane").wait_until_actionable()
    if dock:
        try:
            updated.expect_checked(0)
        except AXError as error:
            if error.reason != "unchecked":
                raise
        else:
            raise AssertionError("The Float control remained checked after docking")
    else:
        updated.expect_checked()
    time.sleep(.5)


def red_bounds(ui):
    # Capture in memory without an OCR pass so the release motion can be sampled.
    buffer = BytesIO()
    buffer.name = "frame.bmp"
    ui.screen.captureScreen(buffer)
    r, g, b = Image.open(buffer).convert("RGB").split()
    mask = ImageChops.subtract(r, ImageChops.lighter(g, b)).point(lambda channel: 255 if channel > 105 else 0)
    # Ignore isolated red artwork. Each horizontal stroke spans most of a pane.
    raw = mask.tobytes()
    rows = [y for y in range(mask.height) if raw.count(b"\xff", y * mask.width, (y + 1) * mask.width) > 100]
    if not rows:
        raise AssertionError("Missing focused pane outline")
    return min(rows), max(rows)


def float_drag(ui, ax, baseline):
    title = ax.get_by_id("pane-drag-handle/0")
    body = library(ax, 0)
    initial = body.frame()
    if initial[2] >= baseline[2] or initial[3] >= baseline[3]:
        raise AssertionError("Floating a split pane did not make room to move it")
    from .pane_drag import dragging
    host = native_frame(ui)
    x, y = center(title.frame())
    with dragging(ui, (x, y), (x + 70, y + 55)):
        if near(body.frame(), initial):
            raise AssertionError("The floating pane did not follow a held drag")
        ui.key("esc")
    if not near(body.frame(), initial):
        raise AssertionError("Cancelling a floating drag changed its position")

    ui.screen.mouseMove(x, y)
    ui.screen.mouseDown(1)
    try:
        for step in range(1, 13):
            ui.screen.mouseMove(x + (right(host) - x - 2) * step // 12,
                                y + (bottom(host) - y - 2) * step // 12)
            time.sleep(.03)
        time.sleep(.3)
        held = body.frame()
        # The library body is inset by its border. The held pane may cross
        # the Comfortable padding, but never the sidebar or window edge.
        dx, dy = right(held) - right(baseline), bottom(held) - bottom(baseline)
        if not (6 <= dx <= 9 and 6 <= dy <= 9 and bottom(host) - 3 <= bottom(held) <= bottom(host)):
            raise AssertionError(f"Held pane did not reach the outer corner: {held} vs {baseline}")
        edge = red_bounds(ui)[1]
    finally:
        ui.screen.mouseUp(1)
    deadline = time.monotonic() + .6
    samples = []
    while time.monotonic() < deadline:
        samples.append(edge - red_bounds(ui)[1])
        if abs(samples[-1] - dy) <= 1 and any(0 < d < dy - 1 for d in samples):
            # The VNC server may hold the next request on a stationary screen.
            break
    if not samples or min(samples) < -1 or max(samples) > dy + 2:
        raise AssertionError("Floating pane escaped the workspace or jumped on release")
    time.sleep(.3)
    settled = body.frame()
    if not near((right(settled), bottom(settled)), (right(baseline), bottom(baseline)), tolerance=1):
        raise AssertionError("Floating pane did not settle back at the padded inset")
    if not any(0 < d < dy - 1 for d in samples):
        raise AssertionError("No intermediate frame sampled during the return to padding")
    print("Held padding traversal and release samples (px)", dx, dy, samples, flush=True)

    # Stay just below the Above toolbar to avoid creating a new tab.
    drag(ui, center(title.frame()), (host[0] + 2, baseline[1] - 32))
    moved = body.frame()
    if not near(moved[:2], baseline[:2]) or near(moved, held):
        raise AssertionError("Title drag failed to reach the opposite padded corner")


def floating(ui, app):
    with preserve_workspace(ui, app, playable=False) as root, preferences(ui, app, root) as base:
        configure(ui, base, "comfortable", "always")
        ui.shell(base + r"""
            sed -Ei '' '/^(PaneActiveEdges|PaneHighlightColor|PaneHighlightOpacity|PaneAnimation)=/d' "$localcfg"
            printf '\nPaneActiveEdges=true\nPaneHighlightColor=red\nPaneHighlightOpacity=100\nPaneAnimation=natural\n' >> "$localcfg"
        """)
        ax = start(ui, app)
        original = library(ax, 0).frame()
        ax.get_by_id("move_pane_to_new_tab").expect_absent()
        button(ax, 0, *CONTROLS[2]).expect_disabled()
        button(ax, 0, *CONTROLS[0]).click()
        divider(ax, 0).wait_until_visible()
        time.sleep(.5)
        initial_pair = [library(ax, i).frame() for i in (0, 1)]
        ui.screen.mouseMove(*center(button(ax, 0, *CONTROLS[2]).frame()))
        ui.wait("Float Pane", timeout=5)
        toggle_float(ax, 0)
        ui.screen.mouseMove(*center(button(ax, 0, "toggle_float_pane", "Dock Pane").frame()))
        ui.wait("Dock Pane", timeout=5)
        float_drag(ui, ax, original)
        host = native_frame(ui)
        drag(ui, (right(host) - 2, center(host)[1]), (host[0] + 470, center(host)[1]))
        small = native_frame(ui)
        if small[2] >= host[2] - 100 or right(library(ax, 0).frame()) > right(small) - 4:
            raise AssertionError("Floating pane was not contained after launcher shrink")
        drag(ui, (right(small) - 2, center(small)[1]), (right(host) - 2, center(small)[1]))
        toggle_float(ax, 0, dock=True)
        if not near(native_frame(ui), host) or not all(
                near(library(ax, i).frame(), frame) for i, frame in enumerate(initial_pair)):
            raise AssertionError("Docking did not restore the original pair")
        split = divider(ax, 0)
        split.wait_until_visible()
        time.sleep(.5)
        resize(ui, split, x=center(split.frame())[0] + 65)
        pair = [library(ax, i).frame() for i in (0, 1)]
        toggle_float(ax, 1)
        split.expect_absent()
        if not near(library(ax, 0).frame(), original):
            raise AssertionError("Docked sibling did not fill the workspace")
        drag(ui, center(ax.get_by_id("pane-drag-handle/1").frame()), (host[0] + 5, original[1] - 32))
        if not near(library(ax, 1).frame()[:2], original[:2]):
            raise AssertionError("The floating split leaf did not follow its title")
        toggle_float(ax, 1, dock=True)
        split.wait_until_visible()
        if not all(near(library(ax, i).frame(), rect) for i, rect in enumerate(pair)):
            raise AssertionError("Docking lost the original split order or ratio")


        ui.stop(app, menu=False)
        for layout in ("above", "below", "left", "right"):
            toolbar_drop(ui, app, base, layout)


def toolbar_drop(ui, app, base, layout):
    from . import tab_count
    from .pane_drag import dragging

    ui.shell(base + f"""sed -i '' 's/^ToolbarLayout=.*/ToolbarLayout={layout}/' "$localcfg" """)
    ax = start(ui, app)
    toolbar = ax.get_by_id("workspace-toolbar")
    tab_count(ui, 1)
    original = library(ax, 0).frame()
    host = native_frame(ui)
    x, y, w, h = toolbar.frame()
    target = center((x, y, w, h))
    vertical = layout in ("left", "right")
    axis = 0 if vertical else 1
    if vertical != (h > w) or (target[axis] < center(host)[axis]) != (layout in ("left", "above")):
        raise AssertionError(f"Toolbar did not occupy the {layout} edge")

    button(ax, 0, *CONTROLS[2]).expect_disabled()
    button(ax, 0, *CONTROLS[0]).click()
    library(ax, 1).wait_until_visible()
    time.sleep(.5)
    toggle_float(ax, 1)
    title = ax.get_by_id("pane-drag-handle/1")
    initial = library(ax, 1).frame()
    preview = ax.get_by_id("float-tab-preview")
    first = ax.get_by_id("workspace-tab/0")
    start_slot = center(first.frame())
    title_frame = title.frame()
    press = center(title_frame)
    grab = tuple(p - origin for p, origin in zip(press, title_frame[:2]))

    def check_preview(pointer):
        expected = tuple(p - offset for p, offset in zip(pointer, grab))
        if not near(preview.frame()[:2], expected, tolerance=3):
            raise AssertionError("The tab preview moved away from its original grab point")

    with dragging(ui, press, target):
        preview.wait_until_visible()
        check_preview(target)
        library(ax, 1).expect_absent()
        if not vertical:
            new_tab = center(ax.get_by_id("new-tab").frame())
            ui.screen.mouseMove(*new_tab)
            time.sleep(.3)
            check_preview(new_tab)
        ui.screen.mouseMove(*center(original))
        time.sleep(.4)
        preview.expect_absent()
        library(ax, 1).wait_until_visible()
        ui.key("esc")
    tab_count(ui, 1)
    if not near(initial, library(ax, 1).frame()):
        raise AssertionError("Cancelling the toolbar preview moved the floating pane")
    with dragging(ui, press, target):
        preview.wait_until_visible()
        ui.screen.mouseMove(*start_slot)
        time.sleep(.45)
        check_preview(start_slot)
        along = 1 if vertical else 0
        if not vertical and right(first.frame()) > ax.get_by_id("new-tab").frame()[0]:
            raise AssertionError("A shifted tab overlaps the New Tab button")
    tab_count(ui, 2)
    if center(ax.get_by_id("workspace-tab/1").frame())[along] >= center(first.frame())[along]:
        raise AssertionError("Toolbar drop did not retain the preview order")
    preview.expect_absent()
    button(ax, 0, *CONTROLS[2]).expect_disabled()
    if not near(library(ax, 1).frame(), original):
        raise AssertionError(f"{layout}: new tab did not dock the dragged pane")
    library(ax, 0).expect_absent()
    ax.get_by_id("workspace-tab/0").click()
    library(ax, 1).expect_absent()
    if not near(library(ax, 0).frame(), original):
        raise AssertionError(f"{layout}: original tab lost its remaining Library")
    print(f"{layout}: reversed toolbar preview, cancelled and docked split pane", flush=True)
    ui.stop(app, menu=False)


def layout_recovery(ui, app):
    with preserve_workspace(ui, app, playable=False) as root, preferences(ui, app, root) as base:
        configure(ui, base, "comfortable", "always")
        ui.shell(base + r"""
            sed -Ei '' '/^(PaneActiveEdges|PaneHighlightColor|PaneHighlightOpacity)=/d' "$localcfg"
            printf '\nPaneActiveEdges=true\nPaneHighlightColor=red\nPaneHighlightOpacity=100\n' >> "$localcfg"
        """)
        ax = start(ui, app)
        button(ax, 0, *CONTROLS[0]).click()
        button(ax, 1, *CONTROLS[1]).click()
        library(ax, 2).wait_until_visible()
        columns, rows = divider(ax, 0), divider(ax, 1, rows=True)
        start_col, start_row = center(columns.frame())[0], center(rows.frame())[1]
        resize(ui, columns, x=start_col + 110)
        resize(ui, rows, y=start_row - 80)
        if (abs(center(columns.frame())[0] - start_col) < 65
                or abs(center(rows.frame())[1] - start_row) < 45):
            raise AssertionError("Both nested split dividers must move during the baseline drags")

        def layout():
            return [library(ax, i).frame() for i in range(3)]

        original = layout()
        native = native_frame(ui)
        button(ax, 2, *CONTROLS[3]).click()
        library(ax, 2).wait_until_visible()
        library(ax, 0).expect_absent()
        library(ax, 1).expect_absent()
        button(ax, 2, "zoom_pane", "Restore Pane Layout").click()
        library(ax, 0).wait_until_visible()
        if not all(near(a, b) for a, b in zip(original, layout())):
            raise AssertionError("Zoom restore changed the pane rectangles")

        change_appearance(ui, app, ax, base, style="compact")
        compact = layout()
        if not near(native_frame(ui), native):
            raise AssertionError("Changing pane style resized the native window")
        width, height = 425, 325
        drag(ui, (right(native) - 2, center(native)[1]), (native[0] + width, center(native)[1]))
        narrower = native_frame(ui)
        drag(ui, (center(narrower)[0], bottom(narrower) - 2), (center(narrower)[0], native[1] + height))
        smaller = native_frame(ui)
        if smaller[2] >= native[2] - 150 or smaller[3] >= native[3] - 100:
            raise AssertionError("Could not constrain both dimensions of the native launcher")
        layout()
        drag(ui, (right(smaller) - 2, center(smaller)[1]), (right(native) - 2, center(smaller)[1]))
        wider = native_frame(ui)
        drag(ui, (center(wider)[0], bottom(wider) - 2), (center(wider)[0], bottom(native) - 2))
        if not near(native_frame(ui), native) or not all(near(a, b) for a, b in zip(compact, layout())):
            raise AssertionError("Expanding the native window failed to restore the Compact layout")

        change_appearance(ui, app, ax, base, style="comfortable")
        if not all(near(a, b) for a, b in zip(original, layout())):
            raise AssertionError("Returning to Comfortable changed the original layout")
        # Check focus before invoking the pane-specific action, which can itself focus a pane.
        from ..launcher_settings.interface import red_edge_rows
        _, strokes = red_edge_rows(ui, min_width=125)
        x, y, width, height = original[2]
        if abs(strokes[min(strokes)][0] - x) > 18 or abs(max(strokes) - (y + height)) > 6:
            raise AssertionError("The lower right pane lost focus after resize and style changes")
        button(ax, 2, *CONTROLS[3]).click()
        library(ax, 0).expect_absent()
        library(ax, 1).expect_absent()
        library(ax, 2).wait_until_visible()
        button(ax, 2, "zoom_pane", "Restore Pane Layout").click()
        library(ax, 0).wait_until_visible()
        if not all(near(a, b) for a, b in zip(original, layout())):
            raise AssertionError("Focus or proportions failed to recover after the final zoom")
        print("Nested resize, zoom, focus, style and native launcher frame recovered", flush=True)


def live_owner(ui, base):
    return guest_check(ui, base + r"""
        pid=$(/usr/sbin/lsof -a -c java -t "$log" | sort -u)
        [[ "$pid" =~ ^[0-9]+$ ]] && printf '%s' "$pid"
    """, "Could not identify the tagged game process")


def live_frames(ui, owners):
    return tuple(native_frame(ui, owner) for owner in owners)


def frame_order(ui, owner):
    return ui.shell(f"{WINDOW_BOUNDS} {owner} order")


def wait_frames(ui, owners, predicate):
    deadline = time.monotonic() + 20
    while time.monotonic() < deadline:
        frames = live_frames(ui, owners)
        if predicate(frames):
            return frames
        time.sleep(.3)
    raise AssertionError("Native game frames did not reach the expected two-pane presentation")


def launch_game(ui, ax, base, tile, *, second=False):
    tile.click()
    if second:
        # Opening a game switches to the separate, initially collapsed game sidebar.
        ax.get_by_id("toggle-instance-sidebar", name="Show Instance Sidebar").click()
    ax.get_by_id("sidebar-launch").wait_until_actionable()
    game.mark_launch(ui, base)
    ax.get_by_id("sidebar-launch").click()
    wait_game(ui, base)
    return live_owner(ui, base)


def verify_game_float(ui, ax, owners, initial):
    toggle_float(ax, 1)

    def overlap(frames):
        back, front = frames
        return (back[2] > initial[0][2] + 100 and front[2] > 100 and front[3] > 100
                and back[0] <= front[0] + 3 and back[1] <= front[1] + 3
                and right(front) <= right(back) + 3 and bottom(front) <= bottom(back) + 3)

    back, front = wait_frames(ui, owners, overlap)
    # Drag the front game down and left, then check the overlapping native
    # regions receive clicks in the correct process, even after focus changes.
    title = ax.get_by_id("pane-drag-handle/1").frame()
    drag(ui, center(title), (back[0], bottom(back)))
    back, moved = wait_frames(ui, owners, lambda frames: overlap(frames)
                              and abs(frames[1][0] - frames[0][0]) < 5
                              and abs(bottom(frames[1]) - bottom(frames[0])) < 5)
    if near(front, moved) or right(back) - right(moved) < 30:
        raise AssertionError("Floating game did not move or left no accessible background")
    for owner, rect in ((owners[0], back), (owners[1], moved)):
        if not all(near(a, b) for a, b in zip(live_frames(ui, owners), (back, moved))):
            raise AssertionError("A game surface disappeared or changed before the overlap click")
        click_at(ui, (right(rect) - 30, bottom(rect) - 45, 2, 2))
        time.sleep(.5)
        if ui.shell(f"{WINDOW_BOUNDS} frontmost") != owner:
            if not all(near(a, b) for a, b in zip(live_frames(ui, owners), (back, moved))):
                raise AssertionError("A game surface disappeared or changed during the overlap click")
            raise AssertionError("Native click targeted the wrong overlapping game")
    toggle_float(ax, 1, dock=True)
    wait_frames(ui, owners, lambda frames: all(near(a, b) for a, b in zip(frames, initial)))
    print("Both native games received clicks and recovered their docked frames", flush=True)


def surface_games(ui, app):
    overlay_games(ui, app, check_surface=True)


def verify_game_content(ui, owners, frames):
    contrasts = []
    for active in (1, 0):
        x, y, width, height = frames[active]
        click_at(ui, (x + width // 10, y + height // 3, 2, 2))
        deadline = time.monotonic() + 12
        while time.monotonic() < deadline:
            time.sleep(.5)
            if ui.shell(f"{WINDOW_BOUNDS} frontmost") != owners[active]:
                continue
            ui.words()
            image = Image.open(BytesIO(ui.frame)).convert("L")
            headers, games = [], []
            for x, y, w, h in frames:
                lo, hi = image.crop((x + 8, y - 28, x + 120, y - 6)).getextrema()
                headers.append(hi - lo)
                lo, hi = image.crop((x + 15, y + 15, x + w - 15, y + h - 15)).getextrema()
                games.append(hi - lo)
            if min(headers) > 50 and min(games) > 60:
                contrasts.append(games)
                break
        else:
            raise AssertionError("Expected two visible game titles and game images")
    for index in (0, 1):
        if contrasts[index][index] < .9 * contrasts[1 - index][index]:
            raise AssertionError("Surface opacity faded the inactive game")
    if not all(near(a, b) for a, b in zip(frames, live_frames(ui, owners))):
        raise AssertionError("Surface opacity changed native game placement")


def overlay_games(ui, app, *, check_surface=False):
    with preserve_workspace(ui, app) as root, preferences(ui, app, root) as base:
        configure(ui, base, "comfortable", "always")
        if check_surface:
            guest_check(ui, base + r"""
                sed -Ei '' '/^(InactivePaneContentOpacity|InactivePaneSurfaceOpacity)=/d' "$localcfg"
                printf '\nInactivePaneContentOpacity=100\nInactivePaneSurfaceOpacity=0\n' >> "$localcfg"
            """, "Could not configure inactive game headers")
        left_base = fixture_paths(base)
        set_dimensions(ui, left_base, 800, 500)
        follower = "WoolPane" + uuid.uuid4().hex[:10]
        follower_base = base + f"follower={follower}\n"
        right_base = follower_base + r"""
            test -d "$follower" && test ! -L "$follower" && test -f "$follower/pane-$tag"
            log=$follower/.minecraft/logs/latest.log
        """
        guest_check(ui, follower_base + r"""
            test ! -e "$follower" && test ! -L "$follower"
            mkdir "$follower"
            touch "$follower/pane-$tag"
            mkdir "$follower/.minecraft"
            # Keep both software-rendered clients within the guest memory budget.
            sed -Ei '' '/^(OverrideMemory|MinMemAlloc|MaxMemAlloc)=/d' WoolSource/instance.cfg
            printf '\nOverrideMemory=true\nMinMemAlloc=256\nMaxMemAlloc=1024\n' >> WoolSource/instance.cfg
            cp WoolSource/mmc-pack.json "$follower/mmc-pack.json"
            cp WoolSource/.minecraft/options.txt "$follower/.minecraft/options.txt"
            sed "s/^name=.*/name=$follower/" WoolSource/instance.cfg > "$follower/instance.cfg"
        """, "Could not prepare the second synthetic Minecraft instance")
        try:
            ax = start(ui, app)
            button(ax, 0, *CONTROLS[0]).click()
            right_owner = launch_game(ui, ax, right_base, ax.get_by_id(f"pane/1/instance/{follower}"))
            left_owner = launch_game(ui, ax, left_base, ax.get_by_id("pane/0/instance/WoolSource"), second=True)
            owners = (left_owner, right_owner)
            initial = wait_frames(ui, owners, lambda frames: all(f[2] > 150 for f in frames) and right(frames[0]) <= frames[1][0])
            if check_surface:
                verify_game_content(ui, owners, initial)
                return
            verify_game_float(ui, ax, owners, initial)
            # Drag the inactive title without letting the game take mouse capture.
            from .pane_drag import dragging
            click_at(ui, initial[0])
            time.sleep(.6)
            if ui.shell(f"{WINDOW_BOUNDS} frontmost") != left_owner:
                raise AssertionError("Left game did not receive focus before title drag")
            x, y, _, _ = initial[1]
            with dragging(ui, (x + 35, y - 17), (x + 50, y + 60)):
                if tuple(frame_order(ui, owner) for owner in owners) != ("below", "below"):
                    raise AssertionError("Inactive game title drag did not raise the workspace")
            wait_frames(ui, owners, lambda frames: all(near(a, b) for a, b in zip(frames, initial))
                        and all(frame_order(ui, owner) == "above" for owner in owners))
            if ui.shell(f"{WINDOW_BOUNDS} frontmost") != left_owner:
                raise AssertionError("Cancelling an inactive game drag changed game focus")
            change_appearance(ui, app, ax, base, header="hover")
            host = native_frame(ui)
            handle = divider(ax, 0)
            resize(ui, handle, x=host[0] + 88)
            settled = wait_frames(ui, owners, lambda frames: 70 < frames[0][2] < 115 and frames[1][2] > 200)
            left, right_game = settled
            click_at(ui, right_game)
            time.sleep(.5)
            original_order = tuple(frame_order(ui, owner) for owner in owners)
            if original_order != ("above", "above"):
                raise AssertionError("Both tagged clients must be presented above the launcher before hover")
            focused = ui.shell(f"{WINDOW_BOUNDS} frontmost")
            if focused != right_owner:
                raise AssertionError("The right Java game did not receive focus before hover")

            ui.screen.mouseMove(left[0] + 25, left[1] + 19)
            time.sleep(.65)
            controls = button_frames(ax, 0, 5, host)
            zoom = overhang(controls[3], right_game[0])
            ui.screen.mouseMove(*center(zoom))
            time.sleep(.5)
            if ui.shell(f"{WINDOW_BOUNDS} frontmost") != focused:
                raise AssertionError("Hovering across the game divider changed native game focus")
            if tuple(frame_order(ui, owner) for owner in owners) != ("below", "below"):
                raise AssertionError("The shared header did not rise above both tagged game surfaces")

            def restored(frames):
                return (all(near(a, b) for a, b in zip(frames, settled))
                        and tuple(frame_order(ui, owner) for owner in owners) == original_order)

            ui.screen.mouseMove(*center(right_game))
            wait_frames(ui, owners, restored)
            ui.screen.mouseMove(left[0] + 25, left[1] + 19)
            time.sleep(.5)
            click_at(ui, zoom)
            wait_frames(ui, owners, lambda frames: frames[0][2] > host[2] // 2 and frames[1][2:] == (0, 0))
            button(ax, 0, "zoom_pane", "Restore Pane Layout").click()
            ui.screen.mouseMove(*center(right_game))
            wait_frames(ui, owners, restored)
            if (live_owner(ui, left_base), live_owner(ui, right_base)) != owners:
                raise AssertionError("The original game processes did not survive the overlay and restore")
            print("Two original Minecraft surfaces recovered after hover and a cross-divider Zoom click", flush=True)
        finally:
            # Quit only Java processes verified against these tagged fixture logs.
            failures = []
            for fixture in (left_base, right_base):
                try:
                    running = guest_check(ui, fixture + r"""
                        if test -f "$log" && test ! -L "$log" &&
                            /usr/sbin/lsof -a -c java -t "$log" >/dev/null 2>&1; then printf running; fi
                    """, "Could not check the tagged Java lifetime")
                    if running == "running":
                        request_client_quit(ui, fixture)
                except (RuntimeError, AssertionError) as error:
                    failures.append(error)
            if failures:
                raise RuntimeError("Could not confirm both tagged Minecraft clients exited") from failures[0]
            if ui.process and ui.process.poll() is None:
                ui.stop(app, menu=False)
            guest_check(ui, right_base + r"""
                ! /usr/sbin/lsof -t +D "$follower" >/dev/null 2>&1 || exit 45
                rm -rf -- "$follower"
            """, "Could not safely remove the closed synthetic game fixture")
