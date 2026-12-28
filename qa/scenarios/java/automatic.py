# SPDX-License-Identifier: GPL-3.0-only
"""Verify automatic Java selection without starting Minecraft or executing game code."""

from contextlib import contextmanager
import time

from ax import AXError

from .global_installation import SWITCHES, isolated_installation, persisted, preferences
from .instance_detect import guest_check
from .pins import save
from ..accounts.instance_profile import select_instance
from ..instance_management import shortcut_game
from ..instance_management.copy import fixture
from ..launcher_settings.console_settings import search_console
from ..launching import expect_console_diagnostic
from ..modpacks.archives import action, checked, single_pane

# The Mojang recommendation for Minecraft 1.20.1 is the Java 17 gamma runtime.
RUNTIME = "java-runtime-gamma"
UPDATE = "AutomaticJavaUpdate"
DOWNLOAD = "AutomaticJavaDownload"
STALE = "0" * 40
FAILURE = "Pre-Launch command failed with code 72."


@contextmanager
def _fixture(ui, app, *, download):
    enabled = str(download).lower()
    with single_pane(ui, app), fixture(ui, app, "shortcut_game", unique=True) as root:
        with isolated_installation(
            ui, app, AutomaticJavaSwitch="true", AutomaticJavaDownload=enabled,
            AutomaticJavaUpdate=enabled, IgnoreJavaWizard="true",
        ) as (settings, _):
            base = settings + root + r'''
                test ! -L WoolSource && test -f "WoolSource/$tag" || exit 61
                test ! -L "$guard" && test -f "$guard/saved" || exit 62
                test ! -L ../../.guest-only && test ! -L WoolSource/.minecraft || exit 62
                cd ..
                instance=instances/WoolSource
                local_cfg="$instance/instance.cfg"
                game="$instance/.minecraft"
                java="$instance/managed-$tag"
                target="$java/java-runtime-gamma"
                exe="$target/bin/java"
                jar="$HOME/SheepQA/runtime/SheepLauncher.app/Contents/MacOS/jars/JavaCheck.jar"
                trusted="$HOME/SheepQA/runtime/java17/bin/java"
                test -f "$local_cfg" && test ! -L "$local_cfg" && test -f "$jar" && test -x "$trusted" || exit 63
                extra='^(JavaDir|JavaDirBookmark|AutomaticJavaHashes|AutomaticJavaHashFolders|PinnedJavaPaths)='
                selection='^(OverrideJavaLocation|JavaPath|AutomaticJava)='
                set -o pipefail
            '''
            guest_check(ui, base + r'''
                test ! -e "$java" && test ! -L "$java" || exit 64
                if grep -q '^MetaURLOverride=.' "$cfg"; then exit 79; fi
                mkdir "$java"
                touch "$java/$tag"
                sed -En "/$extra/p" "$cfg" > "$guard/java-extra"
            ''')
            try:
                guest_check(ui, base + r'''
                    sed -Ei '' "/$extra/d" "$cfg"
                    printf 'JavaDir=%s\nPinnedJavaPaths={}\n' "$java" > "$guard/java-settings"
                    sed -i '' "1r $guard/java-settings" "$cfg"
                    sed -Ei '' "/$selection/d" "$local_cfg"
                    printf 'uuid=%s\n' "${tag#copy-check-}" >> "$local_cfg"
                    printf '%s\n' 'OverrideCommands=true' 'PreLaunchCommand=/bin/sh qa-check.sh' \
                        'WrapperCommand=/bin/sh qa-refuse.sh' 'OverrideConsole=true' \
                        'ShowConsole=false' 'ShowConsoleOnError=false' >> "$local_cfg"
                    mkdir "$instance/patches"
                    cat > "$instance/patches/net.minecraft.json" <<'PATCH'
{"formatVersion":1,"uid":"net.minecraft","name":"Minecraft","version":"1.20.1","compatibleJavaMajors":[17],"compatibleJavaName":"java-runtime-gamma"}
PATCH
                    cat > "$game/qa-check.sh" <<'CHECK'
#!/bin/sh
set -eu
test "$INST_ID" = WoolSource && test -f "$INST_DIR/qa-owner" || exit 73
touch qa-prelaunch-start
expected=$(cat qa-expected)
case "$expected" in /*) ;; *) expected="$INST_DIR/$expected";; esac
if ! test -x "$INST_JAVA"; then touch qa-unusable; exit 74; fi
if ! test "$INST_JAVA" = "$expected"; then touch qa-different; exit 74; fi
touch qa-checked
exit 72
CHECK
                    cat > "$game/qa-refuse.sh" <<'REFUSE'
#!/bin/sh
touch qa-wrapper-reached
exit 75
REFUSE
                    touch "$instance/qa-owner"
                    ln -s "$trusted" "$instance/qa-first"
                    ln -s "$trusted" "$instance/qa-second"
                    test ! -e "$game/logs/latest.log"
                ''')
                yield base
            finally:
                if ui.process and ui.process.poll() is None:
                    ui.stop(app, menu=False)
                guest_check(ui, base + r'''
                    test -f "$guard/java-extra" && test ! -L "$guard/java-extra" || exit 65
                    sed -Ei '' "/$extra/d" "$cfg"
                    sed -i '' "1r $guard/java-extra" "$cfg"
                    sed -En "/$extra/p" "$cfg" | cmp -s - "$guard/java-extra"
                    rm -f "$guard/java-extra" "$guard/java-settings" "$guard/selection" \
                        "$guard/hash" "$guard/identity" "$guard/stale" "$guard/marker"
                ''')


