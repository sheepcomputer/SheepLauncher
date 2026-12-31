# SPDX-License-Identifier: GPL-3.0-only
"""Check responsive pane headers, nested recovery and native game presentation."""

from io import BytesIO
import time
import uuid

from PIL import Image, ImageChops, ImageStat

from ax import AXError

from . import pointer_scale
from ..instance_management import shortcut_game as game
from ..instance_settings.window_layout_guards import fixture_paths, set_dimensions, wait_game
from ..instance_settings.window_size import guest_check, window_fixture
from ..java.instance_download import editor_close_position
from ..launcher_settings import open_page
from ..launcher_settings.interface import plain_background, saved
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
        sed -Ei '' '/^(ShowPaneSplitRight|ShowPaneSplitDown|ShowPaneMove|ShowPaneZoom|ShowPaneClose|ShowNewTab|ShowCommandPalette)=/d' "$localcfg"
        sed -Ei '' '/^(PaneStyle|PaneHeaderBehavior|PaneAnimation|PanePaddingX|PanePaddingY|ToolbarLayout|ToolbarBehavior)=/d' "$localcfg"
    """ + f"""
        printf '%s\\n' 'PaneStyle={style}' 'PaneHeaderBehavior={header}' 'PaneAnimation=off' \\
            'PanePaddingX=0' 'PanePaddingY=0' 'ToolbarLayout=above' 'ShowCommandPalette=true' >> "$localcfg"
    """, "Could not configure the synthetic workspace appearance")


def default_shortcuts(ui, base):
    # The tagged workspace fixture backs up and restores this file on exit.
    guest_check(ui, base + r"""
        test -f "$saved/$tag" && test ! -L "$settings" || exit 71
        if test -f "$settings"; then
            test -f "$saved/settings" && cmp -s "$settings" "$saved/settings" || exit 72
            if plutil -extract keybindings json -o - "$settings" >/dev/null 2>&1; then
                plutil -remove keybindings "$settings"
            fi
        fi
    """, "Could not isolate the default workspace shortcuts")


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


def pixels(coordinates, scale):
    return tuple(value * scale for value in coordinates)


def drag(ui, start, end, *, scale=1):
    # Existing callers supply framebuffer pixels. For point inputs, convert
    # each move after interpolation to preserve the gesture timing.
    ui.screen.mouseMove(*pixels(start, scale))
    ui.screen.mouseDown(1)
    try:
        # vncdotool mouseDrag calls doPoll, unavailable on macOS SelectReactor.
        steps = max(1, max(abs(a - b) for a, b in zip(start, end)) // 5)
        for step in range(1, steps + 1):
            point = (a + (b - a) * step // steps for a, b in zip(start, end))
            ui.screen.mouseMove(*pixels(point, scale))
            time.sleep(.015)
    finally:
        ui.screen.mouseUp(1)
    time.sleep(.45)


def resize(ui, handle, *, x=None, y=None, scale=1):
    at = center(handle.frame())
    drag(ui, at, (at[0] if x is None else x, at[1] if y is None else y), scale=scale)


def native_frame(ui, owner="sheep"):
    return tuple(map(int, ui.shell(f"{WINDOW_BOUNDS} {owner} frame").split()))


def window_geometry(ui, app):
    from . import native_control_position

    scale = pointer_scale(ui)

    def move(point, dx, dy):
        x, y = point
        drag(ui, (x * scale, y * scale), ((x + dx) * scale, (y + dy) * scale))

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
            visible_width, visible_height = map(int, ui.shell(f"{WINDOW_BOUNDS} visible").split())
            move(point, min(45, max(1, (visible_width - width) // 4)),
                  min(32, max(1, (visible_height - height) // 4)))
            moved = native_frame(ui)
            if moved[:2] == initial[:2] or moved[2:] != initial[2:]:
                raise AssertionError(f"Expected a move without resizing: {initial} to {moved}")
            x, y, width, height = moved
            corner = (x + width - 2, y + height - 2)
            move(corner, -88, -56)
            expected = native_frame(ui)
            # At a display edge AppKit can give the corner drag to one edge only.
            if expected[2] == width:
                left, top, w, h = expected
                move((left + w - 2, top + h // 2), -88, 0)
                expected = native_frame(ui)
            if expected[3] == height:
                left, top, w, h = expected
                move((left + w // 2, top + h - 2), 0, -56)
                expected = native_frame(ui)
            if expected[2] == width or expected[3] == height:
                raise AssertionError(f"Resize did not change both dimensions: {moved} to {expected}")
            print("Window frames before, moved, resized", initial, moved, expected, flush=True)
            position = native_control_position(ui, *expected[:2])
            ui.screen.mouseMove(*position)
            time.sleep(.2)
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
                    move(point, -36, -24)
                    expected = native_frame(ui)
                    if expected[:2] == actual[:2]:
                        raise AssertionError("Window did not move before quitting")
                ui.stop(app, menu=False)
            ui.shell(backup + """defaults write "$domain" "$key" -string '{{50000, 50000}, {8000, 8000}}'""")
            start(ui, app)
            x, y, width, height = native_frame(ui)
            screen_width, screen_height = map(int, ui.shell(f"{WINDOW_BOUNDS} screen").split())
            visible = tuple(map(int, ui.shell(f"{WINDOW_BOUNDS} visible").split()))
            # CGWindow rounds to whole points. Keep the same one-point bound as the
            # earlier restored-frame checks, and still require every edge on screen.
            if any(abs(a - b) > 1 for a, b in zip((width, height), visible)) or not (
                0 <= x and 0 <= y and x + width <= screen_width and y + height <= screen_height
            ):
                raise AssertionError(
                    f"Oversized offscreen frame was not fitted to the screen. Got {(x, y, width, height)}, "
                    f"visible {visible}, screen {(screen_width, screen_height)}"
                )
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
            # Use the default rail width independently of any previous customized layout.
            sed -Ei '' '/^(ToolbarLayout|LeftToolbarWidth)=/d' "$localcfg"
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

        print("Drag fixture window and left rail", native_frame(ui),
              ax.get_by_id("workspace-toolbar").frame(), flush=True)

        def blank_header(index):
            title = ax.get_by_id(f"pane-drag-handle/{index}").frame()
            controls = button(ax, index, *CONTROLS[0]).frame()
            if controls[0] - right(title) < 10:
                raise AssertionError(f"Pane {index} has no usable blank space between {title} and {controls}")
            return (right(title) + controls[0]) // 2, center(title)[1]

        ordered = sorted(range(3), key=lambda index: blank_header(index)[1])
        for index in ordered[:2]:
            verify_move(blank_header(index))
        lower = blank_header(ordered[-1])
        before = native_frame(ui)
        drag(ui, lower, (lower[0], lower[1] + 36))
        if native_frame(ui) != before:
            raise AssertionError("A lower pane header moved the launcher")


def click_at(ui, rect, *, scale=1):
    ui.screen.mouseMove(*pixels(center(rect), scale))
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
    position = editor_close_position(ui, preferences=True)
    ui.screen.mouseMove(*position)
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


def title_state(ui, library_x, first_button, scale):
    # Vision handles the full label. Compare a leading glyph and the first
    # letters in memory where the abbreviated label can be too short for OCR.
    _, cy = center(first_button)
    ui.words()
    region = pixels((library_x, cy - 11, first_button[0], cy + 11), scale)
    full = any("sheep launcher" in text.casefold() for text, _, _ in ui.enlarged_words(region))
    frame = Image.open(BytesIO(ui.frame)).convert("RGB")
    return (
        full,
        frame.crop(pixels((library_x + 6, cy - 8, library_x + 23, cy + 8), scale)),
        frame.crop(pixels((library_x + 31, cy - 6, library_x + 43, cy + 6), scale)),
    )


def pixel_difference(first, second):
    return max(ImageStat.Stat(ImageChops.difference(first, second)).mean)


def header_width(ui, app):
    with window_fixture(ui, app, playable=False) as root, preferences(ui, app, root) as base:
        for style in ("comfortable", "compact"):
            configure(ui, base, style, "always")
            ui.shell(base + r"""
                sed -i '' '/^RestoreWorkspace=/d' "$localcfg"
                printf '\nRestoreWorkspace=false\n' >> "$localcfg"
            """)
            ax = start(ui, app)
            button(ax, 0, *CONTROLS[0]).click()
            library(ax, 1).wait_until_visible()
            left = library(ax, 0).frame()[0]
            handle = divider(ax, 0)
            scale = pointer_scale(ui)
            title_states = []
            for width, count in ((300, 5), (210, 5), (170, 5), (110, 3 if style == "comfortable" else 4)):
                resize(ui, handle, x=left + width, scale=scale)
                pane = library(ax, 0).frame()
                native = native_frame(ui)
                span = (native[0], native[1], center(handle.frame())[0] - native[0], native[3])
                ui.screen.mouseMove(*pixels(center(pane), scale))
                time.sleep(.2)
                frames = button_frames(ax, 0, count, span)
                if count == 5:
                    title_states.append(title_state(ui, left, frames[0], scale))
            full, truncated, icon = title_states
            if (not full[0] or truncated[0] or icon[0]
                    or pixel_difference(full[1], icon[1]) > 8
                    or pixel_difference(full[2], truncated[2]) > 12
                    or pixel_difference(full[2], icon[2]) < 6):
                raise AssertionError("The header did not pass through full, truncated and icon-only titles")

            header_y = center(frames[0])[1]
            change_appearance(ui, app, ax, base, header="hover")
            resize(ui, handle, x=left + 88, scale=scale)
            pane = library(ax, 0).frame()
            ui.screen.mouseMove(*pixels((pane[0] + 25, header_y), scale))
            time.sleep(.5)
            frames = button_frames(ax, 0, 5, native_frame(ui))
            click_at(ui, overhang(frames[3], center(handle.frame())[0]), scale=scale)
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


def red_bounds(ui, held, scale):
    # Capture in memory without an OCR pass so the release motion can be sampled.
    buffer = BytesIO()
    buffer.name = "frame.bmp"
    # Encode only the bottom edge strip so frame processing fits between animation ticks.
    ui.screen.captureRegion(buffer, *pixels((held[0], bottom(held) - 24, held[2], 25), scale))
    r, g, b = Image.open(buffer).convert("RGB").split()
    mask = ImageChops.subtract(r, ImageChops.lighter(g, b)).point(lambda channel: 255 if channel > 105 else 0)
    # Ignore isolated red artwork. Each horizontal stroke spans most of a pane.
    raw = mask.tobytes()
    rows = [y for y in range(mask.height) if raw.count(b"\xff", y * mask.width, (y + 1) * mask.width) > 100 * scale]
    if not rows:
        raise AssertionError("Missing focused pane outline")
    return min(rows) / scale, max(rows) / scale


FLOAT_SIDES = ("left", "right", "top", "bottom", "top-left", "top-right", "bottom-left", "bottom-right")


def float_grip(ax, pane, side):
    return ax.get_by_id(f"float-resize-{pane}-{side}", name="Resize floating pane " + side.replace("-", " "))


def resize_float(ui, ax, pane, side, dx, dy, *, dwell=.3, scale=1):
    grip = float_grip(ax, pane, side)
    grip.run("visible", role="AXSlider")
    x, y = center(grip.frame())
    # Let the native game window observe pointer entry before mouse-down.
    ui.screen.mouseMove(*pixels((x, y), scale))
    time.sleep(dwell)
    drag(ui, (x, y), (x + dx, y + dy), scale=scale)


def check_float_resize(ui, ax, baseline, scale):
    from .pane_drag import dragging

    body = library(ax, 0)
    initial = body.frame()
    x, y, w, h = initial
    # Comfortable, Always, zero content padding: two borders and a 34-point header.
    outer = (w + 2, h + 36)

    def expect(expected):
        actual = body.frame()
        if not near(actual, expected, tolerance=1):
            raise AssertionError(f"Floating body {actual} did not match anchored bounds {expected}")

    for side in FLOAT_SIDES:
        left, top = "left" in side, "top" in side
        dx = 24 if left else -24 if "right" in side else 0
        dy = 20 if top else -20 if "bottom" in side else 0
        expected = x + dx*left, y + dy*top, w - abs(dx), h - abs(dy)
        resize_float(ui, ax, 0, side, dx, dy, scale=scale)
        expect(expected)
        if "-" in side:
            resize_float(ui, ax, 0, side, -dx, -dy, scale=scale)
        else:
            float_grip(ax, 0, side).run("fill", value=str(outer[0 if dx else 1]))
        expect(initial)
    print("All eight resize grips preserved opposite anchors, four AX writes restored size", flush=True)

    corner = float_grip(ax, 0, "bottom-right")
    corner.run("fill", value=str(outer[0]-20))
    expect((x, y, w-20, h-20))
    corner.run("fill", value="1")
    shrink = min(outer) - 96
    expect((x, y, w-shrink, h-shrink))
    corner.run("fill", value=str(outer[0]))
    expect(initial)
    print("Diagonal AX resize stopped at the first minimum and restored both dimensions", flush=True)

    start = center(corner.frame())
    with dragging(ui, start, (start[0]-35, start[1]-28), scale=scale):
        expect((x, y, w-35, h-28))
        ui.key("esc")
    expect(initial)

    # Drag past the allowed minimum, then use that same corner to reach both padded edges.
    resize_float(ui, ax, 0, "bottom-right", 50 - outer[0], 50 - outer[1], scale=scale)
    expect((x, y, 94, 60))
    host = native_frame(ui)
    drag(ui, center(float_grip(ax, 0, "bottom-right").frame()), (right(host)-2, bottom(host)-2), scale=scale)
    expect((x, y, right(baseline)-x, bottom(baseline)-y))
    resize_float(ui, ax, 0, "bottom-right", right(initial)-right(baseline), bottom(initial)-bottom(baseline), scale=scale)
    expect(initial)
    print("Escape restored bounds, 96-point minimum and padded right/bottom clamps verified", flush=True)


def sample_float_release(ui, host, body, baseline, start, phase, scale):
    x, y = start
    ui.screen.mouseMove(*pixels((x, y), scale))
    ui.screen.mouseDown(1)
    try:
        for step in range(1, 13):
            ui.screen.mouseMove(*pixels((x + (right(host) - x - 2) * step // 12,
                                         y + (bottom(host) - y - 2) * step // 12), scale))
            time.sleep(.03)
        time.sleep(.3)
        held = body.frame()
        # The library body is inset by its border. The held pane may cross
        # the Comfortable padding, but never the sidebar or window edge.
        dx, dy = right(held) - right(baseline), bottom(held) - bottom(baseline)
        if not (6 <= dx <= 9 and 6 <= dy <= 9 and bottom(host) - 3 <= bottom(held) <= bottom(host)):
            raise AssertionError(f"Held pane did not reach the outer corner: {held} vs {baseline}")
        edge = red_bounds(ui, held, scale)[1]
        # Vary the release phase relative to the guest display refresh.
        time.sleep(phase)
    finally:
        ui.screen.mouseUp(1)
    deadline = time.monotonic() + .6
    samples = []
    while time.monotonic() < deadline:
        # Keep VNC updating when the pointer would otherwise remain parked
        # against the window corner after release. No button is held here.
        ui.screen.mouseMove(*pixels((right(host) - 24 - len(samples) % 12, bottom(host) - 25), scale))
        samples.append(edge - red_bounds(ui, held, scale)[1])
        if abs(samples[-1] - dy) <= 1 and (any(0 < d < dy - 1 for d in samples) or len(samples) >= 6):
            # The VNC server may hold the next request on a stationary screen.
            break
    if not samples or min(samples) < -1 or max(samples) > dy + 2:
        raise AssertionError("Floating pane escaped the workspace or jumped on release")
    time.sleep(.3)
    settled = body.frame()
    if not near((right(settled), bottom(settled)), (right(baseline), bottom(baseline)), tolerance=1):
        raise AssertionError("Floating pane did not settle back at the padded inset")
    print("Held padding traversal and release samples (px)", dx, dy, samples, flush=True)
    return held, any(0 < d < dy - 1 for d in samples)


def float_drag(ui, ax, baseline, scale):
    title = ax.get_by_id("pane-drag-handle/0")
    body = library(ax, 0)
    initial = body.frame()
    if initial[2] >= baseline[2] or initial[3] >= baseline[3]:
        raise AssertionError("Floating a split pane did not make room to move it")
    from .pane_drag import dragging
    host = native_frame(ui)
    x, y = center(title.frame())
    with dragging(ui, (x, y), (x + 70, y + 55), scale=scale):
        if near(body.frame(), initial):
            raise AssertionError("The floating pane did not follow a held drag")
        ui.key("esc")
    if not near(body.frame(), initial):
        raise AssertionError("Cancelling a floating drag changed its position")

    # VNC can coalesce every intermediate animation frame. Retry the physical
    # release only after the previous attempt verified both endpoint bounds.
    for phase in (0, .012, .025):
        held, sampled = sample_float_release(ui, host, body, baseline, center(title.frame()), phase, scale)
        if sampled:
            break
    else:
        raise AssertionError("No intermediate frame sampled during the return to padding")

    # Stay just below the Above toolbar to avoid creating a new tab.
    drag(ui, center(title.frame()), (host[0] + 2, baseline[1] - 32), scale=scale)
    moved = body.frame()
    if not near(moved[:2], baseline[:2]) or near(moved, held):
        raise AssertionError("Title drag failed to reach the opposite padded corner")


def floating(ui, app):
    with (preserve_workspace(ui, app, playable=False) as root, preferences(ui, app, root) as base,
          plain_background(ui, app, base)):
        configure(ui, base, "comfortable", "always")
        ui.shell(base + r"""
            sed -Ei '' '/^(PaneActiveEdges|PaneHighlightColor|PaneHighlightOpacity|PaneAnimation|RestoreWorkspace)=/d' "$localcfg"
            printf '\nPaneActiveEdges=true\nPaneHighlightColor=red\nPaneHighlightOpacity=100\nPaneAnimation=natural\nRestoreWorkspace=false\n' >> "$localcfg"
        """)
        ax = start(ui, app)
        scale = pointer_scale(ui)
        original = library(ax, 0).frame()
        ax.get_by_id("move_pane_to_new_tab").expect_absent()
        button(ax, 0, *CONTROLS[2]).expect_disabled()
        button(ax, 0, *CONTROLS[0]).click()
        divider(ax, 0).wait_until_visible()
        time.sleep(.5)
        initial_pair = [library(ax, i).frame() for i in (0, 1)]
        ui.screen.mouseMove(*pixels(center(button(ax, 0, *CONTROLS[2]).frame()), scale))
        ui.wait("Float Pane", timeout=5)
        toggle_float(ax, 0)
        ui.screen.mouseMove(*pixels(center(button(ax, 0, "toggle_float_pane", "Dock Pane").frame()), scale))
        ui.wait("Dock Pane", timeout=5)
        check_float_resize(ui, ax, original, scale)
        float_drag(ui, ax, original, scale)
        host = native_frame(ui)
        drag(ui, (right(host) - 2, center(host)[1]), (host[0] + 470, center(host)[1]), scale=scale)
        small = native_frame(ui)
        if small[2] >= host[2] - 100 or right(library(ax, 0).frame()) > right(small) - 4:
            raise AssertionError("Floating pane was not contained after launcher shrink")
        drag(ui, (right(small) - 2, center(small)[1]), (right(host) - 2, center(small)[1]), scale=scale)
        toggle_float(ax, 0, dock=True)
        for side in FLOAT_SIDES:
            float_grip(ax, 0, side).expect_absent(0)
        if not near(native_frame(ui), host) or not all(
                near(library(ax, i).frame(), frame) for i, frame in enumerate(initial_pair)):
            raise AssertionError("Docking did not restore the original pair")
        split = divider(ax, 0)
        split.wait_until_visible()
        time.sleep(.5)
        resize(ui, split, x=center(split.frame())[0] + 65, scale=scale)
        pair = [library(ax, i).frame() for i in (0, 1)]
        toggle_float(ax, 1)
        split.expect_absent()
        if not near(library(ax, 0).frame(), original):
            raise AssertionError("Docked sibling did not fill the workspace")
        drag(ui, center(ax.get_by_id("pane-drag-handle/1").frame()), (host[0] + 5, original[1] - 32), scale=scale)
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
    scale = pointer_scale(ui)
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

    with dragging(ui, press, target, scale=scale):
        preview.wait_until_visible()
        check_preview(target)
        library(ax, 1).expect_absent()
        if not vertical:
            new_tab = center(ax.get_by_id("new-tab").frame())
            ui.screen.mouseMove(*pixels(new_tab, scale))
            time.sleep(.3)
            check_preview(new_tab)
        ui.screen.mouseMove(*pixels(center(original), scale))
        time.sleep(.4)
        preview.expect_absent()
        library(ax, 1).wait_until_visible()
        ui.key("esc")
    tab_count(ui, 1)
    if not near(initial, library(ax, 1).frame()):
        raise AssertionError("Cancelling the toolbar preview moved the floating pane")
    with dragging(ui, press, target, scale=scale):
        preview.wait_until_visible()
        ui.screen.mouseMove(*pixels(start_slot, scale))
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


def verify_focus(ui, pane, scale):
    # The two 2-point horizontal edges occupy four rows at 1x and eight at 2x.
    from ..launcher_settings.interface import red_edge_rows

    _, rows = red_edge_rows(ui, min_width=125, scale=scale)
    # Match the longest continuous edge rather than isolated red pixels
    # from artwork in a neighboring pane at the same height.
    stripe = rows[min(rows)]
    left, end = stripe[0], stripe[-1]
    if abs(left - pane[0] * scale) > 18 * scale or abs(max(rows) - bottom(pane) * scale) > 6 * scale:
        raise AssertionError(f"Active outline {(left, min(rows), end, max(rows))} is outside "
                             f"the expected pane {pixels(pane, scale)} at {scale}x")


def pane_command(ax, key, label):
    ax.get_by_id("open-command-palette").click()
    ax.get_by_id("palette-command-search").fill(label)
    item = ax.get_by_id(key, name=label).wait_until_actionable()
    if not {"id", "AXPress"}.issubset(item.inspect()):
        raise AssertionError(f"Missing accessible pane command {label}")
    item.click()
    ax.get_by_id("command-palette").expect_absent()


def focus_tab_bar(ui, app):
    with window_fixture(ui, app, playable=False) as root, preferences(ui, app, root) as base:
        configure(ui, base, "comfortable", "always")
        default_shortcuts(ui, base)
        ax = start(ui, app)
        ax.get_by_id("new-tab", name="New Tab").click()
        tabs = ax.get_by_id("workspace-tabs").wait_until_visible()
        second = ax.get_by_id("workspace-tab/1")
        second.expect_checked()
        scale = pointer_scale(ui)
        x, y, width, height = tabs.frame()
        borders = [pixels((x + 10, row, x + width - 10, row + 1), scale)
                   for row in (y, y + height - 1)]
        ui.screen.mouseMove(1, 1)
        from ..launcher_settings.interface import frame
        before = frame(ui)
        ui.key("meta-alt-m")
        for key, index in (("space", 1), ("left", 0), ("right", 1)):
            ui.key(key)
            ax.get_by_id(f"workspace-tab/{index}").expect_checked()
            after = frame(ui)
            for border in borders:
                difference = ImageChops.difference(before.crop(border), after.crop(border))
                if max(ImageStat.Stat(difference).mean) > 3:
                    raise AssertionError(f"The tab strip gained a focus border after {key}")
        library(ax, 1).wait_until_visible()
        print("Focused the tab bar and switched tabs with the keyboard.", flush=True)


def pane_commands(ui, app):
    """Exercise the workspace commands against real pane geometry and focus."""
    from . import tab_count

    with (window_fixture(ui, app, playable=False) as root, preferences(ui, app, root) as base,
          plain_background(ui, app, base)):
        configure(ui, base, "comfortable", "always")
        default_shortcuts(ui, base)
        ui.shell(base + r"""
            sed -Ei '' '/^PaneActiveEdges=/d; /^PaneHighlight/d' "$localcfg"
            printf '%s\n' PaneActiveEdges=true PaneHighlightColor=red PaneHighlightOpacity=100 \
                PaneHighlightAnimation=off >> "$localcfg"
        """)
        ax = start(ui, app)
        scale = pointer_scale(ui)
        first = library(ax, 0)
        original = first.frame()
        button(ax, 0, *CONTROLS[4]).expect_disabled()
        for index, direction in enumerate(("left", "right", "up", "down", "best_fit"), start=1):
            label = "Split Pane " + direction.replace("_", " ").title()
            pane_command(ax, "split_pane_" + direction, label)
            added = library(ax, index).wait_until_visible()
            before, after = first.frame(), added.frame()
            expected = direction
            if direction == "best_fit":
                expected = "right" if original[2] >= original[3] else "down"
            axis = 0 if expected in ("left", "right") else 1
            if (after[axis] < before[axis]) != (expected in ("left", "up")):
                raise AssertionError(f"{label} placed the new pane on the wrong side")
            if abs(after[axis] - before[axis]) < original[axis + 2] // 3:
                raise AssertionError(f"{label} did not separate the two library panes")
            verify_focus(ui, after, scale)
            ui.command_key("w")
            added.expect_absent()
            if not near(first.frame(), original):
                raise AssertionError(f"Closing the new pane after {label} changed the original")

        button(ax, 0, *CONTROLS[0]).click()
        second = library(ax, 6).wait_until_visible()
        title = ax.get_by_id("pane-drag-handle/0", name="Focus Sheep Launcher")
        click_at(ui, title.wait_until_actionable().frame(), scale=scale)
        verify_focus(ui, first.frame(), scale)
        for key, label, target in (
            ("focus_pane_right", "Focus Pane Right", second),
            ("focus_next_pane", "Focus Next Pane", first),
            ("focus_previous_pane", "Focus Previous Pane", second),
            ("navigate_back", "Navigate Back", first),
            ("navigate_forward", "Navigate Forward", second),
        ):
            pane_command(ax, key, label)
            verify_focus(ui, target.frame(), scale)
        left, right_side = first.frame(), second.frame()
        pane_command(ax, "move_pane_left", "Move Pane Left")
        if not near(first.frame(), right_side) or not near(second.frame(), left):
            raise AssertionError("Moving the focused pane did not exchange the two positions")
        pane_command(ax, "resize_pane_right", "Resize Pane Right")
        if second.frame()[2] <= left[2]:
            raise AssertionError("Directional resize did not widen the focused left pane")
        pane_command(ax, "balance_splits", "Balance Splits")
        if not near(second.frame(), left) or not near(first.frame(), right_side):
            raise AssertionError("Balancing did not restore equal pane widths")
        pane_command(ax, "move_pane_to_new_tab", "Move Pane to New Tab")
        tab_count(ui, 2)
        ax.get_by_id("workspace-tab/1").expect_checked()
        first.expect_absent()
        if not near(second.frame(), original):
            raise AssertionError("Moving the pane to a new tab did not fill the workspace")
        pane_command(ax, "palette-close-tab", "Close Tab")
        tab_count(ui, 1)
        first.wait_until_visible()
        second.expect_absent()
        pane_command(ax, "palette-close-tab", "Close Tab")
        tab_count(ui, 1)
        first.wait_until_visible()
        button(ax, 0, *CONTROLS[0]).click()
        library(ax, 7).wait_until_visible()
        button(ax, 1, *CONTROLS[1]).click()
        library(ax, 8).wait_until_visible()
        pane_command(ax, "close_other_panes", "Close Other Panes")
        first.expect_absent()
        library(ax, 7).expect_absent()
        if not near(library(ax, 8).frame(), original):
            raise AssertionError("Close Other Panes did not keep the selected pane")
        button(ax, 0, *CONTROLS[4]).expect_disabled()
        print("Verified directional splits, focus history, moving, resizing and closing panes.", flush=True)


def layout_recovery(ui, app):
    with (window_fixture(ui, app, playable=False) as root, preferences(ui, app, root) as base,
          plain_background(ui, app, base)):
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
        scale = pointer_scale(ui)
        resize(ui, columns, x=start_col + 110, scale=scale)
        resize(ui, rows, y=start_row - 80, scale=scale)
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
        drag(ui, (right(native) - 2, center(native)[1]), (native[0] + width, center(native)[1]), scale=scale)
        narrower = native_frame(ui)
        drag(ui, (center(narrower)[0], bottom(narrower) - 2), (center(narrower)[0], native[1] + height), scale=scale)
        smaller = native_frame(ui)
        if smaller[2] >= native[2] - 150 or smaller[3] >= native[3] - 100:
            raise AssertionError("Could not constrain both dimensions of the native launcher")
        layout()
        drag(ui, (right(smaller) - 2, center(smaller)[1]), (right(native) - 2, center(smaller)[1]), scale=scale)
        wider = native_frame(ui)
        drag(ui, (center(wider)[0], bottom(wider) - 2), (center(wider)[0], bottom(native) - 2), scale=scale)
        if not near(native_frame(ui), native) or not all(near(a, b) for a, b in zip(compact, layout())):
            raise AssertionError("Expanding the native window failed to restore the Compact layout")

        change_appearance(ui, app, ax, base, style="comfortable")
        if not all(near(a, b) for a, b in zip(original, layout())):
            raise AssertionError("Returning to Comfortable changed the original layout")
        # Check focus before invoking the pane-specific action, which can itself focus a pane.
        verify_focus(ui, original[2], scale)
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


def wait_frames(ui, owners, predicate, *, stage="presentation"):
    deadline = time.monotonic() + 20
    while time.monotonic() < deadline:
        frames = live_frames(ui, owners)
        if predicate(frames):
            return frames
        time.sleep(.3)
    raise AssertionError(f"Native game frames did not reach the expected two-pane {stage}: {frames}")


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


def wait_for_both_titles(ui, owners, frames, scale):
    # A global title search can find the first game while the second is loading.
    def title(words, bounds):
        left, top, right, bottom = bounds
        labels = ["".join(word.casefold().split()) for word, x, y in words
                  if left <= x < right and top <= y < bottom]
        return (any("quitgame" in word for word in labels)
                and any("singleplayer" in word or "multiplayer" in word for word in labels))

    regions = [pixels((x, y, x + w, y + h), scale) for x, y, w, h in frames]
    settled = 0
    deadline = time.monotonic() + 180
    while time.monotonic() < deadline:
        words = ui.words()
        ready = [title(words, area) or title(ui.enlarged_words(area), area) for area in regions]
        if all(ready) and all(frame_order(ui, owner) == "above" for owner in owners):
            settled += 1
            if settled == 2:
                if not all(near(a, b) for a, b in zip(frames, live_frames(ui, owners))):
                    raise AssertionError("Game frames changed while both title screens were loading")
                print("Verified a separate title menu in each game frame.", flush=True)
                return
        else:
            settled = 0
        time.sleep(.5)
    raise AssertionError(f"Both game title screens must be visible and above Sheep, menu checks {ready}")


def guest_pixels(ui):
    buffer = BytesIO()
    buffer.name = "frame.bmp"
    ui.screen.captureScreen(buffer)
    return Image.open(buffer).convert("RGB")


def floating_menu_scale(ui, rect, scale):
    # The 1.20.1 client chooses its own GUI scale from the framebuffer.
    # In particular the narrow float can use 1x on a 2x guest display.
    x, y, width, height = rect
    bounds = pixels((x, y, x+width, y+height), scale)
    left, top, right, bottom = bounds
    deadline = time.monotonic() + 12
    while time.monotonic() < deadline:
        words = ui.words()
        for attempt in range(2):
            labels = {"".join(c for c in name.casefold() if c.isalpha()): (px, py)
                      for name, px, py in words if left <= px < right and top <= py < bottom}
            if "quitgame" in labels:
                qx, qy = labels["quitgame"]
                for name, dx, dy in (("singleplayer", 51, 84), ("multiplayer", 51, 60), ("options", 102, 0)):
                    if name not in labels:
                        continue
                    px, py = labels[name]
                    unit = round((qy-py) / dy) if dy else round((qx-px) / dx)
                    if (unit > 0 and 164*unit <= right-left and 81*unit <= bottom-top
                            and abs(qx-px-dx*unit) <= 14*unit and abs(qy-py-dy*unit) <= 14*unit):
                        print("Floating game width height display and GUI scales", width, height, scale, unit, flush=True)
                        return unit
            if not attempt:
                words += ui.enlarged_words(bounds)
        time.sleep(.25)
    raise AssertionError("Could not measure the menu in the floating game frame")


def game_title_box(width, unit):
    return width//2 - 82*unit, 25*unit, width//2 + 82*unit, 81*unit


def sample_held_frame(ui, step, positions, previous, original, match):
    # The game agent can prewarm a floating capture for 100 ms. A VNC frame
    # sampled at that boundary may still show the previous pointer position.
    # Keep the button down at this checkpoint until the title catches up.
    expected = positions[-1]
    missing = False
    started = time.monotonic()
    time.sleep(.1)
    while True:
        image = guest_pixels(ui)
        elapsed = time.monotonic() - started
        native, scaled = match(image, expected)
        score = min(native, scaled)
        stale = min(match(image, original))
        prior = stale if previous == original else min(match(image, previous))
        print("Held title native scaled", round(native, 1), round(scaled, 1), flush=True)
        print("Held title step ms expected stale previous", step, round(elapsed * 1000),
              round(score, 1), round(stale, 1), round(prior, 1), flush=True)
        if min(score, prior, stale) > 30:
            # An in-flight frame must show the title at an actual pointer
            # position. Intermediate positions never satisfy the checkpoint.
            errors = [min(match(image, rect)) for rect in positions[:-1]]
            print("Held intermediate title errors", *(round(value, 1) for value in errors), flush=True)
            if min(errors) > 30:
                missing = True
        reached = elapsed <= .3 and score <= 30 and score + 3 < min(stale, prior)
        if reached or time.monotonic() - started >= .3:
            if missing:
                raise AssertionError(f"Game title disappeared during held step {step}")
            if not reached:
                raise AssertionError(f"Game pixels did not track held step {step} within 300 ms")
            return image, score, stale
        time.sleep(.025)


def describe_held_title(reference, image, rect, scale, unit):
    """Diagnose a failed match in memory. Never use the fitted position to pass."""
    x, y, width, height = rect
    frame = image.crop(pixels((x, y, x+width, y+height), scale)).convert("L").resize(reference.size)
    size = (41, 14)
    target = reference.crop(game_title_box(reference.width, unit)).resize(size)

    def difference(a, b):
        return sum(ImageChops.difference(a, b).tobytes()) / (size[0]*size[1])

    for factor in sorted({unit, scale}):
        if 164*factor > frame.width or 81*factor > frame.height:
            continue
        x0, y0, x1, y1 = game_title_box(frame.width, factor)
        source = reference.crop((x0, y0, x1, y1))
        held = frame.crop((x0, y0, x1, y1))
        print("Held crop unit initial and current deviation error", factor,
              round(ImageStat.Stat(source).stddev[0], 1), round(ImageStat.Stat(held).stddev[0], 1),
              round(difference(source.resize(size), held.resize(size)), 1), flush=True)

        def measure(dx, dy):
            patch = frame.crop((x0+dx, y0+dy, x1+dx, y1+dy))
            return difference(patch.resize(size), target), dx, dy

        # Search around the requested point, then refine at pixel resolution.
        def search(xs, ys):
            return min(measure(dx, dy) for dx in xs for dy in ys
                       if 0 <= x0+dx and x1+dx <= frame.width and 0 <= y0+dy and y1+dy <= frame.height)

        _, best_x, best_y = search(range(-128, 129, 4), range(-24, 145, 4))
        error, dx, dy = search(range(best_x-3, best_x+4), range(best_y-3, best_y+4))
        print("Held title fit unit dx dy error", factor, dx, dy, round(error, 1), flush=True)


def wait_float_restored(ui, owners, back, front, grip, initial_grip, match, contrast):
    # The native window can regain its frame before the live layer gives
    # way to the game. Do not use that transition as the next reference.
    deadline = time.monotonic() + 5
    stable = 0
    while time.monotonic() < deadline:
        frames = live_frames(ui, owners)
        ordered = frame_order(ui, owners[1]) == "above"
        handle = grip.frame()
        image = guest_pixels(ui)
        error = min(match(image, front))
        deviation = contrast(image)
        ready = (frames == (back, front) and ordered and handle == initial_grip
                 and error <= 5 and deviation >= 25)
        stable = stable + 1 if ready else 0
        if stable >= 2:
            print("Restored game frame, grip and title error", round(error, 1), flush=True)
            print("Restored title deviation", round(deviation, 1), flush=True)
            return
        time.sleep(.15)
    print("Unsettled title deviation", round(deviation, 1), flush=True)
    print("Game restoration check", frames == (back, front), ordered, handle == initial_grip,
          round(error, 1), flush=True)
    raise AssertionError("Cancelled game gesture did not restore the frame, grip, order and title")


def live_float_drag(ui, ax, owners, back, front, *, resize, cancel, scale, unit):
    """Match the foreground client's title artwork while the mouse remains down."""
    back, front = wait_frames(ui, owners, lambda frames: near(frames[0], back) and near(frames[1], front))
    x, y, w, h = front
    grip = float_grip(ax, 1, "bottom-right") if resize else ax.get_by_id("pane-drag-handle/1")
    initial_grip = grip.frame()
    start = center(initial_grip)
    ui.screen.mouseMove(*pixels(start, scale))
    time.sleep(.3)
    bounds = pixels((x, y, x+w, y+h), scale)
    source = game_title_box(bounds[2]-bounds[0], unit)
    title = (bounds[0]+source[0], bounds[1]+source[1], bounds[0]+source[2], bounds[1]+source[3])

    def contrast(image):
        return ImageStat.Stat(image.crop(title).convert("L")).stddev[0]

    stable = 0
    deadline = time.monotonic() + 5
    while time.monotonic() < deadline:
        image = guest_pixels(ui)
        deviation = contrast(image)
        ready = (deviation >= 25 and grip.frame() == initial_grip
                 and frame_order(ui, owners[1]) == "above")
        stable = stable + 1 if ready else 0
        if stable >= 2:
            break
        time.sleep(.15)
    else:
        print("Unsettled title deviation", round(deviation, 1), flush=True)
        raise AssertionError("The floating game did not show stable title artwork above Sheep")
    print("Floating title deviation", round(deviation, 1), flush=True)
    reference = image.crop(bounds).convert("L")
    expected_title = reference.crop(source).resize((41, 14))

    def match(image, rect):
        # The host live layer scales the window; a native redraw keeps the logo centered.
        left, top, width, height = rect
        rendered = image.crop(pixels((left, top, left+width, top+height), scale)).convert("L")
        native = rendered.crop(game_title_box(rendered.width, unit))
        scaled = rendered.resize(reference.size).crop(source)
        candidates = (native, scaled)
        return tuple(ImageStat.Stat(ImageChops.difference(
            actual.resize(expected_title.size), expected_title)).mean[0] for actual in candidates)

    scores = []
    positions = []
    previous = front
    started = time.monotonic()
    ui.screen.mouseDown(1)
    try:
        for step in range(1, 13):
            dx, dy = (-5*step, -4*step) if resize else (-14*step, 2*step)
            ui.screen.mouseMove(*pixels((start[0]+dx, start[1]+dy), scale))
            time.sleep(.025)
            expected = (x, y, w+dx, h+dy) if resize else (x+dx, y+dy, w, h)
            positions.append(expected)
            if step % 4:
                continue
            try:
                image, score, stale = sample_held_frame(ui, step, positions, previous, front, match)
            except AssertionError:
                describe_held_title(reference, guest_pixels(ui), expected, scale, unit)
                try:
                    gx, gy = center(grip.frame())
                    print("Held grip expected actual", dx, dy, gx-start[0], gy-start[1], flush=True)
                except AXError:
                    print("Held grip unavailable", flush=True)
                raise
            scores.append((round((time.monotonic()-started)*1000), round(score, 1), round(stale, 1)))
            previous = expected
            positions.clear()
        # A second held sample detects a frozen panorama independently of geometry.
        left, top, width, height = expected
        panorama = pixels((left+15, top+height-85, left+width-15, top+height-35), scale)
        time.sleep(.45)
        latest = guest_pixels(ui)
        motion = ImageStat.Stat(ImageChops.difference(image.crop(panorama), latest.crop(panorama)))
        print("Held panorama mean RGB delta after 450ms", round(max(motion.mean), 2), flush=True)
        if max(motion.mean) < 2:
            raise AssertionError("Game panorama stayed static during the held gesture")
        if min(match(latest, expected)) > 30:
            raise AssertionError("Game image disappeared while holding the gesture")
        if cancel:
            ui.key("esc")
    finally:
        ui.screen.mouseUp(1)
    if cancel:
        wait_float_restored(ui, owners, back, front, grip, initial_grip, match, contrast)
    else:
        wait_frames(ui, owners, lambda frames: near(frames[0], back) and near(frames[1], expected))
    print("Held game resize" if resize else "Held game move", "elapsed ms and expected/stale image errors", scores,
          "cancelled" if cancel else "released", flush=True)


