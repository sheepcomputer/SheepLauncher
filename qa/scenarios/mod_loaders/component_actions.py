# SPDX-License-Identifier: GPL-3.0-only
"""Exercise each Version row action on disposable, inspectable profiles."""
from contextlib import contextmanager
import json
import shlex

from ..accounts.order import option_move
from ..instance_management.copy import fixture
from ..modpacks.archives import check
from .version_controls import _version_page


MC = "net.minecraft"
FABRIC = "net.fabricmc.fabric-loader"
FIRST = "qa.alder"
SECOND = "qa.birch"
CHANGED = "The component profile changed on disk. Reload Components before editing it."


@contextmanager
def _profile(ui, app, mode, *, extra=False, first_disabled=False, patch=True, forge=False):
    with fixture(ui, app, mode, unique=True) as root:
        base = root + """
            test -f "WoolSource/$tag" && test ! -L WoolSource || exit 61
            cd WoolSource
        """
        rows = [{"uid": MC, "version": "1.20.1", "cachedName": "Minecraft", "important": True}]
        if extra:
            rows.extend([
                {"uid": FIRST, "version": "1.0", "cachedName": "Alder", "disabled": first_disabled},
                {"uid": SECOND, "version": "2.0", "cachedName": "Birch"},
            ])
        if forge:
            rows.append({"uid": "net.minecraftforge", "version": "47.2.0", "cachedName": "Forge",
                         "cachedRequires": [{"uid": MC, "equals": "1.20.1"}]})
        profile = {"formatVersion": 1, "components": rows, "qaMarker": "preserve"}
        setup = f"printf '%s' {shlex.quote(json.dumps(profile))} > mmc-pack.json\n"
        if extra:
            setup += "mkdir patches\n"
            for row in rows[1:]:
                if row["uid"] == "net.minecraftforge":
                    continue
                if not patch and row["uid"] == FIRST:
                    continue
                data = {"formatVersion": 1, "uid": row["uid"], "version": row["version"], "name": row["cachedName"]}
                setup += f"""printf '%s' {shlex.quote(json.dumps(data))} > patches/{row["uid"]}.json\n"""
            setup += "cp patches/qa.birch.json sibling-before\n"
        check(ui, base + setup + "cp mmc-pack.json original.json", "Could not set up the Version fixture")
        yield base


def _option(ax, uid, name, version, *, enabled=True):
    state = "Enabled" if enabled else "Disabled"
    row = ax.get_by_id("instance-version-component/" + uid, name=f"{name}, {uid}, {version}, {state}")
    if not {"id", "AXStaticText", "AXPress"}.issubset(row.wait_until_actionable(45).inspect()):
        raise AssertionError("A component must expose a selectable, named option.")
    return row


def _menu(ax, uid, action, name):
    ax.get_by_id("instance-version-component-actions/" + uid).click(45)
    entry = ax.get_by_id("component-actions-menu/" + action, name=name).wait_until_actionable()
    if not {"id", "AXMenuItem", "AXPress"}.issubset(entry.inspect()):
        raise AssertionError("A component action must be an identified, actionable menu item.")
    entry.click()


def _unchanged(ui, base):
    check(ui, base + "cmp -s original.json mmc-pack.json", "A canceled action changed the component profile")


def list_components(ui, app):
    with _profile(ui, app, "component-list", extra=True, first_disabled=True) as base:
        ax = _version_page(ui, app)
        _option(ax, MC, "Minecraft", "1.20.1")
        _option(ax, FIRST, "Alder", "1.0", enabled=False).click()
        _option(ax, FIRST, "Alder", "1.0", enabled=False).expect_selected()
        _option(ax, SECOND, "Birch", "2.0").click()
        _option(ax, SECOND, "Birch", "2.0").expect_selected()
        ax.get_by_id("instance-version-component-actions/" + MC).click()
        ax.get_by_id("component-actions-menu/version", name="Change Version…").wait_until_actionable()
        for action in ("enable", "disable", "remove"):
            ax.get_by_id("component-actions-menu/" + action).expect_absent()
        ui.key("esc")
        ui.stop(app, menu=False)
        _unchanged(ui, base)