def wait_before_launch(ui):
    # Each cold launcher validates the saved session with the account service.
    pause = getattr(ui, "next_java_launch", 0) - time.monotonic()
    if pause > 0:
        print(f"Spacing Java launch checks by another {pause:.0f} seconds.", flush=True)
        time.sleep(pause)


def open_for_launch(ui, app):
    wait_before_launch(ui)
    return select_instance(ui, app)


def start_launch(ui, ax, base):
    button = action(ax, "sidebar-launch", "Launch").wait_until_actionable()
    if min(button.frame()[2:]) <= 0:
        raise AssertionError("The synthetic instance had no visible launch action")
    shortcut_game.mark_launch(ui, base + "cd instances\n")
    ui.next_java_launch = time.monotonic() + 90
    button.click()
    return button


def launch_phase(ui, base):
    phase = shortcut_game.rate_limit(ui, base + "cd instances\n")
    if phase == "terminal":
        raise RuntimeError("The launcher reported a terminal service rate limit.")
    if phase.startswith("failed-account"):
        raise RuntimeError(f"The saved account could not be verified ({phase}).")
    return phase


def launch_to_marker(ui, ax, base, marker, *, timeout, directory="game"):
    button = start_launch(ui, ax, base)
    deadline = time.monotonic() + timeout
    while True:
        phase = launch_phase(ui, base)
        if guest_check(ui, base + f'if test -f "${{{directory}}}/{marker}"; then echo ready; fi') == "ready":
            break
        if phase.startswith("failed-") or time.monotonic() >= deadline:
            if phase == "waiting":
                ui.qa_rate_limited = True
            markers = guest_check(ui, base + """
                for mark in qa-preload qa-prelaunch-start qa-unusable qa-different qa-checked; do
                    if test -f "$game/$mark"; then echo "$mark"; fi
                done
                if test -x "$exe"; then echo installed; fi
                if test -f "$target/.sheep-installed"; then echo managed; fi
                for pending in "$java"/.sheep-java-*; do
                    if test -d "$pending"; then echo staging; break; fi
                done
            """)
            try:
                button.wait_until_actionable(3)
                state = "actionable"
            except AXError as error:
                state = error.reason
            prompts = []
            for prompt in ("launch-recovery-cancel", "launch-account-cancel", "launch-offline-cancel",
                           "launcher-error-close", "launch-download-failure-close", "launch-memory-cancel"):
                try:
                    ax.get_by_id(prompt).wait_until_visible(0)
                    prompts.append(prompt)
                except AXError as error:
                    if error.reason != "missing":
                        prompts.append(error.reason)
                        break
            reason = (f"Expected Java marker missing ({phase or 'before launch'}, {markers.split()}, "
                      f"Launch {state}, prompts {prompts}).")
            if phase.startswith("failed-"):
                raise AssertionError(reason)
            raise TimeoutError(reason)
        time.sleep(1)


