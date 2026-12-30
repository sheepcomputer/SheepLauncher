# SPDX-License-Identifier: GPL-3.0-only
"""Exercise explicit Modrinth version choices without launching downloaded content."""

from functools import partial
import re
import shlex
import time

from ax import AXError

from ..engine import held_engine
from ..instance_management.creation_flow import identified
from ..launcher_settings.mod_behavior import preferences
from ..modpacks.archives import action, checked, single_pane
from .online_resource_common import (
    catalog, confirm_prompt, content_fixture, exact_file, expect_absent, open_section, public_json, search,
)
from .resource_updates import TYPES, apply, expect_backup, expect_index, review, seed, start
from .world_refresh import guest_check


DUPLICATE = "The selected resource is missing or has duplicate copies. Refresh the folder before updating."


def _releases(ui, kind):
    # Use the same bounded, game- and loader-specific catalogs as update QA.
    # Avoid a dependency download or a different project if a fixture changes.
    _, _, slug, game, loader = TYPES[kind]
    extension = ".jar" if kind == "mods" else ".zip"
    project = public_json(ui, "project/" + slug)
    project_id = project["id"]
    if project.get("slug") != slug or not re.fullmatch(r"[A-Za-z0-9_-]{1,64}", project_id):
        raise AssertionError("The public project did not match the expected fixture.")
    versions = [
        version for version in catalog(ui, slug, game, loader)
        if version["project"] == project_id
        and re.fullmatch(r"[A-Za-z0-9_-]{1,64}", version["id"])
        and version["file"].lower().endswith(extension)
        and not any(dep.get("dependency_type") in ("required", "optional")
                    for dep in version["dependencies"])
    ]
    if versions:
        newer = versions[0]
        for older in versions[1:]:
            if older["id"] != newer["id"] and older["sha512"] != newer["sha512"]:
                return project["title"], newer, older
    raise AssertionError("The public fixture needs two distinct, self-contained compatible releases.")


def _label(text):
    # The guest AX driver strips mnemonic ampersands when matching names.
    return text.replace("&", "").strip()


def _browse(ui, app, section, title):
    ax = open_section(ui, app, section, browse=False)
    action(ax, "instance-content-browse-downloads", "Download " + section.lower()).click()
    identified(ax.get_by_id("download-search-query", name="Search Modrinth"), "AXTextField")
    search(ui, ax, title)
    return ax


def _picker(ax, title, project):
    trigger = action(ax, "download-version/" + project, "Choose Version for " + _label(title))
    trigger.wait_until_actionable().click()
    identified(ax.get_by_id("download-version-popup", name="Choose Version"), "AXWindow")
    ax.get_by_id("download-version-options", name="Compatible versions").wait_until_visible()
    return ax.within("download-version-options")


def _option(choices, version):
    key = f"download-version/{version['project']}/{version['id']}"
    return action(choices, key, _label(version["title"]), "AXRadioButton").wait_until_actionable(45)


def _review(ax, title, project):
    action(ax, "download-review-install", "Review and Install").click()
    identified(ax.get_by_id("download-review-tree", name="Mods and dependencies"), "AXGroup", timeout=60)
    ax.get_by_id("download-review-instructions", name="Choose which mods to install.").run(
        "visible", role="AXStaticText"
    )
    include = action(ax, "download-review-select/" + project, "Include " + _label(title), "AXCheckBox")
    include.expect_checked()
    submit = action(ax, "download-queue-install", "Install 1 Mod")
    return include, submit


