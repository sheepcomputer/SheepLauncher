# SPDX-License-Identifier: GPL-3.0-only
"""Verify the local instance settings actions and invalid draft across page changes."""

from ..accounts.instance_profile import select_instance
from ..instance_management.copy import fixture


def local_actions(ax):
    control = ax.get_by_id("instance-open-global-settings", name="Open Global Settings")
    if not {"AXButton", "id", "AXPress"}.issubset(control.wait_until_actionable().inspect()):
        raise AssertionError("Expected the local settings action")
    ax.get_by_id("instance-settings-help").expect_absent(0)
    ax.get_by_role("AXButton", name="Instance Settings Help").expect_absent(0)
    ax.get_by_role("AXButton", name="Help").expect_absent(0)


def exercise(ui, app):
    with fixture(ui, app, "settings_help", unique=True) as root:
        base = root + '''
            test -d WoolSource && test ! -L WoolSource && test -f "WoolSource/$tag" && test ! -L "WoolSource/$tag" || exit 1
            cfg=WoolSource/instance.cfg
            baseline=WoolSource/config-before-help
            test -f "$cfg" && test ! -L "$cfg" && test ! -L "$baseline" || exit 1
        '''
        ui.shell(base + """printf 'OverrideMemory=true\nMinMemAlloc=512\nMaxMemAlloc=2048\n' >> "$cfg" """)
        ax = select_instance(ui, app)
        ax.get_by_id("sidebar-overview").click()
        ax.get_by_id("editor-nav-Minecraft").click()
        ax.get_by_id("instance-account-selection").wait_until_visible()
        local_actions(ax)
        ax.get_by_id("editor-nav-Java").click()
        draft = ax.get_by_id("instance-memory-maximum")
        draft.run("value", value="2048")
        ui.shell(base + 'cp "$cfg" "$baseline"')
        draft.fill("7")
        ax.get_by_id("settings-feedback", name="MaxMemAlloc: Enter a whole number between 8 and 1048576 MiB.").wait_until_visible()
        ax.get_by_id("save-settings").expect_absent()
        local_actions(ax)
        ax.get_by_id("editor-nav-Minecraft").click()
        ax.get_by_id("instance-account-selection").wait_until_visible()
        local_actions(ax)
        ax.get_by_id("editor-nav-Java").click()
        draft.run("value", value="7")
        ui.shell(base + 'cmp -s "$cfg" "$baseline"')
        draft.fill("2048")
        draft.run("value", value="2048")
        print("Only local settings actions found. Invalid Java draft retained across tabs.", flush=True)
        ui.stop(app, menu=False)
        ui.shell(base + 'cmp -s "$cfg" "$baseline"')