def toggle(ui, app, *, enable):
    action = "enable" if enable else "disable"
    with _profile(ui, app, "component-toggle", extra=True, first_disabled=enable) as base:
        ax = _version_page(ui, app)
        _option(ax, FIRST, "Alder", "1.0", enabled=not enable)
        sibling = _option(ax, SECOND, "Birch", "2.0")
        sibling.click()
        sibling.expect_selected()
        _menu(ax, FIRST, action, action.title())
        _option(ax, FIRST, "Alder", "1.0", enabled=enable)
        sibling.expect_selected()
        ui.stop(app, menu=False)
        if enable:
            status = "if plutil -extract components.1.disabled raw -o - mmc-pack.json >/dev/null 2>&1; then exit 77; fi\n"
        else:
            status = 'test "$(plutil -extract components.1.disabled raw -o - mmc-pack.json)" = true\n'
        check(ui, base + status + r"""
            test "$(plutil -extract components.1.uid raw -o - mmc-pack.json)" = qa.alder
            test "$(plutil -extract components.2.uid raw -o - mmc-pack.json)" = qa.birch
            test "$(plutil -extract qaMarker raw -o - mmc-pack.json)" = preserve
            cmp -s sibling-before patches/qa.birch.json
            cp mmc-pack.json saved.json
        """, "The toggle did not persist in the selected row")
        ax = _version_page(ui, app)
        _option(ax, FIRST, "Alder", "1.0", enabled=enable)
        _option(ax, SECOND, "Birch", "2.0")
        ui.stop(app, menu=False)
        check(ui, base + "cmp -s saved.json mmc-pack.json", "Restart changed the saved component state")


def move_component_up(ui, app):
    with _profile(ui, app, "component-move", extra=True) as base:
        ax = _version_page(ui, app)
        row = _option(ax, SECOND, "Birch", "2.0")
        row.click()
        row.expect_selected()
        option_move(ui, "up")
        ax.get_by_id("instance-version-reload", name="Refresh").wait_until_actionable(45)
        row.expect_selected()
        order = r"""
            test "$(plutil -extract components.0.uid raw -o - mmc-pack.json)" = net.minecraft
            test "$(plutil -extract components.1.uid raw -o - mmc-pack.json)" = qa.birch
            test "$(plutil -extract components.2.uid raw -o - mmc-pack.json)" = qa.alder
            cmp -s sibling-before patches/qa.birch.json
        """
        ui.stop(app, menu=False)
        check(ui, base + order, "Option+Up did not save the new order")
        ax = _version_page(ui, app)
        _option(ax, SECOND, "Birch", "2.0")
        _option(ax, FIRST, "Alder", "1.0")
        ui.stop(app, menu=False)
        check(ui, base + order, "Component order changed on restart")


def _remove_prompt(ax):
    _menu(ax, FIRST, "remove", "Remove…")
    return ax.get_by_role("AXButton", name="Remove").wait_until_actionable(15)


