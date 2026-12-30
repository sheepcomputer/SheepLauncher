# SPDX-License-Identifier: GPL-3.0-only
"""Exercise Version's local component controls without launching any selected files."""

from contextlib import contextmanager
import re
import subprocess

from ..instance_management.copy import fixture
from ..modpacks.archives import action, check, native, single_pane
from .version_controls import _version_page, feedback_layout

_MC = "net.minecraft"
_IMPORT = "local-version-component"
_MENU = "component-actions-menu"
_PATCH_ERROR = "The component JSON is invalid or uses unsupported file paths or URLs."
_DUPLICATE = "The component identifier already exists or its patch directory is unavailable."
_RESERVED = "Choose an identifier that is not reserved for a built-in component."


@contextmanager
def _fixture(ui, app, *, stock=False, catalog=False):
    with single_pane(ui, app), fixture(ui, app, "local-components", unique=True) as root:
        tag = re.search(r"tag=(copy-check-[a-f0-9]{32})", root)[1]
        version = tag if stock else "1.20.1"
        base = root + r'''
            umask 077
            test ! -L ../../.guest-only && test ! -L WoolSource || exit 71
            cd WoolSource
            test -f "$tag" && test ! -L "$tag" || exit 72
            source="/private/tmp/$tag"
            stock="../../meta/net.minecraft/$tag.json"
            catalog="../../meta/qa.$tag"
        '''
        check(ui, base + rf'''
            mkdir patches
            printf '%s\n' '{{"formatVersion":1,"components":[{{"uid":"net.minecraft","version":"{version}","important":true,"cachedName":"Minecraft"}}]}}' > mmc-pack.json
            cp mmc-pack.json before.json
            mkdir -m 700 "$source"
            touch "$source/$tag"
        ''', "Could not prepare the isolated component fixture")
        try:
            if stock:
                check(ui, base + r'''
                    test ! -L ../../meta && test ! -L ../../meta/net.minecraft || exit 73
                    if [[ ! -d ../../meta/net.minecraft ]]; then
                        mkdir -p ../../meta/net.minecraft
                        touch made-cache-directory
                    fi
                    printf '{"formatVersion":1,"uid":"net.minecraft","name":"Minecraft","version":"%s"}\n' "$tag" > stock.json
                    ln stock.json "$stock"
                ''', "Could not add the unique cached component")
            if catalog:
                check(ui, base + r'''
                    test ! -L ../../meta || exit 73
                    mkdir -p ../../meta
                    mkdir "$catalog" || exit 74
                    printf '{"formatVersion":1,"uid":"qa.%s","versions":[]}\n' "$tag" > catalog.json
                    ln catalog.json "$catalog/index.json"
                ''', "Could not prepare a synthetic catalog for an uninstalled component")
            yield base, tag
        finally:
            if ui.process and ui.process.poll() is None:
                ui.key("esc")
                ui.stop(app, menu=False)
            check(ui, base + r'''
                test ! -L "$source" && test -f "$source/$tag" && test ! -L "$source/$tag" || exit 74
                rm -rf -- "$source"
            ''', "Could not remove the tagged picker inputs")
            if catalog:
                check(ui, base + r'''
                    test ! -L ../../meta && test ! -L "$catalog" && test ! -L "$catalog/index.json" || exit 78
                    test "$catalog/index.json" -ef catalog.json || exit 79
                    rm -- "$catalog/index.json"
                    rmdir "$catalog"
                ''', "Could not remove the unique fixture catalog safely")
            if stock:
                check(ui, base + r'''
                    if [[ -e "$stock" || -L "$stock" ]]; then
                        test ! -L "$stock" && test "$stock" -ef stock.json || exit 77
                        rm -- "$stock"
                    fi
                    if [[ -f made-cache-directory && -d ../../meta/net.minecraft && ! -L ../../meta/net.minecraft ]]; then
                        if [[ -z "$(find ../../meta/net.minecraft -mindepth 1 -print -quit)" ]]; then
                            rmdir ../../meta/net.minecraft
                        fi
                    fi
                ''', "Could not remove the synthetic cached component safely")


def _page(ui, app):
    ax = _version_page(ui, app)
    listing = ax.get_by_id("instance-version-components", name="Installed Components")
    if not {"AXList", "id"}.issubset(listing.wait_until_visible(45).inspect()):
        raise AssertionError("Version did not expose the installed components list.")
    return ax


