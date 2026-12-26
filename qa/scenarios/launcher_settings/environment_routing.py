# SPDX-License-Identifier: GPL-3.0-only
"""Check that opening global preferences never replaces an environment draft."""
import time

from .sorting import preferences
from ..launching.environments import environment_fixture, manager
from ..workspace import library_menu, pointer_scale
from ..workspace.pane_regression import WINDOW_BOUNDS, center, configure, drag, start


def windows(ui):
    # Only the on-screen launcher process, ordered front to back, without titles.
    rows = ui.shell(f"{WINDOW_BOUNDS} sheep-windows").splitlines()
    return {key: frame for key, *frame in (map(int, line.split()) for line in rows)}


def exercise(ui, app):
    with environment_fixture(ui, app) as root, preferences(ui, app, root) as base:
        configure(ui, base, "comfortable", "always")
        ax = start(ui, app)
        scale = pointer_scale(ui)
        home, = windows(ui)
        gear = ax.get_by_id("open-launcher-settings", name="Launcher Settings")
        if not {"AXButton", "id", "AXPress"}.issubset(gear.wait_until_actionable().inspect()):
            raise AssertionError("Missing Settings toolbar button")

        def click(x, y):
            ui.screen.mouseMove(x * scale, y * scale)
            time.sleep(.15)
            ui.screen.mousePress(1)
            time.sleep(.3)

        def move_home(top):
            x, y, width, _ = windows(ui)[home]
            if abs(top-y) > 3:
                left = (x + 3*width//4) * scale
                drag(ui, (left, (y+8)*scale), (left, (top+8)*scale))

        def no_save():
            ui.shell(base + """test -z "$(find "$envs" -name '*.json')" """)

        def normal(existing=None):
            ax.get_by_id("preferences-navigation/General", name="General").wait_until_actionable()
            ax.get_by_id("launcher-settings-search").wait_until_visible()
            ax.get_by_id("environment-name").expect_absent(0)
            ids = list(windows(ui))
            if len(ids) != 3 or set(ids[1:]) != {draft, home} or (existing and ids[0] != existing):
                raise AssertionError("Expected one independent, reused global Settings window")
            no_save()
            return ids[0]

        def toolbar():
            # Reactivate the workspace via exposed blank chrome before pressing the gear.
            bounds = windows(ui)
            x, y, width, _ = bounds[home]
            point = x + 3*width//4, y + 8
            for left, top, w, h in (r for key, r in bounds.items() if key != home):
                for px, py in (point, gear_point):
                    if left <= px < left+w and top <= py < top+h:
                        raise RuntimeError("Window obscures the workspace toolbar")
            click(*point)
            gear.wait_until_actionable()
            click(*gear_point)

        def check_draft(companion=None):
            ax.get_by_id("environment-name").run("value", value=title)
            ax.get_by_id("environment-layout-primary-with-sidebar").expect_selected()
            ids = list(windows(ui))
            if ids[0] != draft or sorted(ids) != sorted([draft, home] + ([companion] if companion else [])):
                raise AssertionError("Original environment window did not regain focus")
            no_save()

        original_top = windows(ui)[home][1]
        move_home(42)
        try:
            for source in ("Library", "Environments"):
                gear_point = center(gear.frame())
                if source == "Library":
                    library_menu(ax, "new-environment", "New Environment")
                else:
                    manager(ax)
                    ax.get_by_id("environment-new").click()
                name = ax.get_by_id("environment-name").wait_until_visible()
                title = "Wool QA " + source
                name.fill(title)
                ax.get_by_id("environment-layout-primary-with-sidebar").click()
                draft = next(iter(windows(ui)))
                check_draft()
                if source == "Library":
                    click(*center(name.frame()))
                    ui.key("alt-,")
                else:
                    toolbar()
                settings = normal()
                ax.get_by_id("preferences-navigation/Minecraft").click()
                ax.get_by_id("launcher-settings-page", name="Minecraft").wait_until_visible()
                ui.key("alt-,")
                normal(settings)
                ax.get_by_id("preferences-navigation/General").click()
                ax.get_by_id("launcher-settings-page", name="General").wait_until_visible()
                toolbar()
                normal(settings)
                ax.get_by_id("preferences-navigation/Environments").click()
                name.wait_until_visible()
                check_draft(settings)
                if source == "Library":
                    ui.key("alt-,")
                    normal(settings)
                    ui.key("alt-w")
                    ax.get_by_id("preferences-navigation/General").expect_absent()
                    if next(iter(windows(ui))) == home:
                        x, y, width, _ = windows(ui)[draft]
                        click(x + width//2, y + 8)
                    check_draft()
                ax.get_by_id("environment-create-cancel").click()
                ax.get_by_id("environment-new").wait_until_actionable()
                remaining = draft if source == "Library" else settings
                # The draft can briefly paint the list before deferred native teardown.
                roles = {home: "workspace", draft: "draft", settings: "settings"}
                for _ in range(16):
                    order = list(windows(ui))
                    if order == [remaining, home]:
                        break
                    time.sleep(.15)
                else:
                    observed = [roles.get(key, "other") for key in order]
                    raise AssertionError(f"Expected one remaining Environments manager, observed {observed}")
                ax.get_by_id("launcher-settings-page", name="Environments").wait_until_visible()
                ax.get_by_id("environment-new").wait_until_actionable()
                ui.key("alt-w")
                ax.get_by_id("pane/0/library").wait_until_visible()
                no_save()
                if list(windows(ui)) != [home]:
                    raise AssertionError("Additional window leaked after draft cancellation")
                print(source, "draft retained across shortcut and toolbar reuse and cancelled", flush=True)
        finally:
            # The exposed top strip belongs to the launcher even on assertion failure.
            bounds = windows(ui)
            if home in bounds:
                x, y, width, _ = bounds[home]
                if all(key == home or top > y+8 for key, (_, top, _, _) in bounds.items()):
                    click(x + 3*width//4, y + 8)
                if next(iter(windows(ui))) == home:
                    move_home(original_top)
