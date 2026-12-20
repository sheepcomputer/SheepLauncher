# SPDX-License-Identifier: GPL-3.0-only
"""Verify texture-pack navigation and the installed legacy table."""
from ..instance_management.create_template import unchecked
from .online_resource_common import LEGACY, confirm_prompt, content_fixture, open_section
from .world_refresh import guest_check, set_filter

SETUP = r'''
    mkdir legacy-source
    printf '%s' 'Synthetic legacy texture pack' > legacy-source/pack.txt
    printf '%s' 'iVBORw0KGgoAAAANSUhEUgAAABAAAAAQCAIAAACQkWg2AAAAFklEQVR4nGOwmPmMJMQwqmFUw/DVAAC0YbcQXSq7eQAAAABJRU5ErkJggg==' | base64 -D > legacy-source/pack.png
    (cd legacy-source && /usr/bin/zip -q original.zip pack.txt pack.png)
    cp legacy-source/original.zip texturepacks/Meadow.zip
'''


def listing(ui, app):
    with content_fixture(ui, app, "modern_pack_sidebar") as base:
        ax = open_section(ui, app, "Resource Packs", browse=False)
        ax.get_by_id("editor-nav-Texture Packs").expect_absent()
        guest_check(ui, base + 'test -z "$(ls -A texturepacks)"', "Opening the modern pack page wrote legacy files")

    with content_fixture(ui, app, "unsupported_pack_sidebar", game="a1.2.0") as base:
        ax = open_section(ui, app, "Notes", browse=False)
        for section in ("Texture Packs", "Resource Packs"):
            ax.get_by_id(f"editor-nav-{section}").expect_absent()
        guest_check(ui, base + 'cmp -s ../mmc-pack.json ../original-profile.json', "Opening the editor changed the old profile")

    with content_fixture(ui, app, "legacy_pack_table", game=LEGACY) as base:
        guest_check(ui, base + SETUP, "Could not seed the legacy pack table")
        ax = open_section(ui, app, "Texture Packs", browse=False)
        ax.get_by_id("editor-nav-Resource Packs").expect_absent()
        ax.get_by_id("texture-pack-row/0", name="Meadow.zip").wait_until_visible()
        ax.get_by_id("texture-pack-artwork/0", name="Pack artwork").wait_until_visible()
        ax.get_by_id("resource-count", name="1 installed and enabled").wait_until_visible()
        ax.get_by_id("instance-content-browse-downloads", name="Download texture packs").wait_until_actionable()
        ax.get_by_id("resource-update-open", name="Check for Updates").wait_until_actionable()
        pad = "instance-resources-row-padding"
        ax.get_by_id(pad).click()
        ax.get_by_id(pad + "/comfortable").click()
        ax.get_by_id(pad, name="Row padding: Comfortable").wait_until_actionable()
        ax.get_by_id(pad).click()
        ax.get_by_id(pad + "/default").click()

        query = ax.get_by_id("instance-content-filter")
        set_filter(ui, query, "", "no match")
        ax.get_by_id("texture-pack-row/0", name="Meadow.zip").expect_absent()
        set_filter(ui, query, "no match", "")
        select = ax.get_by_id("texture-pack-select-all", name="Select all visible texture packs")
        select.click()
        ax.get_by_id("texture-pack-select/0").expect_checked()
        select.click()

        status = ax.get_by_id("texture-pack-status/0")
        status.expect_checked()
        status.click()
        unchecked(status.wait_until_actionable())
        guest_check(ui, base + 'test ! -e texturepacks/Meadow.zip && cmp -s legacy-source/original.zip texturepacks/Meadow.zip.disabled',
                    "Disabling did not preserve the legacy archive")
        ui.stop(app, menu=False)

        ax = open_section(ui, app, "Texture Packs", browse=False)
        status = ax.get_by_id("texture-pack-status/0")
        unchecked(status.wait_until_actionable())
        status.click()
        status.wait_until_actionable().expect_checked()
        guest_check(ui, base + 'test ! -e texturepacks/Meadow.zip.disabled && cmp -s legacy-source/original.zip texturepacks/Meadow.zip',
                    "Enabling did not preserve the legacy archive")


def removal(ui, app):
    with content_fixture(ui, app, "legacy_pack_removal", game=LEGACY) as base:
        guest_check(ui, base + SETUP, "Could not seed the legacy removal fixture")
        ax = open_section(ui, app, "Texture Packs", browse=False)
        row = ax.get_by_id("texture-pack-row/0", name="Meadow.zip")
        row.wait_until_visible()
        ax.get_by_id("texture-pack-trash/0").click()
        confirm_prompt(ui, ax, "Cancel")
        guest_check(ui, base + 'cmp -s legacy-source/original.zip texturepacks/Meadow.zip',
                    "Cancel changed the legacy archive")
        row.focus()
        ui.key("shift-f10")
        ax.get_by_id("texture-pack-row-menu").wait_until_visible()
        ax.get_by_id("texture-pack-remove", name="Remove").click()
        confirm_prompt(ui, ax, "Move to Trash")
        row.expect_absent()
        guest_check(ui, base + 'test ! -e texturepacks/Meadow.zip && test -f legacy-source/original.zip',
                    "Removal affected the source or left the installed archive behind")