def verify_game_float(ui, ax, owners, initial, scale):
    x, y, width, height = initial[1]
    click_at(ui, (x + width // 10, y + height // 3, 2, 2), scale=scale)
    deadline = time.monotonic() + 10
    while ui.shell(f"{WINDOW_BOUNDS} frontmost") != owners[1]:
        if time.monotonic() >= deadline:
            raise AssertionError("The second game did not receive focus before floating")
        time.sleep(.3)
    try:
        toggle_float(ax, 1)
    except AXError:
        for control, label in ((button(ax, 1, *CONTROLS[2]), "Float"),
                               (button(ax, 1, CONTROLS[2][0], "Dock Pane"), "Dock"),
                               (float_grip(ax, 1, "bottom-right"), "resize grip")):
            try:
                control.wait_until_visible(0)
            except AXError:
                print("Missing game pane control", label, flush=True)
            else:
                print("Visible game pane control", label, flush=True)
        print("Native frames after Float", live_frames(ui, owners), flush=True)
        raise

    def overlap(frames):
        back, front = frames
        return (back[2] > initial[0][2] + 100 and front[2] > 100 and front[3] > 100
                and back[0] <= front[0] + 3 and back[1] <= front[1] + 3
                and right(front) <= right(back) + 3 and bottom(front) <= bottom(back) + 3)

    back, front = wait_frames(ui, owners, overlap, stage="floating layout")
    unit = floating_menu_scale(ui, front, scale)
    live_float_drag(ui, ax, owners, back, front, resize=False, cancel=True, scale=scale, unit=unit)
    live_float_drag(ui, ax, owners, back, front, resize=True, cancel=True, scale=scale, unit=unit)
    live_float_drag(ui, ax, owners, back, front, resize=True, cancel=False, scale=scale, unit=unit)
    resize_float(ui, ax, 1, "bottom-right", 60, 48, scale=scale)
    wait_frames(ui, owners, lambda frames: near(frames[0], back) and near(frames[1], front))
    # Move the native front surface's lower corner without disturbing its sibling.
    print("Native float before resize", back, front, float_grip(ax, 1, "bottom-right").frame(), flush=True)
    resize_float(ui, ax, 1, "bottom-right", -45, -35, scale=scale)
    reduced = (*front[:2], front[2]-45, front[3]-35)
    wait_frames(ui, owners, lambda frames: near(frames[0], back) and near(frames[1], reduced))
    resize_float(ui, ax, 1, "bottom-right", 45, 35, scale=scale)
    wait_frames(ui, owners, lambda frames: near(frames[0], back) and near(frames[1], front))
    print("Floating native game shrank and recovered with sibling frame unchanged", flush=True)
    resize_float(ui, ax, 1, "right", -30, 0, dwell=.065, scale=scale)
    narrower = (*front[:2], front[2]-30, front[3])
    wait_frames(ui, owners, lambda frames: near(frames[0], back) and near(frames[1], narrower))
    resize_float(ui, ax, 1, "right", 30, 0, dwell=.065, scale=scale)
    wait_frames(ui, owners, lambda frames: near(frames[0], back) and near(frames[1], front))
    print("Native right edge responded after 65 ms of pointer dwell", flush=True)
    live_float_drag(ui, ax, owners, back, front, resize=False, cancel=False, scale=scale, unit=unit)
    # Drag the front game down and left, then check the overlapping native
    # regions receive clicks in the correct process, even after focus changes.
    title = ax.get_by_id("pane-drag-handle/1").frame()
    drag(ui, center(title), (back[0], bottom(back)), scale=scale)
    back, moved = wait_frames(ui, owners, lambda frames: overlap(frames)
                              and abs(frames[1][0] - frames[0][0]) < 5
                              and abs(bottom(frames[1]) - bottom(frames[0])) < 5)
    if near(front, moved) or right(back) - right(moved) < 30:
        raise AssertionError("Floating game did not move or left no accessible background")
    for owner, rect in ((owners[0], back), (owners[1], moved)):
        if not all(near(a, b) for a, b in zip(live_frames(ui, owners), (back, moved))):
            raise AssertionError("A game surface disappeared or changed before the overlap click")
        click_at(ui, (right(rect) - 30, bottom(rect) - 45, 2, 2), scale=scale)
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


def verify_game_content(ui, owners, frames, scale):
    contrasts = []
    for active in (1, 0):
        x, y, width, height = frames[active]
        click_at(ui, (x + width // 10, y + height // 3, 2, 2), scale=scale)
        deadline = time.monotonic() + 12
        headers, games, samples = [], [], []
        while time.monotonic() < deadline:
            time.sleep(.5)
            if ui.shell(f"{WINDOW_BOUNDS} frontmost") != owners[active]:
                samples.clear()
                continue
            if any(frame_order(ui, owner) != "above" for owner in owners):
                samples.clear()
                continue
            for index, owner in enumerate(owners):
                if ui.shell(f"{WINDOW_BOUNDS} {owner} opacity") != "opaque":
                    raise AssertionError(f"Game {index} lost full opacity after focusing game {active}")
            ui.words()
            image = Image.open(BytesIO(ui.frame)).convert("L")
            headers, games = [], []
            for x, y, w, h in frames:
                lo, hi = image.crop(pixels((x + 8, y - 28, x + 120, y - 6), scale)).getextrema()
                headers.append(hi - lo)
                lo, hi = image.crop(pixels((x + 15, y + 15, x + w - 15, y + h - 15), scale)).getextrema()
                games.append(hi - lo)
            if min(headers) > 50 and min(games) > 60:
                samples.append(games)
                if len(samples) == 3:
                    contrasts.append(samples)
                    break
            else:
                samples.clear()
        else:
            if not games:
                raise AssertionError(f"Game pane {active} did not receive focus above Sheep")
            raise AssertionError(f"Expected two visible titles and images, contrast was {headers} and {games}")
    for index in (0, 1):
        inactive = min(sample[index] for sample in contrasts[index])
        active = max(sample[index] for sample in contrasts[1 - index])
        if inactive < .9 * active:
            raise AssertionError(f"Surface opacity faded game {index}, contrast {inactive} against {active}")
    if not all(near(a, b) for a, b in zip(frames, live_frames(ui, owners))):
        raise AssertionError("Surface opacity changed native game placement")


def verify_game_shortcuts(ui, ax, owners, initial, scale):
    """Send keyboard commands from each client and check both native frames."""
    def focus(index):
        x, y, width, height = initial[index]
        click_at(ui, (x + width // 10, y + height // 3, 2, 2), scale=scale)
        deadline = time.monotonic() + 10
        while time.monotonic() < deadline:
            if ui.shell(f"{WINDOW_BOUNDS} frontmost") == owners[index]:
                return
            time.sleep(.2)
        raise AssertionError(f"Game {index} did not receive focus before the shortcut")

    def restored(frames):
        return all(near(before, after) for before, after in zip(initial, frames))

    focus(1)
    ui.key("meta-alt-m")
    deadline = time.monotonic() + 10
    while ui.shell(f"{WINDOW_BOUNDS} launcher-active") != "yes":
        if time.monotonic() >= deadline:
            raise AssertionError("The tab-bar shortcut did not activate Sheep from the game")
        time.sleep(.2)
    ax.get_by_id("workspace-tabs").wait_until_visible()
    ax.get_by_id("workspace-tab/0").expect_checked()
    print("The global tab-bar shortcut activated Sheep from the game.", flush=True)
    for active in (1, 0):
        focus(active)
        ui.command_key("shift-enter")
        wait_frames(ui, owners, lambda frames: (
            frames[active][2] > initial[active][2] and frames[1-active][2:] == (0, 0)
        ), stage=f"keyboard zoom of game {active}")
        button(ax, active, "zoom_pane", "Restore Pane Layout").click()
        wait_frames(ui, owners, restored, stage="keyboard zoom recovery")
        focus(active)
        ui.command_key("w")
        cancel = ax.get_by_role("AXButton", name="Cancel").wait_until_actionable()
        ax.get_by_role("AXButton", name="Close Pane").wait_until_actionable()
        cancel.click()
        wait_frames(ui, owners, restored, stage="cancelled pane close")
        wait_for_both_titles(ui, owners, initial, scale)
    print("Each game zoomed independently. Cancelling Close Pane preserved both clients.", flush=True)
    pane_command(ax, "close_other_panes", "Close Other Panes")
    ax.get_by_role("AXButton", name="Cancel").wait_until_actionable()
    ax.get_by_role("AXButton", name="Close Other Panes").click()
    wait_frames(ui, owners, lambda frames: (
        frames[0][2] > initial[0][2] and frames[1][2:] == (0, 0)
    ), stage="confirmed Close Other Panes")
    ax.get_by_id("pane-divider/0").expect_absent()
    button(ax, 0, *CONTROLS[4]).click()
    ax.get_by_role("AXButton", name="Cancel").wait_until_actionable()
    ax.get_by_role("AXButton", name="Close Pane").click()
    ax.get_by_id("instance/WoolSource").wait_until_visible()
    wait_frames(ui, owners, lambda frames: all(f[2:] == (0, 0) for f in frames),
                stage="confirmed single game pane closure")
    print("Confirmed closing the other pane and then the last game pane.", flush=True)


def overlay_games(ui, app, *, check_surface=False):
    from ..launching.environments import library_groups

    # Group the other fixtures before creating the follower so both tagged
    # cards stay in the first row, even when a split halves the grid width.
    with (window_fixture(ui, app) as root, library_groups(ui, app, root),
          preferences(ui, app, root) as base):
        configure(ui, base, "comfortable", "always")
        default_shortcuts(ui, base)
        if check_surface:
            guest_check(ui, base + r"""
                sed -Ei '' '/^(InactivePaneContentOpacity|InactivePaneSurfaceOpacity)=/d' "$localcfg"
                printf '\nInactivePaneContentOpacity=100\nInactivePaneSurfaceOpacity=0\n' >> "$localcfg"
            """, "Could not configure inactive game headers")
        if not check_surface:
            # Avoid the intermittent HotSpot 17 C2 crash seen in Tart with paired games.
            ui.shell(base + r"""printf '\nOverrideJavaArgs=true\nJvmArgs=-XX:TieredStopAtLevel=1\n' >> WoolSource/instance.cfg""")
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
            for index in (0, 1):
                library(ax, index).wait_until_visible()
            right_owner = launch_game(ui, ax, right_base, ax.get_by_id(f"pane/1/instance/{follower}"))
            left_owner = launch_game(ui, ax, left_base, ax.get_by_id("pane/0/instance/WoolSource"), second=True)
            owners = (left_owner, right_owner)
            initial = wait_frames(ui, owners, lambda frames: (
                all(f[2] > 150 for f in frames) and right(frames[0]) <= frames[1][0]
            ), stage="initial split")
            scale = pointer_scale(ui)
            wait_for_both_titles(ui, owners, initial, scale)
            if check_surface:
                verify_game_content(ui, owners, initial, scale)
                verify_game_shortcuts(ui, ax, owners, initial, scale)
                if (live_owner(ui, left_base), live_owner(ui, right_base)) != owners:
                    raise AssertionError("Closing another pane stopped or replaced a game process")
                return
            verify_game_float(ui, ax, owners, initial, scale)
            # Drag the inactive title without letting the game take mouse capture.
            from .pane_drag import dragging
            click_at(ui, initial[0], scale=scale)
            time.sleep(.6)
            if ui.shell(f"{WINDOW_BOUNDS} frontmost") != left_owner:
                raise AssertionError("Left game did not receive focus before title drag")
            x, y, _, _ = initial[1]
            with dragging(ui, pixels((x + 35, y - 17), scale), pixels((x + 50, y + 60), scale)):
                if tuple(frame_order(ui, owner) for owner in owners) != ("below", "below"):
                    raise AssertionError("Inactive game title drag did not raise the workspace")
            wait_frames(ui, owners, lambda frames: all(near(a, b) for a, b in zip(frames, initial))
                        and all(frame_order(ui, owner) == "above" for owner in owners))
            if ui.shell(f"{WINDOW_BOUNDS} frontmost") != left_owner:
                raise AssertionError("Cancelling an inactive game drag changed game focus")
            change_appearance(ui, app, ax, base, header="hover")
            host = native_frame(ui)
            handle = divider(ax, 0)
            resize(ui, handle, x=host[0] + 88, scale=scale)
            settled = wait_frames(ui, owners, lambda frames: (
                70 < frames[0][2] < 115 and frames[1][2] > 200
            ), stage="narrow split")
            left, right_game = settled
            click_at(ui, right_game, scale=scale)
            time.sleep(.5)
            original_order = tuple(frame_order(ui, owner) for owner in owners)
            if original_order != ("above", "above"):
                raise AssertionError("Both tagged clients must be presented above the launcher before hover")
            focused = ui.shell(f"{WINDOW_BOUNDS} frontmost")
            if focused != right_owner:
                raise AssertionError("The right Java game did not receive focus before hover")

            ui.screen.mouseMove(*pixels((left[0] + 25, left[1] + 19), scale))
            time.sleep(.65)
            controls = button_frames(ax, 0, 5, host)
            zoom = overhang(controls[3], right_game[0])
            ui.screen.mouseMove(*pixels(center(zoom), scale))
            time.sleep(.5)
            if ui.shell(f"{WINDOW_BOUNDS} frontmost") != focused:
                raise AssertionError("Hovering across the game divider changed native game focus")
            if tuple(frame_order(ui, owner) for owner in owners) != ("below", "below"):
                raise AssertionError("The shared header did not rise above both tagged game surfaces")

            def restored(frames):
                return (all(near(a, b) for a, b in zip(frames, settled))
                        and tuple(frame_order(ui, owner) for owner in owners) == original_order)

            ui.screen.mouseMove(*pixels(center(right_game), scale))
            wait_frames(ui, owners, restored)
            ui.screen.mouseMove(*pixels((left[0] + 25, left[1] + 19), scale))
            time.sleep(.5)
            click_at(ui, zoom, scale=scale)
            wait_frames(ui, owners, lambda frames: frames[0][2] > host[2] // 2 and frames[1][2:] == (0, 0))
            button(ax, 0, "zoom_pane", "Restore Pane Layout").click()
            ui.screen.mouseMove(*pixels(center(right_game), scale))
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
