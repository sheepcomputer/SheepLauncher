# SPDX-License-Identifier: GPL-3.0-only
"""Check the JAR assembled for a launch without running the modified client."""

from ..accounts.instance_profile import select_instance
from ..instance_management import shortcut_game
from ..instance_settings.command_variables import guest_check
from .stop import preserve_workspace


def exercise(ui, app):
    for folder in (".minecraft", "minecraft"):
        with preserve_workspace(ui, app) as root:
            base = root + f"\nfolder={folder}\n" + r'''
                test -f "WoolSource/$tag" && test ! -L WoolSource && test ! -L "WoolSource/$tag" || exit 62
                cd WoolSource
            '''
            guest_check(ui, base + r'''
                if test "$folder" = minecraft; then mv .minecraft minecraft; fi
                mkdir -p bin patches jarmods libraries META-INF/native "$folder/bin"
                printf 'unrelated\n' > bin/minecraft.jar
                printf 'outdated\n' > "$folder/bin/minecraft.jar"
                printf 'inert\n' > qa-payload.txt
                zip -qX jarmods/probe.jar qa-payload.txt
                cp jarmods/probe.jar source.jar
                cp qa-payload.txt META-INF/native/fixture.jnilib
                zip -qX libraries/native.jar META-INF/native/fixture.jnilib
                cp libraries/native.jar native.before
                cat > patches/custom.jarmod.probe.json <<'PATCH'
{"formatVersion":1,"uid":"custom.jarmod.probe","name":"QA payload","libraries":[{"name":"qa:probe:1","MMC-hint":"local","MMC-filename":"native.jar","natives":{"osx":"natives-osx","osx-arm64":"natives-osx-arm64"}}],"jarMods":[{"name":"custom.jarmods:probe:1","MMC-filename":"probe.jar","MMC-hint":"local","MMC-displayname":"QA payload"}]}
PATCH
                cp patches/custom.jarmod.probe.json patch.before
                plutil -insert components.1 -json '{"uid":"custom.jarmod.probe"}' mmc-pack.json
                printf '%s\n' 'OverrideCommands=true' 'WrapperCommand=/bin/sh ../verify-jar.sh' \
                    'PostExitCommand=/bin/sh ../after-jar.sh' 'OverrideConsole=true' 'ShowConsole=false' \
                    'ShowConsoleOnError=false' 'OverrideMiscellaneous=true' 'QuitAfterGameStop=false' >> instance.cfg
                cat > verify-jar.sh <<'WRAPPER'
set -euC
test "$1" -ef "$HOME/SheepQA/runtime/java17/bin/java"
shift
main=
native=
while test "$#" -gt 0; do
    case "$1" in
        -Djava.library.path=*) native="${1#*=}" ;;
        -cp) shift; main="${1##*:}" ;;
    esac
    shift
done
test "$main" = "$(pwd -P)/bin/minecraft.jar"
test "$native" = "$(cd .. && pwd -P)/natives"
cmp -s "$native/META-INF/native/fixture.dylib" ../qa-payload.txt
test ! -L "$main"
unzip -p "$main" qa-payload.txt | cmp -s - ../qa-payload.txt
printf 'unrelated\n' | cmp -s - ../bin/minecraft.jar
cat >/dev/null
touch ../wrapper-checked
WRAPPER
                cat > after-jar.sh <<'POST'
set -euC
test -f ../wrapper-checked
cmp -s ../natives/META-INF/native/fixture.dylib ../qa-payload.txt
unzip -p bin/minecraft.jar qa-payload.txt | cmp -s - ../qa-payload.txt
printf 'checked\n' > ../post-checked
POST
            ''', "Could not prepare synthetic JAR-mod launch inputs")
            ax = select_instance(ui, app)
            launch = ax.get_by_id("sidebar-launch", name="Launch").wait_until_actionable(45)
            if not {"id", "AXButton", "AXPress"}.issubset(launch.inspect()):
                raise AssertionError("Expected an accessible instance launch button")
            shortcut_game.mark_launch(ui, root)
            launch.click()
            shortcut_game.wait_for(ui, root, "test -f WoolSource/post-checked",
                                   "The launch wrapper or post-exit command did not see the merged JAR", 600, starting=True)
            launch.wait_until_actionable(45)
            ui.stop(app, menu=False)
            guest_check(ui, base + r'''
                printf 'checked\n' | cmp -s - post-checked
                printf 'unrelated\n' | cmp -s - bin/minecraft.jar
                test ! -e "$folder/bin/minecraft.jar" && test ! -L "$folder/bin/minecraft.jar" || exit 63
                test "$(find "$folder/bin" -mindepth 1 | wc -l)" -eq 0
                test ! -e "$folder/logs/latest.log"
                cmp -s patch.before patches/custom.jarmod.probe.json
                cmp -s source.jar jarmods/probe.jar
                cmp -s native.before libraries/native.jar
                test ! -e natives && test ! -L natives || exit 64
            ''', "JAR cleanup changed an input, removed an unrelated file or left generated files")
    print("Verified JAR merging, classpath and cleanup in both game directory layouts.", flush=True)
