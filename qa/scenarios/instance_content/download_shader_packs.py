# SPDX-License-Identifier: GPL-3.0-only
from ..instance_management.create_template import unchecked
from .mod_table import choose
from .online_resource_common import content_fixture, exact_file, expect_absent, latest, open_section, public_json
from .resource_updates import expect_index
from .world_refresh import guest_check


def exercise(ui, app):
    with content_fixture(ui, app, "download_shader_packs") as base:
        version = latest(ui, "complementary-reimagined")
        ax = open_section(ui, app, "Shader Packs")
        ax.get_by_id("download-source/curseforge").click()
        ax.get_by_id("shader-packs-curseforge-unavailable").wait_until_visible()
        ax.get_by_id("download-source/modrinth").click()
        title = public_json(ui, "project/" + version["project"])["title"]
        choose(ui, ax, title, version, auto_select=True)
        review = ax.get_by_id("download-review-install", name="Review and Install")
        tree = ax.get_by_id("download-review-tree", name="Shader packs and dependencies")
        submit = ax.get_by_id("download-queue-install", name="Install 1 Shader Pack")
        review.click()
        tree.wait_until_visible()
        ax.get_by_id("download-review-select/" + version["project"]).expect_checked()
        ax.get_by_id("download-review-close").click()
        tree.expect_absent()
        expect_absent(ui, base, "shaderpacks", version)
        review.click()
        submit.click()
        ax.get_by_id("download-status", name="Installed 1 shader pack.").wait_until_visible(120)
        count = ax.get_by_id("resource-count", name="1 installed and enabled")
        count.wait_until_visible()
        exact_file(ui, base, "shaderpacks", version)
        expect_absent(ui, base, "resourcepacks", version)
        expect_index(ui, base, "shaderpacks", version, version["file"])
        status = ax.get_by_id("shader-pack-status/0")
        status.click()
        unchecked(status.wait_until_actionable())
        ax.get_by_id("resource-count", name="1 installed, 0 enabled").wait_until_visible()
        expect_absent(ui, base, "shaderpacks", version)
        exact_file(ui, base, "shaderpacks", version, filename=version["file"] + ".disabled")
        ui.stop(app, menu=False)

        ax = open_section(ui, app, "Shader Packs", browse=False)
        status = ax.get_by_id("shader-pack-status/0")
        unchecked(status.wait_until_actionable())
        status.click()
        status.wait_until_actionable().expect_checked()
        exact_file(ui, base, "shaderpacks", version)
        ax.get_by_id("shader-pack-trash/0").click()
        ax.get_by_role("AXButton", name="Cancel").click()
        exact_file(ui, base, "shaderpacks", version)
        expect_index(ui, base, "shaderpacks", version, version["file"])
        guest_check(ui, base + "cmp -s ../mmc-pack.json ../original-profile.json",
                    "Managing the shader pack modified the profile")
        ui.stop(app, menu=False)