def remove_component(ui, app):
    for patch in (False, True):
        with _profile(ui, app, "component-remove", extra=True, patch=patch) as base:
            ax = _version_page(ui, app)
            _option(ax, FIRST, "Alder", "1.0")
            _remove_prompt(ax)
            ax.get_by_role("AXButton", name="Cancel").click()
            _unchanged(ui, base)
            _option(ax, FIRST, "Alder", "1.0")
            commit = _remove_prompt(ax)
            check(ui, base + r"""
                printf '%s' '{"formatVersion":1,"uid":"qa.alder","name":"External","version":"1.0"}' > external.json
                cp external.json patches/next.json
                mv -f patches/next.json patches/qa.alder.json
            """, "Could not replace the reviewed override")
            commit.click()
            ax.get_by_id("instance-version-notice", name=CHANGED).wait_until_visible(30)
            ui.stop(app, menu=False)
            _unchanged(ui, base)
            check(ui, base + """
                cmp -s external.json patches/qa.alder.json
                cmp -s sibling-before patches/qa.birch.json
            """, "Stale removal changed an unseen patch")
            ax = _version_page(ui, app)
            _option(ax, FIRST, "Alder", "1.0")
            _remove_prompt(ax).click()
            ax.get_by_id("instance-version-component/" + FIRST).expect_absent(30)
            _option(ax, SECOND, "Birch", "2.0")
            ui.stop(app, menu=False)
            removed = r"""
                test ! -e patches/qa.alder.json
                cmp -s sibling-before patches/qa.birch.json
                test "$(plutil -extract components.0.uid raw -o - mmc-pack.json)" = net.minecraft
                test "$(plutil -extract components.1.uid raw -o - mmc-pack.json)" = qa.birch
                test "$(plutil -extract qaMarker raw -o - mmc-pack.json)" = preserve
                ! plutil -extract components.2.uid raw -o - mmc-pack.json >/dev/null 2>&1
            """
            check(ui, base + removed, "Remove did not delete just the reviewed component")
            ax = _version_page(ui, app)
            _option(ax, SECOND, "Birch", "2.0")
            ax.get_by_id("instance-version-component/" + FIRST).expect_absent()
            ui.stop(app, menu=False)
            check(ui, base + removed, "Removed component returned after restart")


def _picker(ui, app):
    ax = _version_page(ui, app)
    install = ax.get_by_id("install-component-loader", name="Install Loader…").wait_until_actionable()
    if not {"id", "AXButton", "AXPress"}.issubset(install.inspect()):
        raise AssertionError("Install Loader does not expose an accessible button.")
    install.click()
    ax.get_by_id("instance-loader-choice/" + FABRIC).wait_until_visible(45)
    return ax


def _back(ax):
    ax.get_by_id("history-back", name="Back").click(45)
    ax.get_by_id("instance-version-reload", name="Refresh").wait_until_actionable(45)
    ax.get_by_id("instance-version-catalog-search").expect_absent()


def open_loader_picker(ui, app):
    with _profile(ui, app, "loader-picker") as base:
        ax = _picker(ui, app)
        for uid, name in (("net.neoforged", "NeoForge"), ("net.minecraftforge", "Forge"),
                          ("com.mumfrey.liteloader", "LiteLoader"), (FABRIC, "Fabric"),
                          ("org.quiltmc.quilt-loader", "Quilt")):
            item = ax.get_by_id("instance-loader-choice/" + uid, name=name).wait_until_visible(45)
            if not {"id", "AXStaticText"}.issubset(item.inspect()):
                raise AssertionError(f"Missing named option for {name}.")
        ax.get_by_id("instance-loader-choice/net.neoforged").expect_selected()
        _back(ax)
        _option(ax, MC, "Minecraft", "1.20.1")
        ui.stop(app, menu=False)
        _unchanged(ui, base)


def _choose(ax, version):
    search = ax.get_by_id("instance-version-catalog-search", name="Search versions")
    search.fill(version)
    row = ax.get_by_id("instance-version-catalog-choice/" + version).wait_until_actionable(60)
    if not {"id", "AXStaticText", "AXPress"}.issubset(row.inspect()):
        raise AssertionError("The filtered catalog option is not selectable through AX.")
    row.click()
    row.expect_selected()
    return row, search


