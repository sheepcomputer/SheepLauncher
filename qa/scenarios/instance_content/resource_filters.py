# SPDX-License-Identifier: GPL-3.0-only
from .online_resource_common import content_fixture, expect_absent, latest, open_section, search
from .world_refresh import guest_check


def exercise(ui, app):
    with content_fixture(ui, app, "resource_filter_loader", fabric=True) as base:
        version = latest(ui, "sodium", loader="fabric")
        ax = open_section(ui, app, "Mods")
        search(ui, ax, "Sodium")
        result = ax.get_by_id(f"download-version/{version['project']}")
        result.wait_until_visible(35)
        toggle = ax.get_by_id("download-filters", name="Filters")
        panel = ax.get_by_id("download-filter-panel", name="Search filters")
        panel.expect_absent()
        toggle.click()
        panel.wait_until_visible()
        ax.get_by_id("download-filter-client").wait_until_visible()
        ax.get_by_id("download-filter-server").wait_until_visible()
        ax.get_by_id("download-filter-hide-installed").wait_until_visible()
        ax.get_by_id("download-filter-open-source").wait_until_visible()
        fabric = ax.get_by_id("download-filter/loader/fabric")
        fabric.expect_checked(35)
        forge = ax.get_by_id("download-filter/loader/forge")
        if not {"id", "AXCheckBox", "AXPress"}.issubset(forge.inspect()):
            raise AssertionError("Missing accessible loader checkbox")
        forge.click()
        forge.expect_checked()
        fabric.click()
        result.expect_absent(35)
        fabric.click()
        fabric.expect_checked()
        result.wait_until_visible(35)
        ui.key("esc")
        panel.expect_absent()
        ax.get_by_id("download-search-query").run("value", value="Sodium")
        expect_absent(ui, base, "mods", version)
        guest_check(ui, base + 'cmp -s ../mmc-pack.json ../original-profile.json && test "$(cat mods/check)" = original',
                    "Filtering altered local content")


def controls(ax):
    toggle = ax.get_by_id("download-filters", name="Filters")
    toggle.wait_until_actionable(40)
    group = ax.get_by_id("download-filter-panel", name="Search filters")
    group.expect_absent()
    toggle.click()
    expanded = toggle
    expanded.wait_until_actionable()
    group.wait_until_visible()
    if not {"id", "AXGroup"}.issubset(group.inspect()):
        raise AssertionError("Missing filter panel")
    game = ax.get_by_id("download-filter-game", name="Minecraft version")
    category = ax.get_by_id("download-filter-category", name="Modrinth category")
    loader = ax.get_by_id("download-filter-loader", name="Mod loader")
    loader.expect_absent()
    for field in (game, category):
        field.run("value", value="")
        traits = field.inspect()
        if "id" not in traits or not {"AXTextArea", "AXTextField"}.intersection(traits):
            raise AssertionError("Missing accessible filter field")
    apply = ax.get_by_id("download-filter-apply", name="Apply Filters")
    reset = ax.get_by_id("download-filter-reset", name="Reset Filters")
    for button in (expanded, apply, reset):
        if not {"id", "AXButton", "AXPress"}.issubset(button.inspect()):
            raise AssertionError("Missing accessible filter action")

    def submit(clear=False):
        (reset if clear else apply).click()
        apply.wait_until_actionable(40)
    return game, category, loader, submit


def resource_pack(ui, app):
    with content_fixture(ui, app, "resource_download_sources") as base:
        version = latest(ui, "bare-bones")
        ax = open_section(ui, app, "Resource Packs")
        query = ax.get_by_id("download-search-query")
        filters = ax.get_by_id("download-filters")
        disclaimer = ax.get_by_id(
            "resource-packs-curseforge-unavailable", name="CurseForge is not available yet.",
        )
        filters.expect_absent()
        search(ui, ax, "Bare Bones")
        result = ax.get_by_id(f"download-version/{version['project']}")
        result.wait_until_visible(35)

        ax.get_by_id("download-source/curseforge").click()
        disclaimer.wait_until_visible()
        query.expect_absent()
        result.expect_absent()
        filters.expect_absent()

        ax.get_by_id("download-source/modrinth").click()
        disclaimer.expect_absent()
        query.run("value", value="Bare Bones")
        result.wait_until_visible(35)
        filters.expect_absent()
        result.click(35)
        ax.get_by_id("download-version-popup").wait_until_visible()
        ax.get_by_id(f"download-version/{version['project']}/{version['id']}").wait_until_actionable(45)
        ax.get_by_id("download-version-close").click()
        ax.get_by_id("download-version-popup").expect_absent()
        expect_absent(ui, base, "resourcepacks", version)
        guest_check(ui, base + 'cmp -s ../mmc-pack.json ../original-profile.json && test "$(cat resourcepacks/check)" = original',
                    "Browsing resource pack sources altered local content")


def texture_pack(ui, app):
    with content_fixture(ui, app, "legacy_filter", game="b1.7.3") as base:
        ax = open_section(ui, app, "Texture Packs")
        ax.get_by_id("editor-nav-Resource Packs").expect_absent()
        game, _, _, apply = controls(ax)
        ax.get_by_id("download-status").expect_absent()
        game.fill("12w08a")
        apply()
        ax.get_by_id("download-status").expect_absent()
        game.fill("1.20.1")
        apply()
        ax.get_by_id("download-status", name="Use Resource Packs for this Minecraft version.").wait_until_visible()
        apply(True)
        ax.get_by_id("download-status").expect_absent()
        guest_check(ui, base + 'cmp -s ../mmc-pack.json ../original-profile.json && test -z "$(ls -A texturepacks)"', "Legacy filtering altered the fixture")
