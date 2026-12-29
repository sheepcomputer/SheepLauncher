# SPDX-License-Identifier: GPL-3.0-only
"""Check Prism-compatible launch arguments without running a game or retaining raw argv."""
from contextlib import contextmanager
import hashlib
import shlex
import time
import uuid

from .stop import preserve_workspace
from ..instance_management import shortcut_game as game
from ..launcher_settings.network_settings import stop
from ..instance_content.world_refresh import guest_check


WRAPPER = r'''
set -eu
cd "$1"
shift
test -f "$2"
shift 2
{
    for arg do
        case "$arg" in
            "-Dorg.lwjgl.glfw.libname=$PWD/qa-glfw.dylib") printf '%s\n' glfw ;;
            "-Dorg.lwjgl.openal.libname=$PWD/qa-openal.dylib") printf '%s\n' openal ;;
            "-Dorg.lwjgl.sdl.libname=$PWD/qa-sdl.dylib") printf '%s\n' sdl ;;
            java.base/java.net=ALL-UNNAMED) printf '%s\n' legacy-services ;;
        esac
    done
    if test "${QA_RUNTIME_ENV-}" = 'qa launch value'; then printf '%s\n' environment; fi
} > runtime-markers.next
mv runtime-markers.next runtime-markers
# Do not read the launch script from stdin or invoke Java.
exit 71
'''


def run_probe(ui, app, base, expected):
    game.wait_before_launch(ui)
    ui.launch(app)
    ax = ui.ax(app)
    ax.get_by_id("instance/WoolSource").click(45)
    game.mark_launch(ui, base)
    ax.get_by_id("sidebar-launch", name="Launch").click()
    deadline = time.monotonic() + 160
    while time.monotonic() < deadline:
        if ui.shell(base + 'if test -f WoolSource/runtime-markers; then printf ready; fi') == "ready":
            break
        time.sleep(1)
    else:
        checkpoint = ui.shell(base + """
            if test -f WoolSource/runtime-invoked; then printf invoked; fi
        """)
        if checkpoint == "invoked":
            raise AssertionError("The synthetic wrapper started but did not reach the marker capture.")
        raise TimeoutError("The launcher did not invoke the synthetic wrapper.")
    stop(ui, app)
    lines = "".join(marker + "\n" for marker in sorted(expected))
    guest_check(ui, base + f"""
        LC_ALL=C sort WoolSource/runtime-markers > WoolSource/runtime-actual
        printf '%b' {shlex.quote(lines)} | cmp -s WoolSource/runtime-actual -
        test ! -e WoolSource/.minecraft/logs/latest.log
    """, "The synthetic JVM argument or environment markers differed")


def fixture(ui, base):
    guest_check(ui, base + f"""
        cat > WoolSource/qa-wrapper-body.sh <<'WRAPPER'
{WRAPPER}
WRAPPER
        {{
            printf 'touch "%s/runtime-invoked"\\n' "$PWD/WoolSource"
            cat WoolSource/qa-wrapper-body.sh
        }} > WoolSource/qa-wrapper.sh
        for library in glfw openal sdl; do touch "WoolSource/qa-$library.dylib"; done
    """, "Could not create the tagged argument fixture")
    guest_check(ui, base + r'''
        cfg=WoolSource/instance.cfg
        sed -E -i '' '/^(OverrideConsole|ShowConsole|ShowConsoleOnError|OverrideNativeWorkarounds|UseNativeGLFW|CustomGLFWPath|ConfigVersion)=/d' "$cfg"
        printf '%s\n' 'ConfigVersion=1.3' 'OverrideConsole=true' 'ShowConsole=false' 'ShowConsoleOnError=false' 'OverrideCommands=true' >> "$cfg"
        case "$PWD" in *[!A-Za-z0-9_./-]*) exit 69 ;; esac
        printf 'WrapperCommand=/bin/sh %s %s -- %s\n' "$PWD/WoolSource/qa-wrapper.sh" "$PWD/WoolSource" "$tag" >> "$cfg"
    ''', "Could not configure the synthetic wrapper")


