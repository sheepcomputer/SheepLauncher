# SPDX-License-Identifier: GPL-3.0-only
"""Check keyboard reorder and same-version loader reinstall in Version."""
import shlex

from ax import AXError

from ..accounts.instance_profile import select_instance
from ..accounts.order import option_move
from ..instance_management.copy import fixture


def feedback_layout(dialog, identifier, *controls, visible=False):
    if visible:
        slot = dialog.get_by_id(identifier, name="Status").wait_until_visible()
        traits = slot.inspect()
        if not {"id", "AXGroup"}.issubset(traits) or "AXPress" in traits or min(slot.frame()[2:]) <= 0:
            raise AssertionError("The dialog feedback area must be visible, identified and read-only.")
    else:
        dialog.get_by_id(identifier).expect_absent()
    frames = tuple(dialog.get_by_id(key).frame() for key in controls)
    if any(min(frame[2:]) <= 0 for frame in frames):
        raise AssertionError("Missing component dialog control bounds.")
    return frames


def _version_page(ui, app):
    ax = select_instance(ui, app)
    ax.get_by_id("sidebar-overview").click()
    ax.get_by_id("editor-nav-Version", name="Version").click()
    ax.get_by_id("instance-version-reload", name="Refresh").wait_until_actionable(45)
    return ax


_FIND_LOADER = r"""
    loader_index=0
    while found=$(plutil -extract components.$loader_index.uid raw -o - mmc-pack.json 2>/dev/null); do
        if [[ "$found" == "$loader_uid" ]]; then break; fi
        loader_index=$((loader_index + 1))
    done
    test "${found:-}" = "$loader_uid"
"""


def _loader_fields(source, uid):
    return source + f"loader_uid={shlex.quote(uid)}\n" + _FIND_LOADER


def move_component_down(ui, app):
    with fixture(ui, app, "keyboard-reorder", unique=True) as root:
        source = root + """
            cd WoolSource
            test -f "$tag"
        """
        ui.shell(source + """
            mkdir patches
            cat > mmc-pack.json <<'JSON'
{"formatVersion":1,"components":[
{"uid":"net.minecraft","version":"1.20.1","important":true,"cachedName":"Minecraft"},
{"uid":"qa.first","version":"1.0","cachedName":"First"},
{"uid":"qa.second","version":"1.0","cachedName":"Second"}
]}
JSON
            printf '%s\n' '{"formatVersion":1,"uid":"qa.first","name":"First","version":"1.0"}' > patches/qa.first.json
            printf '%s\n' '{"formatVersion":1,"uid":"qa.second","name":"Second","version":"1.0"}' > patches/qa.second.json
        """)
        ax = _version_page(ui, app)
        row = ax.get_by_id("instance-version-component/qa.first")
        row.click()
        row.expect_selected()
        for key, order in (("down", ("qa.second", "qa.first")),
                           ("up", ("qa.first", "qa.second"))):
            option_move(ui, key)
            ax.get_by_id("instance-version-reload", name="Refresh").wait_until_actionable(45)
            row.expect_selected()
            saved_order = ui.shell(source + r"""
                row=0
                while uid=$(plutil -extract components.$row.uid raw -o - mmc-pack.json 2>/dev/null); do
                    case "$uid" in qa.first|qa.second) printf '%s\n' "$uid";; esac
                    row=$((row + 1))
                done
            """).splitlines()
            if tuple(saved_order) != order:
                raise AssertionError(f"Option+{key} saved {saved_order!r}; expected {order!r}.")


def reinstall_disabled_loader(ui, app):
    uid = "net.fabricmc.fabric-loader"
    version = "0.16.14"
    with fixture(ui, app, "reinstall-disabled-loader", unique=True) as root:
        source = root + """
            cd WoolSource
            test -f "$tag"
        """
        ui.shell(source + f"""
            cat > mmc-pack.json <<'JSON'
{{"formatVersion":1,"components":[
{{"uid":"net.minecraft","version":"1.20.1","important":true,"cachedName":"Minecraft"}},
{{"uid":"{uid}","version":"{version}","cachedName":"Fabric Loader","disabled":true}}
]}}
JSON
        """)
        ax = _version_page(ui, app)
        row = f"instance-version-component/{uid}"
        ax.get_by_id(row, name=f"Fabric Loader, {uid}, {version}, Disabled").wait_until_visible()
        ax.get_by_id(f"instance-version-component-actions/{uid}").click()
        ax.get_by_id("component-actions-menu/version", name="Change Version…").click()
        ax.get_by_id(f"instance-loader-choice/{uid}").expect_selected()
        ax.get_by_id("instance-version-catalog-search").fill(version)
        ax.get_by_id(f"instance-version-catalog-choice/{version}").expect_selected()
        ax.get_by_id("apply-component-version", name="Enable").click(45)
        enabled = ax.get_by_id(row, name=f"Fabric Loader, {uid}, {version}, Enabled")
        enabled.wait_until_visible(90)
        enabled.expect_selected()
        ui.stop(app, menu=False)
        _check_loader(ui, source, uid, version)
    _disabled_with_conflict(ui, app)


