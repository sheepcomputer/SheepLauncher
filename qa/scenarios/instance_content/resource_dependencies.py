# SPDX-License-Identifier: GPL-3.0-only
import shlex
from ax import AXError

from .online_resource_common import (
    catalog, content_fixture, exact_file, expect_absent, latest, open_section, public_json,
)
from .world_refresh import guest_check


def dependency_project(ui, kind, *, single_required=False):
    sources = (
        ("sodium-extra", "Sodium Extra"),
        ("iris", "Iris Shaders"),
        ("indium", "Indium"),
        ("continuity", "Continuity"),
        ("modmenu", "Mod Menu"),
    )
    for key, query in sources:
        version = latest(ui, key, loader="fabric")
        if single_required:
            required = [item for item in version["dependencies"] if item["dependency_type"] == "required"]
            if len(required) != 1:
                continue
        for item in version["dependencies"]:
            slug = item.get("project_id")
            if item.get("dependency_type") == kind and slug:
                candidates = catalog(ui, slug, loader="fabric")
                pinned = item.get("version_id")
                matches = [entry for entry in candidates if not pinned or entry["id"] == pinned]
                if single_required:
                    matches = [
                        entry for entry in matches
                        if all(dep["dependency_type"] != "required" for dep in entry["dependencies"])
                    ]
                if matches:
                    return query, version, matches
    raise AssertionError(f"No known public fixture declares an eligible {kind} dependency.")


def verify_any_candidate(ui, base, options):
    checks = [
        "(test -f " + shlex.quote("mods/" + version["file"])
        + ' && test "$(/usr/bin/shasum -a 512 -- '
        + shlex.quote("mods/" + version["file"]) + ' | cut -d " " -f1)" = '
        + shlex.quote(version["sha512"]) + ")"
        for version in options[:80]
    ]
    guest_check(ui, base + " || ".join(checks),
                "The downloaded dependency did not match a compatible public project version")


def required_plan(ui, ax, selected):
    pending = [selected]
    chosen = {}
    while pending:
        current = pending.pop()
        for requirement in current["dependencies"]:
            if requirement["dependency_type"] != "required":
                continue
            project = requirement.get("project_id")
            pinned = requirement.get("version_id")
            if not project and pinned:
                project = public_json(ui, "version/" + pinned)["project_id"]
            if not project or project == selected["project"] or project in chosen:
                continue
            identifier = "download-plan-required/" + project
            ax.get_by_id(identifier).wait_until_visible()
            name = public_json(ui, "project/" + project)["title"][:128]
            parent = public_json(ui, "project/" + current["project"])["title"][:128]
            for version in catalog(ui, project, loader="fabric"):
                if pinned and version["id"] != pinned:
                    continue
                title = f"Required · {name} · {version['file']} · Required by {parent}"
                try:
                    ax.get_by_id(identifier, name=title.replace("&", "")).run("visible", 0)
                except AXError as error:
                    if error.reason != "missing":
                        raise
                    continue
                chosen[project] = version
                pending.append(version)
                break
            else:
                raise AssertionError("Required preview did not match a compatible version filename")
    if not chosen:
        raise AssertionError("Expected a required preview")
    return list(chosen.values())


def review(ax):
    ax.get_by_id("download-review-install").click()
    ax.get_by_id("download-review-tree").wait_until_visible(60)
    return ax.get_by_id("download-queue-install")


def close_review(ax):
    ax.get_by_id("download-review-close").click()
    ax.get_by_id("download-review-tree").expect_absent()