@contextmanager
def empty_asset_index(ui, app, root):
    from ..fixture_files import cleanup_guard

    # A missing asset index requests Minecraft's entire legacy collection.
    # Give local Java probes a real, cached index that needs no asset files.
    uid = "wool-index-" + uuid.uuid4().hex
    contents = '{"objects":{}}'
    data = (contents + "\n").encode()
    base = root + f"id={uid}\nexpected={shlex.quote(contents)}\n" + r'''
        test -d WoolSource && test ! -L WoolSource && test -f "WoolSource/$tag" && test ! -L "WoolSource/$tag" || exit 61
        test -d ../assets/indexes && test ! -L ../assets && test ! -L ../assets/indexes || exit 62
        index="../assets/indexes/$id.json"
        copy="WoolSource/$id.json"
    '''
    guest_check(ui, base + r'''
        test ! -e "$index" && test ! -L "$index" || exit 63
        set -C
        printf '%s\n' "$expected" > "$copy"
        ln "$copy" "$index"
    ''', "Could not prepare the synthetic asset index")
    try:
        yield {"id": uid, "sha1": hashlib.sha1(data).hexdigest(), "size": len(data),
               "url": f"https://example.invalid/{uid}.json"}
    finally:
        with cleanup_guard(ui):
            if ui.process and ui.process.poll() is None:
                ui.stop(app, menu=False)
            guest_check(ui, base + r'''
                test -f "$copy" && test ! -L "$copy" && test -f "$index" && test ! -L "$index" || exit 64
                test "$copy" -ef "$index" || exit 65
                printf '%s\n' "$expected" | cmp -s - "$index"
                unlink "$index"
                test ! -e "$index" && test ! -L "$index" || exit 66
            ''', "The synthetic asset index changed or could not be removed")


