# SPDX-License-Identifier: GPL-3.0-only
"""Signed-in checks for the installed resource pack table and its context menu."""
import time

from .online_resource_common import GAME, confirm_prompt, content_fixture, exact_file, install, open_section
from .resource_updates import expect_backup, expect_index, seed, two_versions
from .world_refresh import guest_check, set_filter


def menu(ui, ax, title):
    # AX has no secondary-click action. Only target the tagged row in this fixture.
    row = ax.get_by_id("resource-pack-row/0", name=title + ".zip").wait_until_visible()
    try:
        ui.click(title, button=3)
        method = "secondary click"
    except TimeoutError:
        # A restored narrow name column can leave the filename unreadable to OCR.
        row.focus()
        ui.key("shift-f10")
        method = "AX focus and Shift-F10"
    ax.get_by_id("resource-pack-row-menu").wait_until_visible()
    for key, label in (("open-folder", "Open in Folder…"), ("check-resource", "Check Version…"),
                       ("reset-metadata", "Reset Update Metadata"), ("remove", "Remove")):
        action = ax.get_by_id("resource-pack-" + key, name=label).wait_until_actionable()
        if "AXPress" not in action.inspect():
            raise AssertionError("Missing pack action " + key)
    ax.get_by_id("resource-pack-open-modrinth").expect_absent()
    ax.get_by_id("mod-verify-dependencies-open").expect_absent()
    print("Verified four pack menu actions after " + method, flush=True)


# The synthetic copy fixture uses Prism's unversioned, flat INI syntax.
LOCAL_COLUMNS = r"""printf '\nUI/resourcepacks_Page/ColumnsOverride=true\n' >> ../instance.cfg
"""

SETUP = LOCAL_COLUMNS + r'''
    mkdir pack-source
    printf '%s' '{"pack":{"pack_format":15,"description":"Synthetic pack"}}' > pack-source/pack.mcmeta
    (cd pack-source && /usr/bin/zip -q original.zip pack.mcmeta)
    cp pack-source/original.zip resourcepacks/Orchard.zip
'''


def listing(ui, app):
    with content_fixture(ui, app, "pack_listing") as base:
        guest_check(ui, base + SETUP, "Could not seed the pack listing")
        ax = open_section(ui, app, "Resource Packs", browse=False)
        row = ax.get_by_id("resource-pack-row/0", name="Orchard.zip")
        row.wait_until_visible()
        padding = "instance-resources-row-padding"
        for before, after in (("Default", "Compact"), ("Compact", "Comfortable"), ("Comfortable", "Default")):
            ax.get_by_id(padding, name="Row padding: " + before).click()
            ax.get_by_id(padding + "/" + before.lower()).expect_checked()
            ax.get_by_id(padding + "/" + after.lower(), name=after).click()
            ax.get_by_id(padding, name="Row padding: " + after).wait_until_actionable()
        print("Pack table padding modes verified", flush=True)
        query = ax.get_by_id("instance-content-filter")
        set_filter(ui, query, "", "orch")
        row.click()
        row.expect_selected()
        guest_check(ui, base + "cp pack-source/original.zip resourcepacks/Orchid.zip", "Could not add a second pack")
        other = ax.get_by_id("resource-pack-row/1", name="Orchid.zip")
        other.wait_until_visible(20)
        row.expect_selected()
        query.run("value", value="orch")
        print("External addition retained selection and query", flush=True)
        set_filter(ui, query, "orch", "orchid")
        row.expect_absent()
        all_visible = ax.get_by_id("resource-pack-select-all", name="Select all visible resource packs")
        all_visible.click()
        other.expect_selected()
        all_visible.expect_checked()
        ax.get_by_id("resource-pack-select/1").expect_checked()
        ax.get_by_id("resource-count", name="1 search result").wait_until_visible()
        set_filter(ui, query, "orchid", "orch")
        from ..instance_management.create_template import unchecked
        unchecked(ax.get_by_id("resource-pack-select/0"))
        unchecked(ax.get_by_id("resource-pack-select/1"))
        row.click()
        row.expect_selected()
        print("Select all limited to the filtered row", flush=True)
        guest_check(ui, base + r'''
            cd pack-source
            printf '%s' 'iVBORw0KGgoAAAANSUhEUgAAABAAAAAQCAIAAACQkWg2AAAAFklEQVR4nGOwmPmMJMQwqmFUw/DVAAC0YbcQXSq7eQAAAABJRU5ErkJggg==' | base64 -D > pack.png
            /usr/bin/zip -q replacement.zip pack.mcmeta pack.png
            cp replacement.zip ../resourcepacks/Orchid.zip
        ''', "Could not replace the second pack")
        ax.get_by_id("resource-pack-artwork/1", name="Pack artwork").wait_until_visible(20)
        row.expect_selected()
        print("External replacement updated artwork in place", flush=True)
        guest_check(ui, base + "mv resourcepacks/Orchid.zip pack-source/removed.zip", "Could not move the second pack out")
        other.expect_absent(20)
        row.expect_selected()
        query.run("value", value="orch")
        set_filter(ui, query, "orch", "missing")
        row.expect_absent()
        set_filter(ui, query, "missing", "")
        row.wait_until_visible()
        guest_check(ui, base + """
            mkdir resourcepacks/Willow
            cp pack-source/pack.mcmeta resourcepacks/Willow/
        """, "Could not stage a directory pack")
        ax.get_by_id("resource-pack-row/1", name="Willow").wait_until_visible(20)
        ax.get_by_id("resource-pack-status/1").expect_disabled()
        ax.get_by_id("resource-count", name="2 installed and enabled").wait_until_visible()
        guest_check(ui, base + """
            cmp -s pack-source/replacement.zip pack-source/removed.zip
            cmp -s resourcepacks/Orchard.zip pack-source/original.zip
            cmp -s ../mmc-pack.json ../original-profile.json
        """, "External pack operations changed unrelated data")


