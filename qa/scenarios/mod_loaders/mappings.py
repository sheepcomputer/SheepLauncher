# SPDX-License-Identifier: GPL-3.0-only
"""Choose a compatible component independently of its suggested version."""
from contextlib import contextmanager
import json
from ax import AXError

from ..accounts.instance_profile import select_instance
from ..instance_management.copy import fixture
from ..modpacks.archives import check


@contextmanager
def mapping_catalog(ui, app, root, uid):
    base = root + f"uid={uid}\n" + r'''
        test -f "WoolSource/$tag" && test ! -L WoolSource || exit 61
        test -d ../meta && test ! -L ../meta || exit 62
        test ! -L ../../.guest-only && test ! -L ../.sheep-frontend.lock || exit 63
        if /usr/sbin/lsof -t ../.sheep-frontend.lock >/dev/null 2>&1; then exit 64; fi
        path="../meta/$uid"
        backup="../meta/.$tag"
        test ! -L "$path" && test ! -L "$backup" || exit 65
    '''
    releases = [
        {"version": version, "type": "release", "releaseTime": "2024-01-01T00:00:00Z",
         "recommended": version == "qa-one",
         "requires": [{"uid": "net.minecraft", "equals": minecraft}]}
        for version, minecraft in (("qa-one", "1.20.1"), ("qa-two", "1.20.1"), ("qa-other", "1.19.4"))
    ]
    catalog = {"formatVersion": 1, "uid": uid, "name": "Mappings", "versions": releases}
    profile = {"formatVersion": 1, "components": [
        {"uid": uid, "version": "qa-one", "cachedName": "Mappings", "dependencyOnly": True},
        {"uid": "net.minecraft", "version": "1.20.1", "important": True},
    ]}
    minecraft = {"formatVersion": 1, "uid": "net.minecraft", "version": "1.20.1",
                 "requires": [{"uid": uid, "suggests": "qa-one"}]}
    setup = base + r'''
        mkdir "$backup"
        mkdir "$backup/new"
        touch "$backup/new/$tag"
        mkdir WoolSource/patches
    '''
    for path, data in [
        ("WoolSource/mmc-pack.json", profile),
        ("WoolSource/patches/net.minecraft.json", minecraft),
        ("$backup/new/index.json", catalog),
        *((f"$backup/new/{v}.json", {"formatVersion": 1, "uid": uid, "name": "Mappings", "version": v})
          for v in ("qa-one", "qa-two")),
    ]:
        setup += f"""cat > "{path}" <<'JSON'\n{json.dumps(data)}\nJSON\n"""
    check(ui, setup + r'''
        cp WoolSource/mmc-pack.json WoolSource/original.json
        if test -e "$path"; then
            test -d "$path"
            mv "$path" "$backup/original"
        fi
        if ! mv "$backup/new" "$path"; then
            if test -d "$backup/original"; then mv "$backup/original" "$path"; fi
            exit 66
        fi
    ''', "Could not isolate the guest mapping catalog.")
    try:
        yield
    finally:
        if ui.process and ui.process.poll() is None:
            ui.stop(app, menu=False)
        check(ui, base + r'''
            test -f "$path/$tag" && test ! -L "$path/$tag" && test -d "$backup" || exit 67
            test ! -e "$backup/new" && test ! -L "$backup/new" || exit 68
            mv "$path" "$backup/new"
            if test -d "$backup/original"; then
                test ! -L "$backup/original"
                mv "$backup/original" "$path"
                test -d "$path"
            fi
            rm -rf -- "$backup/new"
            rmdir "$backup"
            sync
        ''', "Could not restore the original guest mapping catalog.")


def exercise(ui, app, *, packages=("net.fabricmc.intermediary", "org.quiltmc.hashed")):
    for uid in packages:
        with fixture(ui, app, "mappings", unique=True) as root, mapping_catalog(ui, app, root, uid):
            base = root + 'cd WoolSource\ntest -f "$tag"\n'
            for step in ("cancel", "apply", "reopen"):
                print("Checking", uid, step, "catalog and filters", flush=True)
                ax = select_instance(ui, app)
                ax.get_by_id("sidebar-overview").click()
                ax.get_by_id("editor-nav-Version", name="Version").click()
                component = ax.get_by_id("instance-version-component/" + uid)
                component.click()
                component.expect_selected()
                ax.get_by_id("instance-version-component-actions/" + uid).click()
                ax.get_by_id("component-actions-menu/version", name="Change Version…").click()
                finish = ax.get_by_id("cancel-component-version", name="Back")
                finish.wait_until_actionable(30)
                row = "instance-version-catalog-choice/"
                ax.get_by_id(row + ("qa-two" if step == "reopen" else "qa-one")).expect_selected()
                ax.get_by_id(row + "qa-other").expect_absent()
                option = ax.get_by_id(row + "qa-two")
                option.click()
                option.expect_selected()
                search = ax.get_by_id("instance-version-catalog-search")
                search.fill("qa-two")
                print("Checking filtered choices for", uid, step, flush=True)
                ax.get_by_id(row + "qa-one").expect_absent()
                option.expect_selected()
                search.fill("")
                ax.get_by_id(row + "qa-one").wait_until_visible()
                option.expect_selected()
                if step == "apply":
                    apply = ax.get_by_id("apply-component-version", name="Change Version")
                    if not {"AXButton", "id", "AXPress"}.issubset(apply.wait_until_actionable().inspect()):
                        raise AssertionError("Mapping changes need an accessible Apply button.")
                    apply.click()
                    print("Applied", uid, "waiting for component resolution", flush=True)
                    try:
                        component.wait_until_visible(90)
                    except AXError:
                        for message in (
                            "The component profile changed on disk. Reload Components before editing it.",
                            "Choose a supported component and version.",
                            "Load the component's version catalog before choosing a version.",
                            "Revert this component's override before changing its version.",
                            "This version is incompatible with Minecraft 1.20.1.",
                        ):
                            try:
                                ax.get_by_id("instance-version-notice", name=message).wait_until_visible(0)
                            except AXError:
                                continue
                            raise AssertionError("Applying the synthetic component failed. " + message) from None
                        raise
                    finish.expect_absent()
                    ax.get_by_id("instance-version-reload", name="Refresh").wait_until_actionable(45).click()
                    ax.get_by_id("instance-version-reload-status", name="Components reloaded.").wait_until_visible(45)
                    ax.get_by_id("instance-version-reload-close", name="Dismiss status").click()
                else:
                    finish.click()
                ui.stop(app, menu=False)
                if step == "cancel":
                    check(ui, base + "cmp -s original.json mmc-pack.json", "Back changed the component profile.")
                else:
                    check(ui, base + f'''
                        test "$(plutil -extract components.0.uid raw -o - mmc-pack.json)" = "{uid}"
                        test "$(plutil -extract components.0.version raw -o - mmc-pack.json)" = qa-two
                        test "$(plutil -extract components.0.dependencyOnly raw -o - mmc-pack.json)" = true
                        test "$(plutil -extract components.1.version raw -o - mmc-pack.json)" = 1.20.1
                    ''', "The chosen mapping did not survive resolution and restart.")
                print("Component", uid, step, "verified.", flush=True)