def asset_paths(ui, app, *, recovery=False):
    from contextlib import ExitStack
    from .download_failures import local_downloads
    from ..accounts.instance_profile import select_instance
    from ..fixture_files import cleanup_guard

    with preserve_workspace(ui, app) as root, ExitStack() as servers:
        base = root + r"""
            test -f "WoolSource/$tag" && test ! -L WoolSource || exit 61
            id="wool-$tag"
            assets="$(cd .. && pwd -P)/assets"
            index="$assets/indexes/$id.json"
            test -d "$assets/indexes" && test ! -L "$assets" && test ! -L "$assets/indexes" || exit 62
        """
        guest_check(ui, base + r"""
            test ! -e "$index" && test ! -L "$index" || exit 63
            cd WoolSource
            mkdir patches libraries .minecraft/resources
            printf '%s\n' "$id" > id
            cp id .minecraft/resources/sentinel
            zip -qX libraries/client.jar id
            printf '%s\n' '{"map_to_resources":true,"objects":{}}' > index.json
            hash=$(/usr/bin/shasum -a 1 < index.json | cut -d' ' -f1)
            cat > patches/net.minecraft.json <<'PATCH'
{"formatVersion":1,"uid":"net.minecraft","version":"1.20.1","compatibleJavaMajors":[17],"mainClass":"fixture.Main","mainJar":{"name":"qa:client:1","MMC-hint":"local","MMC-filename":"client.jar"},"+jvmArgs":["-Dqa.assets=${game_assets}","-Dqa.index=${assets_index_name}"],"minecraftArguments":"--assetsDir ${game_assets}"}
PATCH
            plutil -insert assetIndex -json "{\"id\":\"$id\",\"sha1\":\"$hash\",\"url\":\"https://example.invalid/$id.json\"}" patches/net.minecraft.json
            printf '%s\n' OverrideCommands=true 'PreLaunchCommand=/bin/sh ../assets.sh pre' \
                'WrapperCommand=/bin/sh ../assets.sh wrapper' 'PostExitCommand=/bin/sh ../assets.sh post' \
                OverrideConsole=true ShowConsole=false ShowConsoleOnError=false \
                OverrideMiscellaneous=true QuitAfterGameStop=false >> instance.cfg
            cat > assets.sh <<'SCRIPT'
set -euC
id=$(cat ../id)
assets="$(cd ../../.. && pwd -P)/assets"
index="$assets/indexes/$id.json"
test -d "$assets/indexes" && test ! -L "$assets" && test ! -L "$assets/indexes" || exit 62
expected="$(pwd -P)/resources"
step=$1
shift
run=$(cat ../pass)
if test "$step" = pre && test "$run" = first; then
    test ! -e "$index" && test ! -L "$index" || exit 63
    expected="$assets/virtual/$id"
    cat ../index.json > ../shared-index.json
    ln ../shared-index.json "$index"
    stat -f '%d:%i' "$index" > ../created
fi
if test "$run" = recover && test "$step" = pre; then
    expected="$assets/virtual/$id"
    test ../shared-index.json -ef "$index"
    cmp -s ../invalid-index.json "$index"
else
    cmp -s ../index.json "$index"
    if test "$run" = recover && test "$step" = wrapper; then
        stat -f '%d:%i' "$index" > ../received
    fi
fi
case " $INST_JAVA_ARGS " in *" -Dqa.assets=$expected "*) ;; *) exit 64 ;; esac
if test "$step" = wrapper; then
    test "$1" -ef "$HOME/SheepQA/runtime/java17/bin/java"
    test -f "../pre-$run"
    found=
    matched=
    for arg do
        if test "$arg" = "-Dqa.assets=$expected"; then found=1; fi
        if test "$arg" = "-Dqa.index=$id"; then matched=1; fi
    done
    test "$found$matched" = 11
    IFS= read -r header && test "$header" = "mainClass fixture.Main" || exit 67
    IFS= read -r option && test "$option" = "param --assetsDir" || exit 68
    IFS= read -r target && test "$target" = "param $expected" || exit 69
    cat >/dev/null
elif test "$step" = post; then
    test -f "../wrapper-$run"
fi
printf 'checked\n' > "../$step-$run"
SCRIPT
        """, "Could not prepare the tagged asset index and inert component")
        try:
            if recovery:
                _, _, url = servers.enter_context(local_downloads(ui, root, asset_only=True))
                guest_check(ui, base + f"\nurl={url}/assets.json\n" + r"""
                    cd WoolSource
                    plutil -remove assetIndex.sha1 patches/net.minecraft.json
                    plutil -replace assetIndex.url -string "$url" patches/net.minecraft.json
                    set -C
                    printf '{' > invalid-index.json
                    cat invalid-index.json > shared-index.json
                    ln shared-index.json "$index"
                    stat -f '%d:%i' "$index" > created
                """, "Could not seed the tagged asset index with a damaged cache entry")
            for phase in (("recover",) if recovery else ("first", "cached")):
                guest_check(ui, base + f"echo {phase} > WoolSource/pass", "Could not mark the asset pass")
                game.wait_before_launch(ui)
                ax = select_instance(ui, app)
                launch = ax.get_by_id("sidebar-launch", name="Launch").wait_until_actionable(45)
                game.mark_launch(ui, root)
                launch.click()
                if recovery:
                    game.wait_for(ui, root + "\nlog=WoolSource/download-counts\n", 'grep -Fxq assets.json "$log"',
                                  "The launcher did not request a replacement for the corrupt index.", 180, starting=True)
                    modal = "launch-download-failure-dialog"
                    ax.get_by_id(modal, name="Network Error").wait_until_visible(60)
                    dialog = ax.within(modal)
                    dialog.get_by_id("launch-download-row-0").expect_selected()
                    dialog.get_by_id("launch-download-url-0", name=url + "/assets.json").wait_until_visible()
                    dialog.get_by_id("launch-download-reason-0", name="UnknownNetworkError").wait_until_visible()
                    retry = dialog.get_by_id("launch-download-retry", name="Retry").wait_until_actionable()
                    guest_check(ui, base + r"""
                        test WoolSource/shared-index.json -ef "$index"
                        cmp -s WoolSource/invalid-index.json "$index"
                        test ! -e WoolSource/wrapper-recover
                        test ! -e WoolSource/post-recover
                        test ! -e "$assets/virtual/$id"
                        set -C
                        grep -Fxc assets.json WoolSource/download-counts > WoolSource/rejected
                        : > WoolSource/accept-index
                    """, "The rejected response changed the cache or reached the wrapper")
                    retry.click()
                    ax.get_by_id(modal).expect_absent(30)
                game.wait_for(ui, root + f"\nlog=WoolSource/post-{phase}\n", 'grep -Fxq checked "$log"',
                              f"The {phase} asset paths did not reach post-exit.", 180, starting=True)
                launch.wait_until_actionable(45)
                ui.stop(app, menu=False)
                guest_check(ui, base + r"""
                    cmp -s WoolSource/id WoolSource/.minecraft/resources/sentinel
                    if test -f WoolSource/invalid-index.json; then
                        cmp -s WoolSource/invalid-index.json WoolSource/shared-index.json
                        stat -f '%d:%i' "$index" | cmp -s - WoolSource/received
                        test "$(grep -Fxc assets.json WoolSource/download-counts)" -eq "$(( $(cat WoolSource/rejected) + 1 ))"
                    else
                        test WoolSource/shared-index.json -ef "$index"
                    fi
                    cmp -s WoolSource/index.json "$index"
                    test ! -e WoolSource/.minecraft/logs/latest.log
                    test ! -e "$assets/virtual/$id"
                """, "An asset argument check changed a resource or launched a game")
        finally:
            with cleanup_guard(ui):
                if ui.process and ui.process.poll() is None:
                    ui.stop(app, menu=False)
                guest_check(ui, base + r"""
                    if test -e "$index" || test -L "$index"; then
                        test -f "$index" && test ! -L "$index" && test -f WoolSource/created || exit 65
                        if test -f WoolSource/received; then
                            stat -f '%d:%i' "$index" | cmp -s - WoolSource/received
                            cmp -s WoolSource/index.json "$index"
                        elif test -f WoolSource/invalid-index.json; then
                            stat -f '%d:%i' "$index" | cmp -s - WoolSource/created
                            cmp -s WoolSource/invalid-index.json "$index"
                        else
                            stat -f '%d:%i' "$index" | cmp -s - WoolSource/created
                            cmp -s WoolSource/index.json "$index"
                        fi
                        unlink "$index"
                    fi
                    test ! -e "$index" && test ! -L "$index" || exit 66
                """, "Could not confirm asset index ownership and cleanup")
        if recovery:
            print("Retry repaired the damaged index and preserved the original shared file.", flush=True)
        else:
            print("Pre-launch, wrapper and post-exit used the expected paths before and after caching.", flush=True)


