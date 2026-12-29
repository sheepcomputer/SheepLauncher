# SPDX-License-Identifier: GPL-3.0-only
"""Check empty-state artwork using only synthetic guest content and in-memory frames."""
from io import BytesIO
import time

from PIL import Image, ImageChops

from .world_refresh import guest_check, set_filter
from ..instance_management.copy import fixture
from ..launcher_settings.console_settings import saved_console_preferences
from ..workspace import pointer_scale


def artwork(ui, status, kind, *, pane=None):
    print("Checking empty log artwork", kind, flush=True)
    status.wait_until_visible()
    info = status.inspect()
    if info != ["AXGroup", "id"]:
        raise AssertionError("Expected an identified non-interactive status")
    scale = pointer_scale(ui)
    if pane is None:
        x, y, width, height = status.frame()
    else:
        # The pane ID is dynamic and SheepAX exposes frames only for known IDs.
        # A new file view splits the Library into equal rows. Project the upper
        # content area onto the lower pane, excluding the 28pt search + padding.
        from ..workspace.pane_regression import divider
        x, _, width, _ = divider(pane, 0, rows=True).frame()
        _, y, _, height = pane.get_by_id("pane/0/library").frame()
        top = pane.get_by_id("pane-drag-handle/0").frame()[1]
        lower = pane.get_by_id("pane-drag-handle/1").frame()[1]
        y += lower-top + 44
        height -= 44
        print("Pane projected empty area", width, height, flush=True)
    if width < 188 or height < 90:
        raise AssertionError(f"Unexpected empty-state area {width}x{height}")
    cx, cy = (x + width/2)*scale, (y + height/2)*scale
    # Measure actual ink, excluding the SVG viewport's transparent padding.
    for attempt in range(4):
        time.sleep(.2)
        ui.words()
        with Image.open(BytesIO(ui.frame)) as raw:
            patch = raw.crop(tuple(round(v) for v in (
                cx-92*scale, cy-44*scale, cx+92*scale, cy+44*scale))).convert("RGB")
        background = patch.crop((0, 0, scale, patch.height)).resize(patch.size)
        mask = ImageChops.difference(patch, background).convert("L").point(lambda v: 255 if v > 23 else 0)
        split = 51 * scale
        icon = mask.crop((0, 0, mask.width, split)).getbbox()
        label = mask.crop((0, split, mask.width, mask.height)).getbbox()
        if not icon or not label:
            if attempt == 3:
                print("Missing empty log ink", kind, bool(icon), bool(label), width, height, scale, flush=True)
            continue
        left, top, right, bottom = icon
        a, b, c, d = label
        w, h = (right-left)/scale, (bottom-top)/scale
        gap = (b+split-bottom)/scale
        offset = max(abs(left+right-mask.width), abs(a+c-mask.width),
                     abs(top+split+d-mask.height))/(2*scale)
        if (16 <= w <= 30 and 19 <= h <= 30 and 8 <= gap <= 24
                and c-a >= 38*scale and offset <= 4):
            print(f"{kind}: {info[0]}, ink {w}x{h}pt, text gap {gap}pt, center error {offset}pt", flush=True)
            return
        if attempt == 3:
            print("Unexpected empty log ink", kind, "width height gap offset scale", w, h, gap, offset, scale, flush=True)
    raise AssertionError(f"{kind} expected centered 29pt artwork and label, got ink {icon}, {label} at {scale}x")


def exercise(ui, app):
    with saved_console_preferences(ui, app) as settings, fixture(ui, app, "empty-logs", unique=True) as root:
        guest_check(ui, settings + """
            sed -Ei '' '/^ConsoleAsPane=/d' "$local_cfg"
            echo ConsoleAsPane=false >> "$local_cfg"
        """, "Could not set inline console mode")
        base = root + """
            test -f "WoolSource/$tag"
            cd WoolSource/.minecraft
            test ! -L logs
        """
        guest_check(ui, base + "mkdir logs", "Could not create empty logs directory")
        ui.launch(app)
        ax = ui.ax(app)
        ax.get_by_id("instance/WoolSource").click(45)
        ax.get_by_id("sidebar-overview").click()
        ax.get_by_id("editor-nav-Console", name="Console").click()
        console = ax.get_by_id("console-empty", name="No console output available.")
        artwork(ui, console, "Console")
        print("Checking disabled Copy and Find Next on the empty console", flush=True)
        ax.get_by_id("console-copy").expect_disabled()
        ax.get_by_id("console-next").expect_disabled()
        other = ax.get_by_id("editor-nav-Other Logs", name="Other Logs")
        other.click()
        empty = ax.get_by_id("archived-logs-status", name="No logs found.")
        artwork(ui, empty, "Empty Other Logs")
        print("Checking disabled Select All and Delete on empty logs", flush=True)
        ax.get_by_id("logs-select-all").expect_disabled()
        ax.get_by_id("archived-logs-delete-selected").expect_disabled()
        query = ax.get_by_id("instance-content-filter", name="Filter items")
        bounds = query.frame()
        ui.stop(app, menu=False)

        guest_check(ui, base + "set -C; : > logs/zero.log", "Could not stage empty log")
        ui.launch(app)
        ax.get_by_id("instance/WoolSource").click(45)
        ax.get_by_id("sidebar-overview").click()
        other.click()
        view = ax.get_by_id("logs-view/0", name="View zero.log")
        view.wait_until_actionable()
        row = view.frame()
        set_filter(ui, query, "", "no-such-log")
        view.expect_absent()
        artwork(ui, empty, "Filtered Other Logs")
        if query.frame() != bounds:
            raise AssertionError("Filter geometry changed between empty states")
        set_filter(ui, query, "no-such-log", "")
        view.wait_until_actionable()
        empty.expect_absent()
        if row != view.frame():
            raise AssertionError("Log row moved after clearing the query")
        view.click()
        reader = ax.get_by_id("archived-log-empty", name="Empty log")
        artwork(ui, reader, "Empty reader")
        ax.get_by_id("console-copy").expect_disabled()
        reload = ax.get_by_id("archived-log-reload", name="Reload")
        position = reload.frame()
        guest_check(ui, base + "printf 'Synthetic output' > logs/zero.log", "Cannot populate log")
        reload.click()
        ax.get_by_id("console-output", name="Console output").wait_until_visible()
        ax.get_by_id("console-copy").wait_until_actionable()
        reader.expect_absent()
        if reload.frame() != position:
            raise AssertionError("Reload button shifted after content arrived")
        guest_check(ui, base + 'test "$(cat logs/zero.log)" = "Synthetic output"', "Reload changed the fixture")
