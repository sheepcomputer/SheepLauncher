# SPDX-License-Identifier: GPL-3.0-only
"""Check wheel routing with guest AX controls and in-memory display samples."""
from io import BytesIO
import time

from .accounts.instance_profile import select_instance
from .instance_content.server_refresh import servers_dat
from .instance_management.copy import fixture
from .instance_settings import quick_play
from .launcher_settings import appearance_packs as packs


def wheel(ui, point, direction, count):
    ui.screen.mouseMove(*point)
    time.sleep(.25)
    for _ in range(count):
        ui.screen.mousePress(direction)
        time.sleep(.09)
    time.sleep(.4)


def frame(ui):
    from PIL import Image
    ui.words()
    return Image.open(BytesIO(ui.frame)).convert("RGB")


def changed(before, after, box):
    from PIL import ImageChops
    diff = ImageChops.difference(before.crop(box), after.crop(box)).convert("L")
    return sum(diff.histogram()[12:]) > 80


def contained(ui, heading, point):
    x, y = heading
    a, b = point
    anchor = (x-35, y-9, x+35, y+9)
    content = (a-45, b-25, a+55, b+30)
    ui.screen.mouseMove(a, b)
    time.sleep(.5)
    start = frame(ui)
    for direction in (5, 4):
        wheel(ui, point, direction, 8)
        after = frame(ui)
        if changed(start, after, anchor):
            raise AssertionError("Outer Settings heading moved while scrolling the child")
        if changed(start, after, content):
            break
    else:
        raise AssertionError("No visible motion inside the nested Settings control")
    reverse = 9 - direction
    wheel(ui, point, reverse, 12)
    returned = frame(ui)
    if changed(start, returned, anchor) or not changed(after, returned, content):
        raise AssertionError("Reverse wheel did not move the nested control independently")
    wheel(ui, point, reverse, 4)
    edge = frame(ui)
    if changed(returned, edge, anchor) or changed(returned, edge, content):
        raise AssertionError("Wheel input at the start of the list did not stay contained")
    print("Child moved with stationary heading in both wheel directions", flush=True)


def outer(ui, heading, point):
    x, y = heading
    ui.screen.mouseMove(*point)
    time.sleep(.5)
    start = frame(ui)
    for direction in (5, 4):
        wheel(ui, point, direction, 4)
        if changed(start, frame(ui), (x-35, y-9, x+35, y+9)):
            print("Outer Settings content responds to wheel input", flush=True)
            return
    raise AssertionError("Outer Settings content did not scroll")


def launcher(ui, app):
    with packs.packs(ui, app, extra_icons=True) as base:
        ax, _ = packs.gallery(ui, app, False)
        # Narrow the 900-point Settings window so the icon grid wraps to three columns.
        left, top = map(int, ui.shell('"$HOME/SheepQA/runtime/window-bounds" prefs-close').split())
        right = left - 14 + 900
        ui.screen.mouseMove(right-1, top+200)
        time.sleep(.3)
        ui.screen.mouseDown(1)
        try:
            for amount in range(5, 101, 5):
                ui.screen.mouseMove(right-amount, top+200)
                time.sleep(.025)
        finally:
            ui.screen.mouseUp(1)
        for title in ("Dark Mode", "Icon Themes"):
            if title == "Icon Themes":
                ax.get_by_id("launcher-settings-search").fill("")
                packs.select_icon_themes(ax)
            time.sleep(.5)
            ui.wait(title)
            # Use the content heading, including when the sidebar has the same title.
            x, y = max(((x, y) for label, x, y in ui.labels + ui.enlarged_words()
                        if title.casefold() in label.casefold()
                        and (title != "Icon Themes" or top - 20 <= y <= top + 100)), key=lambda item: item[0])
            print("Testing", title, "at", x, y, flush=True)
            if title == "Dark Mode":
                selected = ax.within("dark-theme-options").get_by_id("theme-card/dark")
                selected.expect_selected()
                # The horizontal gallery lets vertical wheel input reach Settings.
                outer(ui, (x, y), (x+60, y+77))
            else:
                selected = ax.within("icon-theme-options").get_by_id("icon-theme/workspace")
                selected.expect_selected()
                contained(ui, (x, y), (x+45, y+110))
                preview = ax.get_by_id("icon-theme-preview-grid", name="Icon preview")
                if preview.wait_until_visible().inspect()[:2] != ["AXGroup", "id"]:
                    raise AssertionError("Expected an identified icon preview group")
                contained(ui, (x, y), (x+320, y+110))
                selected.expect_selected()
                ax.get_by_id("apply-icon-theme").expect_absent()
                ax.get_by_id("icon-theme-search").fill("Wool")
                ax.get_by_id("icon-theme/workspace").expect_absent()
        ui.stop(app, menu=False)
        packs.guest(ui, base + 'grep -qx DarkTheme=dark "$localcfg" && grep -qx IconTheme=workspace "$localcfg" || exit 75')


