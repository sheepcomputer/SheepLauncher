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
    instructions = "Choose which mods to install. Required dependencies are included automatically."
    ax.get_by_id("download-review-instructions", name=instructions).run("visible", role="AXStaticText")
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
                    row = ax.get_by_id(identifier, name=title.replace("&", ""))
                    row.run("visible", 0, role="AXGroup")
                    if "AXPress" in row.inspect():
                        raise AssertionError("The required file must be read-only")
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


def manual_only(ax, selected):
    instructions = "Choose which mods to install. Install the listed dependencies separately."
    ax.get_by_id("download-review-instructions", name=instructions).run("visible", role="AXStaticText")
    references = [
        dep.get("project_id") or dep["version_id"]
        for dep in selected["dependencies"] if dep["dependency_type"] == "required"
    ]
    if not references:
        raise AssertionError("The fixture must declare at least one required file")
    label = "Dependencies to resolve manually: " + ", ".join(references)
    warning = ax.get_by_id("download-plan-manual", name=label)
    warning.run("visible", role="AXStaticText")
    if "AXPress" in warning.inspect():
        raise AssertionError("Manual dependency references must be read-only")
    ax.get_by_id("download-review-tree/required").expect_absent()


def review(ax):
    ax.get_by_id("download-review-install").click()
    ax.get_by_id("download-review-tree").wait_until_visible(60)
    return ax.get_by_id("download-queue-install")


def close_review(ax):
    ax.get_by_id("download-review-close").click()
    ax.get_by_id("download-review-tree").expect_absent()


def unavailable(ui, app):
    from .mod_table import choose
    from ..engine import instance_flag
    from ..launcher_settings.mod_behavior import preferences
    from ..modpacks.archives import single_pane

    with single_pane(ui, app), content_fixture(ui, app, "missing_dependency", fabric=True) as base:
        query, selected, candidates = dependency_project(ui, "required", single_required=True)
        guest_check(ui, base + r'''
            cp -Rp mods ../original-mods
            test ! -e mods/.index
        ''', "Could not snapshot the original mods directory")
        for manual in (False, True):
            with preferences(ui, app, ModMetadataDisabled=False, ModDependenciesDisabled=manual):
                ax = open_section(ui, app, "Mods")
                instance_flag(ui, base, "no-dependency", 1)
                choose(ui, ax, query, selected)
                ax.get_by_id("download-review-install").click()
                panel = ax.get_by_id("download-review-tree")
                if not manual:
                    reason = "No compatible version of a required mod is available for this instance and its update channels."
                    ax.get_by_id("download-status", name=reason).wait_until_visible(60)
                    panel.expect_absent()
                    ax.get_by_id("download-queue-install").expect_absent()
                    ui.stop(app, menu=False)
                    guest_check(ui, base + "diff -qr ../original-mods mods >/dev/null",
                                "Failed dependency resolution changed the mods directory")
                    print("Unresolved automatic dependency rejected without installing files.", flush=True)
                    continue
                panel.wait_until_visible(60)
                ax.get_by_id("download-review-select/" + selected["project"]).expect_checked()
                manual_only(ax, selected)
                expect_absent(ui, base, "mods", selected)
                ax.get_by_id("download-queue-install").click()
                ax.get_by_id("download-status", name="Installed 1 mod.").wait_until_visible(90)
                ax.get_by_id("instance-content-browse-downloads").wait_until_actionable()
                ui.stop(app, menu=False)
                exact_file(ui, base, "mods", selected)
                expect_absent(ui, base, "mods", candidates[0])
                digest = shlex.quote(selected["sha512"])
                guest_check(ui, base + f'''
                    test "$(find mods -maxdepth 1 -type f -name '*.jar' | wc -l)" -eq 1
                    grep -Frqi -- {digest} mods/.index
                    cmp -s ../original-profile.json ../mmc-pack.json
                ''', "Manual selection must install only the reviewed file and its metadata")
                print("Explicit manual dependency mode installed just the reviewed project.", flush=True)