def _row(ax, uid, name, version):
    row = ax.get_by_id(f"instance-version-component/{uid}", name=f"{name}, {uid}, {version}, Enabled")
    if not {"id", "AXStaticText", "AXPress"}.issubset(row.wait_until_visible(45).inspect()):
        raise AssertionError("Expected an identified, selectable component.")
    row.click()
    row.expect_selected()


def _menu(ax, uid, name):
    ax.get_by_id(f"instance-version-component-actions/{uid}").wait_until_actionable(45)
    action(ax, f"instance-version-component-actions/{uid}", f"Component actions: {name}").click()
    return ax.within(_MENU)


def _choose(ax, uid, name, key, label):
    action(_menu(ax, uid, name), f"{_MENU}/{key}", label, "AXMenuItem").click()


def _local(ax, key, label):
    ax.get_by_id(_IMPORT, name="Import Components").wait_until_actionable(45)
    action(ax, _IMPORT, "Import Components").click()
    action(ax.within("import-components-menu"), f"import-components-menu/{key}", label, "AXMenuItem").click()


def _picker(ui, ax, key, label, path, *, accept=True):
    _local(ax, key, label)
    native(ui, path, chooser=ax.get_by_role("AXButton", name="Open"))
    button = ax.get_by_role("AXButton", name="Add Component")
    button.wait_until_actionable(30)
    ax.get_by_role("AXButton", name="Cancel").wait_until_actionable()
    if accept:
        button.click()
    else:
        ax.get_by_role("AXButton", name="Cancel").click()
    ax.get_by_id("instance-version-reload", name="Refresh").wait_until_actionable(45)


def _notice(ax, message):
    notice = ax.get_by_id("instance-version-notice", name=message).wait_until_visible(30)
    traits = notice.inspect()
    if not {"AXGroup", "id"}.issubset(traits) or "AXPress" in traits:
        raise AssertionError("Version did not expose the refusal as an identified alert.")


def _unchanged(ui, base):
    check(ui, base + r'''
        cmp -s before.json mmc-pack.json
        test -z "$(find patches -mindepth 1 -print -quit)"
        test ! -e libraries && test ! -e jarmods || exit 76
    ''', "A cancelled or refused operation changed the component profile")


def _restart(ui, app, uid, name, version):
    ui.stop(app, menu=False)
    ax = _page(ui, app)
    _row(ax, uid, name, version)
    return ax


def _stock_check(ui, base, *, custom):
    expected = "cmp -s stock.json patches/net.minecraft.json" if custom else "test ! -e patches/net.minecraft.json"
    check(ui, base + r'''
        cmp -s stock.json "$stock"
        test "$(plutil -extract components.0.uid raw -o - mmc-pack.json)" = net.minecraft
        test "$(plutil -extract components.0.version raw -o - mmc-pack.json)" = "$tag"
        test "$(plutil -extract components.0.important raw -o - mmc-pack.json)" = true
        if plutil -extract components.1.uid raw -o - mmc-pack.json >/dev/null 2>&1; then exit 80; fi
    ''' + expected, "The override or its stock metadata did not match the expected state")


def customize_component(ui, app):
    with _fixture(ui, app, stock=True) as (base, tag):
        ax = _page(ui, app)
        _row(ax, _MC, "Minecraft", tag)
        menu = _menu(ax, _MC, "Minecraft")
        menu.get_by_id(f"{_MENU}/open-override").expect_absent()
        menu.get_by_id(f"{_MENU}/revert").expect_absent()
        action(menu, f"{_MENU}/customize", "Customize", "AXMenuItem").click()
        ax.get_by_id("instance-version-reload", name="Refresh").wait_until_actionable(45)
        _row(ax, _MC, "Minecraft", tag)
        menu = _menu(ax, _MC, "Minecraft")
        action(menu, f"{_MENU}/open-override", "Open Override", "AXMenuItem")
        action(menu, f"{_MENU}/revert", "Revert…", "AXMenuItem")
        menu.get_by_id(f"{_MENU}/customize").expect_absent()
        ui.key("esc")
        _stock_check(ui, base, custom=True)
        ax = _restart(ui, app, _MC, "Minecraft", tag)
        action(_menu(ax, _MC, "Minecraft"), f"{_MENU}/open-override", "Open Override", "AXMenuItem")
        ui.key("esc")
        ui.stop(app, menu=False)
        _stock_check(ui, base, custom=True)