def choose_loader_version(ui, app, *, refresh=False):
    from ..launching.restart import wait_for_marker

    with _profile(ui, app, "loader-choice") as base:
        ax = _picker(ui, app)
        fabric = ax.get_by_id("instance-loader-choice/" + FABRIC)
        fabric.click(45)
        fabric.expect_selected()
        row, search = _choose(ax, "0.16.14")
        apply = ax.get_by_id("apply-component-version", name="Install").wait_until_actionable(45)
        if refresh:
            catalog = base + """
                index=../../meta/net.fabricmc.fabric-loader/index.json
                test -s "$index" && test ! -L "$index" || exit 78
            """
            check(ui, catalog + 'stat -f %i "$index" > previous', "Could not identify the active loader catalog")
            button = ax.get_by_id("refresh-component-catalog", name="Refresh")
            if not {"id", "AXButton", "AXPress"}.issubset(button.wait_until_actionable().inspect()):
                raise AssertionError("Catalog refresh is not an accessible action.")
            button.click()
            wait_for_marker(ui, catalog, 'test "$(stat -f %i "$index")" != "$(cat previous)"',
                            "Refresh did not replace the cached Fabric catalog", timeout=90)
            button.wait_until_actionable(60)
            search.run("value", value="0.16.14")
            fabric.expect_selected()
            row.expect_selected()
            apply.wait_until_actionable()
        else:
            search.fill("qa-no-compatible-choice")
            row.expect_absent()
            apply.expect_absent()
            ax.get_by_id("instance-version-catalog-status", name="No Results").wait_until_visible()
            search.fill("0.16.14")
            row.expect_selected()
            apply.wait_until_actionable()
        _back(ax)
        ax.get_by_id("instance-version-component/" + FABRIC).expect_absent()
        ui.stop(app, menu=False)
        _unchanged(ui, base)
        if refresh:
            _recover_loader_index(ui, app, base)


def _recover_loader_index(ui, app, base):
    from ..instance_management import creation_flow as catalogs

    # Hold the original guest catalog outside the runtime and use a loopback
    # server so the recovery must return exactly the reviewed version list.
    with catalogs.creation_data(ui, app, group=False, refresh=True) as (guard, _):
        version = "47.2.0"
        document = catalogs.catalog(catalogs.FORGE, [
            catalogs.release(version, "2023-09-21", game="1.20.1"),
        ])
        catalogs.serve_catalogs(ui, guard, catalogs.MINECRAFT_CATALOG, document)
        for damaged in ("loader", "parent"):
            if damaged == "loader":
                catalogs.guest(ui, guard + "printf '{' > meta/net.minecraftforge/index.json")
            else:
                catalogs.guest(ui, guard + r'''
                    test ! -L meta/net.minecraftforge && test ! -L meta/net.minecraftforge/index.json || exit 70
                    test ! -L meta/index.json && cmp -s "$guard/root.json" meta/index.json || exit 71
                    cmp -s "$guard/forge.json" meta/net.minecraftforge/index.json || exit 72
                    rm -- meta/net.minecraftforge/index.json
                    printf '{' > meta/index.json
                ''')
            ax = _picker(ui, app)
            ax.get_by_id("instance-loader-choice/" + catalogs.FORGE).click(45)
            _choose(ax, version)
            ax.get_by_id("apply-component-version", name="Install").wait_until_actionable()
            _back(ax)
            ax.get_by_id("instance-version-component/" + catalogs.FORGE).expect_absent()
            ui.stop(app, menu=False)
            catalogs.guest(ui, guard + r'''
                cmp -s "$guard/root.json" meta/index.json
                cmp -s "$guard/forge.json" meta/net.minecraftforge/index.json
            ''')
            _unchanged(ui, base)
            print(f"Picker repaired the {damaged} index without a manual refresh or installation.", flush=True)