def _choose_mod(ui, app, base, title, newer, older):
    ax = _browse(ui, app, "Mods", title)
    project = older["project"]
    # A matching row from the previous query stays visible but disabled until
    # the current results arrive. Inspect the actions on the current row.
    key = "download-project-select/" + project
    ax.get_by_id(key).wait_until_actionable(45)
    select = action(ax, key, "Select " + _label(title), "AXCheckBox")
    checked(select, False)
    review = identified(ax.get_by_id("download-review-install", name="Review and Install"), "AXButton")
    review.expect_disabled()
    choices = _picker(ax, title, project)
    _option(choices, newer).click()
    ax.get_by_id("download-version-popup").expect_absent()
    choices = _picker(ax, title, project)
    chosen = _option(choices, newer)
    chosen.expect_selected()
    chosen.expect_checked()
    checked(_option(choices, older), False)
    _option(choices, older).click()
    ax.get_by_id("download-version-popup").expect_absent()
    choices = _picker(ax, title, project)
    _option(choices, older).expect_selected()
    checked(_option(choices, newer), False)
    action(ax, "download-version-close", "Close").click()
    ax.get_by_id("download-version-popup").expect_absent()
    checked(select, False)
    select.click()
    select.expect_checked()

    include, _ = _review(ax, title, project)
    include.click()
    checked(include, False)
    ax.get_by_id("download-queue-install").expect_disabled()
    action(ax, "download-review-close", "Close").click()
    ax.get_by_id("download-review-tree").expect_absent()
    expect_absent(ui, base, "mods", newer)
    expect_absent(ui, base, "mods", older)
    select.expect_checked()
    _, submit = _review(ax, title, project)
    submit.click()
    ax.get_by_id("download-review-tree").expect_absent()
    identified(ax.get_by_id("download-status", name="Installed 1 mod."), "AXGroup", timeout=120)
    ax.get_by_id("mod-row/0", name=_label(title)).wait_until_visible(30)
    ui.stop(app, menu=False)
    exact_file(ui, base, "mods", older)
    expect_index(ui, base, "mods", older, older["file"])
    print("Selected a non-default release, canceled review, then verified the installed mod and metadata.",
          flush=True)


def _choose_data_pack(ui, app, base, title, newer, older, folder):
    ax = _browse(ui, app, "Data Packs", title)
    ax.get_by_id("download-world-target").expect_absent()
    versions = "modrinth-versions/" + older["project"]
    ax.get_by_id(versions).wait_until_actionable(45)
    action(ax, versions, "Versions").click()
    identified(ax.get_by_id("modrinth-install/" + newer["id"], name="Install"),
               "AXButton", press=True, timeout=45)
    install = action(ax, "modrinth-install/" + older["id"], "Install")
    queue = action(ax, "modrinth-queue/" + older["id"], "Queue")
    queue.click()
    identified(ax.get_by_id("download-queue", name="Download queue"), "AXGroup")
    action(ax, "modrinth-queue/" + older["id"], "Remove from Queue").click()
    ax.get_by_id("download-queue").expect_absent()
    expect_absent(ui, base, folder, older)
    install.click()
    identified(ax.get_by_id("download-status", name=f"Installed {older['file']}."), "AXGroup", timeout=120)
    ax.get_by_id("download-world-target").expect_absent()
    ui.stop(app, menu=False)
    exact_file(ui, base, folder, older)
    guest_check(ui, base + f"test ! -e {folder}/.index", "Direct install created an unexpected index")
    print("Installed the chosen release in the configured instance-wide folder.", flush=True)


def _installed(ui, app, section, prefix, name):
    ax = open_section(ui, app, section, browse=False)
    row = ax.get_by_id(f"{prefix}-row/0", name=_label(name)).wait_until_visible(45)
    if not {"id", "AXPress"}.issubset(row.inspect()):
        raise AssertionError("The installed resource row needs an identified selection action.")
    identified(ax.get_by_id("resource-count", name="1 installed and enabled"), "AXGroup")
    row.click()
    row.expect_selected()
    return ax, row


def _check_version(ui, ax, row, prefix, title):
    try:
        row.run("show-menu", 3)
    except AXError as error:
        if error.reason != "unsupported":
            raise
        row.focus()
        ui.key("shift-f10")
        print("Used AX focus and Shift-F10 because Show Menu was unavailable.", flush=True)
    menu_id = prefix + "-row-menu"
    ax.get_by_id(menu_id, name="Actions for " + _label(title)).wait_until_visible()
    key = "check-resource" if prefix == "mod" else "data-pack-check-resource"
    action(ax.within(menu_id), key, "Check Version…", "AXMenuItem").click()
    ax.get_by_id(menu_id).expect_absent()
    if prefix == "mod":
        identified(ax.get_by_id("mod-check-version-popup", name="Check Version"), "AXWindow")
        ax.get_by_id("check-modrinth-versions").expect_absent()
    else:
        confirm_prompt(ui, ax, "Check Version")
        action(ax, "check-modrinth-versions", "Check Versions").wait_until_actionable(45).click()