def _launch(ui, app, base, expected, *, explicit=False):
    guest_check(ui, base + f'''
        test ! -L "$java" && test -f "$java/$tag" && test ! -L "$game/qa-expected" || exit 66
        test ! -e "$game/qa-wrapper-reached" && test ! -e "$game/logs/latest.log" || exit 67
        rm -f "$game/qa-checked" "$game/qa-prelaunch-start" "$game/qa-different" "$game/qa-unusable"
        printf '%s\\n' "{expected}" > "$game/qa-expected"
        sed -En "/$selection/p" "$local_cfg" > "$guard/selection"
    ''')
    ax = open_for_launch(ui, app)
    launch_to_marker(ui, ax, base, "qa-checked", timeout=240)
    expect_console_diagnostic(ax, FAILURE)
    ui.stop(app, menu=False)
    guest_check(ui, base + r'''
        test -f "$game/qa-checked" && test ! -e "$game/qa-wrapper-reached" || exit 68
        test ! -e "$game/logs/latest.log" && test ! -e "$game/crash-reports" || exit 69
        sed -En "/$selection/p" "$local_cfg" | cmp -s - "$guard/selection"
        grep -Fxq "JavaDir=$java" "$cfg"
        grep -Fxq 'AutomaticJavaSwitch=true' "$cfg"
        grep -Fxq 'JavaPath=' "$cfg"
    ''' + ('grep -Fxq "JavaPath=$exe" "$local_cfg"' if explicit else 'test ! -s "$guard/selection"'))


def _pin(ui, app, before, after, *, download=False):
    ax = preferences(ui, app)
    detect = action(ax, "java-pin-auto-detect", "Auto-detect Java version", "AXCheckBox")
    checked(detect, True)
    checked(ax.get_by_role("AXCheckBox", SWITCHES[DOWNLOAD]), download)
    save(ui, ax, before, after, "resolved")
    ui.stop(app, menu=False)


def auto_detect(ui, app):
    with _fixture(ui, app, download=False) as base:
        first, second = "instances/WoolSource/qa-first", "instances/WoolSource/qa-second"
        _pin(ui, app, "", first)
        _launch(ui, app, base, "qa-first")
        _pin(ui, app, first, second)
        _launch(ui, app, base, "qa-second")
        guest_check(ui, base + r'''
            test ! -e "$target" && test ! -L "$target" || exit 70
            test "$(readlink "$instance/qa-first")" = "$trusted"
            test "$(readlink "$instance/qa-second")" = "$trusted"
            grep -Fxq 'AutomaticJavaDownload=false' "$cfg"
            if grep -q '^AutomaticJavaHashes=' "$cfg"; then exit 71; fi
        ''')
        print("Two compatible pins were selected on successive launches with inherited settings.", flush=True)


