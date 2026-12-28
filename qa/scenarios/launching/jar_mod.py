# SPDX-License-Identifier: GPL-3.0-only
"""Check the JAR assembled for a launch without running the modified client."""

from ..accounts.instance_profile import select_instance
from ..instance_management import shortcut_game
from ..instance_management.copy import destination
from ..instance_settings.command_variables import guest_check
from .stop import preserve_workspace


def exercise(ui, app):
    for folder, shared_bin in ((".minecraft", "private"), ("minecraft", "private"),
                               ("minecraft", "directory"), ("minecraft", "missing")):
        shortcut_game.wait_before_launch(ui)
        print(f"Checking {folder} with {shared_bin} JAR output", flush=True)
        with preserve_workspace(ui, app) as root:
            base = root + f"\nfolder={folder}\npeer={destination(root)}\nshared={shared_bin}\n" + r'''
                test -f "WoolSource/$tag" && test ! -L WoolSource && test ! -L "WoolSource/$tag" || exit 62
                cd WoolSource
            '''
            guest_check(ui, base + r'''
                if test "$folder" = minecraft; then mv .minecraft minecraft; fi
                mkdir -p bin patches jarmods libraries META-INF/native "$folder/bin"
                printf 'unrelated\n' > bin/minecraft.jar
                if test "$shared" != missing; then
                    printf 'outdated\n' > "$folder/bin/minecraft.jar"
                fi
                printf 'inert\n' > qa-payload.txt
                zip -qX jarmods/probe.jar qa-payload.txt
                cp jarmods/probe.jar source.jar
                cp qa-payload.txt META-INF/native/fixture.jnilib
                zip -qX libraries/native.jar META-INF/native/fixture.jnilib
                cp libraries/native.jar native.before
                cat > patches/custom.jarmod.probe.json <<'PATCH'
{"formatVersion":1,"uid":"custom.jarmod.probe","name":"QA payload","libraries":[{"name":"qa:probe:1","MMC-hint":"local","MMC-filename":"native.jar","natives":{"osx":"natives-osx","osx-arm64":"natives-osx-arm64"}}],"jarMods":[{"name":"custom.jarmods:probe:1","MMC-filename":"probe.jar","MMC-hint":"local","MMC-displayname":"QA payload"}]}
PATCH
                if test "$folder" = minecraft; then
                    test ! -e "../$peer" && test ! -L "../$peer" || exit 65
                    mkdir "../$peer"
                    touch "../$peer/$tag"
                    printf 'InstanceType=OneSix\nname=%s\n' "$peer" > "../$peer/instance.cfg"
                    cp mmc-pack.json "../$peer/mmc-pack.json"
                    printf 'linkedInstances=["%s"]\n' "$peer" >> instance.cfg
                    if test "$shared" = directory; then
                        mkdir "../$peer/minecraft"
                        mv minecraft/bin "../$peer/minecraft/bin"
                        ln -s "$(cd "../$peer" && pwd -P)/minecraft/bin" minecraft/bin
                    elif test "$shared" = missing; then
                        mkdir -p "../$peer/minecraft/bin"
                        ln -s "$(cd "../$peer" && pwd -P)/minecraft/bin/minecraft.jar" minecraft/bin/minecraft.jar
                    fi
                    mkdir -p jarmods/package "../$peer/jarmods/package" "../$peer/libraries" "../$peer/patches"
                    cp qa-payload.txt jarmods/package/linked.txt
                    cp source.jar libraries/hook.jar
                    plutil -insert jarMods.1 -json '{"name":"qa:directory:1","MMC-filename":"package","MMC-hint":"local"}' patches/custom.jarmod.probe.json
                    plutil -insert +agents -json '[{"name":"qa:hook:1","MMC-filename":"hook.jar","MMC-hint":"local"}]' patches/custom.jarmod.probe.json
                    for item in jarmods/probe.jar jarmods/package/linked.txt libraries/native.jar libraries/hook.jar patches/custom.jarmod.probe.json; do
                        target="$(cd "../$peer" && pwd -P)/$item"
                        mv "$item" "$target"
                        ln -s "$target" "$item"
                    done
                fi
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
hook=
native=
while test "$#" -gt 0; do
    case "$1" in
        -Djava.library.path=*) native="${1#*=}" ;;
        -javaagent:*/libraries/hook.jar) hook="${1#-javaagent:}" ;;
        -cp) shift; main="${1##*:}" ;;
    esac
    shift
done
if test -L bin || test -L bin/minecraft.jar; then
    case "$main" in
        "$(pwd -P)"/.sheep-launch-*/bin/minecraft.jar) ;;
        *) exit 1 ;;
    esac
    if test -L bin; then
        printf 'outdated\n' | cmp -s - bin/minecraft.jar
    else
        test ! -e bin/minecraft.jar
    fi
else
    test "$main" = "$(pwd -P)/bin/minecraft.jar"
fi
test "$native" = "$(cd .. && pwd -P)/natives"
cmp -s "$native/META-INF/native/fixture.dylib" ../qa-payload.txt
test ! -L "$main"
if test -L ../jarmods/probe.jar; then
    test "$hook" = "$(readlink ../libraries/hook.jar)"
    test "$hook" -ef ../libraries/hook.jar
    unzip -p "$main" package/linked.txt | cmp -s - ../qa-payload.txt
fi
unzip -p "$main" qa-payload.txt | cmp -s - ../qa-payload.txt
printf 'unrelated\n' | cmp -s - ../bin/minecraft.jar
cat >/dev/null
printf '%s\n' "$main" > ../wrapper-checked
WRAPPER
                cat > after-jar.sh <<'POST'
set -euC
test -f ../wrapper-checked
cmp -s ../natives/META-INF/native/fixture.dylib ../qa-payload.txt
unzip -p "$(cat ../wrapper-checked)" qa-payload.txt | cmp -s - ../qa-payload.txt
printf 'checked\n' > ../post-checked
POST
            ''', "Could not prepare synthetic JAR-mod launch inputs")
            ax = select_instance(ui, app)
            launch = ax.get_by_id("sidebar-launch", name="Launch").wait_until_actionable(45)
            if not {"id", "AXButton", "AXPress"}.issubset(launch.inspect()):
                raise AssertionError("Expected an accessible instance launch button")
            shortcut_game.mark_launch(ui, root)
            launch.click()
            marker = root + "\nlog=WoolSource/post-checked\n"
            shortcut_game.wait_for(ui, marker, 'grep -Fxq checked "$log"',
                                   "The launch wrapper or post-exit command did not see the merged JAR", 600, starting=True)
            launch.wait_until_actionable(45)
            ui.stop(app, menu=False)
            guest_check(ui, base + r'''
                printf 'checked\n' | cmp -s - post-checked
                printf 'unrelated\n' | cmp -s - bin/minecraft.jar
                main=$(cat wrapper-checked)
                test ! -e "$main" && test ! -L "$main" || exit 63
                if test "$shared" = directory; then
                    test -L minecraft/bin && test minecraft/bin -ef "../$peer/minecraft/bin" || exit 67
                    printf 'outdated\n' | cmp -s - minecraft/bin/minecraft.jar
                elif test "$shared" = missing; then
                    test -L minecraft/bin/minecraft.jar && test ! -e minecraft/bin/minecraft.jar || exit 68
                    target="$(cd "../$peer" && pwd -P)/minecraft/bin/minecraft.jar"
                    test "$(readlink minecraft/bin/minecraft.jar)" = "$target"
                else
                    test ! -e "$folder/bin/minecraft.jar" && test ! -L "$folder/bin/minecraft.jar" || exit 63
                    test "$(find "$folder/bin" -mindepth 1 | wc -l)" -eq 0
                fi
                test "$(find "$folder" -name '.sheep-launch-*' | wc -l)" -eq 0
                test ! -e "$folder/logs/latest.log"
                cmp -s patch.before patches/custom.jarmod.probe.json
                cmp -s source.jar jarmods/probe.jar
                cmp -s native.before libraries/native.jar
                test ! -e natives && test ! -L natives || exit 64
                if test "$folder" = minecraft; then
                    for item in jarmods/probe.jar jarmods/package/linked.txt libraries/native.jar libraries/hook.jar patches/custom.jarmod.probe.json; do
                        test -L "$item" && test "$item" -ef "../$peer/$item" || exit 66
                    done
                    cmp -s source.jar libraries/hook.jar
                    cmp -s qa-payload.txt jarmods/package/linked.txt
                    if test "$shared" != directory; then
                        test ! -e "../$peer/minecraft/bin/minecraft.jar"
                    fi
                    test ! -e "../$peer/natives"
                fi
            ''', "JAR cleanup changed an input, removed an unrelated file or left generated files")
    print("Verified local and linked JARs, native files, classpath, agent and cleanup in both game layouts.", flush=True)
