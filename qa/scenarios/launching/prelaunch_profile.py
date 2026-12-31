# SPDX-License-Identifier: GPL-3.0-only
"""Check profile replacement while a pre-launch command is running."""
from . import expect_console_diagnostic
from ..instance_settings.command_variables import guest_check
from ..instance_management import shortcut_game as game
from .restart import command_fixture, release_command, wait_for_marker


CONFLICT = "Instance update failed because: Conflicting requirements detected during dependency checking!"


def exercise(ui, app, *, case="conflict"):
    script = '''
test "$(wc -l < qa-attempts)" -eq 1
# The resolver can persist cached component fields before the command starts.
test "$(plutil -extract components.0.version raw -o - ../mmc-pack.json)" = 1.20.1
test "$(plutil -extract components.0.uid raw -o - ../mmc-pack.json)" = net.minecraft
if [ -f ../qa-next-minecraft.json ]; then
    cp ../qa-next-minecraft.json ../patches/net.minecraft.next
    mv ../patches/net.minecraft.next ../patches/net.minecraft.json
fi
cp ../qa-external.json ../mmc-pack.next
mv ../mmc-pack.next ../mmc-pack.json
sleep 6
cmp -s ../qa-external.json ../mmc-pack.json
touch qa-preserved
IFS= read -r release < qa-gate
'''
    setup = '''
        mkdir patches
        cat > patches/net.minecraft.json <<'JSON'
{"formatVersion":1,"uid":"net.minecraft","name":"Minecraft","version":"1.20.1","compatibleJavaMajors":[17]}
JSON
        mkfifo .minecraft/qa-gate
    '''
    if case == "malformed":
        setup += """printf '%s' '{invalid' > qa-external.json"""
    elif case == "conflict":
        setup += '''
            cat > patches/qa.one.json <<'JSON'
{"formatVersion":1,"uid":"qa.one","name":"One","version":"1","requires":[{"uid":"qa.shared","equals":"1"}]}
JSON
            cat > patches/qa.two.json <<'JSON'
{"formatVersion":1,"uid":"qa.two","name":"Two","version":"1","requires":[{"uid":"qa.shared","equals":"2"}]}
JSON
            cat > qa-external.json <<'JSON'
{"formatVersion":1,"components":[
{"uid":"net.minecraft","version":"1.20.1","important":true},
{"uid":"qa.one","version":"1"},{"uid":"qa.two","version":"1"}]}
JSON
        '''
    elif case == "java":
        setup += '''
            cat > qa-next-minecraft.json <<'JSON'
{"formatVersion":1,"uid":"net.minecraft","name":"Minecraft","version":"1.21.1","compatibleJavaMajors":[21]}
JSON
            cat > qa-external.json <<'JSON'
{"formatVersion":1,"components":[{"uid":"net.minecraft","version":"1.21.1","important":true}]}
JSON
        '''
    else:
        raise ValueError("Unknown pre-launch profile case.")
    with command_fixture(ui, app, script, extra_setup=setup) as (base, ax):
        launch = ax.get_by_id("sidebar-launch")
        ax.get_by_id("launcher-error").expect_absent()
        game.mark_launch(ui, base + "\ncd ..\n")
        launch.click()
        # Start the observation when the synthetic command begins.
        wait_for_marker(ui, base, 'test -s .minecraft/qa-attempts',
                        "The pre-launch command never started.")
        wait_for_marker(ui, base, 'test -f .minecraft/qa-preserved',
                        "The profile replacement changed while the command was running.", 30)
        guest_check(ui, base + """
            cmp -s qa-external.json mmc-pack.json
            test "$(wc -l < .minecraft/qa-attempts)" -eq 1
            kill -0 "$(head -1 .minecraft/qa-attempts)"
        """, "The replacement changed or the held command exited before release.")
        release_command(ui, base)
        if case == "malformed":
            # Search only the stable prefix. Keep the guest path private.
            expect_console_diagnostic(ax, "Instance update failed because: Couldn't parse file:")
        elif case == "conflict":
            expect_console_diagnostic(ax, CONFLICT)
        else:
            expect_console_diagnostic(ax, "Incompatible Java major version")
        ui.stop(app, menu=False)
        guest_check(ui, base + 'test "$(wc -l < .minecraft/qa-attempts)" -eq 1',
                    "Reloading the profile repeated the pre-launch command.")
        if case == "malformed":
            guest_check(ui, base + 'cmp -s qa-external.json mmc-pack.json',
                        "The malformed external profile changed after failed launch or shutdown.")
        elif case == "conflict":
            guest_check(ui, base + '''
                cmp -s qa-external.json mmc-pack.json
                test "$(plutil -extract components.1.uid raw -o - mmc-pack.json)" = qa.one
                test "$(plutil -extract components.2.uid raw -o - mmc-pack.json)" = qa.two
            ''', "The conflicting external profile was lost after failed launch or shutdown.")
        else:
            guest_check(ui, base + '''
                test "$(plutil -extract components.0.version raw -o - mmc-pack.json)" = 1.21.1
                cmp -s qa-next-minecraft.json patches/net.minecraft.json
                grep -Fqx "JavaPath=$HOME/SheepQA/runtime/java17/bin/java" instance.cfg
                grep -iqx 'AutomaticJava=false' instance.cfg
            ''', "The changed Java requirement or explicit Java choice was lost after failed launch or shutdown.")
        print("The external edit survived launch validation and shutdown after one command.", flush=True)


