# SPDX-License-Identifier: GPL-3.0-only
"""Exercise real pointer drags between Library panes and tabs."""

from contextlib import contextmanager
import time

from PIL import ImageChops, ImageStat

from . import window_controls
from .pane_regression import CONTROLS, button, configure, divider, library, start
from ..launcher_settings.interface import frame, red_edge_rows
from ..launcher_settings.sorting import preferences
from ..launching.stop import preserve_workspace


@contextmanager
def dragging(ui, origin, point):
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


def expect_bounds(ui, expected):
    actual = active_bounds(ui)
    if any(abs(a - b) > 18 for a, b in zip(actual, expected)):
        raise AssertionError(f"Expected focused pane at {expected}, got {actual}")


def blue_change(before, after, box):
    def blue(image):
        r, _, b = ImageStat.Stat(image.crop(box)).mean
        return b - r

    return blue(after) - blue(before)


def verify_half(before, after, target, edge):
    opposite = {"up": "down", "down": "up", "left": "right", "right": "left"}
    changes = []
    for side in (edge, opposite[edge]):
        x, y, r, b = half(target, side)
        changes.append(blue_change(before, after, (x + 12, y + 12, r - 12, b - 12)))
    if changes[0] < 8 or abs(changes[1]) > changes[0] / 3:
        raise AssertionError(f"Unexpected accent coverage for {edge} half: {changes}")


def title_drag(ui, app):
    with preserve_workspace(ui, app, playable=False) as root, preferences(ui, app, root) as base:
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
            title = handle(ax, 0)
            title.wait_until_actionable()
            x, y, width, height = title.frame()
            ui.screen.mouseMove(x + width + 20, y + height // 2)
            plain = frame(ui)
            ui.screen.mouseMove(x + 35, y + height // 2)
            hovered = frame(ui)
            diff = ImageChops.difference(plain, hovered)
            cy = y + height // 2
            icon = x + 4, cy - 9, x + 22, cy + 9
            if max(ImageStat.Stat(diff.crop(icon)).mean) < 5:
                raise AssertionError(f"{pack}: the title did not replace the pane icon on hover")
            lo, hi = hovered.crop(icon).convert("L").getextrema()
            if hi - lo < 40:
                raise AssertionError(f"{pack}: missing move glyph")
            # Check the background in the icon gap and beside the text.
            glyph = hovered.crop(icon).convert("L")
            for box in ((6, 0, 12, 5), (6, 13, 12, 18), (0, 6, 5, 12), (13, 6, 18, 12), (7, 7, 11, 11)):
                if glyph.crop(box).getextrema()[1] < lo + (hi - lo) // 3:
                    raise AssertionError(f"{pack}: missing move glyph stroke at {box}")
            for offset in (23, width // 2):
                if width <= offset + 3 or max(ImageStat.Stat(diff.crop(
                        (x + offset, y + 3, x + offset + 3, y + 6))).median) < 2:
                    raise AssertionError(f"{pack}: missing hover background at {offset}")
            ui.screen.mouseMove(x + width + 20, y + height // 2)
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
        expect_bounds(ui, half(bounds, "left"))
        left, top, right, bottom = bounds
        origin = left + 36, top + 17

        # Drop back over the source. The preview must disappear without moving a pane.
        point = left + 60, top + 100
        preview = ax.get_by_id("pane-drag-preview")
        with dragging(ui, origin, point):
            image = frame(ui)
            x, y = point
            labels = ui.enlarged_words((x + 8, y + 8, x + 198, y + 42))
            if "sheep launcher" not in " ".join(label.lower() for label, _, _ in labels):
                raise AssertionError("Missing library title in drag preview")
            lo, hi = image.crop((x + 14, y + 14, x + 35, y + 34)).convert("L").getextrema()
            if hi - lo < 45:
                raise AssertionError("Missing artwork in drag preview")
        preview.expect_absent()
        expect_bounds(ui, half(bounds, "left"))
        divider(ax, 0).wait_until_visible()

        # Escape must suppress the pending drop even if the mouse is released
        # over a valid target after the preview has disappeared.
        target = half(bounds, "right")
        before = frame(ui)
        with dragging(ui, origin, ((target[0] + right) // 2, top + 17)):
            verify_half(before, frame(ui), target, "up")
            ui.key("esc")
            preview.expect_absent()
            ax.get_by_id("pane-drop-zone/1").expect_absent()
            expect_bounds(ui, half(bounds, "left"))
        divider(ax, 0).wait_until_visible()
        expect_bounds(ui, half(bounds, "left"))

        # Alternate axes so each move requires a real tree mutation.
        for split, (edge, target_side) in enumerate(zip(("up", "right", "down", "left"), ("right", "down", "left", "up")), start=1):
            target = half(bounds, target_side)
            x, y, r, b = target
            cx, cy = (x + r) // 2, (y + b) // 2
            point = {"up": (cx, y + 16), "right": (r - 16, cy),
                     "down": (cx, b - 16), "left": (x + 16, cy)}[edge]
            before = frame(ui)
            with dragging(ui, origin, point):
                verify_half(before, frame(ui), target, edge)
            divider(ax, split, rows=edge in ("up", "down")).wait_until_visible()
            handle(ax, int(edge in ("right", "down"))).wait_until_actionable()
            expected = half(bounds, edge)
            expect_bounds(ui, expected)
            origin = expected[0] + 36, expected[1] + 17

        # A nested destination must split its focused bottom leaf, not the whole tab.
        ax.get_by_id("new-tab").click()
        library(ax, 2).wait_until_visible()
        button(ax, 0, *CONTROLS[1]).click()
        library(ax, 3).wait_until_visible()
        expect_bounds(ui, half(bounds, "down"))
        ax.get_by_id("workspace-tab/0").click()
        library(ax, 0).wait_until_visible()
        _, toolbar_y = window_controls(ui)
        before = frame(ui)
        titles = sorted((x, y) for label, x, y in ui.labels
                        if "sheep launcher" in label.lower() and abs(y - toolbar_y) < 14)
        if len(titles) != 2:
            raise AssertionError(f"Expected two Library tab titles, found {len(titles)}")
        x, y = titles[1]
        with dragging(ui, origin, (x, y)):
            if blue_change(before, frame(ui), (x - 45, y - 10, x + 45, y + 6)) < 6:
                raise AssertionError("Destination tab did not highlight")
            library(ax, 0).wait_until_visible()
        library(ax, 2).wait_until_visible()
        for pane in (0, 2, 3):
            library(ax, pane).wait_until_visible()
        library(ax, 1).expect_absent()
        handle(ax, 2).wait_until_actionable()
        expect_bounds(ui, half(half(bounds, "down"), "right"))
        button(ax, 2, *CONTROLS[4]).click()
        library(ax, 0).expect_absent()
        library(ax, 3).wait_until_visible()
        ax.get_by_id("workspace-tab/0").click()
        library(ax, 1).wait_until_visible()
        divider(ax, 4).expect_absent()