def minecraft_runtime(ui, app):
    """Discover a nested runtime and choose it without a pin or a download."""
    with _fixture(ui, app, download=False) as base:
        base += r'''
            support="$HOME/Library/Application Support"
            root="$support/minecraft/runtime"
            bundle="$root/Wool-$tag"
            nested="$bundle/mac-os-arm64/java-runtime/Vendor.jdk/Contents/Home/jre"
            test ! -L "$support" && test ! -L "$support/minecraft" && test ! -L "$root" || exit 80
            test ! -L "$bundle" && test -f "$instance/qa-owner" || exit 81
        '''
        guest_check(ui, base + r'''
            mkdir -p "$root"
            mkdir "$bundle"
            touch "$bundle/$tag"
        ''')
        try:
            path = guest_check(ui, base + r'''
                test -f "$bundle/$tag" && test ! -L "$bundle/$tag" || exit 1
                mkdir -p "$nested/bin"
                ln -s "$bundle" "$bundle/loop"
                ln -s "$nested" "$bundle/alias"
                cat > "$nested/bin/java" <<'PROBE'
#!/bin/bash
[[ "$#" = 2 && "$1" = -jar && "$2" = */JavaCheck.jar ]] || exit 1
printf 'os.arch=aarch64\njava.version=17.0.0\njava.vendor=Sheep QA discovery\n'
PROBE
                chmod 700 "$nested/bin/java"
                printf '%s\n' "$nested/bin/java"
            ''')
            ax = preferences(ui, app)
            ax.get_by_id("java-executable/detect", name="Detect").click()
            picker = ax.within("java-detection")
            picker.get_by_id("java-detect-refresh").wait_until_actionable(30)
            choice = picker.get_by_name(f"Java 17.0.0 · aarch64 · {path}").wait_until_actionable()
            choice.click()
            choice.expect_selected()
            picker.get_by_id("java-detect-cancel").click()
            ax.get_by_id("java-detection").expect_absent()
            ui.stop(app, menu=False)
            _launch(ui, app, base, "$nested/bin/java")
            guest_check(ui, base + r'''
                test ! -e "$target" && test ! -L "$target" || exit 82
                grep -Fxq 'PinnedJavaPaths={}' "$cfg"
                grep -Fxq 'AutomaticJavaDownload=false' "$cfg"
            ''')
        finally:
            if ui.process and ui.process.poll() is None:
                ui.stop(app, menu=False)
            guest_check(ui, base + r'''
                test -d "$bundle" && test -f "$bundle/$tag" && test ! -L "$bundle/$tag" || exit 83
                rm -rf -- "$bundle"
            ''')


def pin_priority(ui, app):
    with _fixture(ui, app, download=True) as base:
        _pin(ui, app, "", "instances/WoolSource/qa-first", download=True)
        _launch(ui, app, base, "qa-first")
        guest_check(ui, base + r'''
            test ! -e "$target" && test ! -L "$target" || exit 70
            test "$(readlink "$instance/qa-first")" = "$trusted"
            grep -Fxq 'AutomaticJavaDownload=true' "$cfg"
            grep -Fxq 'AutomaticJavaUpdate=true' "$cfg"
            if grep -q '^AutomaticJavaHashes=' "$cfg"; then exit 71; fi
        ''')
        print("The compatible Java pin won before the recommended runtime download.", flush=True)


def auto_missing(ui, app):
    with _fixture(ui, app, download=False) as base:
        guest_check(ui, base + r'''
            patch="$instance/patches/net.minecraft.json"
            sed -i '' 's/"compatibleJavaMajors":\[17\]/"compatibleJavaMajors":[997]/' "$patch"
            grep -Fq '"compatibleJavaMajors":[997]' "$patch"
            printf '%s\n' 'PreLoadCommand=/usr/bin/touch qa-preload' >> "$local_cfg"
            test ! -e "$game/qa-preload" && test ! -e "$game/qa-checked" || exit 70
        ''')
        ax = open_for_launch(ui, app)
        launch_to_marker(ui, ax, base, "qa-preload", timeout=180)
        expect_console_diagnostic(ax, "Java path is not valid. Select an executable in Java settings.")
        search_console(ax, "No compatible Java version was found. Using the default one.", True)
        ui.stop(app, menu=False)
        guest_check(ui, base + r'''
            test ! -e "$game/qa-checked" && test ! -e "$game/qa-wrapper-reached" || exit 71
            test ! -e "$target" && test ! -e "$game/logs/latest.log" || exit 72
            grep -Fxq 'JavaPath=' "$cfg"
            if grep -Eq "$selection" "$local_cfg"; then exit 73; fi
        ''')
        print("No compatible Java was detected. The empty fallback failed before pre-launch.", flush=True)


