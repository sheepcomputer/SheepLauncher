# SPDX-License-Identifier: GPL-3.0-only
"""Launch a reviewed loader pair using a disposable, locally served version catalog."""
from contextlib import contextmanager
import json
import shlex
import time

from ax import AXError

from ..accounts.instance_profile import select_instance
from ..instance_management import creation_flow as catalogs, shortcut_game as game
from ..instance_management.copy import fixture
from ..instance_management.creation_flow import FABRIC, FORGE, MINECRAFT, catalog, guest, identified, release
from ..launching import expect_console_diagnostic, expect_quiet_abort


def documents(prefix, asset_index):
    old = "1.20.1-" + prefix
    new = "1.21.1-" + prefix
    game_data = {
        "compatibleJavaMajors": [17], "mainClass": "qa.Unused", "assetIndex": asset_index,
        "mainJar": {"name": "qa:client:1", "MMC-hint": "local"},
    }
    rows = []
    for uid, name, version, day, extra in (
        (MINECRAFT, "Minecraft", old, "2024-06-01", game_data),
        (MINECRAFT, "Minecraft", new, "2024-08-01", game_data),
        (FABRIC, "Fabric Loader", "0.16.0-" + prefix, "2024-05-01", {"+jvmArgs": ["-Dqa.fabric=enabled"]}),
        (FORGE, "Forge", "47.3.0-" + prefix, "2024-06-02", {"requires": [{"uid": MINECRAFT, "equals": old}]}),
        (FORGE, "Forge", "52.0.0-" + prefix, "2024-08-02", {"requires": [{"uid": MINECRAFT, "equals": new}]}),
    ):
        row = dict(release(version, day, recommended=True), formatVersion=1, uid=uid, name=name, **extra)
        if uid == FORGE:
            row["conflicts"] = [{"uid": FABRIC}]
            row["+jvmArgs"] = ["-Dqa.forge=" + version]
        rows.append(row)
    # The only recommendation is for the old game. For the new game a
    # compatible release outranks a newer snapshot.
    upgrade = rows[-1]
    upgrade["recommended"] = False
    snapshot = "52.1.0-" + prefix
    rows.append(dict(upgrade, version=snapshot, type="snapshot", releaseTime="2024-09-02T00:00:00Z",
                     **{"+jvmArgs": ["-Dqa.forge=" + snapshot]}))
    return rows


@contextmanager
def metadata(ui, app, base, rows):
    setup, cleanup = [], []
    for row in rows:
        uid, version = row["uid"], row["version"]
        file = f"meta/{uid}/{version}.json"
        original = f'"$guard/{version}.json"'
        setup += [
            f"printf '%s\\n' {shlex.quote(json.dumps(row))} > {original}",
            f"test ! -e {file} && test ! -L {file} || exit 81",
            f"ln {original} {file}",
        ]
        cleanup.append(f"""
            if test -e {file} || test -L {file}; then
                test ! -L {file} && test {file} -ef {original} || exit 82
                unlink {file}
            fi
        """)
    try:
        guest(ui, base + "\n".join(setup))
        yield
    finally:
        catalogs.stop_before_restore(ui, app)
        guest(ui, base + 'if pgrep -x SheepLauncher >/dev/null; then exit 83; fi\n' +
              "\n".join(cleanup), cleanup=True)