def change_minecraft(ui, app):
    with _profile(ui, app, "change-minecraft") as base:
        check(ui, base + r"""
            printf '%s\n' 'UseLatestMinecraftVersion=true' 'OverrideJavaLocation=true' \
                'AutomaticJava=false' 'JavaPath=qa-manual-java' >> instance.cfg
        """, "Could not seed pinned Java preferences")
        for operation in ("cancel", "stale", "apply"):
            ax = _version_page(ui, app)
            check(ui, base + "cp instance.cfg before-choice.cfg", "Could not preserve the picker settings")
            _menu(ax, MC, "version", "Change Version…")
            search = ax.get_by_id("instance-version-catalog-search")
            search.fill("1.20.1")
            ax.get_by_id("instance-version-catalog-choice/1.20.1").expect_selected(60)
            _choose(ax, "1.20.2")
            button = ax.get_by_id("apply-component-version", name="Change Version")
            button.wait_until_actionable()
            if operation != "apply":
                if operation == "cancel":
                    _back(ax)
                else:
                    check(ui, base + r"""
                        test ! -L patches
                        mkdir -p patches
                        test ! -e patches/net.minecraft.json && test ! -L patches/net.minecraft.json || exit 87
                        printf '%s' '{"formatVersion":1,"uid":"net.minecraft","name":"External","version":"1.20.1"}' > external.json
                        cp external.json patches/net.minecraft.json
                    """, "Could not add the new override while the picker was open")
                    button.click()
                    ax.get_by_id("instance-version-notice", name=CHANGED).wait_until_visible(30)
                ui.stop(app, menu=False)
                _unchanged(ui, base)
                check(ui, base + "cmp -s before-choice.cfg instance.cfg",
                      "A canceled or stale choice changed the instance settings")
                if operation == "stale":
                    check(ui, base + r"""
                        test ! -L patches && test ! -L patches/net.minecraft.json || exit 88
                        cmp -s external.json patches/net.minecraft.json
                        rm -- patches/net.minecraft.json
                    """, "The rejected change replaced an external Minecraft override")
                continue
            check(ui, base + r"""
                printf '%s\n' 'ExternalSelection=preserved' >> instance.cfg
            """, "Could not edit the fixture while the picker was open")
            button.click()
            row = ax.get_by_id("instance-version-component/net.minecraft",
                               name="Minecraft, net.minecraft, 1.20.2, Enabled")
            row.wait_until_visible(120)
            row.expect_selected()
            ui.stop(app, menu=False)
        saved = base + r"""
            grep -Fxq 'UseLatestMinecraftVersion=false' instance.cfg
            grep -Fxq 'OverrideJavaLocation=true' instance.cfg
            grep -Fxq 'JavaPath=qa-manual-java' instance.cfg
            expected=1.20.2
        """
        version_fields = r"""
            grep -Fxq ExternalSelection=preserved instance.cfg
            test "$(plutil -extract qaMarker raw -o - mmc-pack.json)" = preserve
            i=0
            while uid=$(plutil -extract components.$i.uid raw -o - mmc-pack.json 2>/dev/null); do
                if [[ "$uid" == net.minecraft ]]; then break; fi
                i=$((i+1))
            done
            test "$uid" = net.minecraft
            test "$(plutil -extract components.$i.version raw -o - mmc-pack.json)" = "$expected"
            test "$(plutil -extract components.$i.important raw -o - mmc-pack.json)" = true
        """
        check(ui, saved + version_fields, "Minecraft did not change or the manual Java preference was reset")
        ax = _version_page(ui, app)
        _option(ax, MC, "Minecraft", "1.20.2")
        _menu(ax, MC, "version", "Change Version…")
        ax.get_by_id("instance-version-catalog-search").fill("1.20.2")
        ax.get_by_id("instance-version-catalog-choice/1.20.2").expect_selected(60)
        _back(ax)
        ui.stop(app, menu=False)
        check(ui, saved + version_fields, "The Minecraft choice did not survive restart")

        from ..launcher_settings.service_settings import isolated_settings, seed
        with isolated_settings(ui, app, ("AutomaticJavaSwitch",)) as commands:
            seed(ui, commands, "AutomaticJavaSwitch=TRUE\n")
            check(ui, base + r"""
                sed -Ei '' '/^(AutomaticJava|JavaPath|UseLatestMinecraftVersion|OverrideJavaLocation)=/d' instance.cfg
                printf '%s\n' 'UseLatestMinecraftVersion=True' 'OverrideJavaLocation=TRUE' \
                    'AutomaticJava=True' 'JavaPath=qa-previous-java' >> instance.cfg
            """, "Could not prepare the automatic Java override")
            ax = _version_page(ui, app)
            _menu(ax, MC, "version", "Change Version…")
            _choose(ax, "1.20.1")
            ax.get_by_id("apply-component-version", name="Change Version").click()
            row = ax.get_by_id("instance-version-component/net.minecraft",
                               name="Minecraft, net.minecraft, 1.20.1, Enabled")
            row.wait_until_visible(120)
            row.expect_selected()
            ui.stop(app, menu=False)
            reset = base + r"""
                grep -Fxq UseLatestMinecraftVersion=false instance.cfg
                grep -Fxq OverrideJavaLocation=false instance.cfg
                grep -Fxq JavaPath= instance.cfg
                expected=1.20.1
            """ + version_fields
            check(ui, reset, "The automatic Java override survived a Minecraft version change")
            ax = _version_page(ui, app)
            _option(ax, MC, "Minecraft", "1.20.1")
            ui.stop(app, menu=False)
            check(ui, reset, "The previous automatic Java selection returned on restart")


