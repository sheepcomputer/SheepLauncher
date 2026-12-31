# SPDX-License-Identifier: GPL-3.0-only
"""Exercise real pointer drags between Library panes and tabs."""

from contextlib import contextmanager
import time

from PIL import ImageChops, ImageStat

from . import pointer_scale, window_controls
from .pane_regression import CONTROLS, button, center, configure, divider, guest_pixels, library, pixels, start
from ..launcher_settings.interface import frame, plain_background, red_edge_rows
from ..launcher_settings.sorting import preferences
from ..launching.stop import preserve_workspace


@contextmanager
def dragging(ui, origin, point, *, scale=1):
    origin, point = pixels(origin, scale), pixels(point, scale)
    ui.screen.mouseMove(*origin)
    time.sleep(.25)
    ui.screen.mouseDown(1)
    try:
        for step in range(1, 13):
            ui.screen.mouseMove(*(a + (b - a) * step // 12 for a, b in zip(origin, point)))
            time.sleep(.035)
        time.sleep(.35)
        yield
    finally:
        ui.screen.mouseUp(1)
        time.sleep(.6)


@contextmanager
def tab_strip(ui, app):
    with preserve_workspace(ui, app, playable=False) as root, preferences(ui, app, root) as base:
        configure(ui, base, "comfortable", "always")
        ui.shell(base + r"""
            sed -Ei '' '/^(RestoreWorkspace|TabIconCount|ToolbarBehavior)=/d' "$localcfg"
            printf '%s\n' 'RestoreWorkspace=false' 'TabIconCount=3' 'ToolbarBehavior=always' >> "$localcfg"
        """)
        yield base


def launch_tab_pair(ui, app, base, layout):
    ui.shell(base + f"""sed -i '' 's/^ToolbarLayout=.*/ToolbarLayout={layout}/' "$localcfg" """)
    ax = start(ui, app)
    ax.get_by_id("new-tab", name="New Tab").click()
    ax.get_by_id("workspace-tab/1").wait_until_visible()
    return ax


def tab_preview(ui, app):
    with tab_strip(ui, app) as base:
        for layout, axis, direction in (
            ("above", 1, 1), ("below", 1, -1), ("left", 0, 1), ("right", 0, -1),
        ):
            ax = launch_tab_pair(ui, app, base, layout)
            source = ax.get_by_id("workspace-tab/1")
            preview = ax.get_by_id("workspace-tab-preview/1")
            button(ax, 0, *CONTROLS[0]).click()
            split = divider(ax, 0).wait_until_visible()
            split_before = split.frame()
            slot = source.frame()
            strip = ax.get_by_id("workspace-tabs").frame()
            scale = pointer_scale(ui)
            press = center(slot)
            edge = strip[axis] + (strip[axis + 2] if direction > 0 else 0)
            icon_box = tuple(value * scale for value in (
                slot[0] + 8, slot[1] + 3, slot[0] + 26, slot[1] + slot[3] - 3,
            ))

            def point_at(offset):
                at = list(press)
                at[axis] = edge + offset * direction
                return tuple(value * scale for value in at)

            source.expect_checked()
            before = frame(ui).convert("RGB").crop(icon_box)
            with dragging(ui, tuple(value * scale for value in press), point_at(-6)):
                preview.expect_absent(timeout=0)
                source.expect_absent(timeout=0)
                ui.screen.mouseMove(*point_at(6))
                preview.wait_until_visible()
                source.wait_until_visible()
                far = point_at(max(slot[axis + 2], preview.frame()[axis + 2]) + 70)
                ui.screen.mouseMove(*far)
                time.sleep(.2)
                ghost = frame(ui).convert("RGB").crop(icon_box)
                if not 1 < max(ImageStat.Stat(ghost).stddev) < max(ImageStat.Stat(before).stddev):
                    raise AssertionError(f"{layout}: ghost artwork is missing or fully opaque")
                ui.screen.mouseMove(*(value * scale for value in press))
                preview.expect_absent()
            source.expect_checked()
            with dragging(ui, tuple(value * scale for value in press), far):
                preview.wait_until_visible()
                source.wait_until_visible()
            preview.expect_absent()
            source.expect_checked()
            restored = frame(ui).convert("RGB").crop(icon_box)
            if max(ImageStat.Stat(restored).stddev) < max(ImageStat.Stat(before).stddev) * .8:
                raise AssertionError(f"{layout}: the landed tab did not regain its original icon contrast")
            if split.frame() != split_before or source.frame() != slot:
                raise AssertionError(f"{layout}: returning or placing the preview changed the pane or tab layout")
            ui.stop(app, menu=False)


def reorder_tabs(ui, app):
    with tab_strip(ui, app) as base:
        for layout, axis in (("above", 0), ("left", 1), ("right", 1), ("below", 0)):
            ax = launch_tab_pair(ui, app, base, layout)
            first = ax.get_by_id("workspace-tab/0")
            second = ax.get_by_id("workspace-tab/1")
            scale = pointer_scale(ui)
            origin = tuple(value * scale for value in center(second.frame()))
            destination = tuple(value * scale for value in center(first.frame()))
            with dragging(ui, origin, destination):
                ax.get_by_id("workspace-tab-preview/1").expect_absent(timeout=0)
            second.expect_checked()
            if center(second.frame())[axis] >= center(first.frame())[axis]:
                raise AssertionError(f"{layout}: dragging the second tab to the first slot did not reorder them")
            ui.stop(app, menu=False)


def active_bounds(ui):
    _, rows = red_edge_rows(ui, min_width=125)
    top = min(rows)
    return rows[top][0], top, rows[top][-1], max(rows)


def handle(ax, index):
    return ax.get_by_id(f"pane-drag-handle/{index}", name="Focus Sheep Launcher")


def half(box, edge):
    left, top, right, bottom = box
    cx, cy = (left + right) // 2, (top + bottom) // 2
    return {
        "left": (left, top, cx, bottom),
        "right": (cx, top, right, bottom),
        "up": (left, top, right, cy),
        "down": (left, cy, right, bottom),
    }[edge]


def expect_bounds(ui, expected, scale):
    actual = active_bounds(ui)
    if any(abs(a - b) > 18 * scale for a, b in zip(actual, expected)):
        raise AssertionError(f"Expected focused pane at {expected}, got {actual}")


def blue_change(before, after, box):
    def blue(image):
        r, _, b = ImageStat.Stat(image.crop(box)).mean
        return b - r

    return blue(after) - blue(before)


def verify_half(before, after, target, edge, scale):
    opposite = {"up": "down", "down": "up", "left": "right", "right": "left"}
    changes = []
    for side in (edge, opposite[edge]):
        x, y, r, b = half(target, side)
        changes.append(blue_change(before, after, (x + 12*scale, y + 12*scale, r - 12*scale, b - 12*scale)))
    if changes[0] < 8 or abs(changes[1]) > changes[0] / 3:
        raise AssertionError(f"Unexpected accent coverage for {edge} half: {changes}")


def title_drag(ui, app):
    with (preserve_workspace(ui, app, playable=False) as root, preferences(ui, app, root) as base,
          plain_background(ui, app, base)):
        configure(ui, base, "comfortable", "always")
        ui.shell(base + r"""
            sed -Ei '' '/^(InterfaceStyle|ColorScheme|DarkTheme|Theme|TabIconCount)=/d' "$localcfg"
            printf '\nInterfaceStyle=classic\nColorScheme=dark\nDarkTheme=dark\nTheme=dark\nTabIconCount=1\n' >> "$localcfg"
            sed -Ei '' '/^(PaneActiveEdges|PaneHighlightColor|PaneHighlightOpacity|InactivePaneContentOpacity|InactivePaneSurfaceOpacity|PaneAnimation)=/d' "$localcfg"
            printf '%s\n' PaneActiveEdges=true PaneHighlightColor=red PaneHighlightOpacity=100 \
                InactivePaneContentOpacity=100 InactivePaneSurfaceOpacity=100 PaneAnimation=natural >> "$localcfg"
        """)
        for pack in ("kubai-line", "kubai-two-tone", "kubai-line-solid", "workspace"):
            ui.shell(base + f"""
                sed -i '' '/^IconTheme=/d' "$localcfg"
                printf '\\nIconTheme={pack}\\n' >> "$localcfg"
            """)
            ax = start(ui, app)
            scale = pointer_scale(ui)
            title = handle(ax, 0)
            title.wait_until_actionable()
            x, y, width, height = pixels(title.frame(), scale)
            ui.screen.mouseMove(x + width + 20*scale, y + height // 2)
            plain = frame(ui)
            ui.screen.mouseMove(x + 35*scale, y + height // 2)
            hovered = frame(ui)
            diff = ImageChops.difference(plain, hovered)
            cy = y + height // 2
            icon = x + 4*scale, cy - 9*scale, x + 22*scale, cy + 9*scale
            if max(ImageStat.Stat(diff.crop(icon)).mean) < 5:
                raise AssertionError(f"{pack}: the title did not replace the pane icon on hover")
            lo, hi = hovered.crop(icon).convert("L").getextrema()
            if hi - lo < 40:
                raise AssertionError(f"{pack}: missing move glyph")
            glyph = hovered.crop(icon).convert("L")
            # A 12px glyph is centered in the 18px artwork slot.
            if glyph.point(lambda value: 255 if value > lo + (hi - lo) // 10 else 0).getbbox() != pixels((3, 3, 15, 15), scale):
                raise AssertionError(f"{pack}: move glyph did not occupy the centered 12px square")
            for box in ((7, 3, 11, 6), (7, 12, 11, 15), (3, 7, 6, 11), (12, 7, 15, 11), (8, 8, 10, 10)):
                if glyph.crop(pixels(box, scale)).getextrema()[1] < lo + (hi - lo) // 3:
                    raise AssertionError(f"{pack}: missing move glyph stroke at {box}")
            # Check the background in the icon gap and above the text.
            for offset in (23*scale, width // 2):
                if width <= offset + 3*scale or max(ImageStat.Stat(diff.crop(
                        (x + offset, y + 3*scale, x + offset + 3*scale, y + 6*scale))).median) < 2:
                    raise AssertionError(f"{pack}: missing hover background at {offset}")
            ui.screen.mouseMove(x + width + 20*scale, y + height // 2)
            cleared = ImageChops.difference(plain, frame(ui))
            if max(ImageStat.Stat(cleared.crop((x, y, x + width, y + height))).mean) > 2:
                raise AssertionError(f"{pack}: hover did not clear")
            print(f"{pack}: move glyph and title background visible", flush=True)
            if pack != "workspace":
                ui.stop(app, menu=False)

        bounds = active_bounds(ui)
        button(ax, 0, *CONTROLS[0]).click()
        library(ax, 1).wait_until_visible()
        handle(ax, 0).click()
        expect_bounds(ui, half(bounds, "left"), scale)
        left, top, right, bottom = bounds
        origin = left + 36*scale, top + 17*scale

        # Drop back over the source. The preview must disappear without moving a pane.
        point = left + 60*scale, top + 100*scale
        preview = ax.get_by_id("pane-drag-preview")
        handle_x, handle_y, _, _ = pixels(handle(ax, 0).frame(), scale)
        with dragging(ui, origin, point):
            image = frame(ui)
            x = point[0] - (origin[0] - handle_x)
            y = point[1] - (origin[1] - handle_y)
            labels = ui.enlarged_words((x, y, x + 190*scale, y + 34*scale))
            if "sheep launcher" not in " ".join(label.lower() for label, _, _ in labels):
                raise AssertionError("Missing library title in drag preview")
            lo, hi = image.crop((x + 3*scale, y + 6*scale, x + 27*scale, y + 26*scale)).convert("L").getextrema()
            if hi - lo < 45:
                raise AssertionError("Missing artwork in drag preview")
        preview.expect_absent()
        expect_bounds(ui, half(bounds, "left"), scale)
        divider(ax, 0).wait_until_visible()

        # Escape must suppress the pending drop even if the mouse is released
        # over a valid target after the preview has disappeared.
        target = half(bounds, "right")
        before = frame(ui)
        with dragging(ui, origin, ((target[0] + right) // 2, top + 17*scale)):
            verify_half(before, frame(ui), target, "up", scale)
            ui.key("esc")
            preview.expect_absent()
            ax.get_by_id("pane-drop-zone/1").expect_absent()
            expect_bounds(ui, half(bounds, "left"), scale)
        divider(ax, 0).wait_until_visible()
        expect_bounds(ui, half(bounds, "left"), scale)

        # Alternate axes so each move requires a real tree mutation.
        for split, (edge, target_side) in enumerate(zip(("up", "right", "down", "left"), ("right", "down", "left", "up")), start=1):
            target = half(bounds, target_side)
            x, y, r, b = target
            cx, cy = (x + r) // 2, (y + b) // 2
            point = {"up": (cx, y + 16*scale), "right": (r - 16*scale, cy),
                     "down": (cx, b - 16*scale), "left": (x + 16*scale, cy)}[edge]
            before = frame(ui)
            with dragging(ui, origin, point):
                verify_half(before, frame(ui), target, edge, scale)
            divider(ax, split, rows=edge in ("up", "down")).wait_until_visible()
            handle(ax, int(edge in ("right", "down"))).wait_until_actionable()
            expected = half(bounds, edge)
            expect_bounds(ui, expected, scale)
            origin = expected[0] + 36*scale, expected[1] + 17*scale

        # A nested destination must split its focused bottom leaf, not the whole tab.
        ax.get_by_id("new-tab").click()
        library(ax, 2).wait_until_visible()
        button(ax, 0, *CONTROLS[1]).click()
        library(ax, 3).wait_until_visible()
        expect_bounds(ui, half(bounds, "down"), scale)
        ax.get_by_id("workspace-tab/0").click()
        library(ax, 0).wait_until_visible()
        _, toolbar_y = window_controls(ui)
        before = frame(ui)
        titles = sorted((x, y) for label, x, y in ui.labels
                        if "sheep launcher" in label.lower() and abs(y - toolbar_y * scale) < 14 * scale)
        if len(titles) != 2:
            raise AssertionError(f"Expected two Library tab titles, found {len(titles)}")
        x, y = titles[1]
        # Keep the dragged preview clear of the color sample on the left of the tab.
        tx, ty, tw, th = pixels(ax.get_by_id("workspace-tab/1").frame(), scale)
        if not (tx < x < tx+tw and ty < y < ty+th):
            raise AssertionError("Destination label outside the tab")
        x = tx + tw - 20*scale
        sx, sy, sw, sh = pixels(handle(ax, 1).frame(), scale)
        sibling = (sx, sy, sx+sw, sy+sh)
        with dragging(ui, origin, (x, y)):
            time.sleep(.6)
            # Leave before the first deadline and return. The original timer
            # would now have switched tabs if leaving had not cancelled it.
            library(ax, 0).wait_until_visible()
            ui.screen.mouseMove(*titles[0])
            time.sleep(.5)
            ui.screen.mouseMove(x, y)
            entered = time.monotonic()
            # Avoid OCR latency inside the two-second tab switch deadline.
            time.sleep(.35)
            tint = blue_change(before, guest_pixels(ui), (tx+8*scale, y-10*scale, tx+98*scale, y+6*scale))
            if tint < 6:
                raise AssertionError(f"Destination tab did not highlight ({tint:.1f})")
            # LaunchServices may take longer than the 450ms left after the
            # early sample. Probe AX first, then sample the source tab's
            # right-hand title directly at 1.55s, before the 2s deadline.
            library(ax, 0).wait_until_visible(0)
            time.sleep(max(0, entered + 1.55 - time.monotonic()))
            early = guest_pixels(ui).crop(sibling)
            sampled = time.monotonic() - entered
            if sampled >= 2:
                raise AssertionError("Missed the pre-switch frame deadline")
            time.sleep(max(0, entered + 2.25 - time.monotonic()))
            library(ax, 2).wait_until_visible(1)
            late = guest_pixels(ui).crop(sibling)
            old_error = sum(ImageStat.Stat(ImageChops.difference(early, before.crop(sibling))).mean)
            new_error = sum(ImageStat.Stat(ImageChops.difference(early, late)).mean)
            print("Tab dwell sample seconds and source/destination errors", sampled, old_error, new_error, flush=True)
            if old_error + 5 >= new_error:
                raise AssertionError("Source split did not remain visible through the reset dwell interval")
            library(ax, 3).wait_until_visible()
            library(ax, 0).expect_absent()
            ui.key("esc")
            library(ax, 0).wait_until_visible()
            preview.expect_absent()
        library(ax, 1).wait_until_visible()
        library(ax, 2).expect_absent()
        expect_bounds(ui, half(bounds, "left"), scale)

        # Release well before the dwell deadline for the original shortcut.
        with dragging(ui, origin, (x, y)):
            pass
        library(ax, 2).wait_until_visible()
        for pane in (0, 2, 3):
            library(ax, pane).wait_until_visible()
        library(ax, 1).expect_absent()
        handle(ax, 2).wait_until_actionable()
        expect_bounds(ui, half(half(bounds, "down"), "right"), scale)
        button(ax, 2, *CONTROLS[4]).click()
        library(ax, 0).expect_absent()
        library(ax, 3).wait_until_visible()
        ax.get_by_id("workspace-tab/0").click()
        library(ax, 1).wait_until_visible()
        divider(ax, 4).expect_absent()

        # Dwell again and explicitly choose the left half of the upper pane,
        # away from the default insertion point beside the lower pane.
        button(ax, 0, *CONTROLS[0]).click()
        library(ax, 4).wait_until_visible()
        handle(ax, 0).click()
        with dragging(ui, origin, (x, y)):
            time.sleep(1.9)
            library(ax, 2).wait_until_visible(1)
            library(ax, 1).expect_absent()
            target = half(bounds, "up")
            before = frame(ui)
            ui.screen.mouseMove(left + 16*scale, (top + target[3]) // 2)
            verify_half(before, frame(ui), target, "left", scale)
        for pane in (1, 2, 3):
            library(ax, pane).wait_until_visible()
        library(ax, 4).expect_absent()
        expect_bounds(ui, half(target, "left"), scale)
        button(ax, 0, *CONTROLS[4]).click()
        library(ax, 1).expect_absent()
        library(ax, 2).wait_until_visible()
        ax.get_by_id("workspace-tab/0").click()
        library(ax, 4).wait_until_visible()