def prepare(ui, root, old, fabric):
    profile = {"formatVersion": 1, "components": [
        {"uid": MINECRAFT, "version": old, "important": True},
        {"uid": FABRIC, "version": fabric, "cachedName": "Fabric Loader"},
    ]}
    guest(ui, root + f"""
        test -f "WoolSource/$tag" && test ! -L WoolSource || exit 84
        cd WoolSource
        printf '%s\\n' {shlex.quote(json.dumps(profile))} > mmc-pack.json
    """ + r'''
        mkdir libraries
        printf 'fixture' > libraries/client-1.jar
        printf '%s\n' OverrideConsole=true ShowConsole=false ShowConsoleOnError=false \
            OverrideCommands=true "WrapperCommand=/bin/sh qa-wrapper.sh $tag" >> instance.cfg
        cat > .minecraft/qa-wrapper.sh <<'SCRIPT'
set -eu
test -f "../$1"
printf '%s\n' "$1" >> qa-attempted
shift
java=$1
test "$java" -ef "$HOME/SheepQA/runtime/java17/bin/java"
shift
fabric= forge=
for arg do
    case "$arg" in
        -Dqa.fabric=enabled) fabric=enabled ;;
        -Dqa.forge=*) forge=$arg ;;
    esac
done
test "$fabric" = enabled && test -n "$forge" || exit 1
# The guest runs only the trusted checker. Do not forward game arguments or read stdin.
"$java" -jar "$HOME/SheepQA/runtime/SheepLauncher.app/Contents/Resources/jars/JavaCheck.jar" </dev/null |
    grep -E '^java.version=17([.+-]|$)' >/dev/null
printf '%s\n' "$forge" > qa-marker.next
mv qa-marker.next qa-checked
SCRIPT
    ''')


def verify_warning(ax, expected):
    details = "instance-version-component-problems"
    row = ax.get_by_id(f"instance-version-component/{FORGE}", name=f"Forge, {FORGE}, {expected}, Enabled")
    row.click(45)
    row.expect_selected()
    identified(ax.get_by_id(details, name="Issues with Forge"), "AXGroup")
    warning = "Warning: Forge and Fabric Loader may not work together. Enable only one at a time."
    identified(ax.within(details).get_by_id("instance-version-component-problem/0", name=warning), "AXStaticText")
    ax.within(details).get_by_id("instance-version-component-problem/1").expect_absent()
    ax.get_by_id(f"instance-version-component/{FABRIC}").click()
    ax.get_by_id(details).expect_absent()


def review(ui, app, current):
    ax = select_instance(ui, app)
    ax.get_by_id("sidebar-overview").click()
    ax.get_by_id("editor-nav-Version", name="Version").click()
    ax.get_by_id("install-component-loader").click()
    ax.get_by_id(f"instance-loader-choice/{FORGE}").click()
    ax.get_by_id("apply-component-version", name="Install").click(45)
    prompt = ax.within("instance-loader-conflicts")
    keep = prompt.get_by_id(f"instance-loader-conflict/{FABRIC}/keep")
    identified(keep, "AXButton", press=True).click()
    verify_warning(ax, current)
    ui.stop(app, menu=False)


def check_profile(ui, root, expected):
    checks = []
    checks.append(f'if plutil -extract components.{len(expected)} xml1 -o - "$file" >/dev/null 2>&1; then exit 88; fi')
    for index, row in enumerate(expected):
        for key in ("uid", "version"):
            checks.append(f'test "$(plutil -extract components.{index}.{key} raw -o - "$file")" = {row[key]}')
        checks.append(f'test "$(plutil -extract components.{index}.disabled raw -o - "$file" 2>/dev/null || true)" != true')
    guest(ui, root + 'file=WoolSource/mmc-pack.json\n' + "\n".join(checks) + r'''
        test "$(plutil -extract components.2.cachedConflicts.0.uid raw -o - "$file")" = net.fabricmc.fabric-loader
        test ! -e WoolSource/.minecraft/logs/latest.log
    ''')


def wait_for_loader(ui, base, root):
    deadline = time.monotonic() + 120
    while guest(ui, base + 'if test -f "$guard/waiting"; then echo ready; fi') != "ready":
        state = game.rate_limit(ui, root)
        if state == "terminal" or state.startswith("failed-") or time.monotonic() >= deadline:
            if state == "waiting":
                ui.qa_rate_limited = True
            raise RuntimeError("Loader request did not reach the held response, state " + state)
        time.sleep(.5)


