# SPDX-License-Identifier: GPL-3.0-only
from ..workspace import open_creation
from .archives import single_pane


def modrinth(ui, app):
    ui.launch(app)
    ax = ui.ax(app)
    ax.get_by_id("instance/Seed").click(50)
    ax.get_by_id("instance-sidebar", name="Selected instance: WoolTest").wait_until_visible()
    dialog = open_creation(ax)
    ax.get_by_id("confirm-dialog").wait_until_actionable(60)
    ax.get_by_id("creation-icon-open", name="Instance icon: Sheep · Default").wait_until_visible()
    source = dialog.get_by_id("creation-source/modrinth", name="Modrinth")
    if not {"AXButton", "AXPress", "id"}.issubset(source.inspect()):
        raise AssertionError("Expected the Modrinth provider button")
    ax.get_by_id("creation-source/custom", name="Custom, selected").wait_until_visible()
    source.click()
    ax.get_by_id("creation-source/modrinth", name="Modrinth, selected").wait_until_visible()
    ax.get_by_id("creation-source/custom", name="Custom").wait_until_visible()
    row = dialog.get_by_id("creation-modpack", name="Browse Modrinth modpacks").wait_until_actionable()
    if not {"AXButton", "AXPress", "id"}.issubset(row.inspect()):
        raise AssertionError("Expected the Modpack navigation row")
    dialog.get_by_id("pack-query").expect_absent()
    dialog.get_by_id("confirm-dialog").expect_disabled()
    row.click()
    dialog.get_by_id("creation-instance-name").expect_absent()
    dialog.get_by_id("creation-save-modpack", name="Save Modpack").expect_disabled()
    ax.get_by_id("pack-query", name="Search modpacks").wait_until_visible()
    if "AXTextField" not in ax.get_by_id("pack-query").inspect():
        raise AssertionError("Search modpacks should be a text field")
    for old in ("search-packs", "next-packs", "previous-packs"):
        ax.get_by_id(old).expect_absent()
    dialog.get_by_id("creation-back", name="Back").click()
    row.wait_until_actionable()
    dialog.get_by_id("pack-query").expect_absent()
    dialog.get_by_id("creation-forward", name="Forward").click()
    dialog.get_by_id("pack-query", name="Search modpacks").wait_until_visible()
    ui.key("esc")
    row.wait_until_actionable()
    ax.get_by_id("creation-icon-open", name="Instance icon: Sheep · Default").wait_until_visible()
    ui.key("esc")
    ax.get_by_id("creation-dialog").expect_absent()
    ui.stop(app, menu=False)


def curseforge_notice(ui, app):
    with single_pane(ui, app):
        ui.launch(app)
        ax = ui.ax(app)
        ax.get_by_id("instance/Seed", name="WoolTest").wait_until_visible(45)
        check_curseforge_notice(ui, ax)


def check_curseforge_notice(ui, ax):
    dialog = open_creation(ax)
    ax.get_by_id("confirm-dialog").wait_until_actionable(60)
    ax.get_by_id("creation-icon-open", name="Instance icon: Sheep · Default").wait_until_visible()
    source = dialog.get_by_id("creation-source/curseforge", name="CurseForge")
    if not {"AXButton", "AXPress", "id"}.issubset(source.inspect()):
        raise AssertionError("Expected the CurseForge provider button")
    dialog.get_by_id("creation-source/custom", name="Custom, selected").wait_until_visible()
    source.click()
    dialog.get_by_id("creation-source/curseforge", name="CurseForge, selected").wait_until_visible()
    dialog.get_by_id("creation-source/custom", name="Custom").wait_until_visible()
    notice = dialog.get_by_id("creation-curseforge-notice", name="CurseForge is not available in Sheep Launcher yet.")
    notice.wait_until_visible()
    if "AXGroup" not in notice.inspect():
        raise AssertionError("Missing accessible CurseForge notice")
    for key in ("creation-icon-open", "confirm-dialog", "pack-query"):
        ax.get_by_id(key).expect_absent()
    ui.key("esc")
    ax.get_by_id("creation-dialog").expect_absent()
