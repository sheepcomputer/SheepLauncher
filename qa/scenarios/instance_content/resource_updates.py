# SPDX-License-Identifier: GPL-3.0-only
import shlex
from ax import AXError

from .online_resource_common import (
    GAME, LEGACY, catalog, content_fixture, exact_file, open_section, public_json,
)
from .world_refresh import guest_check, set_filter


TYPES = {
    "mods": ("Mods", "mods", "sodium", GAME, "fabric"),
    "resource_packs": ("Resource Packs", "resourcepacks", "faithful-32x", GAME, None),
    "shader_packs": ("Shader Packs", "shaderpacks", "complementary-reimagined", GAME, None),
    "data_packs": ("Data Packs", "datapacks", "afk-display", "1.21.1", "datapack"),
    "texture_packs": ("Texture Packs", "texturepacks", "prominence-of-minecraft", LEGACY, None),
}


def two_versions(ui, project, game, loader):
    versions = catalog(ui, project, game, loader)
    choices = [row for row in versions if row["sha512"] != versions[0]["sha512"]] if versions else []
    if not choices:
        raise AssertionError("The selected public fixture needs two compatible releases.")
    return versions[0], choices[0]


def seed(ui, base, folder, version, filename):
    path = shlex.quote(f"{folder}/{filename}")
    url = shlex.quote(version["url"])
    config = "printf '\nGlobalDataPacksEnabled=true\n' >> ../instance.cfg\n" if folder == "datapacks" else ""
    guest_check(ui, base + config + f"mkdir -p {shlex.quote(folder)}\n"
                + f"/usr/bin/curl -fSs --max-time 25 {url} -o {path}",
                "Could not seed the older public resource")
    exact_file(ui, base, folder, version, filename=filename)


def start(ax, *, selected=False, channel="release"):
    label = "Check Selected Updates…" if selected else "Check All Updates…"
    button = ax.get_by_id("resource-update-open", name=label)
    button.wait_until_actionable(35)
    traits(button, "AXButton")
    button.click()
    group = ax.get_by_id("resource-update-panel", name="Resource updates")
    group.wait_until_visible()
    if not {"id", "AXGroup"}.issubset(group.inspect()):
        raise AssertionError("Update panel role")
    for key, name in (("configured", "Use Settings"), ("release", "Release Only"), ("beta", "Release and Beta"), ("alpha", "Release, Beta and Alpha")):
        radio = ax.get_by_id("resource-update-channel-" + key, name=name)
        traits(radio, "AXRadioButton")
        if key == "configured":
            radio.expect_checked()
        else:
            radio.click()
            radio.expect_checked()
    option = ax.get_by_id(f"resource-update-channel-{channel}")
    option.click()
    option.expect_checked()
    provider = ax.get_by_id("resource-update-provider-modrinth", name="Check on Modrinth")
    traits(provider, "AXButton")
    provider.click()
    print("Update QA checking", flush=True)


def mod_channel(ax, key):
    labels = {
        "configured": "Use Launcher Settings",
        "release": "Release Only",
        "beta": "Release and Beta",
        "alpha": "Release, Beta and Alpha",
    }
    trigger = ax.get_by_id("mod-update-channel")
    trigger.wait_until_actionable(35)
    traits(trigger, "AXButton")
    trigger.click()
    choice = ax.get_by_id(f"mod-update-channel-{key}", name=labels[key])
    traits(choice, "AXRadioButton")
    choice.click()
    ax.get_by_id("mod-update-channel", name=f"Check for updates: {labels[key]}").wait_until_actionable()


def open_mod_update(ax, index=0):
    icon = ax.get_by_id(f"mod-update/{index}").wait_until_actionable(80)
    traits(icon, "AXButton")
    icon.click()


def reopen_mods(ax):
    ax.get_by_id("editor-nav-Overview").click()
    ax.get_by_id("editor-nav-Mods").click()


def traits(control, role):
    if not {"id", role, "AXPress"}.issubset(control.inspect()):
        raise AssertionError("Missing update AX role")


def review(ax, *, row=0, checked=True, resource_packs=False, pack_name="resource pack"):
    heading = f"Review {pack_name} updates" if resource_packs else "Review resource updates"
    ax.get_by_id("resource-update-status", name=heading).wait_until_visible(80)
    control = ax.get_by_id(f"resource-update-row-{row}").wait_until_actionable()
    traits(control, "AXCheckBox")
    print("Update QA review", row, flush=True)
    if checked:
        control.expect_checked()
    return control


