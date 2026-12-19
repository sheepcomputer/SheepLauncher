# SPDX-License-Identifier: GPL-3.0-only
from .online_resource_common import LEGACY, content_fixture, expect_absent, latest, open_section, search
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
    with content_fixture(ui, app, "resource_filters") as base:
        version = latest(ui, "bare-bones")
        ax = open_section(ui, app, "Resource Packs")
        search(ui, ax, "Bare Bones")
        result = ax.get_by_id(f"modrinth-versions/{version['project']}")
        result.wait_until_visible(35)
        print("Filters QA baseline", flush=True)
        game, category, _, apply = controls(ax)
        query = ax.get_by_id("download-search-query")
        game.fill("1.5.2")
        result.wait_until_visible()
        ax.get_by_id("download-filters").click()
        ax.get_by_id("download-filter-panel").expect_absent()
        ax.get_by_id("download-filters", name="Filters").click()
        game.run("value", value="1.5.2")
        apply()
        result.expect_absent()
        ax.get_by_id("download-status").expect_absent()
        print("Filters QA legacy", flush=True)
        game.fill("1.20.1")
        apply()
        result.wait_until_visible(35)
        category.fill("nonexistent-category-test")
        apply()
        result.expect_absent()
        ax.get_by_id("download-status").expect_absent()
        category.fill("x" * 65)
        apply()
        ax.get_by_id("download-status", name="Use at most 64 bytes per search filter.").wait_until_visible()
        result.expect_absent()
        print("Filters QA oversize", flush=True)
        category.fill("bad/?")
        apply()
        ax.get_by_id("download-status", name="Enter a valid Minecraft version or Modrinth category.").wait_until_visible()
        category.fill("simplistic")
        query.fill("pack")
        apply()
        query.run("value", value="pack")
        # Sorting now uses a dropdown. Shared infinite scrolling is covered
        # by resource_search_sort, which compares the next page to Modrinth.
        ax.get_by_id("download-filters").click()
        ax.get_by_id("download-sort").click()
        ax.get_by_id("download-sort/downloads").click()
        ax.get_by_id("download-filters").click()
        category.run("value", value="simplistic")
        game.run("value", value="1.20.1")
        print("Filters QA retained applied category and version", flush=True)
        query.fill("Bare Bones")
        apply()
        result.wait_until_visible(35)
        category.fill("nonexistent-category-test")
        # An unsubmitted category draft must not affect automatic searches.
        query.fill("wool-no-such-pack-78290")
        result.expect_absent(35)
        query.fill("Bare Bones")
        result.wait_until_visible(35)
        category.run("value", value="nonexistent-category-test")
        apply(True)
        result.wait_until_visible(35)
        game.run("value", value="")
        category.run("value", value="")
        expect_absent(ui, base, "resourcepacks", version)
        print("Filters QA reset", flush=True)
        game.fill("1.21.1")
        apply()
        ax.get_by_id("download-filters").click()
        result.click(35)
        ax.get_by_id("modrinth-install/" + version["id"]).wait_until_actionable(45)
        ax.get_by_id("editor-nav-Resource Packs").click()
        ax.get_by_id("instance-content-browse-downloads").click()
        controls(ax)
        guest_check(ui, base + 'cmp -s ../mmc-pack.json ../original-profile.json && test "$(cat resourcepacks/check)" = original', "Filtering altered local content")
        print("Filters QA instance versions", flush=True)



def texture_pack(ui, app):
    with content_fixture(ui, app, "legacy_filter", game=LEGACY) as base:
        ax = open_section(ui, app, "Texture Packs")
        game, _, _, apply = controls(ax)
        game.fill("1.20.1")
        apply()
        ax.get_by_id("download-status", name="Use Resource Packs for this Minecraft version.").wait_until_visible()
        apply(True)
        ax.get_by_id("download-status").expect_absent()
        guest_check(ui, base + 'cmp -s ../mmc-pack.json ../original-profile.json && test -z "$(ls -A texturepacks)"', "Legacy filtering altered the fixture")