def revert_component(ui, app):
    with _fixture(ui, app, stock=True) as (base, tag):
        check(ui, base + r'''
            printf '{"formatVersion":1,"uid":"net.minecraft","name":"Minecraft","version":"%s","qaMarker":"local"}\n' "$tag" > patches/net.minecraft.json
            cp patches/net.minecraft.json override.json
        ''', "Could not prepare the local override")
        ax = _page(ui, app)
        _row(ax, _MC, "Minecraft", tag)
        _choose(ax, _MC, "Minecraft", "revert", "Revert…")
        ax.get_by_role("AXButton", name="Revert").wait_until_actionable()
        ax.get_by_role("AXButton", name="Cancel").click()
        ax.get_by_id("instance-version-reload").wait_until_actionable(45)
        check(ui, base + 'cmp -s override.json patches/net.minecraft.json && cmp -s before.json mmc-pack.json',
              "Cancel changed the override or manifest")

        _choose(ax, _MC, "Minecraft", "revert", "Revert…")
        confirm = ax.get_by_role("AXButton", name="Revert").wait_until_actionable()
        check(ui, base + r'''
            printf '{"formatVersion":1,"uid":"net.minecraft","name":"Minecraft","version":"%s","qaMarker":"replaced"}\n' "$tag" > replacement.json
            cp replacement.json patches/replacement.next
            mv -- patches/replacement.next patches/net.minecraft.json
        ''', "Could not replace the tagged override during confirmation")
        confirm.click()
        _notice(ax, "The component profile changed on disk. Reload Components before editing it.")
        check(ui, base + 'cmp -s replacement.json patches/net.minecraft.json && cmp -s before.json mmc-pack.json',
              "The stale confirmation discarded the new override or changed the manifest")

        ax = _restart(ui, app, _MC, "Minecraft", tag)
        _choose(ax, _MC, "Minecraft", "revert", "Revert…")
        ax.get_by_role("AXButton", name="Revert").click()
        ax.get_by_id("instance-version-reload").wait_until_actionable(45)
        menu = _menu(ax, _MC, "Minecraft")
        action(menu, f"{_MENU}/customize", "Customize", "AXMenuItem")
        menu.get_by_id(f"{_MENU}/open-override").expect_absent()
        menu.get_by_id(f"{_MENU}/revert").expect_absent()
        ui.key("esc")
        _stock_check(ui, base, custom=False)
        ax = _restart(ui, app, _MC, "Minecraft", tag)
        action(_menu(ax, _MC, "Minecraft"), f"{_MENU}/customize", "Customize", "AXMenuItem")
        ui.key("esc")
        ui.stop(app, menu=False)
        _stock_check(ui, base, custom=False)