def verify_cancel_message(ax):
    from ..launcher_settings.console_settings import search_console

    ax.get_by_id("sidebar-launch", name="Launch").wait_until_actionable(60)
    expect_quiet_abort(ax)
    ax.get_by_id("sidebar-overview", name="Edit Instance").click()
    ax.get_by_id("editor-nav-Console", name="Console").click()
    ax.get_by_id("console-copy").wait_until_actionable(20)
    query = "[Launcher] Aborted"
    try:
        # An arriving line can clear a miss. Repeat only Find, still requiring one hit.
        search_console(ax, query, True)
    except AXError as error:
        if error.reason != "missing":
            raise
        ax.get_by_id("console-search").run("value", value=query)
        # Report only fixed search states. Do not read or copy console contents.
        for label in ("No matching log lines.", "Match 1 of 2", "Match 2 of 2"):
            try:
                ax.get_by_id("console-search-status", name=label).wait_until_visible(0)
            except AXError as probe:
                if probe.reason != "missing":
                    raise
            else:
                raise AssertionError("Expected one cancellation diagnostic. " + label) from None
        raise


def change_while_resolving(ui, root, case, old):
    change = (f"""
        test ! -L patches
        mkdir -p patches
        test ! -e patches/net.minecraft.json && test ! -L patches/net.minecraft.json || exit 1
        printf '%s\\n' {shlex.quote(json.dumps(old))} > external.json
        cp external.json patches/net.minecraft.json
        stat -f '%d:%i' patches/net.minecraft.json > external-id
    """ if case == "override" else r"""
        cp -p mmc-pack.json replacement.json
        ! test replacement.json -ef mmc-pack.json || exit 86
        stat -f '%d:%i' replacement.json > external-id
        mv replacement.json mmc-pack.json
    """)
    guest(ui, root + r"""
        test -f "WoolSource/$tag" && test ! -L WoolSource || exit 85
        cd WoolSource
        test -f mmc-pack.json && test ! -L mmc-pack.json || exit 1
        cmp -s initial.json mmc-pack.json
    """ + change)