def exercise(ui, app):
    from .mod_table import choose

    with content_fixture(ui, app, "resource_dependencies", fabric=True) as base:
        query, selected, dependencies = dependency_project(ui, "required", single_required=True)
        project = dependencies[0]["project"]
        name = public_json(ui, "project/" + project)["title"]
        ax = open_section(ui, app, "Mods")
        choose(ui, ax, query, selected)
        print("Required dependency root checked", flush=True)
        review(ax)
        print("Required dependency review opened", flush=True)
        ax.get_by_id("download-review-tree/required").wait_until_visible()
        print("Required dependency branch visible", flush=True)
        ax.get_by_id("download-review-select/" + selected["project"]).expect_checked()
        close_review(ax)
        print("Required dependency review closed", flush=True)
        expect_absent(ui, base, "mods", selected)
        for candidate in dependencies:
            expect_absent(ui, base, "mods", candidate)

        # The table keeps the root selected across searches and lets us add its dependency explicitly.
        explicit = dependencies[0]
        print("Searching for the explicit dependency", flush=True)
        choose(ui, ax, name, explicit, before=query)
        review(ax)
        ax.get_by_id("download-review-select/" + project).expect_checked()
        ax.get_by_id("download-review-select/" + selected["project"]).expect_checked()
        close_review(ax)
        ax.get_by_id("download-project-select/" + project).click()
        submit = review(ax)
        ax.get_by_id("download-review-tree/required").wait_until_visible()
        submit.click()
        ax.get_by_id("instance-content-browse-downloads").wait_until_visible(120)
        exact_file(ui, base, "mods", selected)
        verify_any_candidate(ui, base, dependencies)
        guest_check(ui, base + 'test "$(find mods -maxdepth 1 -type f -name "*.jar" | wc -l)" -eq 2',
                    "Unexpected number of installed archives")

        # Preserve the installed dependency's bytes and inode through stale-plan rejection and retry.
        ui.stop(app, menu=False)
        original = shlex.quote("mods/" + selected["file"])
        files = " ".join(shlex.quote("mods/" + dep["file"]) for dep in dependencies)
        guest_check(ui, base + f"""
            mkdir saved-queue
            mv {original} saved-queue/root.jar
            for candidate in {files}; do
                if test -f "$candidate"; then mv "$candidate" mods/Renamed.jar && break; fi
            done
            test -f mods/Renamed.jar || exit 61
            if test -d mods/.index; then mv mods/.index saved-queue/index || exit 63; fi
            for metadata in mods/*.pw.toml; do
                if test -f "$metadata"; then mv "$metadata" saved-queue/ || exit 64; fi
            done
            stat -f %i mods/Renamed.jar > saved-queue/inode
        """, "Could not stage the installed dependency check")
        ax = open_section(ui, app, "Mods")
        choose(ui, ax, query, selected)
        review(ax)
        ax.get_by_id("download-plan-installed/" + project).wait_until_visible()
        close_review(ax)
        expect_absent(ui, base, "mods", selected)
        submit = review(ax)
        ax.get_by_id("download-plan-installed/" + project).wait_until_visible()
        guest_check(ui, base + "mv mods/Renamed.jar mods/Changed.jar", "Could not alter the selected dependency path")
        submit.click()
        ax.get_by_id("download-status", name="Review the installation plan again. The files or dependency settings have changed.").wait_until_visible(60)
        expect_absent(ui, base, "mods", selected)
        guest_check(ui, base + "mv mods/Changed.jar mods/Renamed.jar", "Could not restore the synthetic filename")
        submit = review(ax)
        submit.click(60)
        ax.get_by_id("instance-content-browse-downloads").wait_until_visible(120)
        ui.stop(app, menu=False)
        exact_file(ui, base, "mods", selected)
        checks = [
            'test "$(/usr/bin/shasum -a 512 mods/Renamed.jar | cut -d " " -f1)" = '
            + shlex.quote(dep["sha512"])
            for dep in dependencies
        ]
        guest_check(ui, base + " || ".join(checks), "Satisfied dependency bytes changed")
        guest_check(ui, base + f"""
            for candidate in {files}; do test ! -e "$candidate" || exit 62; done
            stat -f %i mods/Renamed.jar | cmp -s - saved-queue/inode || exit 65
            cmp -s ../mmc-pack.json ../original-profile.json
        """, "Satisfied dependency was rewritten or duplicated")