def dependency_recovery(ui, app):
    with _profile(ui, app, "dependency-recovery", extra=True) as base:
        check(ui, base + r"""
            printf '%s\n' UseLatestMinecraftVersion=true OverrideJavaLocation=true \
                AutomaticJava=false JavaPath=qa-manual-java >> instance.cfg
            plutil -insert components.3 -json '{"uid":"org.lwjgl3","version":"3.3.2","cachedName":"LWJGL","dependencyOnly":true}' mmc-pack.json
            plutil -convert json mmc-pack.json
            plutil -insert requires -json '[{"uid":"qa.alder","equals":"9.0"}]' patches/qa.birch.json
            plutil -convert json patches/qa.birch.json
            cp patches/qa.birch.json before-conflict
            cp patches/qa.alder.json before-first
            cp mmc-pack.json before-profile
        """, "Could not set up a manual runtime and a conflicting local requirement")

        def choose(*, snapshot=False):
            ax = _version_page(ui, app)
            if snapshot:
                check(ui, base + "cp instance.cfg before-settings", "Could not preserve the initialized Java settings")
            _option(ax, MC, "Minecraft", "1.20.1")
            _option(ax, "org.lwjgl3", "LWJGL", "3.3.2")
            _menu(ax, MC, "version", "Change Version…")
            row, _ = _choose(ax, "1.20.2")
            ax.get_by_id("apply-component-version", name="Change Version").click()
            return ax, row

        ax, row = choose(snapshot=True)
        error = "Could not change the version. qa.birch requires qa.alder 9.0."
        ax.get_by_id("instance-version-notice", name=error).wait_until_visible(120)
        row.expect_selected()
        ax.get_by_id("apply-component-version", name="Change Version").wait_until_actionable()
        ui.stop(app, menu=False)
        check(ui, base + r"""
            cmp -s before-profile mmc-pack.json
            cmp -s before-settings instance.cfg
            cmp -s before-first patches/qa.alder.json
            cmp -s before-conflict patches/qa.birch.json
            test ! -e .minecraft/logs/latest.log
            cp sibling-before patches/qa.birch.json
        """, "A rejected version change altered the profile, Java settings or local patches")
        ax, _ = choose()
        ax.get_by_id("instance-version-component/net.minecraft",
                     name="Minecraft, net.minecraft, 1.20.2, Enabled").wait_until_visible(150)
        ax.get_by_id("instance-version-notice").expect_absent()
        ui.stop(app, menu=False)
        check(ui, base + r"""
            grep -Fxq UseLatestMinecraftVersion=false instance.cfg
            grep -Fxq OverrideJavaLocation=true instance.cfg
            grep -Fxq AutomaticJava=false instance.cfg
            grep -Fxq JavaPath=qa-manual-java instance.cfg
            cmp -s sibling-before patches/qa.birch.json
            cmp -s before-first patches/qa.alder.json
            test "$(plutil -extract qaMarker raw -o - mmc-pack.json)" = preserve
            osascript -l JavaScript -e '
                ObjC.import("Foundation")
                function run(args) {
                    const rows = JSON.parse(ObjC.unwrap($.NSString.stringWithContentsOfFileEncodingError(
                        args[0], $.NSUTF8StringEncoding, null))).components
                    const minecraft = rows.filter(row => row.uid === "net.minecraft")
                    const runtime = rows.filter(row => row.uid === "org.lwjgl3")
                    if (minecraft.length !== 1 || runtime.length !== 1) throw Error("Missing or duplicate component")
                    const mc = minecraft[0], lib = runtime[0]
                    const req = mc.cachedRequires.find(entry => entry.uid === lib.uid)
                    if (mc.version !== "1.20.2" || mc.cachedVersion !== mc.version) throw Error("Wrong Minecraft")
                    if (!lib.dependencyOnly || !lib.version || !req ||
                        lib.version !== (req.equals || req.suggests) ||
                        lib.cachedVersion !== lib.version) throw Error("Wrong runtime")
                }
            ' "$PWD/mmc-pack.json"
            cp mmc-pack.json after-retry
        """, "The repaired change left a stale runtime, damaged a sibling or lost the manual Java path")
        ax = _version_page(ui, app)
        _option(ax, MC, "Minecraft", "1.20.2")
        _option(ax, SECOND, "Birch", "2.0")
        ui.stop(app, menu=False)
        check(ui, base + "cmp -s after-retry mmc-pack.json", "The replacement version changed on restart")