def compatibility(ui, app):
    with _fixture(ui, app, download=False) as base:
        guest_check(ui, base + r'''
            printf '%s\n' 'OverrideJavaLocation=true' 'AutomaticJava=false' \
                'JavaPath=instances/WoolSource/qa-probe' >> "$local_cfg"
            printf 'qa-probe\n' > "$game/qa-expected"
            cat > "$instance/qa-probe" <<'PROBE'
#!/bin/bash
set -eu
[[ "$#" = 2 && "$1" = -jar && "$2" = */JavaCheck.jar ]] || exit 1
cd "$(dirname "$0")"
test -f qa-owner
touch qa-probed
printf 'os.arch=x86\njava.version=%s\njava.vendor=Sheep QA\n' "$(cat qa-major)"
PROBE
            chmod 700 "$instance/qa-probe"
        ''')
        for major, heap, skip in ((17, 2048, False), (17, 2049, False), (8, 2049, False), (8, 2049, True)):
            setup = f"major={major}\nheap={heap}\nskip={str(skip).lower()}\n"
            guest_check(ui, base + setup + r'''
                rm -f "$instance/qa-probed" "$game/qa-checked"
                printf '%s\n' "$major" > "$instance/qa-major"
                sed -Ei '' '/^(IgnoreJavaCompatibility|MaxMemAlloc)=/d' "$local_cfg"
                printf 'IgnoreJavaCompatibility=%s\nMaxMemAlloc=%s\n' "$skip" "$heap" >> "$local_cfg"
                sed -En "/$selection/p" "$local_cfg" > "$guard/selection"
            ''')
            reaches_guard = major == 17 or skip
            ax = open_for_launch(ui, app)
            launch_to_marker(ui, ax, base, "qa-probed", directory="instance", timeout=180)
            expect_console_diagnostic(ax, FAILURE if reaches_guard else "Incompatible Java major version.")
            search_console(ax, "Max memory allocation exceeds the supported value.", heap > 2048)
            search_console(ax, "Java major version is incompatible. Things might break.", skip)
            ui.stop(app, menu=False)
            guest_check(ui, base + setup + r'''
                test ! -e "$game/qa-wrapper-reached" && test ! -e "$game/logs/latest.log" || exit 74
                grep -Fxq "IgnoreJavaCompatibility=$skip" "$local_cfg" || exit 75
                grep -Fxq "MaxMemAlloc=$heap" "$local_cfg" || exit 76
                sed -En "/$selection/p" "$local_cfg" | cmp -s - "$guard/selection" || exit 77
                grep -Fxq "uuid=${tag#copy-check-}" "$local_cfg" || exit 78
            ''' + ('test -f "$game/qa-checked" || exit 79' if reaches_guard else 'test ! -e "$game/qa-checked" || exit 80'))
            print(f"Java {major}, 32-bit heap {heap} MiB, skip={skip} verified through launch.", flush=True)