def edit_component(ui, app):
    with _fixture(ui, app) as (base, tag):
        config = base + r'''
            cfg=../../sheeplauncher.cfg
            saved="../../.$tag-editor.saved"
            test -f "$cfg" && test ! -L "$cfg" && test "$(head -1 "$cfg")" = '[General]' || exit 79
        '''
        check(ui, config + r'''
            printf '%s\n' '{"formatVersion":1,"uid":"qa.editor","name":"Editor Patch","version":"1"}' > patches/qa.editor.json
            cp patches/qa.editor.json original.json
            printf '%s\n' '{"formatVersion":1,"components":[{"uid":"net.minecraft","version":"1.20.1","important":true},{"uid":"qa.editor","cachedName":"Editor Patch","cachedVersion":"1"}]}' > mmc-pack.json
            cp mmc-pack.json before.json
            sed -n '/^JsonEditor=/p' "$cfg" > editor.saved
            sed -n '/^[[:space:]]*JsonEditor[[:space:]]*=/p' "$cfg" | cmp -s - editor.saved
            ln editor.saved "$saved"
            printf 'JsonEditor=%s/probe\n' "$(pwd -P)" > editor.setting
            cat > probe <<'PROBE'
#!/bin/sh
set -eu
root=${0%/*}
test "$#" = 1 && test "$1" = "$root/patches/qa.editor.json" || exit 70
test -f "$root/../../../.guest-only" && test ! -L "$root/../../../.guest-only" && test -f "$root/'''+tag+r'''" || exit 71
test ! -L "$1" && test ! -L "$root/patches" || exit 72
cmp -s "$1" "$root/original.json"
set -C
printf '%s\n' opened > "$root/editor.received"
PROBE
            chmod 700 probe
        ''', "Could not prepare the guest-only editor probe")
        try:
            check(ui, config + r'''
                sed -n '/^[[:space:]]*JsonEditor[[:space:]]*=/p' "$cfg" | cmp -s - editor.saved
                sed -i '' -e '/^JsonEditor=/d' -e '1r editor.setting' "$cfg"
                sed -n '/^JsonEditor=/p' "$cfg" | cmp -s - editor.setting
            ''', "Could not configure the synthetic JSON editor")
            ax = _page(ui, app)
            check(ui, config + r'''
                test -x probe && test ! -L probe || exit 75
                sed -n '/^[[:space:]]*JsonEditor[[:space:]]*=/p' "$cfg" | cmp -s - editor.setting
            ''', "The fixture editor preference changed before the action")
            _row(ax, "qa.editor", "Editor Patch", "1")
            _choose(ax, "qa.editor", "Editor Patch", "open-override", "Open Override")
            check(ui, base + r'''
                for attempt in {1..50}; do
                    [[ -s editor.received ]] && break
                    sleep .1
                done
                test "$(cat editor.received)" = opened
                cmp -s original.json patches/qa.editor.json
                cmp -s before.json mmc-pack.json
            ''', "The editor did not receive the exact tagged override")
            _restart(ui, app, "qa.editor", "Editor Patch", "1")
            ui.stop(app, menu=False)
            check(ui, base + 'cmp -s original.json patches/qa.editor.json && cmp -s before.json mmc-pack.json',
                  "Opening the override changed the profile after restart")
        finally:
            if ui.process and ui.process.poll() is None:
                ui.stop(app, menu=False)
            check(ui, config + r'''
                test -f editor.saved && test ! -L editor.saved && test ! -L "$saved" &&
                    test "$saved" -ef editor.saved || exit 78
                sed -n '/^[[:space:]]*JsonEditor[[:space:]]*=/p' "$cfg" > editor.current
                if ! cmp -s editor.current editor.saved; then
                    cmp -s editor.current editor.setting || exit 82
                    sed -i '' -e '/^JsonEditor=/d' -e '1r editor.saved' "$cfg"
                fi
                sed -n '/^[[:space:]]*JsonEditor[[:space:]]*=/p' "$cfg" | cmp -s - editor.saved
                rm -- "$saved"
            ''', "Editor preference changed outside the fixture. Retained the original guest setting for recovery")


def _check_added(ui, base, uid, name, version):
    check(ui, base + rf'''
        test "$(plutil -extract components.0.uid raw -o - mmc-pack.json)" = net.minecraft
        test "$(plutil -extract components.0.version raw -o - mmc-pack.json)" = 1.20.1
        test "$(plutil -extract components.0.important raw -o - mmc-pack.json)" = true
        test "$(plutil -extract components.1.uid raw -o - mmc-pack.json)" = "{uid}"
        test "$(plutil -extract components.1.cachedName raw -o - mmc-pack.json)" = "{name}"
        cached="$(plutil -extract components.1.cachedVersion raw -o - mmc-pack.json)"
        test "$cached" = "{version}"
        if plutil -extract components.2.uid raw -o - mmc-pack.json >/dev/null 2>&1; then exit 80; fi
        patch=patches/{uid}.json
        test ! -L "$patch" && test -f "$patch" || exit 81
        test "$(plutil -extract formatVersion raw -o - "$patch")" = 1
        test "$(plutil -extract uid raw -o - "$patch")" = "{uid}"
        test "$(plutil -extract name raw -o - "$patch")" = "{name}"
        test "$(find patches -type f | wc -l)" -eq 1
    ''', "The profile and installed patch do not describe exactly one added component")