def _disabled_with_conflict(ui, app):
    uid = "net.minecraftforge"
    version = "47.2.0"
    with fixture(ui, app, "disabled-loader-conflict", unique=True) as root:
        source = root + """
            cd WoolSource
            test -f "$tag"
        """
        ui.shell(source + r"""
            cat > mmc-pack.json <<'JSON'
{"formatVersion":1,"components":[
{"uid":"net.minecraft","version":"1.20.1","important":true,"cachedName":"Minecraft"},
{"uid":"net.fabricmc.fabric-loader","version":"0.15.11","cachedName":"Fabric Loader"},
{"uid":"net.minecraftforge","version":"47.2.0","cachedName":"Forge","disabled":true}]}
JSON
            cp mmc-pack.json before-enable.json
        """)
        ax = _version_page(ui, app)
        row = ax.get_by_id("instance-version-component/" + uid, name=f"Forge, {uid}, {version}, Disabled")
        row.wait_until_visible()
        ax.get_by_id("instance-version-component-actions/" + uid).click()
        ax.get_by_id("component-actions-menu/version", name="Change Version…").click()
        ax.get_by_id("instance-loader-choice/" + uid).expect_selected()
        ax.get_by_id("instance-version-catalog-search").fill(version)
        ax.get_by_id("instance-version-catalog-choice/" + version).expect_selected(45)
        ax.get_by_id("apply-component-version", name="Enable").click(45)
        refusal = "Disable or remove Fabric Loader before installing this version."
        ax.get_by_id("instance-version-notice", name=refusal).wait_until_visible(45)
        ax.get_by_id("instance-loader-conflicts").expect_absent()
        ui.shell(source + "cmp -s before-enable.json mmc-pack.json")
        ax.get_by_id("history-back", name="Back").click()
        row.wait_until_visible()
        ui.stop(app, menu=False)
        ax = _version_page(ui, app)
        row.wait_until_visible()
        ax.get_by_id("instance-version-component/net.fabricmc.fabric-loader",
                     name="Fabric Loader, net.fabricmc.fabric-loader, 0.15.11, Enabled").wait_until_visible()
        ui.stop(app, menu=False)
        ui.shell(source + "cmp -s before-enable.json mmc-pack.json")
        print("Disabled loader stayed disabled while a conflicting stock loader was enabled.", flush=True)


def _loader_minimum(ui, app):
    for version, compatible in (("1.14-pre1", False), ("1.14", True),
                                ("1.20-pre1", True), ("24w14a", True)):
        with fixture(ui, app, "loader-minimum", unique=True) as root:
            source = root + """
                cd WoolSource
                test -f "$tag"
            """
            ui.shell(source + f"""
                mkdir patches
                printf '%s\\n' '{{"formatVersion":1,"uid":"net.minecraft","name":"Minecraft","version":"{version}"}}' > patches/net.minecraft.json
                printf '%s\\n' '{{"formatVersion":1,"components":[{{"uid":"net.minecraft","version":"{version}","important":true}}]}}' > mmc-pack.json
            """)
            ax = _version_page(ui, app)
            ax.get_by_id("install-component-loader").click()
            ax.get_by_id("instance-loader-choice/net.minecraftforge").wait_until_visible(45)
            for loader in ("net.fabricmc.fabric-loader", "org.quiltmc.quilt-loader"):
                choice = ax.get_by_id(f"instance-loader-choice/{loader}")
                if compatible:
                    choice.wait_until_visible(45)
                else:
                    choice.expect_absent()
            ax.get_by_id("history-back", name="Back").click(45)
            ax.get_by_id("install-component-loader").wait_until_actionable(45)
            ui.stop(app, menu=False)
            ui.shell(source + f"""
                test "$(plutil -extract components.0.uid raw -o - mmc-pack.json)" = net.minecraft
                test "$(plutil -extract components.0.version raw -o - mmc-pack.json)" = {shlex.quote(version)}
                ! plutil -extract components.1.uid raw -o - mmc-pack.json >/dev/null 2>&1
            """)