def apply(ax, count, ui=None, *, resource_packs=False):
    label = "Update Checked Packs" if resource_packs else "Update Checked Files"
    button = ax.get_by_id("resource-update-apply", name=label)
    traits(button, "AXButton")
    button.click()
    if ui is not None:
        busy = ax.get_by_id("resource-update-status", name="Applying resource updates…")
        busy.wait_until_visible(3)
        ax.get_by_id("editor-nav-Version").expect_disabled()
        ui.command_key("w")
        ax.get_by_id("resource-update-panel").wait_until_visible()
        print("Update QA close guard", flush=True)
    ax.get_by_id("resource-update-status", name="No resources were updated." if count == 0 else "Updated 1 resource." if count == 1 else f"Updated {count} resources.").wait_until_visible(120)


def expect_backup(ui, base, old):
    original = shlex.quote(old["sha512"])
    guest_check(ui, base + f'''
        test -d ../.sheep-resource-backups && test ! -L ../.sheep-resource-backups || exit 67
        shopt -s nullglob dotglob
        set -- ../.sheep-resource-backups/*
        test "$#" -eq 1 && test -f "$1" && test ! -L "$1" || exit 68
        test "$(/usr/bin/shasum -a 512 -- "$1" | cut -d " " -f1)" = {original}
    ''', "The resource update did not preserve a backup of the original bytes")