def native_and_environment(ui, app):
    with preserve_workspace(ui, app) as base:
        fixture(ui, base)
        guest_check(ui, base + r'''
            cfg=WoolSource/instance.cfg
            printf '%s\n' 'OverrideNativeWorkarounds=true' 'UseNativeGLFW=true' 'UseNativeOpenAL=true' 'UseNativeSDL=true' 'OverrideEnv=true' \
                'Env="{\"QA_RUNTIME_ENV\":\"qa launch value\"}"' >> "$cfg"
            for library in GLFW OpenAL SDL; do
                lower=$(printf %s "$library" | tr '[:upper:]' '[:lower:]')
                printf 'Custom%sPath=%s/WoolSource/qa-%s.dylib\n' "$library" "$PWD" "$lower" >> "$cfg"
            done
        ''', "Could not set the synthetic native paths and environment")
        run_probe(ui, app, base, {"glfw", "openal", "sdl", "environment"})
        guest_check(ui, base + r'''
            rm -- WoolSource/runtime-markers WoolSource/runtime-invoked WoolSource/qa-sdl.dylib
            sed -E -i '' 's/^UseNativeGLFW=true$/UseNativeGLFW=false/; s/^Env=.*/Env={}/' WoolSource/instance.cfg
        ''', "Could not prepare disabled and missing native library cases")
        run_probe(ui, app, base, {"openal"})
        print("Wrapper received only enabled existing native paths and the selected environment value.", flush=True)


def legacy(ui, app):
    with preserve_workspace(ui, app) as base:
        fixture(ui, base)
        guest_check(ui, base + r'''
            printf '%s\n' 'OverrideNativeWorkarounds=true' 'UseNativeGLFW=false' 'UseNativeOpenAL=false' 'UseNativeSDL=false' \
                'OverrideLegacySettings=true' 'OnlineFixes=true' 'OverrideEnv=true' 'Env={}' >> WoolSource/instance.cfg
        ''', "Could not set the synthetic legacy override")
        run_probe(ui, app, base, set())
        guest_check(ui, base + r'''
            rm -- WoolSource/runtime-markers WoolSource/runtime-invoked
            mkdir WoolSource/patches
            printf '%s\n' '{"formatVersion":1,"uid":"qa.runtime.legacy","name":"Synthetic legacy services trait","version":"1","+traits":["legacyServices"]}' > WoolSource/patches/qa.runtime.legacy.json
            printf '%s\n' '{"formatVersion":1,"components":[{"uid":"net.minecraft","version":"1.20.1","important":true},{"uid":"qa.runtime.legacy","version":"1"}]}' > WoolSource/mmc-pack.json
        ''', "Could not add the synthetic legacy services trait")
        run_probe(ui, app, base, {"legacy-services"})
        guest_check(ui, base + r'''
            rm -- WoolSource/runtime-markers WoolSource/runtime-invoked
            sed -i '' 's/^OnlineFixes=true$/OnlineFixes=false/' WoolSource/instance.cfg
        ''', "Could not disable the synthetic legacy override")
        run_probe(ui, app, base, set())
        print("Only the enabled legacy-services profile received the modular Java network access flag.", flush=True)