def _saved_loader_catalog(ui, app):
    with fixture(ui, app, "loader-saved-version", unique=True) as root:
        source = root + """
            cd WoolSource
            test -f "$tag"
        """
        ui.shell(source + """
            cat > mmc-pack.json <<'JSON'
{"formatVersion":1,"components":[
{"uid":"net.minecraft","version":"1.21.1","cachedVersion":"1.20.1","important":true,"cachedName":"Minecraft"},
{"uid":"net.minecraftforge","version":"47.2.0","cachedName":"Forge"}]}
JSON
            cp mmc-pack.json before.json
        """)
        ax = _version_page(ui, app)
        minecraft = ax.get_by_id("instance-version-component/net.minecraft",
                                 name="Minecraft, net.minecraft, 1.20.1, Enabled")
        minecraft.wait_until_visible()
        ax.get_by_id("instance-version-component-actions/net.minecraftforge").click()
        ax.get_by_id("component-actions-menu/version", name="Change Version…").click()
        ax.get_by_id("instance-loader-choice/net.minecraftforge").expect_selected()
        search = ax.get_by_id("instance-version-catalog-search", name="Search versions")
        search.fill("47.2.0")
        ax.get_by_id("instance-version-catalog-choice/47.2.0").expect_selected(45)
        search.fill("52.1.0")
        ax.get_by_id("instance-version-catalog-status", name="No Results").wait_until_visible()
        ax.get_by_id("instance-version-catalog-choice/52.1.0").expect_absent()
        ax.get_by_id("history-back", name="Back").click()
        minecraft.wait_until_visible()
        ui.stop(app, menu=False)
        ui.shell(source + "cmp -s before.json mmc-pack.json")


def _initial_loader_version(ui, source, uid, minecraft):
    return ui.shell(source + f"""
        cd ../../meta
        test ! -L {uid} && test -f {uid}/index.json && test ! -L {uid}/index.json || exit 72
        /usr/bin/osascript -l JavaScript -e '
            ObjC.import("Foundation");
            const root = ObjC.unwrap($.NSFileManager.defaultManager.currentDirectoryPath);
            const path = root + "/{uid}/index.json";
            const index = JSON.parse(ObjC.unwrap($.NSString.stringWithContentsOfFileEncodingError(
                path, $.NSUTF8StringEncoding, null)));
            const compatible = index.versions.filter(item => item.version && (item.requires || []).every(
                req => req.uid !== "net.minecraft" || !req.equals || req.equals === "{minecraft}"));
            compatible.sort((a, b) => Date.parse(b.releaseTime) - Date.parse(a.releaseTime));
            const choice = compatible.find(item => item.recommended) || compatible[0];
            if (index.uid !== "{uid}" || !choice || !/^[A-Za-z0-9][A-Za-z0-9._+-]*$/.test(choice.version))
                throw Error("Missing default loader version");
            choice.version;
        '
    """).strip()


def _check_loader(ui, source, uid, version):
    ui.shell(_loader_fields(source, uid) + f"""
        test "$(plutil -extract components.$loader_index.version raw -o - mmc-pack.json)" = {shlex.quote(version)}
        if disabled=$(plutil -extract components.$loader_index.disabled raw -o - mmc-pack.json 2>/dev/null); then
            test "$disabled" = false
        fi
    """)


def install_loader(ui, app, uid, minecraft, *, change_version=False):
    if change_version:
        _saved_loader_catalog(ui, app)
    if uid == "net.fabricmc.fabric-loader" and not change_version:
        _loader_minimum(ui, app)
    with fixture(ui, app, "loader-accessibility", unique=True) as root:
        source = root + """
            cd WoolSource
            test -f "$tag"
        """
        ui.shell(source + f"""
            printf '%s\n' '{{"formatVersion":1,"components":[{{"uid":"net.minecraft","version":"{minecraft}","important":true}}]}}' > mmc-pack.json
        """)
        ax = _version_page(ui, app)
        ax.get_by_id("install-component-loader").click()
        loader = ax.get_by_id(f"instance-loader-choice/{uid}")
        loader.wait_until_visible(45)
        try:
            loader.run("selected", timeout=0)
        except AXError as error:
            if error.reason != "unselected":
                raise
            loader.click(45)
        loader.expect_selected()
        install = ax.get_by_id("apply-component-version", name="Install").wait_until_actionable(60)
        original = _initial_loader_version(ui, source, uid, minecraft)
        ax.get_by_id(f"instance-version-catalog-choice/{original}").expect_selected()
        install.click()
        row = f"instance-version-component/{uid}"
        ax.get_by_id(row).wait_until_visible(90)
        ax.get_by_id(row).expect_selected()
        _check_loader(ui, source, uid, original)
        if change_version:
            replacement = "0.16.14" if original != "0.16.14" else "0.15.11"
            ax.get_by_id(f"instance-version-component-actions/{uid}").wait_until_actionable(90).click()
            ax.get_by_id("component-actions-menu/version", name="Change Version…").click()
            loader.expect_selected()
            ax.get_by_id("instance-version-catalog-search").fill(replacement)
            ax.get_by_id(f"instance-version-catalog-choice/{replacement}").click(45)
            ax.get_by_id("apply-component-version", name="Install").click(45)
            ax.get_by_id(row).wait_until_visible(90)
            ax.get_by_id(row).expect_selected()
            original = replacement
        ui.stop(app, menu=False)
        _check_loader(ui, source, uid, original)