def _replacement(ax, older, newer):
    available = identified(ax.get_by_id("modrinth-install/" + newer["id"], name="Replace"),
                           "AXButton", press=True, timeout=60)
    current = identified(ax.get_by_id("modrinth-install/" + older["id"], name="Installed"), "AXButton")
    current.expect_disabled()
    ax.get_by_id("modrinth-queue/" + newer["id"]).expect_absent()
    return available


def _stale_mod_replacement(ui, app, base, title, older, newer, *, changed):
    ax, row = _installed(ui, app, "Mods", "mod", title)
    _check_version(ui, ax, row, "mod", title)
    _replacement(ax, older, newer).click()
    ax.get_by_role("AXButton", name="Replace Version").wait_until_actionable(45)
    path, message = {
        "archive": (shlex.quote("mods/" + older["file"]),
                    "The selected file changed during the download. Check its version again."),
        "index": ("mods/.index/*.pw.toml",
                  "The update metadata changed during download. Check for updates again."),
        "download": ("../.sheep-install-*/0", "The verified download changed before installation."),
    }[changed]
    saved = "../qa-saved-" + changed
    with held_engine(ui, operation="resource-replacement"):
        confirm_prompt(ui, ax, "Replace Version")
        deadline = time.monotonic() + 110
        while ui.shell(base + f"""
            for stage in ../.sheep-install-*/0; do
                if test -f "$stage" && test ! -L "$stage" &&
                    test "$(/usr/bin/shasum -a 512 -- "$stage" | cut -d ' ' -f1)" = {newer["sha512"]}; then
                    echo ready
                fi
            done
        """) != "ready":
            if time.monotonic() >= deadline:
                raise AssertionError("The replacement did not stage the verified download.")
            time.sleep(.25)
        guest_check(ui, base + f"""
            set -- {path}
            test "$#" -eq 1 && test -f "$1" && test ! -L "$1" || exit 73
            test -d "${{1%/*}}" && test ! -L "${{1%/*}}" || exit 76
            test ! -e {saved} && test ! -L {saved} || exit 74
            mv "$1" {saved}
            cp {saved} "$1"
            stat -f %i "$1" > {saved}.inode
        """, "Could not replace the selected file with an identical copy")
    identified(ax.get_by_id("download-status", name=message), "AXGroup", timeout=45)
    action(ax, "download-status-close", "Close").click()
    ax.get_by_id("download-status").expect_absent()
    ui.stop(app, menu=False)
    exact_file(ui, base, "mods", older)
    expect_index(ui, base, "mods", older, older["file"])
    guest_check(ui, base + f"""
        set -- {path}
        test "$#" -eq 1 && test -f "$1" && test ! -L "$1" || exit 75
        cmp -s "$1" {saved}
        stat -f %i "$1" | cmp -s - {saved}.inode
        test ! -e ../.sheep-resource-backups
        if test "{changed}" = download; then
            test -d "${{1%/*}}" && test ! -L "${{1%/*}}" || exit 77
            test "$(/usr/bin/shasum -a 512 -- "$1" | cut -d ' ' -f1)" = {newer["sha512"]}
            unlink "$1"
            rmdir "${{1%/*}}"
        fi
        test -z "$(find .. -maxdepth 1 -name '.sheep-install-*' -print -quit)"
    """, "The stale replacement altered the installed file, created a backup or left staging files")
    print("Sheep preserved the identical replacement and original after refusing the stale download.", flush=True)


