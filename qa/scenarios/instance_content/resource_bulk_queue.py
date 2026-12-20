# SPDX-License-Identifier: GPL-3.0-only
import shlex
import time

from ..instance_management.create_template import unchecked
from .mod_table import choose
from .online_resource_common import catalog, content_fixture, exact_file, expect_absent, latest, open_section
from .world_refresh import guest_check
from .resource_updates import expect_index


def exercise(ui, app, *, subset=False):
    with content_fixture(ui, app, "resource_bulk_queue") as base:
        second = latest(ui, "bare-bones")
        for slug, title in (("faithful-32x", "Faithful 32x"), ("fresh-animations", "Fresh Animations"),
                            ("minecraft-faithful", "Faithful"), ("stay-true", "Stay True")):
            variants = catalog(ui, slug)
            if len(variants) >= 2:
                break
        if len(variants) < 2:
            raise AssertionError("The fixture needs at least two compatible releases")
        first, previous = variants[:2]
        ax = open_section(ui, app, "Resource Packs")
        review = ax.get_by_id("download-review-install", name="Review and Install")
        tree = ax.get_by_id("download-review-tree", name="Resource packs and dependencies")
        close = ax.get_by_id("download-review-close")
        submit = ax.get_by_id("download-queue-install", name="Install 2 Resource Packs")
        first_checked = ax.get_by_id("download-project-select/" + first["project"])
        second_checked = ax.get_by_id("download-project-select/" + second["project"])

        if not subset:
            query = ax.get_by_id("download-search-query")
            query.fill("pack")
            ax.get_by_id("download-source/curseforge").click()
            ax.get_by_id("resource-packs-curseforge-unavailable").wait_until_visible()
            query.expect_absent()
            ax.get_by_id("download-source/modrinth").click()
            query.run("value", value="pack")
            # Plain text column headers have no dedicated AX identifiers.
            _, action_y = ui.wait("Action", exact=True)
            words = ui.words() + ui.enlarged_words()
            headers = {text.strip().lower() for text, _, y in words if abs(y - action_y) < 10}
            if "version" not in headers or "description" in headers:
                raise AssertionError("Expected Version and Action without Description")
            print("Verified Version and Action headers visually", flush=True)
            all_loaded = ax.get_by_id("download-project-select-all")
            all_loaded.click(45)
            all_loaded.expect_checked()
            review.expect_disabled()
            ui.wait("Select up to 12")
            all_loaded.click()
            unchecked(all_loaded)
            review.expect_disabled()
            print("Rapid source switch retained query and blocked over-limit selection", flush=True)
        choose(ui, ax, title, previous, before="" if subset else "pack", auto_select=True)
        first_checked.click()
        unchecked(first_checked)
        review.expect_disabled()
        choose(ui, ax, title, first, before=title, auto_select=True)
        print("Resource pack version choice and selection verified", flush=True)

        ax.get_by_id("editor-nav-Shader Packs").click()
        ax.get_by_id("instance-content-browse-downloads").click()
        ax.get_by_id("download-search-query").wait_until_visible(35)
        review.expect_disabled()
        ax.get_by_id("download-project-select/" + first["project"]).expect_absent()
        ax.get_by_id("editor-nav-Resource Packs").click()
        ax.get_by_id("instance-content-browse-downloads").click()
        review.expect_disabled()
        choose(ui, ax, title, first, auto_select=True)
        choose(ui, ax, "Bare Bones", second, before=title, auto_select=True)
        second_checked.expect_checked()

        def plan():
            review.click()
            tree.wait_until_visible(65)
            if not {"AXGroup", "id"}.issubset(tree.inspect()):
                raise AssertionError("Missing download review group")
            for version in (first, second):
                ax.get_by_id("download-review-select/" + version["project"]).expect_checked()
            submit.wait_until_actionable()

        plan()
        include_second = ax.get_by_id("download-review-select/" + second["project"])
        if subset:
            # Exercise the text in the full-width row in addition to AXPress.
            # The same text appears in the search field beneath the review popup.
            ui.wait("Choose which resource packs")
            time.sleep(.4)
            words = ui.words()
            heading = next(y for text, _, y in words if "choose which resource packs" in text.lower())
            matches = [(x, y) for text, x, y in words if text.strip().lower() == "bare bones" and y > heading]
            if len(matches) != 1:
                raise AssertionError("Could not isolate the Bare Bones review row")
            ui.screen.mouseMove(*matches[0])
            time.sleep(.2)
            ui.screen.mousePress(1)
            time.sleep(.5)
            print("Clicked review row text to test the mouse hit target", flush=True)
        else:
            include_second.click()
        unchecked(include_second)
        ax.get_by_id("download-queue-install", name="Install 1 Resource Pack").wait_until_actionable()
        if subset:
            ax.get_by_id("download-queue-install", name="Install 1 Resource Pack").click()
            ax.get_by_id("download-status", name="Installed 1 resource pack.").wait_until_visible(120)
            ax.get_by_id("resource-count", name="1 installed and enabled").wait_until_visible()
            ui.stop(app, menu=False)
            exact_file(ui, base, "resourcepacks", first)
            expect_absent(ui, base, "resourcepacks", second)
            guest_check(ui, base + 'cmp -s ../mmc-pack.json ../original-profile.json && test "$(cat resourcepacks/check)" = original',
                        "Installing one checked pack changed unrelated files")
            print("Subset archive checksum, exclusion and unrelated files verified", flush=True)
            expect_index(ui, base, "resourcepacks", first, first["file"])
            return
        close.click()
        tree.expect_absent()
        second_checked.expect_checked()
        expect_absent(ui, base, "resourcepacks", first)
        expect_absent(ui, base, "resourcepacks", second)
        print("Resource pack review canceled with selections intact", flush=True)

        plan()
        path = shlex.quote("resourcepacks/" + second["file"])
        guest_check(ui, base + f"test ! -e {path} && printf tagged > {path}", "Could not seed a second-file collision")
        submit.click()
        ax.get_by_id("download-status", name=f"Could not install {second['file']}. A file with this name is already present in the instance.").wait_until_visible(120)
        expect_absent(ui, base, "resourcepacks", first)
        guest_check(ui, base + f'test "$(cat {path})" = tagged && rm -- {path}', "Collision modified the tagged file")
        print("Resource pack collision rollback verified", flush=True)

        plan()
        submit.click()
        ax.get_by_id("editor-nav-Resource Packs", name="Resource Packs, selected").wait_until_visible(120)
        ax.get_by_id("download-status", name="Installed 2 resource packs.").wait_until_visible(30)
        ax.get_by_id("resource-count", name="2 installed and enabled").wait_until_visible()
        ui.stop(app, menu=False)
        exact_file(ui, base, "resourcepacks", first)
        exact_file(ui, base, "resourcepacks", second)
        ax = open_section(ui, app, "Resource Packs", browse=False)
        ax.get_by_id("resource-count", name="2 installed and enabled").wait_until_visible()
        ui.stop(app, menu=False)
        guest_check(ui, base + 'cmp -s ../mmc-pack.json ../original-profile.json && test "$(cat resourcepacks/check)" = original',
                    "Resource pack installation changed unrelated data")
