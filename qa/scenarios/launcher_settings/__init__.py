# SPDX-License-Identifier: GPL-3.0-only
"""Check global options without changing the persistent QA preferences."""


def open_settings(ui, ax):
    ax.get_by_id("open-command-palette").click()
    ax.get_by_id("command-palette").wait_until_visible()
    ui.type("launcher settings")
    ax.get_by_id("palette-settings").click()
    ax.get_by_id("launcher-settings-search").wait_until_visible()


def open_page(ui, app, page):
    ax = ui.ax(app)
    open_settings(ui, ax)
    ax.get_by_id("preferences-navigation/" + page, name=page).click()
    ax.get_by_id("launcher-settings-page", name=page).wait_until_visible()


def sort_label(ui, ax):
    ax.get_by_id("preferences-instance-sort").wait_until_actionable()
    x, y = ui.wait("General", exact=True, leftmost=True)
    # Limit enlarged OCR to General's first settings card, beside the sidebar.
    for title, col, row in ui.enlarged_words((x + 145, y - 40, x + 740, y + 145)):
        if title.casefold().startswith("sort"):
            return col, row
    raise AssertionError("Sort label missing from the General settings card")


def general(ui, app):
    open_page(ui, app, "General")
    ax = ui.ax(app)
    controls = ("preferences-toggle/RestoreWorkspace", "preferences-toggle/EditInstanceOnDoubleClick",
                "preferences-instance-sort", "InstRenamingMode", "clear-metadata")
    positions = [ax.get_by_id(control).frame()[1] for control in controls]
    if any(a >= b for a, b in zip(positions, positions[1:])):
        raise AssertionError("Unexpected Workspaces row order")
    x, y = sort_label(ui, ax)
    # Verify the visible rename label below the sort control.
    rows = ui.enlarged_words((x - 100, y + 15, x + 400, y + 170))
    if not any("when renaming an instance" in title.casefold() for title, _, _ in rows):
        ui.wait("When renaming an instance")

    search = ax.get_by_id("launcher-settings-search")
    search.fill("Folders")
    folders = ax.get_by_id("preferences-section/General/Folders", name="Folders")
    folders.wait_until_actionable().click()
    folders.expect_selected()
    heading = ax.get_by_id("preferences-heading/General/Folders", name="Folders")
    heading.wait_until_visible()
    ax.get_by_id("add-instance-folder").wait_until_actionable()
    search.fill("folder")
    mods = ax.get_by_id("preferences-section/General/Mods and Modpacks")
    mods.wait_until_actionable().click()
    mods.expect_selected()
    ax.get_by_id("preferences-heading/General/Mods and Modpacks").wait_until_visible()
    folders.click()
    folders.expect_selected()
    search.fill("")
    folders.expect_absent()
    ax.get_by_id("preferences-navigation/General").wait_until_actionable()


def minecraft(ui, app):
    open_page(ui, app, "Minecraft")
    ui.wait("Game Window")
    ui.wait("Start Minecraft maximized")


def theme_editor(ui, app):
    from .appearance_packs import packs

    # Start on an installed theme even if the guest last used a removed custom pack.
    with packs(ui, app):
        check_theme_editor(ui, app)


def check_theme_editor(ui, app):
    ui.launch(app)
    ax = ui.ax(app)
    ax.get_by_id("instance/Seed").wait_until_visible(45)
    open_page(ui, app, "Appearance")
    page = ax.get_by_id("launcher-settings-page", name="Appearance")
    page.wait_until_visible()
    ax.get_by_id("launcher-settings-search").fill("Import Theme")
    ui.click("Appearance", leftmost=True, exact=True)
    ax.get_by_id("edit-theme").wait_until_actionable().click()
    ui.wait("Theme name")
    print("Drop QA theme editor opened", flush=True)
    ax.get_by_id("theme-name").wait_until_visible()
    ax.get_by_id("cancel-theme").click()
    ui.wait_gone("Theme name")
    ui.wait("Edit Theme")
    page.wait_until_visible()
    ui.stop(app, menu=False)
    print("Drop QA theme editor canceled without saving", flush=True)
