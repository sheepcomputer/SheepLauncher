# SPDX-License-Identifier: GPL-3.0-only
"""Exercise the library background menu and verify an empty group after restart."""
import time

from . import library_menu, open_creation, pointer_scale
from ..instance_management.group_icon import groups, verify


def exercise(ui, app):
    with groups(ui, app) as (base, _):
        ui.launch(app)
        ax = ui.ax(app)
        ax.get_by_id("instance/WoolSource").wait_until_visible(45)
        for old_id in ("new-group", "add-instance", "import-url", "import-instance", "settings"):
            ax.get_by_id(old_id).expect_absent()
        menu = ax.get_by_id("pane/0/library-menu", name="Library actions")
        ax.get_by_id("pane/0/library", name="Installed instances").wait_until_visible()
        # WoolSource is the only card in its group. Click the empty grid beside it.
        scale = pointer_scale(ui)
        ax.get_by_id("pane/0/group/", name="Ungrouped").click()
        time.sleep(.5)
        x, y, width, height = ax.get_by_id("instance/WoolSource").frame()
        left, top, pane_width, pane_height = ax.get_by_id("pane/0/library").frame()
        target = (x + width + 40, y + height // 2)
        if not (left < target[0] < left + pane_width and top < target[1] < top + pane_height):
            raise AssertionError("Blank grid point must be inside the Library")
        ui.screen.mouseMove(target[0] * scale, target[1] * scale)
        time.sleep(.2)
        ui.screen.mousePress(3)
        menu.wait_until_visible()
        rows = [ax.get_by_id("pane/0/library-menu/" + key, name=label).wait_until_actionable()
                for key, label in (("new-instance", "New Instance"), ("new-environment", "New Environment"),
                                   ("new-group", "New Group"))]
        ax.get_by_id("pane/0/library-menu/manage-environments").expect_absent()
        if any(a.frame()[1] >= b.frame()[1] for a, b in zip(rows, rows[1:])):
            raise AssertionError("Expected New Instance, New Environment, New Group")
        ui.key("esc")
        menu.expect_absent()

        creation = open_creation(ax)
        menu.expect_absent()
        creation.get_by_id("close-dialog", name="Cancel").click()
        ax.get_by_id("creation-dialog").expect_absent()

        def open_group():
            library_menu(ax, "new-group", "New Group")
            ax.get_by_id("new-group-dialog", name="Create Group").wait_until_visible()
            group = ax.within("new-group-dialog")
            group.get_by_id("new-group-submit", name="Create Group").expect_disabled()
            group.get_by_id("new-group-name", name="Group name").fill("WoolNewGroup")
            return group

        group = open_group()
        group.get_by_id("new-group-cancel", name="Cancel").click()
        ax.get_by_id("new-group-dialog").expect_absent()
        ui.shell(base + r'''
            if plutil -extract groups.WoolNewGroup json "$groups" >/dev/null 2>&1; then
                exit 78
            fi
        ''')

        group = open_group()
        group.get_by_id("new-group-submit", name="Create Group").click()
        ax.get_by_id("new-group-dialog").expect_absent()
        heading = ax.get_by_id("pane/0/group/WoolNewGroup", name="WoolNewGroup")
        heading.wait_until_visible()
        ui.stop(app, menu=False)
        ui.shell(base + r'''
            test "$(plutil -extract groups.WoolNewGroup.instances json -o - "$groups")" = '[]' || exit 78
        ''')
        verify(ui, base, "")
        ui.launch(app)
        heading.wait_until_visible(45)
        print("Library mouse and AX menu, creation cancel, and empty group restart verified", flush=True)