def picker_points(window, screen, choose, listing, row, scale):
    """Keep the wheel outside the list until both controls are visible."""
    left, top, width, height = window
    x, y, w, h = choose
    a, b, size, extent = listing
    rx, ry, rw, rh = row
    right = min(left + width, screen[0])
    bottom = min(top + height - 15, screen[1])
    if not (w >= 60 and h >= 20 and size >= 120 and extent >= 110 and rw >= 120 and rh >= 20
            and max(left + 45, 45) <= a <= x < x + w <= right + 1
            and max(top + 75, 0) <= y < y + h <= b + 1
            and a - 1 <= rx < rx + rw <= min(a + size, right) + 1
            and b <= ry < ry + rh <= min(b + extent, bottom)):
        return None
    heading = (x + w // 2, y + h // 2)
    # Point at the varying letters of the centered synthetic server names.
    item = (rx + rw // 2 - min(42, rw // 5), ry + rh // 2)
    outside = (a - 35, heading[1])
    return tuple((u * scale, v * scale) for u, v in (heading, item, outside))


def instance(ui, app):
    from ax import AXError
    from .engine import check_loading
    from .instance_settings.command_variables import guest_check
    from .modpacks.archives import single_pane
    from .workspace import pointer_scale
    from .workspace.custom_title import frame as front_window

    with single_pane(ui, app), fixture(ui, app, "scroll", unique=True) as root:
        base = quick_play.fixture_paths(root)
        entries = [(f"Grove {chr(65+i)*5}", f"127.0.0.1:{26000+i}") for i in range(24)]
        files = base + "cd WoolSource/.minecraft\n"
        seed = files + "test ! -L servers.dat && test ! -e servers.dat.next && test ! -L servers.dat.next || exit 91\n"
        guest_check(ui, seed + servers_dat(entries) + "cp servers.dat baseline\n",
                    "Could not seed the saved destinations")
        ax = select_instance(ui, app)
        quick_play.open_editor(ax, search=True).click()
        choose = ax.get_by_id("instance-quick-play-choose-server", name="Choose Server")
        loading = ax.get_by_id(quick_play.STATUS, name="Loading saved destinations…")
        check_loading(ui, choose, loading, role="AXGroup")
        listing = ax.get_by_id(quick_play.LIST, name="Saved servers")

        def option(i):
            name, address = entries[i]
            return ax.within(quick_play.LIST).get_by_id(
                f"instance-quick-play-destination-{i}", name=f"{name} · {address}")

        target = option(2)
        scale = pointer_scale(ui)
        window = front_window(ui)
        screen = tuple(d // scale for d in frame(ui).size)
        left, top, width, height = window
        anchor = ((left + 2 * width // 5) * scale, (top + height // 2) * scale)
        print("Opened the Quick Play chooser at display scale", scale, flush=True)
        for direction in (5, 4):
            for _ in range(9):
                # A clipped child can be absent from the guest accessibility tree.
                try:
                    points = picker_points(window, screen, choose.frame(0), listing.frame(0),
                                           target.frame(0), scale)
                    if points:
                        break
                except AXError as error:
                    if error.reason != "missing":
                        raise
                wheel(ui, anchor, direction, 2)
            else:
                continue
            break
        else:
            raise AssertionError("Could not reveal the saved server list")
        heading, point, outside = points
        listing.run("visible", role="AXList")
        for row in (option(0), target):
            if not {"id", "AXStaticText", "AXPress"}.issubset(row.wait_until_actionable().inspect()):
                raise AssertionError("Expected a pressable Quick Play list option")
        ui.wait("Grove", timeout=5)
        print("Quick Play heading and row located in the visible list", flush=True)
        start = choose.frame()
        contained(ui, heading, point)
        if choose.frame() != start:
            raise AssertionError("The chooser moved while scrolling its list")
        ax.get_by_id(quick_play.ADDRESS).run("value", value="")
        outer(ui, heading, outside)
        if choose.frame()[1] == start[1]:
            raise AssertionError("The chooser did not move with the outer Settings page")
        ax.get_by_id("instance-quick-play-enable").click()
        ax.get_by_id(quick_play.ADDRESS).wait_until_visible().expect_disabled()
        ui.stop(app, menu=False)
        quick_play.check_settings(ui, base, None)
        guest_check(ui, files + "cmp -s baseline servers.dat", "Scrolling modified the saved servers")
