# SPDX-License-Identifier: GPL-3.0-only
import shlex

from ..instance_management.create_template import unchecked
from .mod_table import choose
from .online_resource_common import (
    GAME, confirm_prompt, content_fixture, exact_file, expect_absent, install, open_section, public_json, search,
)
from .resource_updates import expect_backup, expect_index, two_versions, seed, seed_index
from .world_refresh import guest_check


def exercise(ui, app):
    with content_fixture(ui, app, "download_shader_packs") as base:
        replacement, version = two_versions(ui, "complementary-reimagined", GAME, None)
        ax = open_section(ui, app, "Shader Packs")
        title = public_json(ui, "project/" + version["project"])["title"]
        search(ui, ax, title)
        ax.get_by_id("download-source/curseforge").click()
        ax.get_by_id("shader-packs-curseforge-unavailable").wait_until_visible()
        ax.get_by_id("download-source/modrinth").click()
        ax.get_by_id("download-search-query").run("value", value=title)
        # Returning to Modrinth submits the retained query before the picker can open.
        choose(ui, ax, title, version, before=title, auto_select=True)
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
        replace(ui, app, base, ax, version, replacement)

        ax = open_section(ui, app, "Shader Packs", browse=False)
        status = ax.get_by_id("shader-pack-status/0")
        unchecked(status.wait_until_actionable())
        status.click()
        status.wait_until_actionable().expect_checked()
        exact_file(ui, base, "shaderpacks", replacement, filename=version["file"])
        ax.get_by_id("shader-pack-trash/0").click()
        confirm_prompt(ui, ax, "Cancel")
        exact_file(ui, base, "shaderpacks", replacement, filename=version["file"])
        expect_index(ui, base, "shaderpacks", replacement, version["file"])
        ax.get_by_id("shader-pack-trash/0").click()
        confirm_prompt(ui, ax, "Move to Trash")
        ax.get_by_id("shader-pack-row/0").expect_absent(40)
        expect_absent(ui, base, "shaderpacks", version)
        guest_check(ui, base + "test -z \"$(find shaderpacks -maxdepth 1 -name '*.pw.toml' -print)\"",
                    "Removed shader pack left update metadata behind")
        guest_check(ui, base + "cmp -s ../mmc-pack.json ../original-profile.json",
                    "Managing the shader pack modified the profile")
        ui.stop(app, menu=False)


def replace(ui, app, base, ax, version, replacement, *, tracked=False):
    index_listing = """
        shopt -s nullglob
        set -- shaderpacks/*.pw.toml
        test "$#" = 1 || exit 1
        printf '%s' "$1"
    """
    original_index = ui.shell(base + index_listing)
    for choice in ("Cancel", "Check Version"):
        ax.get_by_id("shader-pack-row/0").focus()
        ui.key("shift-f10")
        ax.get_by_id("shader-pack-row-menu").wait_until_visible()
        ax.get_by_id("shader-pack-check-resource").click()
        confirm_prompt(ui, ax, choice)
        if choice == "Cancel":
            exact_file(ui, base, "shaderpacks", version, filename=version["file"] + ".disabled")
    print("Shader version confirmation completed.", flush=True)
    ax.get_by_id("check-modrinth-versions").click(45)
    current = ax.get_by_id(f"modrinth-install/{version['id']}", name="Installed")
    current.run("visible", 60, role="AXButton")
    current.expect_disabled()
    ax.get_by_id(f"modrinth-install/{replacement['id']}", name="Replace").wait_until_actionable(60)
    for choice in ("Cancel", "Replace Version"):
        install(ax, replacement)
        confirm_prompt(ui, ax, choice)
        if choice == "Cancel":
            exact_file(ui, base, "shaderpacks", version, filename=version["file"] + ".disabled")
            guest_check(ui, base + "test ! -e ../.sheep-resource-backups",
                        "Canceled shader version change created a backup")
    ax.get_by_id("download-status").wait_until_visible(90)
    ax.get_by_id("download-progress").expect_absent(90)
    exact_file(ui, base, "shaderpacks", replacement, filename=version["file"] + ".disabled")
    expect_backup(ui, base, version)
    guest_check(
        ui,
        base + f'test "$( {index_listing} )" = {shlex.quote(original_index)}',
        "Shader replacement changed the index filename or left duplicate indexes",
    )
    expect_index(ui, base, "shaderpacks", replacement, version["file"], tracked=tracked)
    ui.stop(app, menu=False)


def change_version(ui, app):
    with content_fixture(ui, app, "shader_version_change") as base:
        replacement, version = two_versions(ui, "complementary-reimagined", GAME, None)
        seed(ui, base, "shaderpacks", version, version["file"] + ".disabled")
        seed_index(ui, base, "shaderpacks", version, version["file"])
        ax = open_section(ui, app, "Shader Packs", browse=False)
        replace(ui, app, base, ax, version, replacement, tracked=True)