def import_component(ui, app):
    with _fixture(ui, app, catalog=True) as (base, tag):
        check(ui, base + r'''
            printf '%s\n' '{"formatVersion":1,"uid":"qa.imported","name":"Imported Patch","version":"2.4","libraries":[],"+jvmArgs":["-Dtest=true"]}' > "$source/input.json"
            printf '%s\n' '{"formatVersion":1,"uid":"qa.badargs","name":"Bad arguments","version":"1","+jvmArgs":"-Dtest=true"}' > "$source/arguments.json"
            printf '%s\n' '{"formatVersion":1,"uid":"qa.badargs","name":"Bad arguments","version":"1","+jvmArgs":[false]}' > "$source/argument-type.json"
            printf '%s\n' '{"formatVersion":1,"uid":"qa.invalid","name":"Invalid Patch","version":"1","libraries":[{"name":"qa:bad:1","MMC-filename":"../outside.jar"}]}' > "$source/invalid.json"
            printf '%s\n' '{"formatVersion":1,"uid":"qa.bad","name":"Bad","version":"1","requires":[{}]}' > "$source/requires.json"
            printf '%s\n' '{"formatVersion":1,"uid":"qa.bad","name":"Bad","version":"1","conflicts":[{"uid":"qa.other","equals":1}]}' > "$source/conflicts.json"
            printf '{"formatVersion":1,"uid":"qa.%s","name":"Stock ID","version":"1"}\n' "$tag" > "$source/reserved.json"
            for file in requires conflicts arguments argument-type reserved; do cp "$source/$file.json" "$file.json"; done
            cp "$source/input.json" original.json
            cp "$source/invalid.json" rejected.json
        ''', "Could not prepare synthetic component JSON")
        ax = _page(ui, app)
        args = ("import-json", "Import Component JSON…")
        path = f"/private/tmp/{tag}/input.json"
        _picker(ui, ax, *args, path, accept=False)
        _unchanged(ui, base)
        _picker(ui, ax, *args, f"/private/tmp/{tag}/invalid.json")
        _notice(ax, _PATCH_ERROR)
        _unchanged(ui, base)
        for filename in ("requires", "conflicts", "arguments", "argument-type", "reserved"):
            _picker(ui, ax, *args, path.replace("input.json", f"{filename}.json"))
            _notice(ax, _RESERVED if filename == "reserved" else "Sheep could not validate this component.")
            _unchanged(ui, base)
        _picker(ui, ax, *args, path)
        uid, name, version = "qa.imported", "Imported Patch", "2.4"
        _row(ax, uid, name, version)
        _check_added(ui, base, uid, name, version)
        _picker(ui, ax, *args, path)
        _notice(ax, _DUPLICATE)
        _restart(ui, app, uid, name, version)
        ui.stop(app, menu=False)
        _check_added(ui, base, uid, name, version)
        check(ui, base + r'''
            cmp -s original.json "$source/input.json"
            cmp -s rejected.json "$source/invalid.json"
            for file in requires conflicts arguments argument-type reserved; do cmp -s "$file.json" "$source/$file.json" || exit 83; done
            cmp -s catalog.json "$catalog/index.json"
            cmp -s original.json patches/qa.imported.json
        ''', "An import changed its input or did not retain the exact JSON bytes")


def _empty(ax):
    _local(ax, "add-empty", "Add Empty Component…")
    dialog = ax.within("empty-component-dialog")
    box = ax.get_by_id("empty-component-dialog", name="Add Empty Component").wait_until_visible()
    if box.inspect()[:2] != ["AXWindow", "id"]:
        raise AssertionError("Expected the identified component dialog.")
    name = dialog.get_by_id("empty-component-name", name="Component name")
    uid = dialog.get_by_id("empty-component-uid", name="Component ID")
    for field in (name, uid):
        if not {"AXTextField", "id"}.issubset(field.wait_until_visible().inspect()):
            raise AssertionError("Expected an identified component text field.")
        field.run("value", value="")
    submit = dialog.get_by_id("add-empty-component", name="Add Component")
    submit.expect_disabled()
    return dialog, name, uid, submit