def _replace(ui, app, base, section, folder, prefix, title, older, newer):
    name = title if prefix == "mod" else older["file"]
    ax, row = _installed(ui, app, section, prefix, name)
    _check_version(ui, ax, row, prefix, name)
    replace = _replacement(ax, older, newer)
    replace.click()
    confirm_prompt(ui, ax, "Cancel")
    replace.wait_until_actionable()
    exact_file(ui, base, folder, older)
    guest_check(ui, base + "test ! -e ../.sheep-resource-backups", "Cancellation created a backup")
    if prefix == "mod":
        expect_index(ui, base, folder, older, older["file"])
        action(ax, "mod-check-version-close", "Close").click()
        ax.get_by_id("mod-check-version-popup").expect_absent()
        _check_version(ui, ax, row, prefix, name)
        replace = _replacement(ax, older, newer)

    # Refuse an enabled/disabled duplicate introduced after review. Keep
    # the original archive untouched, then remove only our tagged duplicate.
    path = shlex.quote(folder + "/" + older["file"])
    duplicate = shlex.quote(folder + "/" + older["file"] + ".disabled")
    replace.click()
    ax.get_by_role("AXButton", name="Replace Version").wait_until_actionable(45)
    guest_check(ui, base + f"""
        test -d {folder} && test ! -L {folder} && test -f {path} && test ! -L {path} || exit 68
        test ! -e {duplicate} && test ! -L {duplicate} || exit 69
        stat -f %i {path} > ../original-inode
        cp {path} {duplicate}
    """, "Could not prepare a duplicate in the disposable content folder")
    confirm_prompt(ui, ax, "Replace Version")
    identified(ax.get_by_id("download-status", name=DUPLICATE), "AXGroup", timeout=90)
    exact_file(ui, base, folder, older)
    guest_check(ui, base + f"""
        test ! -e ../.sheep-resource-backups
        test ! -L {duplicate}
        cmp -s {path} {duplicate}
        rm -- {duplicate}
    """, "The duplicate refusal changed a file or made a backup")
    action(ax, "download-status-close", "Close").click()
    ax.get_by_id("download-status").expect_absent()
    replace.wait_until_actionable().click()
    confirm_prompt(ui, ax, "Replace Version")
    identified(ax.get_by_id("mods-status-notification", name="Download Complete"), "AXWindow", timeout=120)
    identified(ax.get_by_id("download-status"), "AXGroup", timeout=120)
    if prefix == "mod":
        ax.get_by_id("mod-check-version-popup").expect_absent()
    ui.stop(app, menu=False)

    exact_file(ui, base, folder, newer, filename=older["file"])
    if older["file"] != newer["file"]:
        expect_absent(ui, base, folder, newer)
    expect_backup(ui, base, older)
    guest_check(ui, base + f"""
        set -- ../.sheep-resource-backups/*
        test "$#" -eq 1 && test -f "$1" && test ! -L "$1" || exit 70
        stat -f %i "$1" | cmp -s - ../original-inode
        test ! {path} -ef "$1"
    """, "The backup did not retain the original archive independently of the replacement")
    if prefix == "mod":
        expect_index(ui, base, folder, newer, older["file"])
        guest_check(ui, base + f"""
            grep -Fxq 'hash = "{newer["sha512"]}"' mods/.index/*.pw.toml
            grep -Fxq 'version = "{newer["id"]}"' mods/.index/*.pw.toml
        """, "The updated mod index does not contain the installed file's exact hash and version")
    else:
        # Direct data-pack installs and replacements have no Packwiz index.
        guest_check(ui, base + f"test ! -e {folder}/.index", "Replacement wrote an unexpected index")
    ax, row = _installed(ui, app, section, prefix, name)
    _check_version(ui, ax, row, prefix, name)
    current = identified(ax.get_by_id("modrinth-install/" + newer["id"], name="Installed"),
                         "AXButton", timeout=60)
    current.expect_disabled()
    action(ax, "modrinth-install/" + older["id"], "Replace").wait_until_actionable()
    ui.stop(app, menu=False)
    exact_file(ui, base, folder, newer, filename=older["file"])
    expect_backup(ui, base, older)
    guest_check(ui, base + r"""
        cmp -s ../original-profile.json ../mmc-pack.json
        test ! -e logs/latest.log
        test -z "$(find .. -maxdepth 1 -name '.sheep-install-*' -print -quit)"
    """, "The replacement altered the profile, started a game or left staging files")
    print("Verified cancellation, duplicate refusal, replacement, backup and installed-version state after restart.",
          flush=True)


def mods(ui, app):
    with single_pane(ui, app), preferences(ui, app, ModMetadataDisabled=False, ModDependenciesDisabled=False):
        with content_fixture(ui, app, "resource_versions_mods", fabric=True) as base:
            title, newer, older = _releases(ui, "mods")
            _choose_mod(ui, app, base, title, newer, older)
            for changed in ("archive", "index", "download"):
                _stale_mod_replacement(ui, app, base, title, older, newer, changed=changed)
            _replace(ui, app, base, "Mods", "mods", "mod", title, older, newer)
            guest_check(ui, base + 'test "$(cat mods/check)" = original', "A neighboring mod file changed")