def saved_duplicates(ui, app):
    from ..accounts.instance_profile import select_instance

    with _profile(ui, app, "saved-duplicates", extra=True, first_disabled=True) as base:
        check(ui, base + r"""
            plutil -insert components.3 -json '{"uid":"net.minecraft","version":"1.2.5","important":true}' mmc-pack.json
            plutil -insert components.4 -json '{"uid":"qa.alder","version":"9.0","disabled":false}' mmc-pack.json
            plutil -convert json mmc-pack.json
            cp mmc-pack.json before-duplicates
        """, "Could not prepare a saved profile with repeated component identifiers")
        ax = select_instance(ui, app)
        # Only the first Minecraft version supports the demo action.
        ui.key("meta-alt-o")
        ax.get_by_id("launch-demo-dialog", name="Launch Demo").wait_until_visible()
        ax.get_by_id("launch-demo-submit").expect_disabled()
        ax.get_by_id("launch-demo-cancel", name="Cancel").click()
        ax.get_by_id("launch-demo-dialog").expect_absent()
        ax.get_by_id("sidebar-overview").click()
        ax.get_by_id("editor-nav-Version", name="Version").click()
        ax.get_by_id("instance-version-reload", name="Refresh").wait_until_actionable(45)
        _option(ax, MC, "Minecraft", "1.20.1")
        _option(ax, FIRST, "Alder", "1.0", enabled=False)
        _menu(ax, MC, "version", "Change Version…")
        _choose(ax, "1.20.2")
        _back(ax)
        _option(ax, MC, "Minecraft", "1.20.1")
        ui.stop(app, menu=False)
        check(ui, base + "cmp -s before-duplicates mmc-pack.json && test ! -e .minecraft/logs/latest.log",
              "Canceling the demo prompt or a version change rewrote the profile or launched the game")

        ax = _version_page(ui, app)
        _option(ax, FIRST, "Alder", "1.0", enabled=False)
        check(ui, base + r"""
            plutil -insert components.4.cachedRequires -json '{}' mmc-pack.json
            plutil -convert json mmc-pack.json
            cp mmc-pack.json invalid-duplicate
        """, "Could not prepare a malformed later occurrence")
        ax.get_by_id("instance-version-reload", name="Refresh").click()
        ax.get_by_id("instance-version-reload-status",
                     name="Could not reload the instance’s component profile.").wait_until_visible()
        ax.get_by_id("instance-version-component/" + FIRST,
                     name="Alder, qa.alder, 1.0, Disabled").wait_until_visible()
        ui.stop(app, menu=False)
        check(ui, base + r"""
            cmp -s invalid-duplicate mmc-pack.json
            cp before-duplicates mmc-pack.json
        """, "Reloading a malformed duplicate changed the saved profile")

        ax = _version_page(ui, app)
        _menu(ax, FIRST, "enable", "Enable")
        _option(ax, FIRST, "Alder", "1.0")
        ui.stop(app, menu=False)
        check(ui, base + r"""
            test "$(plutil -extract qaMarker raw -o - mmc-pack.json)" = preserve
            test "$(plutil -extract components.0.uid raw -o - mmc-pack.json)" = net.minecraft
            test "$(plutil -extract components.0.version raw -o - mmc-pack.json)" = 1.20.1
            test "$(plutil -extract components.1.uid raw -o - mmc-pack.json)" = qa.alder
            test "$(plutil -extract components.1.version raw -o - mmc-pack.json)" = 1.0
            test "$(plutil -extract components.2.uid raw -o - mmc-pack.json)" = qa.birch
            if plutil -extract components.1.disabled raw -o - mmc-pack.json >/dev/null 2>&1; then exit 81; fi
            if plutil -extract components.3 json -o - mmc-pack.json >/dev/null 2>&1; then exit 82; fi
            cmp -s sibling-before patches/qa.birch.json
            cp mmc-pack.json after-edit
        """, "A successful edit did not retain the first occurrence of each component in order")
        ax = _version_page(ui, app)
        _option(ax, MC, "Minecraft", "1.20.1")
        _option(ax, FIRST, "Alder", "1.0")
        _option(ax, SECOND, "Birch", "2.0")
        ui.stop(app, menu=False)
        check(ui, base + "cmp -s after-edit mmc-pack.json", "The edited profile changed on restart")