def _runtime(ui, base, *, stale=False, marked=True, recorded=True):
    # Read only Sheep's official metadata after launch. Compare the exact platform
    # row and checksum in the guest, without returning paths or configuration.
    guest_check(ui, base + f"stale={int(stale)}\nmarked={int(marked)}\nrecorded={int(recorded)}\n" + r'''
        test -d "$target" && test ! -L "$target" && test -x "$exe" || exit 72
        test -f "$java/$tag" && test ! -L "$java" || exit 72
        marker="$target/.sheep-installed"
        test ! -L "$marker" || exit 73
        if test "$marked" = 1; then test -f "$marker"; else test ! -e "$marker"; fi
        meta=meta/net.minecraft.java/java17.json
        test -f "$meta" && test ! -L "$meta" || exit 74
        case "$(uname -m)" in
            arm64) platform=mac-os-arm64 ;;
            x86_64) platform=mac-os-x64 ;;
            *) exit 75 ;;
        esac
        hash=
        index=0
        while name=$(plutil -extract "runtimes.$index.name" raw -o - "$meta" 2>/dev/null); do
            if test "$name" = java-runtime-gamma &&
                test "$(plutil -extract "runtimes.$index.runtimeOS" raw -o - "$meta")" = "$platform"; then
                hash=$(plutil -extract "runtimes.$index.checksum.hash" raw -o - "$meta")
                break
            fi
            index=$((index+1))
        done
        [[ "$hash" =~ ^([a-fA-F0-9]{40}|[a-fA-F0-9]{64})$ ]] || exit 76
        if test "$stale" = 1; then hash=''' + STALE + r'''; fi
        printf 'AutomaticJavaHashes={\\"java-runtime-gamma\\":\\"%s\\"}\n' "$hash" > "$guard/hash"
        if test "$recorded" = 1; then
            grep '^AutomaticJavaHashes=' "$cfg" | cmp -s - "$guard/hash"
        elif grep -q '^AutomaticJavaHashes=' "$cfg"; then
            exit 82
        fi
        "$exe" -jar "$jar" | grep -E '^java.version=17([.+-]|$)' >/dev/null
        grep -Fxq 'AutomaticJavaDownload=true' "$cfg"
    ''')


def _install(ui, app, base):
    guest_check(ui, base + r'''
        test ! -e "$target" && test ! -L "$target" || exit 77
        if grep -q '^AutomaticJavaHashes=' "$cfg"; then exit 78; fi
    ''')
    _launch(ui, app, base, "managed-$tag/" + RUNTIME + "/bin/java")
    _runtime(ui, base)


def auto_download(ui, app):
    with _fixture(ui, app, download=True) as base:
        _install(ui, app, base)
        guest_check(ui, base + 'stat -f "%d:%i" "$target" > "$guard/identity"')
        _launch(ui, app, base, "managed-$tag/" + RUNTIME + "/bin/java")
        _runtime(ui, base)
        guest_check(ui, base + 'stat -f "%d:%i" "$target" | cmp -s - "$guard/identity"')
        print("The recommended Java was downloaded, verified and reused after restart.", flush=True)


def _update_switch(ui, app, base, enabled):
    ax = preferences(ui, app)
    checked(action(ax, "java-pin-auto-detect", "Auto-detect Java version", "AXCheckBox"), True)
    checked(ax.get_by_role("AXCheckBox", SWITCHES[DOWNLOAD]), True)
    switch = ax.get_by_role("AXCheckBox", SWITCHES[UPDATE]).wait_until_actionable()
    if not {"AXCheckBox", "id", "AXPress"}.issubset(switch.inspect()):
        raise AssertionError("Automatic updates need an identified checkbox")
    checked(switch, not enabled)
    switch.click()
    checked(switch, enabled)
    persisted(ui, base, UPDATE, str(enabled).lower())
    ui.stop(app, menu=False)


