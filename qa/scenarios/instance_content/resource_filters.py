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
