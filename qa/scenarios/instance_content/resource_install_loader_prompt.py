# SPDX-License-Identifier: GPL-3.0-only
from ..mod_loaders.version_controls import _loader_fields
from .online_resource_common import FABRIC, content_fixture, latest, open_section, search
from .world_refresh import guest_check


def exercise(ui, app):
    with content_fixture(ui, app, "loader_search_override") as base:
        guest_check(ui, base + r"""
            printf '\nOverrideModDownloadLoaders=true\nModDownloadLoaders=[\\"fabric\\"]\n' >> ../instance.cfg
        """, "Could not set a synthetic Fabric search override")
        ax = open_section(ui, app, "Mods")
        ax.get_by_id("download-missing-loader", name="Install a compatible mod loader to browse Modrinth mods.").wait_until_visible(35)
        ax.get_by_id("history-back").click()
        guest_check(ui, base + "cmp -s ../mmc-pack.json ../original-profile.json", "Search override changed a vanilla instance")
        print("Loader QA vanilla with override", flush=True)
    with content_fixture(ui, app, "resource_install_loader_prompt") as base:
        version = latest(ui, "sodium", loader="fabric")
        ax = open_section(ui, app, "Mods")
        prompt = ax.get_by_id("download-missing-loader", name="Install a compatible mod loader to browse Modrinth mods.")
        prompt.wait_until_visible(35)
        choose = ax.get_by_id("download-install-loader", name="Go to Version")
        cancel = ax.get_by_id("history-back", name="Back")
        for control in (choose, cancel):
            if not {"id", "AXButton", "AXPress"}.issubset(control.inspect()):
                raise AssertionError("Missing accessible loader choice")
        ax.get_by_id("download-search-query").expect_absent()
        print("Loader QA prompt", flush=True)
        ax.get_by_id("history-back").click()
        guest_check(ui, base + "cmp -s ../mmc-pack.json ../original-profile.json",
                    "Canceling the missing-loader prompt changed the tagged profile")
        ax.get_by_id("instance-content-browse-downloads").click()
        choose.click(35)
        ax.get_by_id("instance-version-component/net.minecraft").wait_until_visible(25)
        ax.get_by_id("install-component-loader").click()
        fabric = ax.get_by_id("instance-loader-choice/net.fabricmc.fabric-loader")
        fabric.click(45)
        fabric.expect_selected()
        ax.get_by_id("instance-version-catalog").wait_until_visible(45)
        ax.get_by_id("history-back", name="Back").click(45)
        ax.get_by_id("instance-version-catalog").expect_absent()
        ax.get_by_id("editor-nav-Mods").click()
        ax.get_by_id("instance-content-browse-downloads").click()
        prompt.wait_until_visible(35)
        guest_check(ui, base + "cmp -s ../mmc-pack.json ../original-profile.json", "Loader catalog Back wrote a component")
        print("Loader QA canceled", flush=True)
        choose.click(35)
        ax.get_by_id("instance-version-component/net.minecraft").wait_until_visible(25)
        ax.get_by_id("install-component-loader").click()
        fabric = ax.get_by_id("instance-loader-choice/net.fabricmc.fabric-loader")
        fabric.click(45)
        fabric.expect_selected()
        print("Selected Fabric from the loader row.", flush=True)
        ax.get_by_id("instance-version-catalog").wait_until_visible(30)
        ax.get_by_id("apply-component-version", name="Install").click(45)
        print("Loader QA installing", flush=True)
        search(ui, ax, "Sodium")
        ax.get_by_id(f"download-version/{version['project']}").wait_until_visible(45)
        ui.stop(app, menu=False)
        guest_check(ui, base + '''
            /usr/bin/plutil -extract components json -o - ../mmc-pack.json | /usr/bin/grep -q net.fabricmc.fabric-loader
            test "$(cat mods/check)" = original
        ''', "The selected loader did not persist in the tagged instance profile")

        print("Loader QA persisted", flush=True)
        ax = open_section(ui, app, "Mods")
        ax.get_by_id("download-search-query").wait_until_visible(45)
        ax.get_by_id("download-missing-loader").expect_absent()
        ui.stop(app, menu=False)
        guest_check(ui, base + r"""
            printf '\nOverrideModDownloadLoaders=true\nModDownloadLoaders=[]\n' >> ../instance.cfg
            cp ../mmc-pack.json ../after-loader.json
        """, "Could not set a disposable empty loader override")
        ax = open_section(ui, app, "Mods")
        ax.get_by_id("download-status", name="Select a supported mod loader before browsing Modrinth mods.").wait_until_visible(35)
        ax.get_by_id("download-missing-loader").expect_absent()
        ui.stop(app, menu=False)
        guest_check(ui, base + "cmp -s ../mmc-pack.json ../after-loader.json", "Unsupported loader override changed the installed loader")

    _enable_disabled_loader(ui, app, version["project"])