def type_update(ui, app, kind):
    print("Update QA seed", kind, flush=True)
    section, folder, project, game, loader = TYPES[kind]
    with content_fixture(ui, app, f"update_{kind}", game=game, fabric=loader == "fabric") as base:
        new, old = two_versions(ui, project, game, loader)
        filename = old["file"] + (".disabled" if kind == "texture_packs" else "")
        seed(ui, base, folder, old, filename)
        tracked = kind in {"shader_packs", "texture_packs"}
        if tracked:
            seed_index(ui, base, folder, old, filename)
        ax = open_section(ui, app, section, browse=False)
        print("Update QA open", flush=True)
        resource_packs = kind == "resource_packs"
        if kind == "mods":
            mod_channel(ax, "release")
            open_mod_update(ax)
        elif resource_packs:
            channel = "resource-pack-update-channel"
            for key, label in (("beta", "Release and Beta"), ("alpha", "Release, Beta and Alpha"),
                               ("configured", "Use Launcher Settings"), ("release", "Release Only")):
                ax.get_by_id(channel).click()
                choice = ax.get_by_id(channel + "-" + key, name=label)
                traits(choice, "AXRadioButton")
                choice.click()
                ax.get_by_id(channel, name="Check for updates: " + label).wait_until_actionable()
            ui.stop(app, menu=False)
            guest_check(ui, base + """
                grep -qx 'SheepResourcePackUpdateChannel=release' ../instance.cfg
                ! grep -q '^SheepModUpdateChannel=release' ../instance.cfg
            """, "Resource pack channel did not persist independently")
            ax = open_section(ui, app, section, browse=False)
            ax.get_by_id(channel, name="Check for updates: Release Only").wait_until_actionable()
            print("Pack channel persisted without changing Mods", flush=True)
            ax.get_by_id("resource-pack-select/0").click()
            ax.get_by_id("resource-update-open", name="Check for Updates").click()
            selected = review(ax, resource_packs=True)
            selected.click()
            ax.get_by_id("resource-update-apply").expect_disabled()
            ax.get_by_id("resource-update-close").click()
            exact_file(ui, base, folder, old, filename=filename)
            ax.get_by_id("resource-pack-select/0").expect_checked()
            ax.get_by_id("resource-pack-select/0").click()
            print("Selected review canceled before checking all", flush=True)
            guest_check(ui, base + "printf synthetic-unknown > resourcepacks/Untracked.zip",
                        "Could not add a pack without a matching release")
            ax.get_by_id("resource-count", name="2 installed and enabled").wait_until_visible(20)
            ax.get_by_id("resource-update-open", name="Check for Updates").click()
            ax.get_by_id("resource-pack-updates-popup", name="Check for Updates").wait_until_visible()
            ax.get_by_id("resource-update-channels").expect_absent()
            ax.get_by_id("resource-update-status", name="Some resources could not be checked.").wait_until_visible(80)
            ax.get_by_id("resource-update-failures").wait_until_visible()
            ax.get_by_id("resource-update-continue").click()
            review(ax, resource_packs=True)
            ax.get_by_id("resource-update-row-1").expect_absent()
            ax.get_by_id("resource-update-close").click()
            exact_file(ui, base, folder, old, filename=filename)
            guest_check(ui, base + """
                test "$(cat resourcepacks/Untracked.zip)" = synthetic-unknown
                mv resourcepacks/Untracked.zip ../untracked.zip
            """, "The unrecognized pack changed during partial review")
            ax.get_by_id("resource-count", name="1 installed and enabled").wait_until_visible(20)
            print("All-pack review reported unknown pack and continued without it", flush=True)
            ax.get_by_id("resource-update-open").click()
        elif kind in ("shader_packs", "texture_packs"):
            pack = kind.replace("_packs", "-pack")
            channel = ax.get_by_id(f"{pack}-update-channel")
            channel.click()
            ax.get_by_id(f"{pack}-update-channel-release", name="Release Only").click()
            channel.wait_until_actionable()
            ui.stop(app, menu=False)
            var = "SheepShaderPackUpdateChannel" if kind == "shader_packs" else "SheepTexturePackUpdateChannel"
            guest_check(ui, base + f"""
                grep -qx '{var}=release' ../instance.cfg
                ! grep -q '^SheepModUpdateChannel=release' ../instance.cfg || exit 1
                ! grep -q '^SheepResourcePackUpdateChannel=release' ../instance.cfg
            """, f"{section} update channel did not persist independently")
            ax = open_section(ui, app, section, browse=False)
            ax.get_by_id(f"{pack}-update-channel", name="Check for updates: Release Only").wait_until_actionable()
            ax.get_by_id("resource-update-open", name="Check for Updates").click()
            ax.get_by_id(f"{pack}-updates-popup", name="Check for Updates").wait_until_visible()
        else:
            start(ax)
        pack_table = kind in ("resource_packs", "shader_packs", "texture_packs")
        pack_name = section.lower().removesuffix("s")
        control = review(ax, checked=kind != "texture_packs", resource_packs=pack_table, pack_name=pack_name)
        title = public_json(ui, "project/" + new["project"])["title"]
        state = "Disabled" if kind == "texture_packs" else "Enabled"
        for file in (filename, f"{title} · {filename}", f"Wool Tracked · {filename}", f"{old['file']} · {filename}"):
            label = f"Update {file}, from {old['title']} to {new['title']}, Release, Modrinth"
            try:
                ax.get_by_id("resource-update-row-0", name=label.replace("&", "")).run("visible", 0)
                break
            except AXError as error:
                if error.reason != "missing":
                    raise
        else:
            raise AssertionError("Missing release row label")
        ax.get_by_id("resource-update-file-0", name=f"{file} · {state}".replace("&", "")).wait_until_visible()
        print("Update QA named", flush=True)
        if kind == "texture_packs":
            ax.get_by_id("resource-update-apply").expect_disabled()
            control.click()
            control.expect_checked()
        apply(ax, 1, ui if resource_packs else None, resource_packs=pack_table)
        ax.get_by_id("resource-update-failures").expect_absent()
        ui.stop(app, menu=False)
        exact_file(ui, base, folder, new, filename=filename)
        expect_index(ui, base, folder, new, filename, tracked)
        expect_backup(ui, base, old)
        if resource_packs:
            ax = open_section(ui, app, section, browse=False)
            ax.get_by_id("resource-update-open").click()
            ax.get_by_id("resource-update-status", name=title.replace("&", "") + " is up to date.").wait_until_visible(80)
            ax.get_by_id("resource-update-close").click()
            exact_file(ui, base, folder, new, filename=filename)
            expect_backup(ui, base, old)
        if kind == "mods":
            ax = open_section(ui, app, section, browse=False)
            ax.get_by_id("mod-update-channel", name="Check for updates: Release Only").wait_until_actionable()
            ax.get_by_id("mod-update/0", name=f"{title} is up to date".replace("&", "")).wait_until_visible(80).expect_disabled()
            print("Update QA current", flush=True)
    if kind == "data_packs":
        world_update(ui, app)


def selection_and_review(ui, app):
    if not hasattr(ui, "resource_update_result"):
        try:
            selection(ui, app)
        except Exception as error:
            ui.resource_update_result = error
            raise
        ui.resource_update_result = True
    if ui.resource_update_result is not True:
        raise ui.resource_update_result


