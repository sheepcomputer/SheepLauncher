# SPDX-License-Identifier: GPL-3.0-only
import shlex
from ax import AXError
from .online_resource_common import (
    content_fixture, exact_file, expect_absent, open_section,
)
from .resource_dependencies import close_review, dependency_project, review, verify_any_candidate
from .world_refresh import guest_check


def unchecked(item):
    try:
        item.expect_checked(0)
    except AXError as error:
        if error.reason == "unchecked":
            return
        raise
    raise AssertionError("Unexpected optional selection")


def exercise(ui, app):
    from .mod_table import choose

    for include_optional in (False, True):
        with content_fixture(ui, app, "resource_optional_dependencies", fabric=True) as base:
            query, selected, dependencies = dependency_project(ui, "optional")
            project = dependencies[0]["project"]
            ax = open_section(ui, app, "Mods")
            choose(ui, ax, query, selected)
            submit = review(ax)
            optional = ax.get_by_id("download-optional/" + project)
            optional.wait_until_actionable()
            if not {"AXCheckBox", "id", "AXPress"}.issubset(optional.inspect()):
                raise AssertionError("Optional dependency must expose a checkbox")
            unchecked(optional)
            optional.click()
            optional.expect_checked()
            optional.click()
            unchecked(optional)
            optional.click()
            optional.expect_checked()
            close_review(ax)
            expect_absent(ui, base, "mods", selected)
            for candidate in dependencies:
                expect_absent(ui, base, "mods", candidate)

            submit = review(ax)
            unchecked(optional)
            if include_optional:
                optional.click()
                optional.expect_checked()
            submit.click()
            ax.get_by_id("instance-content-browse-downloads").wait_until_visible(120)
            exact_file(ui, base, "mods", selected)
            if include_optional:
                verify_any_candidate(ui, base, dependencies)
            else:
                for candidate in dependencies:
                    expect_absent(ui, base, "mods", candidate)
            guest_check(ui, base + "cmp -s ../mmc-pack.json ../original-profile.json",
                        "Optional dependency install changed the Minecraft profile")

            if not include_optional:
                continue
            ui.stop(app, menu=False)
            original = shlex.quote("mods/" + selected["file"])
            files = " ".join(shlex.quote("mods/" + dep["file"]) for dep in dependencies)
            guest_check(ui, base + f"""
                mkdir optional-saved
                mv {original} optional-saved/root.jar
                for candidate in {files}; do
                    if test -f "$candidate"; then mv "$candidate" optional-saved/optional.jar && break; fi
                done
                test -f optional-saved/optional.jar || exit 61
                if test -d mods/.index; then mv mods/.index optional-saved/index || exit 63; fi
                for metadata in mods/*.pw.toml; do
                    if test -f "$metadata"; then mv "$metadata" optional-saved/ || exit 64; fi
                done
            """, "Could not stage an optional dependency recheck")
            ax = open_section(ui, app, "Mods")
            choose(ui, ax, query, selected)
            submit = review(ax)
            optional.click(60)
            optional.expect_checked()
            guest_check(ui, base + "mv optional-saved/optional.jar mods/Renamed.jar.disabled",
                        "Could not add a disabled optional dependency")
            submit.click()
            tree = ax.get_by_id("download-review-tree")
            ax.get_by_id(
                "download-status",
                name="An optional dependency is no longer available. Review the queue again.",
            ).wait_until_visible(60)
            expect_absent(ui, base, "mods", selected)
            try:
                tree.run("visible", 0)
            except AXError as error:
                if error.reason != "missing":
                    raise
            else:
                close_review(ax)
            for filename in ("Renamed.jar.disabled", "Renamed.jar"):
                if filename == "Renamed.jar":
                    guest_check(ui, base + "mv mods/Renamed.jar.disabled mods/Renamed.jar",
                                "Could not enable the optional dependency")
                review(ax)
                optional.expect_absent()
                close_review(ax)
                verify_renamed_optional(ui, base, dependencies, filename)
                expect_absent(ui, base, "mods", selected)
                for candidate in dependencies:
                    expect_absent(ui, base, "mods", candidate)


def verify_renamed_optional(ui, base, dependencies, filename):
    checks = [
        '(test -f ' + shlex.quote("mods/" + filename)
        + ' && test "$(/usr/bin/shasum -a 512 -- '
        + shlex.quote("mods/" + filename) + ' | cut -d " " -f1)" = '
        + shlex.quote(dep["sha512"]) + ")"
        for dep in dependencies
    ]
    guest_check(ui, base + " || ".join(checks), "Optional dependency bytes changed")