def _enable_disabled_loader(ui, app, project):
    with content_fixture(ui, app, "resume_disabled_loader", fabric=True) as base:
        guest_check(ui, base + r"""
            sed -i '' 's/"cachedName": "Fabric Loader"/"cachedName": "Fabric Loader", "disabled": true/' ../mmc-pack.json
            test "$(plutil -extract components.1.disabled raw -o - ../mmc-pack.json)" = true
            cp ../mmc-pack.json ../disabled.json
        """, "Could not prepare a disabled Fabric loader")
        ax = open_section(ui, app, "Mods")
        prompt = ax.get_by_id("download-missing-loader", name="Install a compatible mod loader to browse Modrinth mods.")
        prompt.wait_until_visible(35)
        ax.get_by_id("download-install-loader", name="Go to Version").click(35)
        ax.get_by_id("instance-version-component/" + FABRIC,
                     name=f"Fabric Loader, {FABRIC}, 0.16.10, Disabled").wait_until_visible(35)
        for cancel in (True, False):
            ax.get_by_id("install-component-loader").click(45)
            ax.get_by_id("instance-loader-choice/" + FABRIC).click(45)
            ax.get_by_id("instance-version-catalog-search").fill("0.16.10")
            ax.get_by_id("instance-version-catalog-choice/0.16.10").expect_selected(45)
            enable = ax.get_by_id("apply-component-version", name="Enable").wait_until_actionable(45)
            if not {"id", "AXButton", "AXPress"}.issubset(enable.inspect()):
                raise AssertionError("The loader cannot be enabled through accessibility.")
            if cancel:
                ax.get_by_id("history-back", name="Back").click()
                ax.get_by_id("instance-version-catalog").expect_absent()
                ax.get_by_id("download-search-query").expect_absent()
                guest_check(ui, base + "cmp -s ../mmc-pack.json ../disabled.json",
                            "Canceling Enable changed the disabled loader")
            else:
                enable.click()
        search(ui, ax, "Sodium")
        ax.get_by_id(f"download-version/{project}").wait_until_visible(45)
        prompt.expect_absent()
        ui.stop(app, menu=False)
        saved = _loader_fields(base + "cd ..\n", FABRIC) + r"""
            test "$(plutil -extract components.$loader_index.version raw -o - mmc-pack.json)" = 0.16.10
            if state=$(plutil -extract components.$loader_index.disabled raw -o - mmc-pack.json 2>/dev/null); then
                test "$state" = false
            fi
            test "$(cat .minecraft/mods/check)" = original
        """
        guest_check(ui, saved, "Enabling Fabric did not persist or changed the mods folder")
        ax = open_section(ui, app, "Mods")
        ax.get_by_id("download-search-query").wait_until_visible(45)
        ax.get_by_id("download-missing-loader").expect_absent()
        ui.stop(app, menu=False)
        guest_check(ui, saved, "Restart changed the saved Fabric selection or mods folder")
        print("Enable resumed mod browsing and preserved the loader on restart.", flush=True)