def selection(ui, app):
    with content_fixture(ui, app, "resource_updates_all", fabric=True) as base:
        first_new, first_old = two_versions(ui, "sodium", GAME, "fabric")
        _, second_old = two_versions(ui, "modmenu", GAME, "fabric")
        seed(ui, base, "mods", first_old, "A-Canopy.jar")
        seed(ui, base, "mods", second_old, "B-Meadow.jar")
        ax = open_section(ui, app, "Mods", browse=False)
        mod_channel(ax, "beta")
        open_mod_update(ax)
        review(ax)
        ax.get_by_id("resource-update-row-1").expect_absent()
        ax.get_by_id("resource-update-close", name="Cancel").click()
        exact_file(ui, base, "mods", first_old, filename="A-Canopy.jar")
        exact_file(ui, base, "mods", second_old, filename="B-Meadow.jar")

        mod_channel(ax, "configured")
        field = ax.get_by_id("instance-content-filter")
        set_filter(ui, field, "", "Canopy")
        ax.get_by_id("mod-update/1").expect_absent()
        ax.get_by_id("mod-update/0").wait_until_actionable(80)
        set_filter(ui, field, "Canopy", "")
        ax.get_by_id("mod-update/1").wait_until_actionable(80)
        open_mod_update(ax, 1)
        review(ax)
        ax.get_by_id("resource-update-row-1").expect_absent()
        ax.get_by_id("resource-update-close", name="Cancel").click()
        mod_channel(ax, "release")
        open_mod_update(ax)
        another = review(ax)
        another.click()
        ax.get_by_id("resource-update-apply").expect_disabled()
        another.click()
        apply(ax, 1)
        ui.stop(app, menu=False)
        exact_file(ui, base, "mods", first_new, filename="A-Canopy.jar")
        exact_file(ui, base, "mods", second_old, filename="B-Meadow.jar")
        expect_backup(ui, base, first_old)


def failure_recovery(ui, app):
    with content_fixture(ui, app, "continue_update_errors", fabric=True) as base:
        new, old = two_versions(ui, "sodium", GAME, "fabric")
        seed(ui, base, "mods", old, "Canopy.jar")
        guest_check(ui, base + "printf 'synthetic unknown\n' > mods/Unknown.jar",
                    "Could not seed the unrecognized resource fixture")
        ax = open_section(ui, app, "Mods", browse=False)
        mod_channel(ax, "alpha")
        print("Update QA checking unknown resource", flush=True)
        for index in (1, 0):
            try:
                unknown = ax.get_by_id(f"mod-update/{index}", name="Could not check updates for Unknown.jar")
                unknown.wait_until_visible(20)
            except AXError as error:
                if error.reason != "missing" or index == 0:
                    raise
            else:
                unknown.expect_disabled()
                break
        print("Update QA unknown resource disabled", index, flush=True)
        open_mod_update(ax, 1 - index)
        ax.get_by_id("resource-update-close", name="Cancel").click()
        exact_file(ui, base, "mods", old, filename="Canopy.jar")
        print("Update QA cancellation verified", flush=True)
        mod_channel(ax, "release")
        open_mod_update(ax, 1 - index)
        review(ax)
        apply(ax, 1)
        ui.stop(app, menu=False)
        exact_file(ui, base, "mods", new, filename="Canopy.jar")
        guest_check(ui, base + "test \"$(cat mods/Unknown.jar)\" = 'synthetic unknown'",
                    "The unresolved resource changed after continuing")
        expect_backup(ui, base, old)
        print("Update QA partial recovery, unknown file and backup verified", flush=True)
    protected(ui, app)


def world_update(ui, app):
    with content_fixture(ui, app, "update_data_packs", game="1.21.1", world=True) as base:
        new, old = two_versions(ui, "afk-display", "1.21.1", "datapack")
        folder = "saves/Canopy/datapacks"
        seed(ui, base, folder, old, "Canopy.zip")
        ax = open_section(ui, app, "Data Packs", world=True, browse=False)
        start(ax)
        review(ax)
        apply(ax, 1)
        ui.stop(app, menu=False)
        exact_file(ui, base, folder, new, filename="Canopy.zip")
        expect_index(ui, base, folder, new, "Canopy.zip")
        expect_backup(ui, base, old)
        guest_check(ui, base + """
            test "$(cat datapacks/probe)" = synthetic-global
            test ! -e datapacks/Canopy.zip
            diff -qr saves/Reserve ../original-saves/Reserve >/dev/null
        """, "World update leaked to a sibling or global packs")
        print("Update QA world", flush=True)


