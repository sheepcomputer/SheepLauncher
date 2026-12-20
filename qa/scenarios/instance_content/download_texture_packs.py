# SPDX-License-Identifier: GPL-3.0-only
from .world_refresh import guest_check
from .online_resource_common import LEGACY, content_fixture, exact_file, expect_absent, latest, open_section, public_json
from .mod_table import choose
from .resource_updates import expect_index


def exercise(ui, app):
    with content_fixture(ui, app, "modern_texture_guard") as base:
        ax = open_section(ui, app, "Resource Packs", browse=False)
        ax.get_by_id("editor-nav-Texture Packs").expect_absent()
        guest_check(ui, base + 'test -z "$(ls -A texturepacks)"', "Opening the modern pack page wrote a legacy pack")

    with content_fixture(ui, app, "download_texture_packs", game=LEGACY) as base:
        version = latest(ui, "prominence-of-minecraft", LEGACY)
        title = public_json(ui, "project/" + version["project"])["title"]
        ax = open_section(ui, app, "Texture Packs", browse=False)
        browse = ax.get_by_id("instance-content-browse-downloads", name="Download texture packs")
        browse.wait_until_actionable()
        if not {"AXButton", "id", "AXPress"}.issubset(browse.inspect()):
            raise AssertionError("Missing texture download AX button")
        browse.click()
        choose(ui, ax, title, version, auto_select=True)
        review = ax.get_by_id("download-review-install", name="Review and Install")
        review.click()
        tree = ax.get_by_id("download-review-tree", name="Texture packs and dependencies")
        tree.wait_until_visible()
        ax.get_by_id("download-review-close").click()
        expect_absent(ui, base, "texturepacks", version)
        review.click()
        tree.wait_until_visible()
        ax.get_by_id("download-queue-install", name="Install 1 Texture Pack").click()
        ax.get_by_id("download-status", name="Installed 1 texture pack.").wait_until_visible(90)
        ui.stop(app, menu=False)
        exact_file(ui, base, "texturepacks", version)
        expect_absent(ui, base, "resourcepacks", version)
        expect_index(ui, base, "texturepacks", version, version["file"])

        ax = open_section(ui, app, "Texture Packs", browse=False)
        ax.get_by_id("texture-pack-row/0", name=title.replace("&", "")).wait_until_visible(30)
        ax.get_by_id("editor-nav-Resource Packs").expect_absent()
        ui.stop(app, menu=False)
        guest_check(ui, base + "cmp -s ../mmc-pack.json ../original-profile.json", "Texture download modified the profile")
