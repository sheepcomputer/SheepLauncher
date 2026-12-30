# SPDX-License-Identifier: GPL-3.0-only
"""Verify the workspace saved beside the active Sheep library."""

from . import pane_regression as panes
from . import tab_count
from ..accounts.instance_profile import select_instance
from ..instance_management.restore_selection import selected
from ..instance_settings.window_size import guest_check
from ..launcher_settings.sorting import preferences
from ..launching.stop import preserve_workspace
from ..modpacks.archives import single_pane


def rename(ui, ax, number, title):
    ax.get_by_id("open-command-palette").click()
    ax.get_by_id("command-palette").wait_until_visible()
    ui.type("rename tab")
    ax.get_by_id("palette-rename-tab").click()
    field = ax.get_by_role("AXTextField", name="Tab title").wait_until_visible()
    ui.type(title)
    field.run("value", value=title)
    ax.get_by_id("palette-form-submit", name=f"Rename to “{title}”").click()
    ax.get_by_id("workspace-tab/" + str(number), name=title).expect_checked()


def verify_split(ui, app):
    ui.launch(app)
    ax = ui.ax(app)
    first = ax.get_by_id("workspace-tab/0", name="orchard").wait_until_visible(45)
    second = ax.get_by_id("workspace-tab/1", name="meadow").wait_until_visible()
    second.expect_checked()
    if first.frame()[0] >= second.frame()[0]:
        raise AssertionError("Restoring the workspace changed the order of its tabs")
    ax.get_by_id("workspace-tab/2").expect_absent()
    left = panes.library(ax, 1).frame()
    right = panes.library(ax, 2).frame()
    if panes.right(left) > right[0] or min(left[2], right[2]) < 80:
        raise AssertionError("The two restored library columns did not have separate visible frames")
    ax.get_by_id("pane/1/instance/Seed", name="WoolTest").wait_until_visible()
    ax.get_by_id("pane/2/instance/WoolSource", name="WoolSource").wait_until_visible()
    ax.get_by_id("instance-sidebar", name="Selected instance: WoolSource").wait_until_visible()
    first.click()
    first.expect_checked()
    selected(ax, "Seed", "WoolTest")
    second.click()
    second.expect_checked()
    ax.get_by_id("instance-sidebar", name="Selected instance: WoolSource").wait_until_visible()
    ui.stop(app, menu=False)


def exercise(ui, app):
    with single_pane(ui, app), preserve_workspace(ui, app, playable=False) as root, preferences(ui, app, root) as base:
        panes.configure(ui, base, "comfortable", "always")
        base += r"""
            session=../workspace-session-v1.json
            test ! -L "$session"
        """
        guest_check(ui, base + r"""
            test ! -e "$session"
            sed -i '' '/^RestoreWorkspace=/d' "$localcfg"
            printf '%s\n' RestoreWorkspace=true >> "$localcfg"
        """, "Could not enable restoration for the synthetic workspace")
        ax = select_instance(ui, app)
        selected(ax, "Seed", "WoolTest", click=True)
        rename(ui, ax, 0, "orchard")
        ax.get_by_id("new-tab", name="New Tab").click()
        selected(ax, "Seed", "WoolTest", click=True)
        rename(ui, ax, 1, "meadow")
        panes.button(ax, 0, *panes.CONTROLS[0]).click()
        ax.get_by_id("pane/2/instance/WoolSource", name="WoolSource").click()
        ax.get_by_id("instance-sidebar", name="Selected instance: WoolSource").wait_until_visible()
        ui.stop(app, menu=False)
        saved = base + r"""
            test -f "$session"
            value() { plutil -extract "$1" raw "$session"; }
            test "$(value selected)" = 1
            test "$(value tabs.0.title)" = orchard
            test "$(value tabs.0.root.instance)" = Seed
            test "$(value tabs.1.title)" = meadow
            test "$(value tabs.1.root.kind)" = split
            test "$(value tabs.1.root.axis)" = horizontal
            test "$(value tabs.1.root.first.instance)" = Seed
            test "$(value tabs.1.root.second.instance)" = WoolSource
            test "$(value tabs.1.focused)" = 1
        """
        guest_check(ui, saved, "The workspace did not persist its tab order, names, focus or selection")
        verify_split(ui, app)
        guest_check(ui, saved + r"""
            cp "$session" WoolSource/saved-layout
            sed -i '' 's/^RestoreWorkspace=true$/RestoreWorkspace=false/' "$localcfg"
            grep -qx RestoreWorkspace=false "$localcfg"
        """, "The reopened layout changed before restoration was disabled")
        ui.launch(app)
        ax.get_by_id("instance/Seed").wait_until_visible(45)
        tab_count(ui, 1)
        ax.get_by_id("workspace-tab/1").expect_absent()
        ax.get_by_id("pane/2/library").expect_absent()
        ui.stop(app, menu=False)
        guest_check(ui, saved + r"""
            cmp -s "$session" WoolSource/saved-layout
            sed -i '' 's/^RestoreWorkspace=false$/RestoreWorkspace=true/' "$localcfg"
        """, "Starting fresh overwrote the previous session")
        verify_split(ui, app)
        guest_check(ui, saved, "Re-enabling restoration failed to preserve the selected split")
        print("Verified named tabs, both library selections, focused split and opt-out persistence.", flush=True)