def nonregular(ui, app, *, options=False, fullscreen=False):
    """A command cannot leave the launcher waiting for a writer to a named pipe."""
    if options:
        target = "options.txt"
        setup = f"echo OverrideWindow=true >> instance.cfg\necho LaunchMaximized={str(fullscreen).lower()} >> instance.cfg"
        message = ("Could not read fullscreen preferences in options.txt." if fullscreen
                   else "Could not apply windowed mode in options.txt.")
    else:
        target = "../mmc-pack.json"
        setup = r"""
            mkdir patches
            printf '%s\n' '{"formatVersion":1,"uid":"net.minecraft","name":"Minecraft","version":"1.20.1","compatibleJavaMajors":[17]}' > patches/net.minecraft.json
        """
        message = "Instance update failed because: Could not read the instance’s component profile."
    script = f"""
test -f {target} && test ! -L {target} || exit 76
cp {target} qa-before
mkfifo qa-input
mv qa-input {target}
touch qa-replaced
"""
    with command_fixture(ui, app, script, extra_setup=setup) as (base, ax):
        game.mark_launch(ui, base + "\ncd ..\n")
        ax.get_by_id("sidebar-launch", name="Launch").click()
        wait_for_marker(ui, base, "test -f .minecraft/qa-replaced",
                        "The pre-launch command did not install the named pipe.")
        expect_console_diagnostic(ax, message)
        ui.stop(app, menu=False, timeout=35)
        guest_check(ui, base + f"""
            cd .minecraft
            test -p {target} && test ! -L {target} || exit 77
            test -s qa-before
            test "$(wc -l < qa-attempts)" -eq 1
            test ! -e logs/latest.log
        """, "The launch rewrote the pipe, repeated the command or started Minecraft")
    print("Sheep rejected a named pipe, released the instance and quit.", flush=True)
    if options and not fullscreen:
        nonregular(ui, app, options=True, fullscreen=True)