def data_packs(ui, app, *, nested=False):
    folder = "saves/shared/packs" if nested else "qa-global/packs"
    with single_pane(ui, app), preferences(ui, app, ModMetadataDisabled=False):
        with content_fixture(ui, app, "resource_versions_data", game="1.21.1", world=True) as base:
            guest_check(ui, base + rf"""
                test ! -e saves/shared && test ! -L saves/shared || exit 67
                printf '%s\n' GlobalDataPacksEnabled=true GlobalDataPacksPath={folder} >> ../instance.cfg
                mkdir -p {folder}
                cp -R datapacks ../original-global
            """, "Could not prepare a separate global pack destination")
            title, newer, older = _releases(ui, "data_packs")
            _choose_data_pack(ui, app, base, title, newer, older, folder)
            _replace(ui, app, base, "Data Packs", folder, "data-pack", title, older, newer)
            if nested:
                guest_check(ui, base + """
                    test ! -L saves/shared && test ! -L saves/shared/packs || exit 68
                    mv saves/shared ../nested-pack-results
                """, "The chosen global folder changed unexpectedly")
            guest_check(ui, base + rf"""
                diff -rq saves ../original-saves >/dev/null
                diff -rq datapacks ../original-global >/dev/null
                grep -Fxq GlobalDataPacksPath={folder} ../instance.cfg
            """, "The global pack workflow changed a world, default pack folder or destination setting")


def _tracked_release(ui, base, version):
    exact_file(ui, base, "datapacks", version, filename="Tracked.zip")
    expect_index(ui, base, "datapacks", version, "Tracked.zip")
    guest_check(ui, base + f"""
        set -- datapacks/.index/*.pw.toml
        test "$#" -eq 1 && test -f "$1" && test ! -L "$1" || exit 71
        grep -Fxq 'hash-format = "sha512"' "$1"
        grep -Fxq 'hash = "{version["sha512"]}"' "$1"
        grep -Fxq 'mod-id = "{version["project"]}"' "$1"
        grep -Fxq 'version = "{version["id"]}"' "$1"
    """, "The saved data pack metadata does not describe the installed release")


def _read_only_index(ui, ax, base, replace, newer, older):
    folder = base + """
        test -d datapacks && test ! -L datapacks || exit 77
        index=datapacks/.index
        test -d "$index" && test ! -L "$index" || exit 78
    """
    guest_check(ui, folder + """
        test -w "$index" || exit 79
        set -C
        stat -f '%d:%i' "$index" > ../index-identity
        stat -f '%Lp' "$index" > ../index-mode
        stat -f '%d:%i' datapacks/Tracked.zip > ../tracked-identity
        chmod 500 "$index"
    """, "Could not protect the tracked data pack index")
    try:
        guest_check(ui, folder + 'test ! -w "$index"', "Expected a read-only data pack index")
        replace.click()
        confirm_prompt(ui, ax, "Replace Version")
        error = ("Could not save the Packwiz index. Check folder permissions and free space. "
                 "The original archive was restored.")
        identified(ax.get_by_id("download-status", name=error), "AXGroup", timeout=120)
        action(ax, "download-status-close", "Close").click()
        ax.get_by_id("download-status").expect_absent()
        _tracked_release(ui, base, newer)
        expect_backup(ui, base, older)
        guest_check(ui, folder + """
            stat -f '%d:%i' datapacks/Tracked.zip | cmp -s - ../tracked-identity
            cmp -s "$index"/*.pw.toml ../tracked-before.toml
            test -z "$(find "$index" -name '.sheep-document-*' -print -quit)"
            test -z "$(find .. -maxdepth 1 -name '.sheep-install-*' -print -quit)"
        """, "A failed index write changed the file, index or backup or left staging files")
    finally:
        guest_check(ui, folder + """
            stat -f '%d:%i' "$index" | cmp -s - ../index-identity
            mode=$(cat ../index-mode)
            [[ "$mode" =~ ^[0-7]{3,4}$ ]] || exit 80
            chmod "$mode" "$index"
            stat -f '%Lp' "$index" | cmp -s - ../index-mode
        """, "Could not restore the tagged data pack folder permissions")


