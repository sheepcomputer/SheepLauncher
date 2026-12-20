# SPDX-License-Identifier: GPL-3.0-only
"""Verify installed resource counts in a tagged, signed-in Sheep instance."""


from ax import AXError
from ..accounts.instance_profile import select_instance
from ..instance_management.copy import fixture
from .world_refresh import guest_check, set_filter, world_file


def press(ui, locator, label):
    try:
        locator.click(timeout=0)
    except AXError as error:
        if error.reason != "unsupported":
            raise
        ui.click(label, exact=True)
        print(f"Used a visual press for the synthetic or static label {label!r} because AXPress is unavailable.",
              flush=True)


def exercise(ui, app):
    with fixture(ui, app, "resource_count", unique=True) as root:
        base = root + r'''
            test -d WoolSource && test ! -L WoolSource && test -f "WoolSource/$tag"
            cd WoolSource/.minecraft
        '''
        guest_check(ui, base + "printf '\\nGlobalDataPacksEnabled=true\\n' >> ../instance.cfg",
                    "Could not enable global data packs for the tagged instance")
        guest_check(ui, base + world_file("CanopyWorld", "Canopy World") + r'''
            mkdir -p count-fixture coremods nilmods texturepacks datapacks saves/CanopyWorld/datapacks
            printf '%s\n' '{"pack":{"pack_format":15,"description":"Disposable count fixture"}}' > count-fixture/pack.mcmeta
            (cd count-fixture && /usr/bin/zip -q archive.zip pack.mcmeta)
            cp count-fixture/archive.zip mods/CanopyEast.jar
            cp count-fixture/archive.zip mods/CanopyWest.jar.disabled
            cp count-fixture/archive.zip mods/Meadow.jar
            cp count-fixture/archive.zip coremods/CountCore.jar
            cp count-fixture/archive.zip resourcepacks/CountResource.zip
            cp count-fixture/archive.zip resourcepacks/CountResourceOff.zip.disabled
            cp count-fixture/archive.zip shaderpacks/CountShader.zip.disabled
            cp count-fixture/archive.zip texturepacks/CountTexture.zip
            cp count-fixture/archive.zip datapacks/CountGlobal.zip
            cp count-fixture/archive.zip saves/CanopyWorld/datapacks/CountWorld.zip.disabled
        ''', "Could not prepare tagged resource archives")

        ax = select_instance(ui, app)
        ax.get_by_id("sidebar-overview").click()
        filter_items = ax.get_by_id("instance-content-filter", name="Filter items")

        def button(name):
            if name in ("CanopyEast.jar", "CanopyWest.jar", "Meadow.jar"):
                return ax.get_by_name(name)
            return ax.get_by_role("AXButton", name=name)

        def count(label):
            print(f"Expected resource status {label}", flush=True)
            status = ax.get_by_id("resource-count", name=label).wait_until_visible()
            traits = status.inspect()
            if "AXGroup" not in traits or "id" not in traits or "AXPress" in traits:
                raise AssertionError("Resource count must be an identified, read-only AX status.")

        def visit(label):
            print(f"Visiting editor page {label}", flush=True)
            ax.get_by_id(f"editor-nav-{label}").click()
            ax.get_by_id(f"editor-nav-{label}", name=f"{label}, selected").wait_until_visible()

        visit("Mods")
        count("3 installed, 2 enabled")
        set_filter(ui, filter_items, "", "meadow")
        rows = [ax.get_by_id(f"mod-row/{i}", name=label) for i, label in enumerate(
            ("CanopyEast.jar", "CanopyWest.jar", "Meadow.jar"))]
        rows[2].wait_until_visible()
        rows[0].expect_absent()
        rows[1].expect_absent()
        count("3 installed, 2 enabled")
        set_filter(ui, filter_items, "meadow", "Canopy.*")
        ax.get_by_id("installed-mods-status", name="No matching mods.").wait_until_visible()
        for row in rows:
            row.expect_absent()
        count("3 installed, 2 enabled")
        set_filter(ui, filter_items, "Canopy.*", "  cAnOpY  ")
        rows[0].wait_until_visible()
        rows[1].wait_until_visible()
        rows[2].expect_absent()
        ax.get_by_id("mod-select-all").click()
        for row in rows[:2]:
            row.expect_selected()
        count("3 installed, 2 enabled")
        set_filter(ui, filter_items, "  cAnOpY  ", "")
        rows[2].wait_until_visible()
        count("3 installed, 2 enabled")
        ax.get_by_id("mod-status/1").click()
        count("3 installed and enabled")
        guest_check(ui, base + r'''
            test ! -e mods/CanopyWest.jar.disabled
            cmp -s mods/CanopyWest.jar count-fixture/archive.zip
        ''', "Enabling the selected mod did not persist")

        ax.get_by_id("mod-status/1").click()
        count("3 installed, 2 enabled")
        ax.get_by_id("mod-trash/1").click()
        ax.get_by_id("mod-edit-cancel").click()
        count("3 installed, 2 enabled")
        guest_check(ui, base + r'''
            test ! -e mods/CanopyWest.jar
            for archive in mods/CanopyEast.jar mods/CanopyWest.jar.disabled mods/Meadow.jar; do
                cmp -s "$archive" count-fixture/archive.zip
            done
        ''', "Disabling or canceling removal changed the archives unexpectedly")
        print("Verified totals, literal filter and filtered selection, persisted enable and disable, and canceled removal.",
              flush=True)

        press(ui, button("Core Mods").wait_until_visible(), "Core Mods")
        count("1 installed and enabled")
        ax.get_by_id("nil-mod-tab").expect_absent()

        visit("Resource Packs")
        count("2 installed, 1 enabled")
        first = ax.get_by_id("resource-pack-select/0")
        second = ax.get_by_id("resource-pack-select/1")
        all_packs = ax.get_by_id("resource-pack-select-all")
        first.click()
        first.expect_checked()
        from ..instance_management.create_template import unchecked
        unchecked(second)
        all_packs.click()
        first.expect_checked()
        second.expect_checked()
        all_packs.expect_checked()
        ax.get_by_id("resource-pack-disable-selected").click()
        count("2 items selected")
        for index in (0, 1):
            unchecked(ax.get_by_id(f"resource-pack-status/{index}").wait_until_actionable())
        all_packs.expect_checked()
        all_packs.click()
        count("2 installed, 0 enabled")
        guest_check(ui, base + r'''
            for pack in CountResource CountResourceOff; do
                test ! -e "resourcepacks/$pack.zip" || exit 61
                cmp -s "resourcepacks/$pack.zip.disabled" count-fixture/archive.zip || exit 62
            done
        ''', "Bulk disable changed the selected resource pack archives")
        all_packs.click()
        ax.get_by_id("resource-pack-enable-selected").click()
        count("2 items selected")
        for index in (0, 1):
            ax.get_by_id(f"resource-pack-status/{index}").wait_until_actionable().expect_checked()
        all_packs.expect_checked()
        all_packs.click()
        count("2 installed and enabled")
        guest_check(ui, base + r'''
            for pack in CountResource CountResourceOff; do
                test ! -e "resourcepacks/$pack.zip.disabled" || exit 63
                cmp -s "resourcepacks/$pack.zip" count-fixture/archive.zip || exit 64
            done
        ''', "Bulk enable changed the selected resource pack archives")

        for section, label in (
            ("Shader Packs", "1 installed, 0 enabled"),
            ("Texture Packs", "1 installed and enabled"),
            ("Data Packs", "1 installed and enabled"),
        ):
            visit(section)
            count(label)
        for section in ("Screenshots", "Servers", "Other Logs"):
            visit(section)
            ax.get_by_id("resource-count").expect_absent()
        visit("Worlds")
        ax.get_by_id("resource-count").expect_absent()
        press(ui, button("Canopy World").wait_until_visible(), "Canopy World")
        ax.get_by_id("world-data-packs").click()
        count("1 installed, 0 enabled")
        ax.get_by_id("all-data-packs").click()
        count("1 installed and enabled")
        visit("Worlds")
        press(ui, button("Canopy World").wait_until_visible(), "Canopy World")
        ax.get_by_id("world-data-packs").click()
        count("1 installed, 0 enabled")
        ax.get_by_id("editor-nav-Data Packs").click()
        ax.get_by_id("editor-nav-Data Packs", name="Data Packs, selected").wait_until_visible()
        count("1 installed and enabled")
        print("Verified the other mods and pack sections, including distinct world and global data-pack counts.", flush=True)

        guest_check(ui, base + r'''
            mv mods count-fixture/mods
            printf 'fixture' > mods
        ''', "Could not stage a synthetic resource folder error")
        visit("Mods")
        ax.get_by_id("mod-error").wait_until_visible()
        ax.get_by_id("resource-count").expect_absent()
        guest_check(ui, base + r'''
            test -f mods && test ! -L mods && test "$(cat mods)" = fixture
            rm -- mods
            mv count-fixture/mods mods
        ''', "Could not restore the tagged resource folder")
        visit("Resource Packs")
        count("2 installed and enabled")
        visit("Mods")
        count("3 installed, 2 enabled")
        print("Verified unavailable counts on a folder error and recovered counts after reopening.", flush=True)
        ui.stop(app, menu=False)