def latest(ui, app, *, conflict=False):
    """Reapply the saved release channel to the profile written by the pre-launch command."""
    import time
    from ax import AXError
    from ..accounts.instance_profile import select_instance
    from ..modpacks.archives import single_pane
    from .stop import preserve_workspace

    with single_pane(ui, app), preserve_workspace(ui, app) as root:
        base = root + r"""
            cache=../meta/net.minecraft
            index="$cache/index.json"
            saved="../meta/.qa-update-$tag"
            release="$cache/$tag-release.json"
            test ! -L ../meta && test -d "$cache" && test ! -L "$cache" || exit 71
            test ! -L "$index" && test ! -L "$saved" && test ! -L "$release" || exit 72
            test ! -L WoolSource && test -f "WoolSource/$tag" || exit 73
        """
        guest_check(ui, base + r"""
            if pgrep -x SheepLauncher >/dev/null; then exit 74; fi
            test ! -e "$saved" && test ! -e "$release" || exit 75
            mkdir -m 700 "$saved"
            touch "$saved/$tag"
            if test -e "$index"; then
                test -f "$index"
                stat -f '%d:%i' "$index" > "$saved/identity"
                cp -p "$index" "$saved/before"
            fi
            cat > "$saved/index" <<JSON
{"formatVersion":1,"uid":"net.minecraft","versions":[
{"version":"$tag-release","type":"release","releaseTime":"2024-01-10T00:00:00Z"},
{"version":"$tag-snapshot","type":"snapshot","releaseTime":"2024-01-12T00:00:00Z"}]}
JSON
            cat > "$saved/release" <<JSON
{"formatVersion":1,"uid":"net.minecraft","name":"Test release","version":"$tag-release","compatibleJavaMajors":[21]}
JSON
            cd WoolSource
            mkdir patches
            printf '%s\n' '{"formatVersion":1,"uid":"net.minecraft","name":"Minecraft","version":"1.20.1","compatibleJavaMajors":[17]}' > patches/net.minecraft.json
            sed -i '' 's/^AutomaticJava=false$/AutomaticJava=true/' instance.cfg
            printf '%s\n' UseLatestMinecraftVersion=true UseLatestMinecraftVersionType=release \
                IgnoreJavaCompatibility=false OverrideConsole=true ShowConsole=false ShowConsoleOnError=false \
                OverrideCommands=true 'PreLaunchCommand=/bin/sh qa-change.sh' "WrapperCommand=qa-missing-$tag" >> instance.cfg
            grep -Fqx 'AutomaticJava=true' instance.cfg
            printf '%s\n' '{"formatVersion":1,"components":[{"uid":"net.minecraft","version":"qa-outdated","important":true}]}' > qa-replacement
            cat > .minecraft/qa-change.sh <<'SCRIPT'
set -eu
echo once >> qa-attempts
test "$(wc -l < qa-attempts)" -eq 1
test "$(plutil -extract components.0.version raw -o - ../mmc-pack.json)" = 1.20.1
mv ../patches/net.minecraft.json ../qa-initial-patch
cp ../qa-replacement ../mmc-pack.next
mv ../mmc-pack.next ../mmc-pack.json
touch qa-replaced
SCRIPT
        """, "Could not prepare a tagged release and snapshot")
        try:
            if conflict:
                guest_check(ui, base + r"""
                    cd WoolSource
                    cat > qa-replacement <<'JSON'
{"formatVersion":1,"components":[
{"uid":"net.minecraft","version":"qa-outdated","important":true},
{"uid":"org.lwjgl3","version":"3.3.2","dependencyOnly":true},
{"uid":"qa.alder","version":"1.0"},{"uid":"qa.birch","version":"2.0"},
{"uid":"net.minecraft","version":"qa-later","important":true}]}
JSON
                    printf '%s\n' '{"formatVersion":1,"uid":"qa.alder","version":"1.0","name":"Alder"}' > patches/qa.alder.json
                    cat > patches/qa.birch.json <<'JSON'
{"formatVersion":1,"uid":"qa.birch","version":"2.0","name":"Birch","requires":[{"uid":"qa.alder","equals":"9.0"}]}
JSON
                    cp patches/qa.alder.json before-alder
                    cp patches/qa.birch.json before-birch
                """, "Could not prepare a conflict for the replacement profile")
            guest_check(ui, base + r"""
                if test -e "$index"; then
                    cmp -s "$index" "$saved/before"
                    mv "$index" "$saved/original"
                fi
                ln "$saved/index" "$index"
                ln "$saved/release" "$release"
            """, "Could not isolate the synthetic release catalog")
            ax = select_instance(ui, app)
            game.mark_launch(ui, root)
            ax.get_by_id("sidebar-launch", name="Launch").click()
            wait_for_marker(ui, base, 'test -f WoolSource/.minecraft/qa-replaced',
                            "The command did not replace the locally patched profile.", timeout=90)
            launch = ax.get_by_id("sidebar-launch", name="Launch")
            try:
                launch.wait_until_actionable(60)
                # A delayed library result must not hide Launch again.
                for _ in range(4):
                    time.sleep(.4)
                    launch.wait_until_actionable(0)
            except AXError:
                flags = ui.shell(base + r"""
                    cd WoolSource
                    if test "$(plutil -extract components.0.version raw -o - mmc-pack.json)" = "$tag-release"; then echo release; fi
                    if grep -Fqx "JavaPath=$HOME/SheepQA/runtime/java17/bin/java" instance.cfg; then echo java17; fi
                    if test -e .minecraft/logs/latest.log; then echo started; fi
                    if grep -q '] Launch failed$' ../../logs/SheepLauncher-0.log; then echo failed; fi
                """)
                print("Release selection before returning to the library", flags.split(), flush=True)
                raise
            expected = ("Instance update failed because: qa.birch requires qa.alder 9.0."
                        if conflict else "Incompatible Java major version")
            expect_console_diagnostic(ax, expected)
            ui.stop(app, menu=False, timeout=35)
            if conflict:
                guest_check(ui, base + r"""
                    cd WoolSource
                    cmp -s qa-replacement mmc-pack.json
                    cmp -s patches/qa.alder.json before-alder
                    cmp -s patches/qa.birch.json before-birch
                """, "Use Latest overwrote an unresolved profile or one of its local patches")
            else:
                guest_check(ui, base + r"""
                    cd WoolSource
                    test "$(plutil -extract components.0.version raw -o - mmc-pack.json)" = "$tag-release"
                """, "Use Latest did not select the requested release")
            guest_check(ui, base + r"""
                cd WoolSource
                printf 'once\n' | cmp -s - .minecraft/qa-attempts
                grep -Fqx "JavaPath=$HOME/SheepQA/runtime/java17/bin/java" instance.cfg
                for entry in OverrideJavaLocation=true AutomaticJava=true UseLatestMinecraftVersion=true UseLatestMinecraftVersionType=release; do
                    grep -Fqx "$entry" instance.cfg
                done
                test ! -e .minecraft/logs/latest.log
            """, "The release, Java selection or one-command guarantee did not persist")
        finally:
            if ui.process and ui.process.poll() is None:
                ui.stop(app, menu=False, timeout=35)
            guest_check(ui, base + r"""
                if pgrep -x SheepLauncher >/dev/null; then exit 76; fi
                test -f "$saved/$tag" && test ! -L "$saved/$tag" || exit 77
                if test "$release" -ef "$saved/release"; then unlink "$release"; fi
                if test "$index" -ef "$saved/index"; then unlink "$index"; fi
                if test -f "$saved/original"; then
                    test ! -e "$index"
                    mv "$saved/original" "$index"
                fi
                if test -f "$saved/identity"; then
                    stat -f '%d:%i' "$index" | cmp -s - "$saved/identity"
                    cmp -s "$index" "$saved/before"
                    unlink "$saved/before"
                    unlink "$saved/identity"
                else
                    test ! -e "$index"
                fi
                test ! -e "$release"
                unlink "$saved/index"
                unlink "$saved/release"
                unlink "$saved/$tag"
                rmdir "$saved"
            """, "Could not restore the original Minecraft catalog")
    result = "preserved the conflicting profile" if conflict else "reselected the latest release"
    print(f"The command ran once, {result}, preserved Java and restored the original catalog.", flush=True)