SDL_PROBE = r'''
import java.nio.file.Path;

class SdlProbe {
    public static void main(String[] args) throws Exception {
        Path expected = Path.of(args[0]).toRealPath();
        String configured = System.getProperty("org.lwjgl.sdl.libname");
        if (configured == null || !Path.of(configured).toRealPath().equals(expected))
            throw new IllegalStateException("Wrong SDL path");
        System.load(configured);
        Process check = new ProcessBuilder("/usr/sbin/lsof", "-a", "-p",
            Long.toString(ProcessHandle.current().pid()), "-d", "txt", "-Fn", expected.toString())
            .redirectError(ProcessBuilder.Redirect.DISCARD).start();
        String mappings = new String(check.getInputStream().readAllBytes(), java.nio.charset.StandardCharsets.UTF_8);
        if (check.waitFor() != 0 || mappings.lines().noneMatch(line -> line.equals("n" + expected)))
            throw new IllegalStateException("Configured SDL file was not mapped");
        Path.of("runtime-markers").toFile().createNewFile();
    }
}
'''


def load_sdl(ui, app):
    with preserve_workspace(ui, app) as base:
        guest_check(ui, base + f'''
            test -f "WoolSource/$tag" && test ! -L "WoolSource/$tag" && test ! -L WoolSource || exit 1
            test -f "$HOME/SheepQA/runtime/qa-sdl.dylib" && test ! -L "$HOME/SheepQA/runtime/qa-sdl.dylib" || exit 1
            cp "$HOME/SheepQA/runtime/qa-sdl.dylib" WoolSource/qa-sdl.dylib
            cat > WoolSource/SdlProbe.java <<'JAVA'
{SDL_PROBE}
JAVA
            cat > WoolSource/qa-sdl-wrapper.sh <<'WRAPPER'
set -eu
cd "$1"
shift
test -f "$1"
shift
java="$1"
shift
for flag do
    case "$flag" in
        -Dorg.lwjgl.sdl.libname=*)
            exec "$java" "$flag" SdlProbe.java "$PWD/qa-sdl.dylib" </dev/null >/dev/null 2>&1
            ;;
    esac
done
exit 71
WRAPPER
        ''', "Could not prepare the trusted SDL library and synthetic Java consumer")
        guest_check(ui, base + r'''
            cfg=WoolSource/instance.cfg
            sed -E -i '' '/^(OverrideNativeWorkarounds|UseNativeGLFW|CustomGLFWPath|ConfigVersion)=/d' "$cfg"
            printf '%s\n' 'ConfigVersion=1.3' 'OverrideConsole=true' 'ShowConsole=false' 'ShowConsoleOnError=false'                 'OverrideCommands=true' 'OverrideNativeWorkarounds=true' 'UseNativeGLFW=false' 'UseNativeOpenAL=false' 'UseNativeSDL=true' >> "$cfg"
            case "$PWD" in *[!A-Za-z0-9_./-]*) exit 69 ;; esac
            printf 'WrapperCommand=/bin/sh %s %s %s\n' "$PWD/WoolSource/qa-sdl-wrapper.sh" "$PWD/WoolSource" "$tag" >> "$cfg"
            printf 'CustomSDLPath=%s/WoolSource/qa-sdl.dylib\n' "$PWD" >> "$cfg"
        ''', "Could not configure the SDL consumer for this instance")
        run_probe(ui, app, base, set())
        print("The launcher-started synthetic client loaded and mapped the exact custom SDL library.", flush=True)