def verify_saved_graph(ui, app, base, name):
    from .resource_optional_dependencies import unchecked

    # Leave only the downloaded Packwiz sidecars as a source of dependency edges.
    guest_check(ui, base + r"""
        set -- mods/.index/*.pw.toml
        test "$#" -eq 2 && test -f "$1" && test -f "$2" || exit 66
        mkdir -p graph/original
        printf 'fixture' > graph/marker
        (cd graph && zip -q empty.jar marker)
        for file in mods/*.jar; do
            test -f "$file" && test ! -L "$file" || exit 67
            mv "$file" graph/original/
            cp graph/empty.jar "$file"
        done
        cp -R mods/.index graph/index
    """, "Could not isolate the saved dependency metadata")
    ax = open_section(ui, app, "Mods", browse=False)
    ax.get_by_id("mod-row/1").wait_until_visible(30)
    try:
        ax.get_by_id("mod-row/0", name=name).run("visible", 0)
        dep = 0
    except AXError as error:
        if error.reason != "missing":
            raise
        ax.get_by_id("mod-row/1", name=name).wait_until_visible()
        dep = 1
    for apply in (False, True):
        ax.get_by_id(f"mod-status/{dep}").click()
        related = ax.get_by_id("mod-edit-related-item/0").wait_until_visible()
        ax.get_by_id("mod-edit-related-item/1").expect_absent()
        ax.get_by_id("mod-edit-confirm" if apply else "mod-edit-cancel").click()
        related.expect_absent()
        if not apply:
            for i in range(2):
                ax.get_by_id(f"mod-status/{i}").expect_checked()
            guest_check(ui, base + r"""
                for file in graph/original/*.jar; do
                    cmp -s graph/empty.jar "mods/$(basename "$file")" || exit 68
                done
            """, "Canceling a dependency action changed the synthetic mods")
    ui.stop(app, menu=False)
    ax = open_section(ui, app, "Mods", browse=False)
    for i in range(2):
        unchecked(ax.get_by_id(f"mod-status/{i}").wait_until_visible(30))
    ui.stop(app, menu=False)
    guest_check(ui, base + r"""
        diff -qr graph/index mods/.index > /dev/null
        for file in graph/original/*.jar; do
            target="mods/$(basename "$file")"
            test ! -e "$target" && test ! -L "$target" || exit 69
            cmp -s graph/empty.jar "$target.disabled" || exit 70
            mv "$target.disabled" "graph/$(basename "$file").disabled"
            mv "$file" "$target"
        done
    """, "The saved dependency relationship or the original indexes did not survive restart")
    print("Reopened downloaded metadata, canceled and applied dependent disable without embedded descriptors.", flush=True)


def resolved_version(ui, app):
    from .mod_table import choose
    from ..engine import instance_flag
    from ..launcher_settings.mod_behavior import preferences

    with preferences(ui, app, ModMetadataDisabled=False, ModDependenciesDisabled=False), \
            content_fixture(ui, app, "version_dependency", fabric=True) as base:
        selected = latest(ui, "sodium", loader="fabric")
        dependencies = catalog(ui, "P7dR8mSH", loader="fabric")
        name = public_json(ui, "project/P7dR8mSH")["title"]
        if selected["project"] != "AANobbMI" or not dependencies:
            raise AssertionError("The selected public fixtures are unavailable")
        ax = open_section(ui, app, "Mods")
        # Only the required edge and its version lookup are synthetic. The
        # Fabric replacement, files, metadata and checksums use the live catalog.
        instance_flag(ui, base, "version-dependency", 1)
        choose(ui, ax, "Sodium", selected)
        review(ax)
        ax.get_by_id("download-review-tree/required").wait_until_visible()
        close_review(ax)
        guest_check(ui, base + 'test -z "$(find mods -name "*.jar" -o -name "*.pw.toml")"',
                    "Canceling the dependency plan wrote files")
        review(ax).click()
        ax.get_by_id("instance-content-browse-downloads").wait_until_visible(120)
        ui.stop(app, menu=False)
        exact_file(ui, base, "mods", selected)
        verify_any_candidate(ui, base, dependencies)
        guest_check(ui, base + r"""
            root=$(grep -Fl 'mod-id = "AANobbMI"' mods/.index/*.pw.toml)
            test -f "$root" && test ! -L "$root" || exit 74
            grep -Fqx 'x-prismlauncher-dependencies = [{ addonId = "P7dR8mSH", type = "required", version = "" }]' "$root"
        """, "The saved dependency kept the wrong loader or a stale pin")
        verify_saved_graph(ui, app, base, name)
        exact_file(ui, base, "mods", selected)
        verify_any_candidate(ui, base, dependencies)