def _check_separate_roots(ui, app, base):
    from .global_installation import native_picker
    from ..launcher_settings import open_page

    other = base + r"""
        java="$instance/manual-$tag"
        target="$java/java-runtime-gamma"
        exe="$target/bin/java"
    """
    guest_check(ui, other + r"""
        test ! -e "$java" && test ! -L "$java" || exit 81
        mkdir "$java" "$target" "$target/bin"
        ln -s "$trusted" "$exe"
        touch "$java/$tag" "$target/.sheep-installed"
        stat -f '%d:%i' "$target" "$exe" > "$instance/manual-identity"
    """)

    def choose(commands):
        folder = guest_check(ui, commands + 'test -f "$java/$tag" && printf %s "$java"')
        ui.launch(app)
        ax = ui.ax(app)
        ax.get_by_id("instance/Seed").wait_until_visible(45)
        open_page(ui, app, "General")
        browse = action(ax, "preferences-folder/JavaDir/browse", "Browse for Java")
        native_picker(ui, ax, browse, "~/SheepQA/sheep/" + folder)
        ax.get_by_id("preferences-folder/JavaDir", name=folder.rsplit("/", 1)[-1]).wait_until_visible(30)
        persisted(ui, commands, "JavaDir", folder)
        ui.stop(app, menu=False)

    choose(other)
    guest_check(ui, other + r"""
        if grep -q '^AutomaticJavaHashes=' "$cfg"; then exit 82; fi
        grep -q '^AutomaticJavaHashFolders=' "$cfg"
    """)
    _launch(ui, app, other, "manual-$tag/" + RUNTIME + "/bin/java")
    guest_check(ui, other + r"""
        stat -f '%d:%i' "$target" "$exe" | cmp -s - "$instance/manual-identity"
        test "$(readlink "$exe")" = "$trusted"
        if grep -q '^AutomaticJavaHashes=' "$cfg"; then exit 83; fi
    """)
    choose(base)
    _runtime(ui, base, stale=True)
    guest_check(ui, base + 'stat -f "%d:%i" "$target" | cmp -s - "$guard/identity"')
    print("Switching between identically named runtimes preserved both directories and their update eligibility.",
          flush=True)


def auto_update(ui, app):
    with _fixture(ui, app, download=True) as base:
        _install(ui, app, base)
        expected = "managed-$tag/" + RUNTIME + "/bin/java"
        guest_check(ui, base + r'''
            test -f "$java/$tag" && test -f "$target/.sheep-installed" || exit 80
            stat -f '%d:%i' "$target" > "$guard/identity"
            sed -i '' '/^AutomaticJavaHashes=/d' "$cfg"
            printf 'AutomaticJavaHashes={\\"java-runtime-gamma\\":\\"%s\\"}\n' ''' + STALE + r''' > "$guard/stale"
            sed -i '' "1r $guard/stale" "$cfg"
        ''')
        _check_separate_roots(ui, app, base)
        _update_switch(ui, app, base, False)
        _launch(ui, app, base, expected)
        _runtime(ui, base, stale=True)
        guest_check(ui, base + 'stat -f "%d:%i" "$target" | cmp -s - "$guard/identity"')
        _update_switch(ui, app, base, True)
        guest_check(ui, base + "sed -i '' '/^AutomaticJavaHashes=/d' \"$cfg\"")
        _launch(ui, app, base, expected)
        _runtime(ui, base, recorded=False)
        guest_check(ui, base + r'''
            stat -f '%d:%i' "$target" | cmp -s - "$guard/identity"
            sed -i '' "1r $guard/stale" "$cfg"
            test -f "$target/.sheep-installed" && test ! -L "$target/.sheep-installed" || exit 80
            mv "$target/.sheep-installed" "$guard/marker"
        ''')
        _launch(ui, app, base, expected)
        _runtime(ui, base, stale=True, marked=False)
        guest_check(ui, base + r'''
            stat -f '%d:%i' "$target" | cmp -s - "$guard/identity"
            mv "$guard/marker" "$target/.sheep-installed"
            printf 'OverrideJavaLocation=true\nJavaPath=%s\nAutomaticJava=false\n' "$exe" >> "$local_cfg"
        ''')
        _launch(ui, app, base, expected, explicit=True)
        _runtime(ui, base, stale=True)
        guest_check(ui, base + r'''
            stat -f '%d:%i' "$target" | cmp -s - "$guard/identity"
            sed -Ei '' "/$selection/d" "$local_cfg"
        ''')
        _launch(ui, app, base, expected)
        _runtime(ui, base)
        guest_check(ui, base + r'''
            grep -Fxq 'AutomaticJavaUpdate=true' "$cfg"
            if stat -f '%d:%i' "$target" | cmp -s - "$guard/identity"; then exit 81; fi
        ''')
        print("The managed runtime updated only with a recorded hash, its marker and updates enabled.",
              flush=True)