def exercise(ui, app, *, case="upgrade"):
    from ..launching.runtime_arguments import empty_asset_index

    with (catalogs.fixture(ui, app, refresh=True) as (base, prefix),
          fixture(ui, app, "shortcut_game") as root, empty_asset_index(ui, app, root) as index):
        rows = documents(prefix, index)
        old, new, fabric, current, upgrade, snapshot = rows
        with metadata(ui, app, base, rows):
            prepare(ui, root, old["version"], fabric["version"])
            for row in (old, current, fabric):
                uid = row["uid"]
                guest(ui, base + f"printf '%s\\n' {shlex.quote(catalog(uid, [row]))} > meta/{uid}/index.json")
            review(ui, app, current["version"])
            previous = (old, fabric, current)
            check_profile(ui, root, previous)
            repair = case == "repair"
            successful = case in {"upgrade", "repair"}
            latest = "false" if repair else "true"
            guest(ui, root + rf'''
                cp WoolSource/mmc-pack.json WoolSource/initial.json
                printf '%s\n' UseLatestMinecraftVersion={latest} UseLatestMinecraftVersionType=release >> WoolSource/instance.cfg
            ''')
            choices = [current] if case == "unavailable" else [current, snapshot, upgrade]
            catalogs.serve_catalogs(ui, base, catalog(MINECRAFT, [old, new]), catalog(FORGE, choices))
            if not repair:
                guest(ui, base + "touch -t 202001010000 meta/net.minecraft/index.json meta/net.minecraftforge/index.json")
            ax = select_instance(ui, app)
            game.mark_launch(ui, root)
            if repair:
                guest(ui, base + r'''
                    test -f "$guard/minecraft.json" && test -f "$guard/override" || exit 88
                    test -f meta/net.minecraft/index.json && test ! -L meta/net.minecraft/index.json || exit 89
                    cp -p meta/net.minecraftforge/index.json "$guard/before-forge"
                    printf '{' > "$guard/damaged"
                    cp "$guard/damaged" "$guard/damaged-next"
                    mv "$guard/damaged-next" meta/net.minecraft/index.json
                    cmp -s "$guard/damaged" meta/net.minecraft/index.json
                ''')
            held = case in {"replaced", "override", "cancel"}
            if held:
                guest(ui, base + r"""
                    cp -p meta/net.minecraftforge/index.json "$guard/before-forge"
                    touch "$guard/hold"
                """)
            try:
                ax.get_by_id("sidebar-launch", name="Launch").click()
                if held:
                    wait_for_loader(ui, base, root)
                    if case == "cancel":
                        cancel = ax.get_by_id("cancel-launch", name="Cancel Launch")
                        identified(cancel, "AXButton", press=True).click()
                        ax.get_by_id("sidebar-launch", name="Launch").wait_until_actionable(45)
                        cancel.expect_absent()
                        expect_quiet_abort(ax)
                    else:
                        change_while_resolving(ui, root, case, old)
            finally:
                if held:
                    guest(ui, base + 'unlink "$guard/hold"', cleanup=True)
            marker = "WoolSource/.minecraft/qa-checked"
            if case == "cancel":
                verify_cancel_message(ax)
                expected = previous
            elif not successful:
                deadline = time.monotonic() + 120
                while True:
                    state = game.rate_limit(ui, root)
                    if state == "failed-components":
                        break
                    if state == "terminal" or state.startswith("failed-") or time.monotonic() >= deadline:
                        if state == "waiting":
                            ui.qa_rate_limited = True
                        raise RuntimeError("The blocked upgrade check stopped at " + state)
                    time.sleep(.5)
                message = ("The component profile changed while reloading. Reload Components to try again."
                           if held else
                           f"No compatible version of {FORGE} found for Minecraft {new['version']}.")
                expect_console_diagnostic(ax, message)
                expected = previous
            else:
                game.wait_for(ui, root + f"log={marker}\n", "test -s \"$log\"",
                              "The selected pair never reached the Java checker", 120, starting=True)
                expected = previous if repair else (new, fabric, upgrade)
            ui.stop(app, menu=False)
            forge_index = "before-forge" if case in {"cancel", "repair"} else "forge.json"
            guest(ui, base + 'cmp -s "$guard/minecraft.json" meta/net.minecraft/index.json\n'
                            f'cmp -s "$guard/{forge_index}" meta/net.minecraftforge/index.json')
            check_profile(ui, root, expected)
            ax = select_instance(ui, app)
            ax.get_by_id("sidebar-overview").click()
            ax.get_by_id("editor-nav-Version", name="Version").click()
            verify_warning(ax, expected[2]["version"])
            ui.stop(app, menu=False)
            check_profile(ui, root, expected)
            if not successful:
                guest(ui, root + f"""
                    test ! -e WoolSource/.minecraft/qa-attempted
                    test ! -e {marker}
                    cmp -s WoolSource/initial.json WoolSource/mmc-pack.json
                """)
                if case == "cancel":
                    guest(ui, base + 'cmp -s "$guard/before-forge" meta/net.minecraftforge/index.json')
                elif held:
                    target = "patches/net.minecraft.json" if case == "override" else "mmc-pack.json"
                    guest(ui, root + f"target={target}\n" + r"""
                        cd WoolSource
                        test ! -L "$target"
                        if test "$target" != mmc-pack.json; then cmp -s external.json "$target"; fi
                        stat -f '%d:%i' "$target" | cmp -s external-id -
                        ! find . -name '.sheep-document-*' | grep -q . || exit 87
                    """)
            else:
                guest(ui, root + f"""
                    printf '%s\\n' "$tag" | cmp -s - WoolSource/.minecraft/qa-attempted
                    printf '%s\\n' -Dqa.forge={expected[2]['version']} | cmp -s - {marker}
                """)
                if repair:
                    guest(ui, root + r'''
                        cmp -s WoolSource/initial.json WoolSource/mmc-pack.json
                        grep -Fqx UseLatestMinecraftVersion=false WoolSource/instance.cfg
                    ''')
                    guest(ui, base + 'cmp -s "$guard/minecraft.json" meta/net.minecraft/index.json')
        print({
            "upgrade": "Loader review, latest compatible release, Java handoff and restart verified",
            "repair": "Online launch repaired the index and kept the selected versions through Java handoff and restart",
            "unavailable": "An unsupported upgrade kept the original component list through restart",
            "replaced": "An identical external profile replacement survived a held upgrade and restart",
            "override": "An added Minecraft override survived a held upgrade and restart",
            "cancel": "Cancel Launch preserved the old profile and loader catalog through restart",
        }[case], flush=True)