def change_with_disabled_loader(ui, app):
    """Change Minecraft after disabling Forge, then resolve and download the new profile."""
    uid = "net.minecraftforge"
    with _profile(ui, app, "change-with-loader", extra=True, forge=True) as base:
        ax = _version_page(ui, app)
        _option(ax, uid, "Forge", "47.2.0")
        _menu(ax, uid, "disable", "Disable")
        _option(ax, uid, "Forge", "47.2.0", enabled=False)
        _menu(ax, MC, "version", "Change Version…")
        _choose(ax, "1.20.2")
        ax.get_by_id("apply-component-version", name="Change Version").click()
        ax.get_by_id("instance-version-component/net.minecraft",
                     name="Minecraft, net.minecraft, 1.20.2, Enabled").wait_until_visible(150)
        saved = base + r"""
            test "$(plutil -extract qaMarker raw -o - mmc-pack.json)" = preserve
            cmp -s sibling-before patches/qa.birch.json
            test ! -e .minecraft/logs/latest.log
            osascript -l JavaScript -e '
                ObjC.import("Foundation")
                function run(args) {
                    const text = ObjC.unwrap($.NSString.stringWithContentsOfFileEncodingError(
                        args[0], $.NSUTF8StringEncoding, null))
                    const rows = JSON.parse(text).components
                    const mc = rows.filter(item => item.uid === "net.minecraft")
                    const forge = rows.filter(item => item.uid === "net.minecraftforge")
                    if (mc.length !== 1 || mc[0].version !== "1.20.2" || !mc[0].important) return ""
                    if (forge.length !== 1 || forge[0].disabled !== true) return ""
                    const next = forge[0]
                    if (!next.cachedRequires.some(req => req.uid === "net.minecraft" && req.equals === "1.20.2")) return ""
                    if (next.cachedVersion !== next.version || !/^48\.[0-9.]+$/.test(next.version)) return ""
                    return next.version
                }
            ' "$PWD/mmc-pack.json"
        """
        version = ui.shell(saved)
        if not version:
            raise AssertionError("Disabling Forge left a stale or missing dependency after changing Minecraft")
        _option(ax, uid, "Forge", version, enabled=False)
        ax.get_by_id("instance-version-reload", name="Refresh").click(45)
        ax.get_by_id("instance-version-reload-status", name="Components reloaded.").wait_until_visible(120)
        ax.get_by_id("instance-version-download", name="Download").click(45)
        ax.get_by_id("instance-version-download-status", name="Minecraft files downloaded.").wait_until_visible(360)
        ui.stop(app, menu=False)
        check(ui, base + 'test -s ../../libraries/com/mojang/minecraft/1.20.2/minecraft-1.20.2-client.jar',
              "The new Minecraft client was missing after Download All")
        ax = _version_page(ui, app)
        _option(ax, MC, "Minecraft", "1.20.2")
        _option(ax, uid, "Forge", version, enabled=False)
        _option(ax, SECOND, "Birch", "2.0")
        ui.stop(app, menu=False)
        if ui.shell(saved) != version:
            raise AssertionError("Restart changed the compatible disabled loader or a sibling patch")