def tracked_data_packs(ui, app):
    with single_pane(ui, app), preferences(ui, app, ModMetadataDisabled=False):
        with content_fixture(ui, app, "resource_versions_data", game="1.21.1") as base:
            title, newer, older = _releases(ui, "data_packs")
            seed(ui, base, "datapacks", older, "Tracked.zip")
            ax = open_section(ui, app, "Data Packs", browse=False)
            start(ax)
            review(ax)
            apply(ax, 1)
            ax.get_by_id("resource-update-failures").expect_absent()
            ui.stop(app, menu=False)
            _tracked_release(ui, base, newer)
            expect_backup(ui, base, older)
            guest_check(ui, base + "cp datapacks/.index/*.pw.toml ../tracked-before.toml",
                        "Could not save the original update metadata")

            ax, row = _installed(ui, app, "Data Packs", "data-pack", title)
            _check_version(ui, ax, row, "data-pack", title)
            replace = _replacement(ax, newer, older)
            replace.click()
            confirm_prompt(ui, ax, "Cancel")
            replace.wait_until_actionable()
            _tracked_release(ui, base, newer)
            expect_backup(ui, base, older)
            guest_check(ui, base + "cmp -s datapacks/.index/*.pw.toml ../tracked-before.toml",
                        "Canceling replacement changed the existing data pack metadata")
            _read_only_index(ui, ax, base, replace, newer, older)
            ui.stop(app, menu=False)

            ax, row = _installed(ui, app, "Data Packs", "data-pack", title)
            _check_version(ui, ax, row, "data-pack", title)
            _replacement(ax, newer, older).click()
            confirm_prompt(ui, ax, "Replace Version")
            identified(ax.get_by_id("mods-status-notification", name="Download Complete"), "AXWindow", timeout=120)
            identified(ax.get_by_id("download-status"), "AXGroup", timeout=120)
            ui.stop(app, menu=False)
            _tracked_release(ui, base, older)
            ax, row = _installed(ui, app, "Data Packs", "data-pack", title)
            _check_version(ui, ax, row, "data-pack", title)
            _replacement(ax, older, newer).wait_until_actionable()
            ui.stop(app, menu=False)
            _tracked_release(ui, base, older)
            guest_check(ui, base + rf"""
                test -d ../.sheep-resource-backups && test ! -L ../.sheep-resource-backups || exit 72
                shopt -s nullglob dotglob
                set -- ../.sheep-resource-backups/*
                test "$#" -eq 2 || exit 73
                for backup in "$@"; do
                    test -f "$backup" && test ! -L "$backup" || exit 74
                    test ! "$backup" -ef datapacks/Tracked.zip || exit 75
                done
                actual=$(/usr/bin/shasum -a 512 -- "$@" | cut -d " " -f1 | sort)
                expected=$(printf '%s\n' {older["sha512"]} {newer["sha512"]} | sort)
                test "$actual" = "$expected" || exit 76
                cmp -s ../original-profile.json ../mmc-pack.json
                test "$(cat saves/Example/check)" = original
                test ! -e logs/latest.log
                test -z "$(find .. -maxdepth 1 -name '.sheep-install-*' -print -quit)"
            """, "Replacing a tracked data pack lost a backup or changed unrelated instance state")


def cases(grouped_checks):
    return (
        *grouped_checks(mods, (
            ("instance_content.resource_version_picker", "Choose a compatible non-default mod release and reload it"),
            ("instance_content.change_version_mods", "Replace the selected mod and verify the backup and index"),
        )),
        *grouped_checks(partial(data_packs, nested=True), (
            ("instance_content.download_nested_global_data_packs", "Identify and replace global data packs inside a non-world folder under saves"),
        )),
        *grouped_checks(tracked_data_packs, (
            ("instance_content.change_version_indexed_data_packs", "Change a tracked global data pack after updating it and verify both backups and the index"),
        )),
        *grouped_checks(data_packs, (
            ("instance_content.download_data_packs", "Install a selected release in a custom global pack folder"),
            ("instance_content.change_version_data_packs", "Replace the global pack and preserve both worlds"),
        )),
    )
