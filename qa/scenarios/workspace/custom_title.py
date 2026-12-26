# SPDX-License-Identifier: GPL-3.0-only
"""Measure native frames while dragging custom window chrome in the guest."""
import time

from . import open_creation, pointer_scale
from .pane_regression import WINDOW_BOUNDS, center, drag, start
from ..accounts.launch_account import account_window
from ..launcher_settings import open_page
from ..launching.stop import preserve_workspace


def frame(ui):
    return tuple(map(int, ui.shell(f"{WINDOW_BOUNDS} sheep-front").split()))


def exercise(ui, app):
    scale = pointer_scale(ui)

    def pixels(x, y):
        return round(x * scale), round(y * scale)

    def control(node, *, disabled=False):
        if disabled:
            node.expect_disabled()
        else:
            node.wait_until_actionable()
            if "AXPress" not in node.inspect():
                raise AssertionError("Missing header press action")
        point = pixels(*center(node.frame()))
        before = frame(ui)
        drag(ui, point, (point[0], point[1] + 58 * scale))
        if frame(ui) != before:
            raise AssertionError("Header control dragged its window")
        ui.screen.mouseMove(*point)
        time.sleep(.12)
        ui.screen.mousePress(1)
        time.sleep(.35)

    def chrome(name, ax, creation=False):
        prefix = "creation-" if creation else "history-"
        back = ax.get_by_id(prefix + "back", name="Back")
        forward = ax.get_by_id(prefix + "forward", name="Forward")
        x, y, width, height = frame(ui)
        bx, by, _, _ = back.frame()
        fx, _, fw, _ = forward.frame()
        if not (x < bx < fx < x + width and y <= by < y + 42):
            raise AssertionError("History buttons outside front window title")
        for region, dx, dy in (
            ("sidebar", 125, 32), ("margin", 8, 30), ("gap", bx-x-6, 22),
            ("title", fx+fw-x+23, 24), ("blank", width//2+40, 46 if creation else 40),
        ):
            before = frame(ui)
            point = (before[0]+dx, before[1]+dy)
            drag(ui, pixels(*point), pixels(point[0]+48, point[1]))
            after = frame(ui)
            mx, my = after[0]-before[0], after[1]-before[1]
            if (mx, my) != (0, 0):
                drag(ui, pixels(point[0]+mx, point[1]+my), pixels(point[0]+mx-48, point[1]+my))
            restored = frame(ui)
            if (abs(mx-48) > 3 or abs(my) > 3 or after[2:] != (width, height)
                    or restored[2:] != before[2:] or max(abs(a-b) for a, b in zip(restored, before)) > 2):
                raise AssertionError(f"{name} {region} moved {mx},{my} restore offset {restored[0]-before[0]},{restored[1]-before[1]}")
        control(forward, disabled=True)
        print(f"{name} title, gap, margin, blank and disabled Forward verified.", flush=True)
        return back, forward

    with preserve_workspace(ui, app, playable=False):
        ax = start(ui, app)
        open_page(ui, app, "General")
        ax.get_by_id("preferences-navigation/Minecraft").click()
        back, forward = chrome("Settings", ax)
        control(back)
        ax.get_by_id("launcher-settings-page", name="General").wait_until_visible()
        control(forward)
        ax.get_by_id("launcher-settings-page", name="Minecraft").wait_until_visible()
        ax.get_by_id("preferences-navigation/Environments").click()
        control(ax.get_by_id("environment-new"))
        ax.get_by_id("environment-name").wait_until_visible()
        ax.get_by_id("environment-nav-accounts").click()
        back, forward = chrome("Environment", ax)
        control(back)
        ax.get_by_id("environment-name").wait_until_visible()
        control(forward)
        ax.get_by_id("environment-nav-accounts", name="Accounts, selected").wait_until_visible()
        control(ax.get_by_id("environment-create-cancel"))
        ax.get_by_id("environment-new").wait_until_visible()
        ui.stop(app, menu=False)

        ax = start(ui, app)
        ax.get_by_id("instance/WoolSource").click()
        ax.get_by_id("sidebar-overview").click()
        ax.get_by_id("editor-nav-Minecraft").click()
        back, forward = chrome("Editor", ax)
        control(back)
        ax.get_by_id("instance-open-global-settings").expect_absent()
        control(forward)
        ax.get_by_id("instance-open-global-settings").wait_until_visible()
        ui.stop(app, menu=False)

        ax = start(ui, app)
        form = open_creation(ax)
        back, forward = chrome("Create", form, creation=True)
        control(back, disabled=True)
        form.get_by_id("creation-minecraft-version").click()
        form.get_by_id("creation-version-search").wait_until_visible()
        control(back)
        form.get_by_id("creation-instance-name").wait_until_visible()
        control(forward)
        form.get_by_id("creation-version-search").wait_until_visible()
        back.click()
        control(form.get_by_id("close-dialog", name="Cancel"))
        ax.get_by_id("creation-dialog").expect_absent()
        ui.stop(app, menu=False)

        ax = account_window(ui)
        ax.get_by_role("AXButton", name="Signed In, Default Account").wait_until_visible()
        chrome("Accounts", ax)
        control(ax.get_by_id("account-options"))
        ax.get_by_id("account-options-menu").wait_until_visible()
        ui.key("esc")
        ax.get_by_id("account-options-menu").expect_absent()