def _full_profile_rollback(ui, app):
    with _fixture(ui, app) as (base, _):
        check(ui, base + r'''
            printf '%s\n' '{"formatVersion":1,"uid":"qa.keep","name":"Kept Patch","version":"1"}' > patches/qa.keep.json
            cp patches/qa.keep.json kept.json
            {
                printf '%s' '{"formatVersion":1,"components":[{"uid":"net.minecraft","version":"1.20.1","important":true}'
                printf '%s' ',{"uid":"qa.keep","cachedName":"Kept Patch","cachedVersion":"1"}'
                for ((i = 2; i < 256; i++)); do
                    printf ',{"uid":"qa.row%s","version":"1","disabled":true}' "$i"
                done
                printf ']}\n'
            } > mmc-pack.json
            cp mmc-pack.json before.json
        ''', "Could not prepare an instance at the component limit")
        unchanged = base + r'''
            cmp -s before.json mmc-pack.json
            test ! -L patches/qa.keep.json && cmp -s kept.json patches/qa.keep.json || exit 84
            test "$(find patches -mindepth 1 -print)" = patches/qa.keep.json
            test -z "$(find . -name '.sheep-component-*' -o -name '.sheep-document-*')"
        '''
        ax = _page(ui, app)
        _row(ax, "qa.keep", "Kept Patch", "1")
        dialog, name, uid, submit = _empty(ax)
        name.fill("Overflow")
        uid.fill("qa.overflow")
        controls = ("empty-component-feedback", "empty-component-name", "empty-component-uid",
                    "cancel-empty-component", "add-empty-component")
        before = feedback_layout(dialog, *controls)
        submit.wait_until_actionable().click()
        _notice(dialog, "The instance would have too many components.")
        dialog.get_by_id("empty-component-saving").expect_absent()
        submit.wait_until_actionable()
        if feedback_layout(dialog, *controls, visible=True) != before:
            raise AssertionError("A failed addition moved a component field or button.")
        check(ui, unchanged, "The rejected component left files behind or changed the existing component")
        action(dialog, "cancel-empty-component", "Cancel").click()
        _restart(ui, app, "qa.keep", "Kept Patch", "1")
        ui.stop(app, menu=False)
        check(ui, unchanged, "The component profile or an existing patch changed after restart")


def add_empty_component(ui, app):
    _full_profile_rollback(ui, app)
    with _fixture(ui, app, catalog=True) as (base, tag):
        ax = _page(ui, app)
        dialog, name, uid, submit = _empty(ax)
        name.fill("Cancelled Patch")
        submit.wait_until_actionable()
        action(dialog, "cancel-empty-component", "Cancel").click()
        ax.get_by_id("empty-component-dialog").expect_absent()
        _unchanged(ui, base)
        dialog, name, uid, submit = _empty(ax)
        name.fill("Blue Oak")
        for reserved in (_MC, f"QA.{tag}", "qa.bad."):
            uid.fill(reserved)
            action(dialog, "add-empty-component", "Add Component").click()
            dialog.get_by_id("instance-version-notice", name=_RESERVED).wait_until_visible()
            _unchanged(ui, base)
        uid.fill("")
        submit.click()
        ax.get_by_id("empty-component-dialog").expect_absent(30)
        _row(ax, "custom.blue-oak", "Blue Oak", "1")
        dialog, name, uid, submit = _empty(ax)
        name.fill("Explicit Patch")
        uid.fill("qa.explicit")
        submit.click()
        ax.get_by_id("empty-component-dialog").expect_absent(30)
        _row(ax, "qa.explicit", "Explicit Patch", "1")
        ax = _restart(ui, app, "custom.blue-oak", "Blue Oak", "1")
        _row(ax, "qa.explicit", "Explicit Patch", "1")
        ui.stop(app, menu=False)
        check(ui, base + r'''
            test "$(plutil -extract components.0.uid raw -o - mmc-pack.json)" = net.minecraft
            test "$(plutil -extract components.1.uid raw -o - mmc-pack.json)" = custom.blue-oak
            test "$(plutil -extract components.2.uid raw -o - mmc-pack.json)" = qa.explicit
            if plutil -extract components.3.uid raw -o - mmc-pack.json >/dev/null 2>&1; then exit 80; fi
            for uid in custom.blue-oak qa.explicit; do
                test "$(plutil -extract uid raw -o - "patches/$uid.json")" = "$uid"
                test "$(plutil -extract version raw -o - "patches/$uid.json")" = 1
            done
            test "$(plutil -extract name raw -o - patches/custom.blue-oak.json)" = "Blue Oak"
            test "$(plutil -extract name raw -o - patches/qa.explicit.json)" = "Explicit Patch"
            test "$(find patches -type f | wc -l)" -eq 2
        ''', "The generated or explicit component did not survive restart")


