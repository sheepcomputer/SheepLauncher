# SPDX-License-Identifier: GPL-3.0-only
import shlex
import time

from ..engine import held_engine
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
            ax.get_by_id("download-review-instructions", name="Choose which resource packs to install.").run(
                "visible", role="AXStaticText"
            )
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

        # The editor queues the checked project IDs in sorted order.
        first, second = sorted((first, second), key=lambda version: version["project"])
        plan()
        path = shlex.quote("resourcepacks/" + second["file"])
        guest_check(ui, base + f"test ! -e {path} && printf tagged > {path}", "Could not seed a second-file collision")
        submit.click()
        ax.get_by_id("download-status", name=f"Could not install {second['file']}. A file with this name is already present in the instance.").wait_until_visible(120)
        expect_absent(ui, base, "resourcepacks", first)
        guest_check(ui, base + f'test "$(cat {path})" = tagged && rm -- {path}', "Collision modified the tagged file")
        print("Resource pack collision rollback verified", flush=True)

        plan()
        guest_check(ui, base + """
            test ! -L resourcepacks && test "$(cat resourcepacks/check)" = original || exit 72
            mv resourcepacks ../qa-reviewed-folder
            mkdir resourcepacks
            printf replacement > resourcepacks/check
        """, "Could not exchange the reviewed resource pack folder")
        submit.click()
        ax.get_by_id("download-status", name=(
            "Review the installation plan again. The files or dependency settings have changed."
        )).wait_until_visible(120)
        guest_check(ui, base + """
            test ! -L resourcepacks && test "$(cat resourcepacks/check)" = replacement || exit 73
            test "$(cat ../qa-reviewed-folder/check)" = original
            unlink resourcepacks/check
            rmdir resourcepacks
            mv ../qa-reviewed-folder resourcepacks
        """, "The unreviewed destination received a file or lost its marker")
        expect_absent(ui, base, "resourcepacks", first)
        expect_absent(ui, base, "resourcepacks", second)
        print("The folder changed after review, and Sheep preserved both folders.", flush=True)

        first_path = shlex.quote("resourcepacks/" + first["file"])
        disabled = shlex.quote("resourcepacks/" + first["file"] + ".disabled")
        changed = f"The installed file {first['file']} changed during installation."
        incomplete = f" Check these files in the instance: {first['file']}"

        def interrupt(command):
            plan()
            with held_engine(ui, operation="resource-published"):
                submit.click()
                deadline = time.monotonic() + 115
                while ui.shell(base + f"if test -f {first_path}; then echo ready; fi") != "ready":
                    if time.monotonic() >= deadline:
                        raise AssertionError("The batch did not publish its first resource pack")
                    time.sleep(.25)
                exact_file(ui, base, "resourcepacks", first)
                guest_check(ui, base + f"""
                    test ! -L {first_path} && test "$(stat -f %l {first_path})" = 2 || exit 74
                    test ! -e {path} && test ! -L {path} || exit 75
                    test ! -e {disabled} && test ! -L {disabled} || exit 76
                """ + command, "Could not interrupt the first resource before publication of the second")

        def aborted(label, *, collision=False):
            ax.get_by_id("download-status", name=label).wait_until_visible(45)
            if not collision:
                expect_absent(ui, base, "resourcepacks", second)
            guest_check(ui, base + """
                shopt -s nullglob
                test ! -L resourcepacks/.index
                set -- ../.sheep-install-* resourcepacks/.index/*.pw.toml
                test "$#" -eq 0
            """, "An aborted batch left a temporary link, directory or metadata entry")

        interrupt(f"""
            printf edited-in-place > {first_path}
            set -C
            printf collision > {path}
        """)
        aborted(f"Could not install {second['file']}. A file with this name is already present in the instance."
                + incomplete, collision=True)
        guest_check(ui, base + f"""
            test ! -L {first_path} && test "$(cat {first_path})" = edited-in-place || exit 77
            test "$(stat -f %l {first_path})" = 1
            test ! -L {path} && test "$(cat {path})" = collision || exit 78
            mv {first_path} ../qa-edited-first
            mv {path} ../qa-second-collision
        """, "Rollback removed a local edit or a conflicting file")
        print("Sheep retained the edited resource and identified it in the rollback notice.", flush=True)

        interrupt(f"""
            cp -p {first_path} ../qa-new
            stat -f '%d:%i' ../qa-new > ../qa-replacement-id
            mv ../qa-new {first_path}
        """)
        aborted(changed + incomplete)
        exact_file(ui, base, "resourcepacks", first)
        guest_check(ui, base + f"""
            test "$(stat -f '%d:%i' {first_path})" = "$(cat ../qa-replacement-id)"
            test "$(stat -f %l {first_path})" = 1
            mv {first_path} ../qa-replaced-first
        """, "An identical external replacement was lost during rollback")

        interrupt(f"""
            set -C
            printf sibling > {disabled}
            stat -f '%d:%i' {disabled} > ../qa-sibling-id
        """)
        aborted(changed)
        expect_absent(ui, base, "resourcepacks", first)
        guest_check(ui, base + f"""
            test ! -L {disabled} && test "$(cat {disabled})" = sibling || exit 79
            test "$(stat -f '%d:%i' {disabled})" = "$(cat ../qa-sibling-id)"
            mv {disabled} ../qa-sibling
        """, "An external disabled copy was lost during rollback")

        interrupt(f"""
            stat -f '%d:%i' {first_path} > ../qa-renamed-id
            mv {first_path} {disabled}
        """)
        aborted(changed + incomplete)
        expect_absent(ui, base, "resourcepacks", first)
        exact_file(ui, base, "resourcepacks", first, filename=first["file"] + ".disabled")
        guest_check(ui, base + f"""
            test "$(stat -f '%d:%i' {disabled})" = "$(cat ../qa-renamed-id)"
            test "$(stat -f %l {disabled})" = 1
            mv {disabled} ../qa-renamed-first
        """, "Disabling the first pack left a link or lost the renamed file")
        print("Identical replacement, separate disabled copy and disabling by rename verified.", flush=True)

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
        guest_check(ui, base + f"""
            cmp -s ../mmc-pack.json ../original-profile.json
            test "$(cat resourcepacks/check)" = original
            test "$(cat ../qa-edited-first)" = edited-in-place
            test "$(cat ../qa-second-collision)" = collision
            test "$(cat ../qa-sibling)" = sibling
            test "$(stat -f '%d:%i' ../qa-sibling)" = "$(cat ../qa-sibling-id)"
            test "$(stat -f '%d:%i' ../qa-replaced-first)" = "$(cat ../qa-replacement-id)"
            test "$(stat -f '%d:%i' ../qa-renamed-first)" = "$(cat ../qa-renamed-id)"
            cmp -s ../qa-replaced-first {first_path}
            cmp -s ../qa-renamed-first {first_path}
            shopt -s nullglob
            set -- ../.sheep-install-*
            test "$#" -eq 0
            test -d resourcepacks/.index && test ! -L resourcepacks/.index || exit 80
            set -- resourcepacks/.index/*.pw.toml
            test "$#" -eq 2
        """, "The retry changed unrelated files or lost resource metadata after restart")
        for version in (first, second):
            exact_file(ui, base, "resourcepacks", version)
            guest_check(ui, base + f"""
                test "$(stat -f %l {shlex.quote("resourcepacks/" + version["file"])})" = 1
                index=$(grep -lF -- {shlex.quote(version["project"])} resourcepacks/.index/*.pw.toml)
                test -f "$index" && test ! -L "$index" || exit 81
                grep -qF -- {shlex.quote(version["id"])} "$index"
                grep -qF -- {shlex.quote(version["file"])} "$index"
            """, "An installed pack was still linked or had the wrong project or release after restart")