def protected(ui, app):
    with content_fixture(ui, app, "continue_update_errors", fabric=True) as base:
        new, old = two_versions(ui, "sodium", GAME, "fabric")
        seed(ui, base, "mods", old, "Canopy.jar")
        guest_check(ui, base + """
            mkdir -p mods/.index
            cat > mods/.index/sodium.pw.toml <<'EOF'
name = "Canopy"
filename = "Canopy.jar"
x-prismlauncher-lock-update = true
[download]
mode = "url"
url = "https://example.invalid/Canopy.jar"
hash-format = "sha512"
hash = "synthetic"
[update.modrinth]
mod-id = "AANobbMI"
version = "synthetic"
EOF
            cp mods/.index/sodium.pw.toml ../original-index
        """, "Could not seed locked update")
        ax = open_section(ui, app, "Mods", browse=False)
        mod_channel(ax, "release")
        lock = ax.get_by_id("mod-update-lock/0", name="Unlock updates for Sodium")
        lock.wait_until_actionable(35)
        lock.expect_checked()
        # The mod's embedded display name takes precedence over the index name.
        locked_label = f"Update available for Sodium to {new['title']}. Updates locked by the modpack."
        ax.get_by_id("mod-update/0", name=locked_label).wait_until_visible(80).expect_disabled()
        exact_file(ui, base, "mods", old, filename="Canopy.jar")
        guest_check(ui, base + "cmp -s mods/.index/sodium.pw.toml ../original-index",
                    "Locked update metadata changed")
        print("Update QA locked", flush=True)
        guest_check(ui, base + """
            mv mods/.index protected-index
            ln -s ../protected-index mods/.index
        """, "Could not seed synthetic linked index")
        reopen_mods(ax)
        ax.get_by_id("mod-update/0", name="Could not check updates for Sodium").wait_until_visible(80).expect_disabled()
        guest_check(ui, base + """
            test -L mods/.index
            cmp -s protected-index/sodium.pw.toml ../original-index
            unlink mods/.index
        """, "Linked index changed")
        print("Update QA linked", flush=True)
        reopen_mods(ax)
        open_mod_update(ax)
        review(ax)
        guest_check(ui, base + "mv mods/Canopy.jar ../held.jar && printf stale > mods/Canopy.jar", "Could not stage stale update")
        apply(ax, 0)
        ax.get_by_id("resource-update-retry").wait_until_visible()
        ax.get_by_id("resource-update-failures").wait_until_visible()
        ui.stop(app, menu=False)
        guest_check(ui, base + """
            test "$(cat mods/Canopy.jar)" = stale
            test ! -e ../.sheep-resource-backups
            cmp -s protected-index/sodium.pw.toml ../original-index
        """, "Stale update was published")
        exact_file(ui, base, "..", old, filename="held.jar")
        print("Update QA stale", flush=True)


def seed_index(ui, base, folder, version, filename):
    import json
    prefix = folder if folder == "shaderpacks" else folder + "/.index"
    data = f"""name = "Wool Tracked"
filename = {json.dumps(filename)}
x-prismlauncher-lock-update = false
[download]
mode = "url"
url = "https://example.invalid/Wool.zip"
hash-format = "sha512"
hash = "{version['sha512']}"
[update.modrinth]
mod-id = {json.dumps(version["project"])}
version = {json.dumps(version["id"])}
"""
    guest_check(ui, base + f"mkdir -p {prefix}\nprintf '%s' {shlex.quote(data)} > {prefix}/wool.pw.toml",
                "Could not seed existing index")


def expect_index(ui, base, folder, version, filename, tracked=False):
    prefix = folder if folder == "shaderpacks" else folder + "/.index"
    pattern = "wool.pw.toml" if tracked else "*.pw.toml"
    guest_check(ui, base + f"""
        test -d {prefix} && test ! -L {prefix} || exit 60
        shopt -s nullglob
        set -- {prefix}/{pattern}
        test "$#" -eq 1 || exit 61
        test -f "$1" && test ! -L "$1" || exit 62
        grep -F -- {shlex.quote(version["project"])} "$1" >/dev/null || exit 63
        grep -F -- {shlex.quote(version["id"])} "$1" >/dev/null || exit 64
        grep -F -- {shlex.quote(filename.removesuffix(".disabled"))} "$1" >/dev/null || exit 65
        grep -F -- 'x-prismlauncher-lock-update = false' "$1" >/dev/null || exit 66
    """, "Updated resource index did not point at the new public release")
    print("Update QA index", flush=True)
