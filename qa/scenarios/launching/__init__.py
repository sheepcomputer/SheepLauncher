# SPDX-License-Identifier: GPL-3.0-only
import re
import time
from ax import AXError


def expect_quiet_abort(ax):
    for identifier in ("launcher-error-dialog", "launcher-error", "library-status"):
        ax.get_by_id(identifier).expect_absent()


def expect_process_exit(ax, *, killed):
    ax.get_by_id("sidebar-launch", name="Launch").wait_until_actionable(60)
    expect_quiet_abort(ax)
    ax.get_by_id("sidebar-overview", name="Edit Instance").click()
    ax.get_by_id("editor-nav-Console", name="Console").click()
    check_exit_log(ax, killed=killed)


def check_exit_log(ax, *, killed):
    from ..launcher_settings.console_settings import search_console

    ax.get_by_id("console-copy").wait_until_actionable(20)
    search_console(ax, "Process was killed by user.", killed)
    search_console(ax, "Process exited with code 0.", not killed)
    search_console(ax, "Process crashed.", False)


def expect_console_diagnostic(ax, message, *, wool_source_ui=None):
    ax.get_by_id("sidebar-launch", name="Launch").wait_until_actionable(60)
    expect_quiet_abort(ax)
    if wool_source_ui is None:
        ax.get_by_id("sidebar-overview", name="Edit Instance").click()
        ax.get_by_id("editor-nav-Console", name="Console").click()
    else:
        from .account import open_menu
        open_menu(wool_source_ui, ax)
        ax.within("pane/0/instance-context-menu").get_by_role("AXMenuItem", name="View Logs").click()
    copy = ax.get_by_id("console-copy").wait_until_actionable(20)
    query = "[Launcher] " + message
    search = ax.get_by_id("console-search")
    search.fill(query)
    try:
        ax.get_by_id("console-next").click()
    except AXError as error:
        if error.reason != "disabled":
            raise
        # Check only fixed control states. Never include log or field contents.
        copy.wait_until_actionable(1)
        search.run("value", timeout=1, value=query)
        for direction in ("previous", "next"):
            button = ax.get_by_id("console-" + direction)
            if not {"AXButton", "id", "AXPress"}.issubset(button.inspect()):
                raise AssertionError("Console Find " + direction + " lacks button semantics.") from None
        raise AssertionError("Find Next stayed disabled with a populated console and search field.") from None
    ax.get_by_id("console-search-status", name="Match 1 of 1").wait_until_visible()


def launch_control(ui, app):
    """Check the selected instance's action row. No game process is started."""
    from ..instance_management.restore_selection import selected
    ui.launch(app)
    ax = ui.ax(app)
    selected(ax, "Seed", "WoolTest", click=True)
    sidebar = ax.within("instance-sidebar")
    for key, label in (("launch", "Launch"), ("overview", "Edit Instance")):
        button = sidebar.get_by_id("sidebar-" + key, name=label).wait_until_actionable()
        if not {"AXButton", "id", "AXPress"}.issubset(button.inspect()):
            raise AssertionError("Missing sidebar semantics for " + label)
    deadline = time.monotonic() + 15
    ui.wait("Edit Instance", sidebar=True)
    while True:
        # Constrain matching to the selected instance's sidebar. The play
        # glyph can be recognized as an extra character before the label.
        for label, x, y in ui.labels + ui.enlarged_words():
            if x > 850 and y > 150 and re.fullmatch(r".{0,3}launch.{0,2}", label.strip(), re.I):
                if ui.instance_name(app) != "WoolTest":
                    raise AssertionError("Unexpected instance selected")
                ui.stop(app, menu=False)
                return
        if time.monotonic() > deadline:
            raise TimeoutError("Selected instance has no visible Launch action")
        ui.words()