def removal(ui, app):
    with content_fixture(ui, app, "pack_remove") as base:
        guest_check(ui, base + SETUP, "Could not seed the removal fixture")
        ax = open_section(ui, app, "Resource Packs", browse=False)
        row = ax.get_by_id("resource-pack-row/0", name="Orchard.zip")
        for by_menu in (True, False):
            for choice in ("Cancel", "Move to Trash"):
                row.wait_until_visible(20)
                if by_menu:
                    menu(ui, ax, "Orchard")
                    ax.get_by_id("resource-pack-remove").click()
                else:
                    ax.get_by_id("resource-pack-trash/0").click()
                confirm_prompt(ui, ax, choice)
                if choice == "Cancel":
                    guest_check(ui, base + "cmp -s resourcepacks/Orchard.zip pack-source/original.zip",
                                "Cancel changed the installed pack")
                else:
                    row.expect_absent(20)
                    guest_check(ui, base + "test ! -e resourcepacks/Orchard.zip && test -f resourcepacks/check",
                                "Removal did not remove only the requested archive")
            print("Verified cancel and removal via " + ("menu" if by_menu else "trash icon"), flush=True)
            guest_check(ui, base + "cp pack-source/original.zip resourcepacks/Orchard.zip", "Could not restore test archive")
            row.wait_until_visible(20)
        ui.stop(app, menu=False)
        ax = open_section(ui, app, "Resource Packs", browse=False)
        menu(ui, ax, "Orchard")
        ax.get_by_id("resource-pack-open-folder").click()
        ui.wait("Orchard")
        time.sleep(.6)
        ui.key("meta-alt-c")
        guest_check(ui, base + 'test "$(/usr/bin/pbpaste)" = "$PWD/resourcepacks/Orchard.zip"',
                    "Finder did not select the exact tagged archive")
        ui.command_key("w")
        print("Finder selection verified by Copy as Pathname", flush=True)


def replacement(ui, app):
    with content_fixture(ui, app, "pack_replacement") as base:
        guest_check(ui, base + LOCAL_COLUMNS, "Could not isolate pack column defaults")
        new, old = two_versions(ui, "faithful-32x", GAME, None)
        filename = "Orchard.zip.disabled"
        seed(ui, base, "resourcepacks", old, filename)
        ax = open_section(ui, app, "Resource Packs", browse=False)
        for choice in ("Cancel", "Check Version"):
            menu(ui, ax, "Orchard")
            ax.get_by_id("resource-pack-check-resource").click()
            confirm_prompt(ui, ax, choice)
            if choice == "Cancel":
                exact_file(ui, base, "resourcepacks", old, filename=filename)
        print("Pack hash lookup confirmed", flush=True)
        ax.get_by_id("check-modrinth-versions").click(45)
        ax.get_by_id("modrinth-install/" + new["id"], name="Replace").wait_until_actionable(60)
        ax.get_by_id("modrinth-install/" + old["id"], name="Installed").expect_disabled()
        for choice in ("Cancel", "Replace Version"):
            install(ax, new)
            ax.get_by_role("AXButton", name="Replace Version").wait_until_actionable(45)
            confirm_prompt(ui, ax, choice)
            if choice == "Cancel":
                exact_file(ui, base, "resourcepacks", old, filename=filename)
                guest_check(ui, base + "test ! -e ../.sheep-resource-backups", "Canceled change created a backup")
        ax.get_by_id("download-status").wait_until_visible(90)
        ax.get_by_id("download-progress").expect_absent(90)
        ui.stop(app, menu=False)
        exact_file(ui, base, "resourcepacks", new, filename=filename)
        expect_backup(ui, base, old)
        ax = open_section(ui, app, "Resource Packs", browse=False)
        ax.get_by_id("resource-count", name="1 installed, 0 enabled").wait_until_visible()
        guest_check(ui, base + "cmp -s ../mmc-pack.json ../original-profile.json", "Replacement changed the profile")
        ui.stop(app, menu=False)
        print("Replacement SHA-512, backup and disabled state verified after restart", flush=True)
        expect_index(ui, base, "resourcepacks", new, filename)