def _jar(ui, app, key, title, kind, suffix):
    with _fixture(ui, app) as (base, tag):
        check(ui, base + r'''
            mkdir -p "$source/META-INF"
            printf '%s\n' synthetic > "$source/payload.txt"
            printf 'Manifest-Version: 1.0\r\n\r\n' > "$source/META-INF/MANIFEST.MF"
            (cd "$source" && /usr/bin/zip -qX ordinary.jar META-INF/MANIFEST.MF payload.txt)
            printf 'Manifest-Version: 1.0\r\nPremain-Class: qa.NoSuchClass\r\n\r\n' > "$source/META-INF/MANIFEST.MF"
            (cd "$source" && /usr/bin/zip -qX agent.jar META-INF/MANIFEST.MF payload.txt)
            printf '%s\n' invalid > "$source/broken.jar"
            cp "$source/ordinary.jar" ordinary.before
            cp "$source/agent.jar" agent.before
            cp "$source/broken.jar" broken.before
        ''', "Could not prepare the inert archives")
        ax = _page(ui, app)
        valid = "agent" if kind == "agent" else "ordinary"
        invalid = "ordinary" if kind == "agent" else "broken"
        path = f"/private/tmp/{tag}/{valid}.jar"
        _picker(ui, ax, key, title, path, accept=False)
        _unchanged(ui, base)
        _picker(ui, ax, key, title, f"/private/tmp/{tag}/{invalid}.jar")
        _notice(ax, "Choose a readable JAR with an agent Premain-Class manifest entry."
                if kind == "agent" else "Choose a readable local Java archive of at most 512 MiB.")
        _unchanged(ui, base)
        _picker(ui, ax, key, title, path)
        if kind == "customjar":
            uid = "customjar"
        else:
            try:
                uid = ui.shell(base + rf'''
                    uid="$(plutil -extract components.1.uid raw -o - mmc-pack.json)"
                    [[ "$uid" =~ ^custom\.{kind}\.[a-f0-9]{{8}}-[a-f0-9]{{4}}-[a-f0-9]{{4}}-[a-f0-9]{{4}}-[a-f0-9]{{12}}$ ]] || exit 70
                    printf '%s' "$uid"
                ''')
            except subprocess.CalledProcessError:
                raise AssertionError("The installer did not generate a valid component ID.") from None
        name = f"{valid} ({suffix})"
        _row(ax, uid, name, "")
        _check_added(ui, base, uid, name, "")
        if kind == "customjar":
            _picker(ui, ax, key, title, f"/private/tmp/{tag}/agent.jar")
            _notice(ax, "Remove the existing Minecraft JAR replacement before adding another.")
        _restart(ui, app, uid, name, "")
        ui.stop(app, menu=False)
        _check_added(ui, base, uid, name, "")
        if kind == "customjar":
            entry, directory, filename, coordinate = "mainJar", "libraries", "customjar-1.jar", "custom:customjar:1"
        else:
            token = uid.rsplit(".", 1)[-1]
            entry = "+agents.0" if kind == "agent" else "jarMods.0"
            directory = "libraries" if kind == "agent" else "jarmods"
            filename, coordinate = f"{token}.jar", f"custom.{kind}s:{token}:1"
        check(ui, base + rf'''
            patch=patches/{uid}.json
            test "$(plutil -extract '{entry}.name' raw -o - "$patch")" = "{coordinate}"
            test "$(plutil -extract '{entry}.MMC-hint' raw -o - "$patch")" = local
            test "$(plutil -extract '{entry}.MMC-displayname' raw -o - "$patch")" = "{valid}"
            test ! -L "{directory}" && test ! -L "{directory}/{filename}" || exit 82
            cmp -s {valid}.before "{directory}/{filename}"
            test "$(find {directory} -type f | wc -l)" -eq 1
            for item in ordinary agent broken; do
                cmp -s "$item.before" "$source/$item.jar"
            done
        ''' + (f'''test "$(plutil -extract '{entry}.MMC-filename' raw -o - "$patch")" = "{filename}"'''
               if kind != "customjar" else ""), "The archive, patch, or source changed after restart")


def add_jar_mod(ui, app):
    _jar(ui, app, "add-jar-mod", "Add to Minecraft JAR…", "jarmod", "jar mod")


def replace_minecraft_jar(ui, app):
    _jar(ui, app, "replace-jar", "Replace Minecraft JAR…", "customjar", "custom jar")


def add_java_agent(ui, app):
    _jar(ui, app, "add-agent", "Add Java Agent…", "agent", "agent")