def exercise(ui, app):
    from .mod_table import choose
    from ..engine import instance_flag
    from ..launcher_settings.mod_behavior import preferences

    with preferences(ui, app, ModMetadataDisabled=False, ModDependenciesDisabled=False), \
            content_fixture(ui, app, "resource_dependencies", fabric=True) as base:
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

        ui.stop(app, menu=False)
        verify_saved_graph(ui, app, base, name)
        exact_file(ui, base, "mods", selected)
        verify_any_candidate(ui, base, dependencies)

        # Preserve the installed dependency's bytes and inode through stale-plan rejection and retry.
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
            stat -f '%d:%i' mods/Renamed.jar > saved-queue/inode
            /usr/bin/shasum -a 512 -- mods/Renamed.jar > saved-queue/sha512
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

        check_installed_conflicts(ui, ax, base, project, name)

        # The guest catalog repeats a real file under a second version ID.
        # The fixture title proves the extra record reached this review.
        parent = public_json(ui, "project/" + selected["project"])["title"][:128]
        instance_flag(ui, base, "shared-artifact", 1)
        submit = review(ax)
        label = f"Shared archive · Renamed.jar · Required by {parent}"
        ax.get_by_id("download-plan-installed/" + project, name=label.replace("&", "")).wait_until_visible()
        ax.get_by_id("download-review-tree/required").expect_absent()
        submit.click(60)
        ax.get_by_id("instance-content-browse-downloads").wait_until_visible(120)
        ui.stop(app, menu=False)
        verify_shared_file(ui, base, selected, files, dependencies)
        ax = open_section(ui, app, "Mods", browse=False)
        ax.get_by_id("mod-row/1").wait_until_visible(30)
        ax.get_by_id("mod-row/2").expect_absent()
        for index in range(2):
            ax.get_by_id(f"mod-status/{index}").expect_checked()
        ui.stop(app, menu=False)
        verify_shared_file(ui, base, selected, files, dependencies)
        print("Rejected duplicate and disabled files. Reopened one file shared by two versions.", flush=True)


def check_installed_conflicts(ui, ax, base, project, name):
    reason = f"A disabled, duplicate, or different version of {name[:128]} is already installed."
    error = ax.get_by_id("download-status", name=reason.replace("&", ""))

    def reject():
        error.expect_absent()
        ax.get_by_id("download-review-install").click()
        error.wait_until_visible(60)
        ax.get_by_id("download-review-tree").expect_absent()
        ax.get_by_id("download-queue-install").expect_absent()

    guest_check(ui, base + """
        test ! -e mods/Second.jar && test ! -L mods/Second.jar || exit 66
        cp mods/Renamed.jar mods/Second.jar
        cp -R mods saved-queue/duplicates
    """, "Could not prepare two installed copies")
    reject()
    guest_check(ui, base + """
        diff -qr saved-queue/duplicates mods >/dev/null || exit 67
        mv mods/Second.jar saved-queue/Second.jar
    """, "Rejecting a duplicate dependency changed the installed files")
    review(ax)
    ax.get_by_id("download-plan-installed/" + project).wait_until_visible()
    close_review(ax)

    guest_check(ui, base + """
        test ! -e mods/Renamed.jar.disabled && test ! -L mods/Renamed.jar.disabled || exit 68
        mv mods/Renamed.jar mods/Renamed.jar.disabled
        cp -R mods saved-queue/disabled
    """, "Could not disable the installed dependency")
    reject()
    guest_check(ui, base + """
        diff -qr saved-queue/disabled mods >/dev/null || exit 69
        mv mods/Renamed.jar.disabled mods/Renamed.jar
    """, "Rejecting a disabled dependency changed the installed files")


def verify_shared_file(ui, base, selected, files, dependencies):
    exact_file(ui, base, "mods", selected)
    checks = [
        'test "$(/usr/bin/shasum -a 512 mods/Renamed.jar | cut -d " " -f1)" = '
        + shlex.quote(dep["sha512"])
        for dep in dependencies
    ]
    guest_check(ui, base + " || ".join(checks), "Satisfied dependency bytes differ from the public release")
    guest_check(ui, base + rf"""
        for candidate in {files}; do test ! -e "$candidate" && test ! -L "$candidate" || exit 62; done
        stat -f '%d:%i' mods/Renamed.jar | cmp -s - saved-queue/inode || exit 65
        /usr/bin/shasum -a 512 -- mods/Renamed.jar | cmp -s - saved-queue/sha512 || exit 66
        test "$(find mods -maxdepth 1 \( -name '*.jar' -o -name '*.jar.disabled' \) | wc -l)" -eq 2 || exit 67
        cmp -s ../mmc-pack.json ../original-profile.json
    """, "Satisfied dependency was rewritten or duplicated")
