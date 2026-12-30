# SPDX-License-Identifier: GPL-3.0-only
"""Exercise the shipped CLI against the original signed-in Sheep process in Tart."""
from contextlib import contextmanager
import subprocess
import time
import uuid

from ..accounts.instance_profile import select_instance
from . import enable_sidebar_actions
from ..instance_management import shortcut_game as game
from ..instance_management.copy import fixture
from ..instance_settings.window_layout_guards import fixture_paths, quit_game, wait_game
from ..launching import expect_console_diagnostic
from ..launching.account import check_saved as check_temporary_name
from ..launching.real_game import PROCESS
from ..launching.stop import preserve_workspace
from ..modpacks import archives


INSTALLED = r'''
    set -eu
    test -f "$HOME/SheepQA/.guest-only"
    rt="$HOME/SheepQA/runtime"
    exe="$rt/SheepLauncher.app/Contents/MacOS/SheepLauncher"
    test -x "$exe"
'''

ENV = INSTALLED + r'''
    export DYLD_FRAMEWORK_PATH="$rt/lib" DYLD_LIBRARY_PATH="$rt/lib"
    export SHEEP_DATA_DIR="$HOME/SheepQA/sheep"
'''


def send(ui, base, arguments, *, rejected=False):
    # All inputs here are test-owned shell fragments. Resolve --profile within
    # Tart and never include the expanded arguments in output or diagnostics.
    command = base + ENV + '\n"$exe" ' + arguments + ' >/dev/null 2>&1'
    try:
        ui.shell(command, timeout=25)
    except subprocess.TimeoutExpired:
        raise AssertionError("Secondary Sheep did not exit after forwarding") from None
    except subprocess.CalledProcessError as exc:
        if rejected and exc.returncode in (1, 2):
            return
        raise AssertionError(f"Secondary Sheep failed with status {exc.returncode}") from None
    if rejected:
        raise AssertionError("Invalid launch arguments were accepted")


def remember(ui, base):
    # Check process identity inside the guest, including after activation.
    archives.check(ui, base + r'''
        set -C
        /usr/bin/pgrep -x SheepLauncher > "WoolSource/primary-$tag"
        test "$(wc -l < "WoolSource/primary-$tag")" -eq 1
        ! /usr/bin/pgrep -x sheep-backend >/dev/null
    ''', "Expected one Sheep process")


def same_process(ui, base):
    if ui.process.poll() is not None:
        raise AssertionError("The primary launcher exited during forwarding")
    archives.check(ui, base + r'''
        /usr/bin/pgrep -x SheepLauncher | cmp -s - "WoolSource/primary-$tag"
        ! /usr/bin/pgrep -x sheep-backend >/dev/null
    ''', "The primary process changed during forwarding")


def visibility(ui, base, hide=False):
    # The UI accepts a request before GPUI finishes raising its window.
    # Wait for that activation to settle, then observe from fresh AppKit processes.
    command = base + r'''
        export QA_PID=$(cat "WoolSource/primary-$tag")
        observe_sheep() {
            osascript -l JavaScript -e '
                ObjC.import("AppKit")
                function run() {
                    const env = $.NSProcessInfo.processInfo.environment
                    const pid = Number(ObjC.unwrap(env.objectForKey("QA_PID")))
                    const app = $.NSRunningApplication.runningApplicationWithProcessIdentifier(pid)
                    if (!ObjC.unwrap(app.executableURL.path).endsWith("/SheepQA/runtime/SheepLauncher.app/Contents/MacOS/SheepLauncher"))
                        throw Error("Unexpected executable")
                    const hidden = Number(ObjC.unwrap(app.valueForKey("hidden"))) === 1
                    const front = $.NSWorkspace.sharedWorkspace.frontmostApplication.processIdentifier === pid
                    return hidden ? "hidden" : (front ? "active" : "inactive")
                }
            '
        }
        stable_visibility() {
            local target="$1" consecutive=0 sample
            for i in {1..11}; do
                sample=$(observe_sheep) || return 71
                case "$sample" in active|inactive|hidden) ;; *) return 72 ;; esac
                if [[ "$sample" == "$target" ]]; then
                    consecutive=$((consecutive + 1))
                    if [[ "$consecutive" == 2 ]]; then return 0; fi
                else
                    consecutive=0
                fi
                sleep .15
            done
            return 65
        }
        stable_visibility active || exit 64
    '''
    if hide:
        command += r'''
            for attempt in 1 2 3; do
                reply=$("$HOME/SheepQA/runtime/window-bounds" hide-sheep)
                stable_visibility hidden && exit 0
            done
            if [[ "$reply" == refused ]]; then exit 66; fi
            exit 65
    '''
    try:
        ui.shell(command, timeout=30)
    except subprocess.CalledProcessError as error:
        issue = {
            64: "Sheep did not become frontmost",
            65: "Sheep did not stay hidden",
            66: "AppKit declined the hide request",
        }.get(error.returncode, "Could not observe the original Sheep process")
        raise AssertionError(issue) from None


def activate(ui, app):
    with fixture(ui, app, "shortcut") as base:
        ui.launch(app)
        ax = ui.ax(app)
        # Send during startup, as soon as the primary has entered its runtime.
        archives.check(ui, base + r'''
            for i in {1..200}; do
                if /usr/sbin/lsof -a -c SheepLauncher -t ../.sheep-frontend.lock >/dev/null 2>&1; then exit 0; fi
                sleep .05
            done
            exit 61
        ''', "Primary launcher was not started")
        send(ui, base + 'cd ..\n', '--dir .')
        ax.get_by_id("instance/WoolSource").click(45)
        sidebar = ax.get_by_id("instance-sidebar", name="Selected instance: WoolSource")
        sidebar.wait_until_visible()
        remember(ui, base)
        visibility(ui, base, hide=True)
        send(ui, base, "")
        visibility(ui, base)
        sidebar.wait_until_visible()
        same_process(ui, base)
        # Concurrent senders must both terminate without spawning another owner.
        ui.shell(base + ENV + r'''
            "$exe" --dir "$SHEEP_DATA_DIR/instances/.." >/dev/null 2>&1 & a=$!
            "$exe" >/dev/null 2>&1 & b=$!
            wait "$a"
            wait "$b"
        ''', timeout=25)
        same_process(ui, base)
        sidebar.wait_until_visible()
        send(ui, base, "--launch", rejected=True)
        send(ui, base, "--launch WoolSource --offline ab", rejected=True)
        same_process(ui, base)
        ui.stop(app, menu=False)
        print("Same-root activation retained one launcher and its selection", flush=True)


def primary(ui, app, base, arguments):
    if app != "sheep" or ui.process is not None:
        raise AssertionError("Expected a stopped Sheep launcher")
    ui.app = app
    command = base + ENV + '\numask 077\nexec "$exe" ' + arguments
    ui.process = subprocess.Popen([*ui.remote, command], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    return ui.ax(app)


def cold_start(ui, app, base, arguments):
    ui.stop(app, menu=False)
    return primary(ui, app, base + '\ncd "$dir"\n', arguments)


def information(ui, app, *, help_text):
    with fixture(ui, app, "shortcut") as base:
        shell = base + ENV + r'''
            export SHEEP_DATA_DIR="relative-$tag"
            test ! -e "$SHEEP_DATA_DIR" && test ! -L "$SHEEP_DATA_DIR" || exit 1
            expect_invalid_options() {
                if diagnostic=$("$exe" "$@" 2>&1); then exit 74; else status=$?; fi
                test "$status" -eq 1 || exit 75
                test "$diagnostic" = "Invalid Sheep launch or import arguments." || exit 76
            }
        '''
        if help_text:
            shell += r'''
                output=$("$exe" --help)
                test "$output" = "$("$exe" -h)"
                test "$output" = "$("$exe" --help-all)"
                test "$output" = "$("$exe" --help --alive -- --unknown)"
                expect_invalid_options --help --dir
                expect_invalid_options --unknown -h
                expect_invalid_options --help-all --unknown
                for option in dir launch server world profile offline import show show-window alive help version; do
                    printf '%s\n' "$output" | grep -Eq -- "--$option([[:space:]]|$)"
                done
            '''
        else:
            shell += r'''
                output=$("$exe" --version)
                test "$output" = "$("$exe" -v)"
                test "$output" = "$("$exe" -h --version)"
                test "$output" = "$("$exe" -v --help-all)"
                expect_invalid_options --version --unknown
                expect_invalid_options --unknown --version
                expect_invalid_options -v --launch
                for key in CFBundleShortVersionString CFBundleVersion; do
                    version=$(plutil -extract "$key" raw "$rt/SheepLauncher.app/Contents/Info.plist")
                    test "$output" = "SheepLauncher $version"
                done
                [[ "$output" =~ ^SheepLauncher[[:space:]][0-9]+\.[0-9]+\.[0-9]+$ ]] || exit 73
            '''
        archives.check(ui, shell + r'''
            test ! -e "$SHEEP_DATA_DIR" && test ! -L "$SHEEP_DATA_DIR" || exit 77
            ! /usr/sbin/lsof -t ../.sheep-frontend.lock >/dev/null 2>&1
        ''', "CLI information did not exit cleanly before opening a launcher")


MOVED_LAYOUT = INSTALLED + r"""
    unset DYLD_FRAMEWORK_PATH DYLD_LIBRARY_PATH
    moved="$PWD/WoolSource/Moved Launcher $tag"
    bundle="$moved/SheepLauncher.app/Contents"
    standalone="$moved/Standalone Launcher"
    jars="$rt/SheepLauncher.app/Contents/Resources/jars"
    [[ -f "WoolSource/$tag" && ! -L "WoolSource/$tag" && ! -L WoolSource && ! -L "$moved" ]] || exit 64
    copy_bundle() {
        cp -RP "$rt/SheepLauncher.app" "$moved/SheepLauncher.app"
    }
    copy_standalone() {
        mkdir "$standalone"
        cp -p "$exe" "$standalone/SheepLauncher"
        cp -RP "$jars" "$standalone/jars"
    }
    check_copy() {
        executable="$1"
        [[ -x "$executable" && ! -L "$executable" && ! -L "$exe" && ! -L "$rt" ]] || exit 65
        [[ ! -L "$moved/SheepLauncher.app" && ! -L "$bundle" && ! -L "$bundle/MacOS" &&
           ! -L "$standalone" && ! -L "$jars" ]] || exit 65
        [[ ! "$exe" -ef "$executable" ]] || exit 65
        cmp -s "$exe" "$executable"
        [[ ! -e "${executable%/*}/sheep-backend" && ! -L "${executable%/*}/sheep-backend" ]] || exit 66
        helpers=$(cd "${executable%/*}/jars" && pwd -P)
        case "$helpers" in
            "$bundle/Resources/jars"|"$standalone/jars") ;;
            *) exit 66 ;;
        esac
        for name in JavaCheck NewLaunch NewLaunchLegacy; do
            [[ -s "$helpers/$name.jar" && ! -L "$helpers/$name.jar" && ! -L "$jars/$name.jar" ]] || exit 67
            [[ ! "$jars/$name.jar" -ef "$helpers/$name.jar" ]] || exit 67
            cmp -s "$jars/$name.jar" "$helpers/$name.jar"
        done
    }
"""


def package_relocation(ui, app):
    with archives.single_pane(ui, app), fixture(ui, app, "shortcut", unique=True) as base:
        layout = base + MOVED_LAYOUT + 'export SHEEP_DATA_DIR="$HOME/SheepQA/sheep"\n'
        # First discovery assigns a missing UUID. Seed one before taking the
        # byte-for-byte baseline so only the relocation workflow is measured.
        unchanged = layout + r"""
            cmp -s WoolSource/instance.cfg WoolSource/before-relocation || exit 71
            test ! -e WoolSource/.minecraft/logs/latest.log && test ! -L WoolSource/.minecraft/logs/latest.log || exit 72
        """
        archives.check(ui, layout + r"""
            test -f WoolSource/instance.cfg && test ! -L WoolSource/instance.cfg || exit 73
            printf 'uuid=%s\n' "${tag#copy-check-}" >> WoolSource/instance.cfg
            cp WoolSource/instance.cfg WoolSource/before-relocation
            mkdir "$moved"
            copy_bundle
            copy_standalone
            test -x "$rt/java17/bin/java"
            version=$(plutil -extract CFBundleShortVersionString raw "$bundle/Info.plist")
            help=$("$exe" --help)
            for executable in "$bundle/MacOS/SheepLauncher" "$standalone/SheepLauncher"; do
                check_copy "$executable"
                test "$("$executable" --version)" = "SheepLauncher $version"
                test "$("$executable" -h)" = "$help"
                probe=$("$rt/java17/bin/java" -jar "$helpers/JavaCheck.jar")
                printf '%s\n' "$probe" | grep -Eq '^java.version=17([.+-]|$)'
                printf '%s\n' "$probe" | grep -Eq '^os.arch=.+'
                check="$(dirname "$executable")/engine-checks"
                test -x "$rt/engine-checks" && test ! -L "$rt/engine-checks" || exit 69
                test ! -e "$check" && test ! -L "$check" || exit 70
                cp -p "$rt/engine-checks" "$check"
                cmp -s "$check" "$rt/engine-checks"
                checked=$(JAVA_HOME="$rt/java17" "$check" --ignored --exact \
                    backend::integration::relocated_launcher_checks_java 2>&1)
                printf '%s\n' "$checked" | grep -q 'test result: ok. 1 passed'
                cmp -s "$check" "$rt/engine-checks"
                rm -- "$check"
            done
            if /usr/bin/pgrep -x SheepLauncher >/dev/null; then exit 68; fi
        """, "The relocated bundle, standalone CLI or Java helpers did not match the installed Sheep build")
        ax = select_instance(ui, app)
        sidebar = ax.get_by_id("instance-sidebar", name="Selected instance: WoolSource")
        remember(ui, base)
        archives.check(ui, unchanged, "The initial launch changed the instance or started a game")
        for executable in ("$bundle/MacOS/SheepLauncher", "$standalone/SheepLauncher"):
            visibility(ui, base, hide=True)
            ui.shell(layout + f"""
                cmp -s "$exe" "{executable}"
                "{executable}" --dir "$SHEEP_DATA_DIR" >/dev/null 2>&1
            """, timeout=25)
            visibility(ui, base)
            sidebar.wait_until_visible()
            same_process(ui, base)
            archives.check(ui, unchanged, "Relocated activation changed the instance or started a game")
        ui.stop(app, menu=False)
        archives.check(ui, unchanged, "Closing after relocation changed the instance or started a game")
        print("Both relocated layouts preserved the CLI, Java helpers, original launcher and selection.", flush=True)


MOVED_OWNER = r"""
    owner="WoolSource/primary-$tag"
    lock=../.sheep-frontend.lock
    verify_owner() {
        check_copy "$target"
        [[ -f "$owner" && ! -L "$owner" && -f "$lock" && ! -L "$lock" ]] || exit 70
        launcher=$(cat "$owner")
        [[ "$launcher" =~ ^[1-9][0-9]*$ ]] || exit 71
        test "$(/usr/bin/pgrep -x SheepLauncher)" = "$launcher"
        ! /usr/bin/pgrep -x sheep-backend >/dev/null || exit 72
        test "$(/usr/sbin/lsof -a -p "$launcher" -d txt -t "$target")" = "$launcher"
        test "$(/usr/sbin/lsof -t "$lock" | sort -u)" = "$launcher"
        /usr/bin/perl -MFcntl=:flock -MErrno=EWOULDBLOCK -e '
            open my $lock, "<", $ARGV[0] or die;
            die if flock($lock, LOCK_EX | LOCK_NB) || $! != EWOULDBLOCK;
        ' "$lock"
    }
"""


# The fresh fixture pins only Minecraft. A normal online launch resolves its
# runtime and caches metadata before the title appears. Compare the entire
# resolved profile with the requested version and the two metadata files.
MOVED_PROFILE = r"""
    manifest=WoolSource/mmc-pack.json
    [[ -f "$manifest" && ! -L "$manifest" ]] || exit 81
    set -C
    cat "$manifest" > "$moved/pack.resolved"
    [[ ! -L ../meta && ! -L ../meta/net.minecraft && ! -L ../meta/org.lwjgl3 ]] || exit 81
    /usr/bin/perl -Mstrict -MJSON::PP -e '
        sub document {
            my ($path) = @_;
            die unless -f $path && !-l $path;
            open my $input, "<", $path or die;
            local $/;
            return decode_json(<$input>);
        }
        sub resolve {
            my ($entry) = @_;
            my $data = document("../meta/$entry->{uid}/$entry->{version}.json");
            die unless $data->{uid} eq $entry->{uid} && $data->{version} eq $entry->{version};
            for my $key (qw(name version requires conflicts volatile)) {
                my $value = $data->{$key};
                next unless $value;
                next if ref($value) eq "ARRAY" && !@$value;
                $entry->{"cached" . ucfirst($key)} = $value;
            }
        }
        my $json = JSON::PP->new->canonical;
        my $expected = document($ARGV[0]);
        my $mc = $expected->{components}[0];
        die unless $mc->{uid} eq "net.minecraft" && $mc->{version} eq "1.20.1";
        resolve($mc);
        my ($dependency) = grep { $_->{uid} eq "org.lwjgl3" } @{$mc->{cachedRequires}};
        my $version = $dependency->{equals} || $dependency->{suggests};
        die unless $version =~ /\A[0-9]+\.[0-9]+\.[0-9]+\z/;
        my $runtime = {uid => "org.lwjgl3", version => $version, dependencyOnly => JSON::PP::true};
        resolve($runtime);
        unshift @{$expected->{components}}, $runtime;
        die unless $json->encode(document($ARGV[1])) eq $json->encode($expected);
    ' "$moved/pack.before" "$moved/pack.resolved" 2>/dev/null || exit 82
    cmp -s "$manifest" "$moved/pack.resolved" || exit 83
"""


def finish_moved(ui, base):
    # The installed app's quit helper cannot target either relocated executable.
    # A cleanup signal is never a successful automatic exit.
    process = ui.process
    if process.poll() is None:
        try:
            archives.check(ui, base + 'verify_owner\nkill -TERM "$launcher"\n',
                           "Could not safely stop the tagged relocated launcher")
            process.wait(timeout=35)
        except (AssertionError, OSError, subprocess.SubprocessError):
            # Keep the registered app's quit helper out of this failure path.
            # The fixture guards independently wait for lock release before restoring.
            ui.process = None
            ui.qa_fixture_blocked = True
            raise RuntimeError("Relocated launcher shutdown is unconfirmed. Preserve guest backups.") from None
    ui.process = None
    archives.check(ui, base + r"""
        ! /usr/bin/pgrep -x SheepLauncher >/dev/null || exit 73
        [[ -f "$lock" && ! -L "$lock" ]] || exit 74
        /usr/bin/perl -MFcntl=:flock -e '
            open my $lock, "<", $ARGV[0] or die;
            flock($lock, LOCK_EX | LOCK_NB) or die;
        ' "$lock"
        ! /usr/sbin/lsof -t +D WoolSource >/dev/null 2>&1 || exit 75
    """, "Relocated launcher or game still owns the fixture or its lock")


def package_launch(ui, app, *, standalone):
    if app != "sheep" or ui.process is not None:
        raise AssertionError("Expected a stopped Sheep launcher")
    game.wait_before_launch(ui)
    with archives.single_pane(ui, app), preserve_workspace(ui, app) as root:
        target = "$standalone/SheepLauncher" if standalone else "$bundle/MacOS/SheepLauncher"
        base = fixture_paths(root) + MOVED_LAYOUT + f'target="{target}"\n' + MOVED_OWNER + PROCESS
        copy = "copy_standalone" if standalone else "copy_bundle"
        archives.check(ui, base + f'mkdir "$moved"\n{copy}\n' + r"""
            check_copy "$target"
            ! /usr/bin/pgrep -x SheepLauncher >/dev/null || exit 76
            ! /usr/bin/pgrep -x sheep-backend >/dev/null || exit 77
            ! /usr/sbin/lsof -t "$lock" >/dev/null 2>&1 || exit 78
            [[ ! -e "$log" && ! -L "$log" && ! -e "$owner" && ! -L "$owner" ]] || exit 79
            printf '%s\n' "uuid=${tag#copy-check-}" 'OverrideMiscellaneous=true' 'CloseAfterLaunch=false' \
                'QuitAfterGameStop=true' 'OverrideConsole=true' 'ShowConsole=false' \
                'ShowConsoleOnError=false' >> "$cfg"
            cp WoolSource/mmc-pack.json "$moved/pack.before"
            cp "$cfg" "$moved/settings.before"
        """, "Could not prepare a fresh signed-in game and verified relocated package")
        game.mark_launch(ui, base)
        command = base + r"""
            umask 077
            unset SHEEP_DATA_DIR
            for variable in ${!DYLD_@}; do unset "$variable"; done
            check_copy "$target"
            set -C
            printf '%s\n' "$$" > "$owner"
            cd "$moved"
            exec "$target" --dir "$HOME/SheepQA/sheep" --launch WoolSource
        """
        ui.app = app
        ui.process = subprocess.Popen([*ui.remote, command], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        try:
            # Only the installed executable is trusted by the AX helper. Check
            # the moved app through its owned processes and in-memory title screen.
            wait_game(ui, base)
            archives.check(ui, base + r"""
                verify_owner
                game_owner
                test "$(ps -p "$pid" -o ppid= | awk '{print $1}')" = "$launcher"
                test "$(/usr/sbin/lsof -a -p "$pid" -t "$helpers/NewLaunch.jar" | sort -u)" = "$pid"
                ! /usr/sbin/lsof -a -p "$pid" -t "$jars/NewLaunch.jar" >/dev/null 2>&1 || exit 80
            """, "The moved launcher did not own the signed-in client and its relocated NewLaunch.jar")
            archives.check(ui, base + MOVED_PROFILE, "Unexpected Minecraft or runtime component after launch")
            quit_game(ui, base)
            try:
                result = ui.process.wait(timeout=40)
            except subprocess.TimeoutExpired:
                raise AssertionError("The relocated launcher did not quit automatically.") from None
            if result:
                raise AssertionError("The relocated launcher exited abnormally.")
        finally:
            finish_moved(ui, base)

        persisted = base + r"""
            check_copy "$target"
            cmp -s WoolSource/mmc-pack.json "$moved/pack.resolved" || exit 83
            grep -Fxq 'QuitAfterGameStop=true' "$cfg" || exit 84
            grep -q 'Stopping!' "$log" || exit 85
        """
        archives.check(ui, persisted + r"""
            grep -q '] SheepLauncher stopped$' ../logs/SheepLauncher-0.log || exit 86
            # A game can reorder the INI and add its header and playtime fields.
            stable_settings() {
                LC_ALL=C sort "$1" |
                    sed -E '/^(lastLaunchTime|lastTimePlayed|totalTimePlayed|ConfigVersion)=|^\[General\]$/d'
            }
            stable_settings "$cfg" | cmp -s - <(stable_settings "$moved/settings.before") || exit 87
            cp "$cfg" "$moved/settings.after"
        """, "Game shutdown changed the fixture or the original package")
        ax = select_instance(ui, app)
        ax.get_by_id("sidebar-launch", name="Launch").wait_until_actionable(40)
        reopened = persisted + 'cmp -s "$cfg" "$moved/settings.after" || exit 88\n'
        archives.check(ui, reopened + r"""
            installed=$(/usr/bin/pgrep -x SheepLauncher)
            test "$(/usr/sbin/lsof -a -p "$installed" -d txt -t "$exe")" = "$installed"
            test "$(/usr/sbin/lsof -t "$lock" | sort -u)" = "$installed"
        """, "The installed launcher did not reopen the same instance and settings")
        ui.stop(app, menu=False)
        archives.check(ui, reopened, "Reopening changed the saved instance or package")
        print("Verified the moved primary, signed-in game, relocated JAR, automatic quit and installed reopening.",
              flush=True)


def startup_marker(ui, app):
    with archives.single_pane(ui, app), fixture(ui, app, "shortcut") as base:
        setup = base + ENV + r'''
            marker=../live.check
            version=$("$exe" --version)
            expected=pl$(printf %s "$SHEEP_DATA_DIR-${version#SheepLauncher }" | shasum -a 1 | cut -c1-12)
        '''
        archives.check(ui, setup + 'test ! -e "$marker" && test ! -L "$marker"', "Startup marker already exists")
        try:
            ui.launch(app)
            ui.ax(app).get_by_id("instance/WoolSource").wait_until_visible(45)
            archives.check(ui, setup + 'test ! -e "$marker"', "Startup wrote an unsolicited marker")
            ui.stop(app, menu=True)
            ax = primary(ui, app, base, "--alive")
            ax.get_by_id("instance/WoolSource").wait_until_visible(45)
            remember(ui, base)
            archives.check(ui, setup + r'''
                test -f "$marker" && test ! -L "$marker" || exit 1
                printf %s "$expected" | cmp -s - "$marker"
                stat -f '%i %m' "$marker" > "WoolSource/marker-$tag"
            ''', "The startup marker did not match the data directory and version")
            send(ui, base, "--alive")
            same_process(ui, base)
            ui.stop(app, menu=True)
            archives.check(ui, setup + r'''
                stat -f '%i %m' "$marker" | cmp -s - "WoolSource/marker-$tag"
                printf %s "$expected" | cmp -s - "$marker"
            ''', "Forwarding activation rewrote the original startup marker")
        finally:
            archives.check(ui, setup + r'''
                if [[ -f "$marker" && ! -L "$marker" ]] && printf %s "$expected" | cmp -s - "$marker"; then
                    rm -- "$marker"
                fi
            ''', "Failed to remove the exact synthetic startup marker")


def data_directory(ui, app):
    with archives.single_pane(ui, app), fixture(ui, app, "shortcut") as base:
        ax = primary(ui, app, base, "-d ..")
        ax.get_by_id("instance/WoolSource").click(45)
        ax.get_by_id("instance-sidebar", name="Selected instance: WoolSource").wait_until_visible()
        remember(ui, base)
        send(ui, base, '--dir="$SHEEP_DATA_DIR/instances/.."')
        send(ui, base, '--dir .. -d ..', rejected=True)
        send(ui, base, '--dir', rejected=True)
        same_process(ui, base)
        ui.stop(app, menu=True)


def show_instance(ui, app):
    from ..java.instance_download import editor_close_position
    from .lifetime import wait_for_windows

    with archives.single_pane(ui, app), fixture(ui, app, "shortcut") as base:
        archives.check(ui, base + r'''
            printf 'notes=Target orchard\n' >> WoolSource/instance.cfg
            test ! -e WoolSource/.minecraft/logs/latest.log
        ''', "Could not prepare a distinct instance editor")
        ax = primary(ui, app, base, "--show WoolSource")
        for warm in (False, True):
            if warm:
                send(ui, base, "--show=WoolSource")
            ax.get_by_id("editor-nav-Notes", name="Notes").click(45)
            ax.get_by_id("instance-notes-field").run("value", timeout=20, value="Target orchard")
            if not warm:
                remember(ui, base)
            _, home = wait_for_windows(ui, 2)
            if warm and home != original:
                raise AssertionError("Expected the reopened editor above the same library window")
            original = home
            print("Closing forwarded editor" if warm else "Closing startup editor", flush=True)
            position = editor_close_position(ui)
            ui.screen.mouseMove(*position)
            time.sleep(.15)
            ui.screen.mousePress(1)
            wait_for_windows(ui, 1, home)
            ax.get_by_id("instance/WoolSource").wait_until_visible(20)
            ax.get_by_id("editor-nav-Notes").expect_absent()
            same_process(ui, base)
        # Close the local client before the listener sees end of input. The next
        # real CLI activation waits behind it and confirms the queue was drained.
        archives.check(ui, base + r"""
            test -f ../../.guest-only && test ! -L ../../.guest-only && test ! -L ../.sheep-frontend.lock || exit 1
            /usr/sbin/lsof -a -c SheepLauncher -t ../.sheep-frontend.lock | cmp -s - "WoolSource/primary-$tag"
            /usr/bin/perl -MIO::Socket::UNIX -MSocket=SOCK_STREAM -e '
                my $peer = <STDIN>;
                die unless $peer =~ m{^(/tmp/sheep-open-[a-zA-Z0-9_-]+)/open\z};
                my $folder = $1;
                die unless -d $folder && -o $folder && !-l $folder && !((stat $folder)[2] & 077);
                die unless -S $peer && -o $peer && !-l $peer;
                my $client = IO::Socket::UNIX->new(Type => SOCK_STREAM, Peer => $peer) or die;
                print $client q|{"command":"show","id":"WoolSource"}| or die;
                close $client or die;
            ' < ../.sheep-frontend.lock
        """, "Could not submit the disconnected fixture request")
        send(ui, base, "")
        wait_for_windows(ui, 1, home)
        ax.get_by_id("instance/WoolSource").wait_until_visible(20)
        ax.get_by_id("editor-nav-Notes").expect_absent()
        same_process(ui, base)
        send(ui, base, "--show qa-missing-instance")
        archives.dismiss_launcher_error(ax, "Instance not found.")
        send(ui, base, "--show ../WoolSource", rejected=True)
        send(ui, base, "--show WoolSource --launch WoolSource", rejected=True)
        wait_for_windows(ui, 1, home)
        ax.get_by_id("editor-nav-Notes").expect_absent()
        same_process(ui, base)
        ui.stop(app, menu=False)
        archives.check(ui, base + r'''
            grep -Fxq 'notes=Target orchard' WoolSource/instance.cfg
            test ! -e WoolSource/.minecraft/logs/latest.log
        ''', "Showing the instance edited its notes or launched the game")


def visible_launch(ui, app):
    with archives.single_pane(ui, app), preserve_workspace(ui, app) as base:
        base += r'''
            cfg=WoolSource/instance.cfg
            log=WoolSource/.minecraft/logs/latest.log
            test -f "WoolSource/$tag" && test -f "$cfg" && test ! -L "$cfg" || exit 70
        '''
        archives.check(ui, base + r'''
            printf '%s\n' 'OverrideMiscellaneous=true' 'CloseAfterLaunch=true' 'QuitAfterGameStop=false' \
                'OverrideConsole=true' 'ShowConsole=false' 'ShowConsoleOnError=false' >> "$cfg"
            test ! -e "$log" && test ! -L "$log" || exit 1
        ''', "Could not prepare the game-only preference")
        game.mark_launch(ui, base)
        ax = primary(ui, app, base, "--show-window -l WoolSource")
        wait_game(ui, base)
        try:
            remember(ui, base)
            ax.get_by_id("new-tab").wait_until_visible(20)
            ax.get_by_id("game-only-presentation").expect_absent()
            ax.get_by_id("game-only-show-launcher").expect_absent()
            same_process(ui, base)
        finally:
            quit_game(ui, base)
        ax.get_by_id("instance/WoolSource").wait_until_visible(30)
        ui.stop(app, menu=False)
        archives.check(ui, base + r'''
            grep -iqx CloseAfterLaunch=true "$cfg"
            grep -iqx OverrideMiscellaneous=true "$cfg"
            grep -q 'Stopping!' "$log"
            ! /usr/sbin/lsof -t "$log" >/dev/null 2>&1
        ''', "The visibility override changed preferences or left Minecraft running")


def archive_draft(ax, stem):
    form = ax.within("creation-dialog")
    form.get_by_id("creation-source/import", name="Import, selected").wait_until_visible(45)
    archives.source_field(form).run("value", value="")
    archives.name_field(form).run("value", value=stem)
    return form, archives.submit(form).wait_until_actionable()


def cli_import(ui, app):
    with archives.single_pane(ui, app), archives.sample(ui, app) as (_, base, key):
        archives.check(ui, base + r'''
            mkdir -p "$dir/overrides/config"
            cp "$src/config/$key" "$dir/overrides/config/"
            cd "$dir"
            printf '{"formatVersion":1,"game":"minecraft","versionId":"wool1","name":"%s","files":[],"dependencies":{"minecraft":"1.21.1"}}' "$key" > modrinth.index.json
            zip -qr "$key.mrpack" modrinth.index.json overrides
            cp "$key.mrpack" "Wool Draft.mrpack"
        ''', "Could not prepare the cold-start archives")
        send(ui, base, "--import", rejected=True)
        send(ui, base, '--import "$dir/missing.zip"', rejected=True)
        ax = cold_start(ui, app, base, '--import "Wool Draft.mrpack" "https://example.invalid/Wool.mrpack"')
        form, _ = archive_draft(ax, "Wool Draft")
        archives.action(form, "creation-import-cancel", "Cancel").click()
        form, _ = archive_draft(ax, "Wool")
        archives.cancel(ax, form)
        archives.unchanged(ui, base)
        ax = cold_start(ui, app, base, '"$key.mrpack"')
        _, submit = archive_draft(ax, key)
        remember(ui, base)
        submit.click()
        archives.persisted(ui, app, ax, base, key, mrpack=True)
        print("CLI imports resolved local names, cancelled queued drafts and retained the accepted pack.", flush=True)


def link_launcher_import(ui, app):
    with archives.single_pane(ui, app), archives.sample(ui, app) as (_, base, _):
        ax = cold_start(ui, app, base,
                        '-I "sheeplauncher://import?url=https%3A%2F%2Fexample.invalid%2FQuery.zip" '
                        '"prismlauncher://import/https%3A%2F%2Fexample.invalid%2FPath.mrpack"')
        form, _ = archive_draft(ax, "Query")
        archives.action(form, "creation-import-cancel", "Cancel").click()
        form, _ = archive_draft(ax, "Path")
        archives.cancel(ax, form)
        remember(ui, base)
        for target, error in (
            ("sheeplauncher://import", "Enter a direct HTTPS archive URL."),
            ("prismlauncher://import?url=http%3A%2F%2Fexample.invalid%2FBlocked.zip",
             "Use a direct HTTPS download link without credentials. Import CurseForge files from disk."),
        ):
            send(ui, base, f'-I "{target}"')
            ax.get_by_id("launcher-error", name=error).wait_until_visible()
            ax.get_by_id("creation-dialog").expect_absent()
            ax.get_by_id("launcher-error-close").click()
        same_process(ui, base)
        archives.unchanged(ui, base)
        print("Launcher query and path links required confirmation. Invalid targets created no instance.", flush=True)


def env_data_root(ui, app):
    with archives.single_pane(ui, app), fixture(ui, app, "shortcut") as base:
        archives.check(ui, base + ENV + r'''
            bad="relative-$tag"
            test ! -e "$bad" && test ! -L "$bad" || exit 1
            if error=$(SHEEP_DATA_DIR="$bad" "$exe" 2>&1); then exit 70; else test "$?" = 1; fi
            test "$error" = 'SHEEP_DATA_DIR must be an absolute path.'
            test ! -e "$bad" && test ! -L "$bad" || exit 1
        ''', "Relative environment data root was not rejected before startup")
        ui.launch(app)
        ax = ui.ax(app)
        ax.get_by_id("instance/WoolSource").click(45)
        sidebar = ax.get_by_id("instance-sidebar", name="Selected instance: WoolSource")
        sidebar.wait_until_visible()
        remember(ui, base)
        archives.check(ui, base + ENV + r'''
            /usr/sbin/lsof -a -c SheepLauncher -t "$SHEEP_DATA_DIR/.sheep-frontend.lock" | cmp -s - "WoolSource/primary-$tag"
            SHEEP_DATA_DIR="relative-$tag" "$exe" --dir .. >/dev/null 2>&1
            test ! -e "relative-$tag" && test ! -L "relative-$tag" || exit 1
        ''', "The enrolled environment root owner did not receive the explicit directory override")
        same_process(ui, base)
        sidebar.wait_until_visible()
        ui.stop(app, menu=False)
        print("Verified the data root lock, explicit directory precedence and invalid environment rejection.", flush=True)


def forward_import(ui, app):
    with archives.sample(ui, app) as (ax, base, key):
        archives.check(ui, base + r'''
            mkdir -p "$dir/overrides/config" "$dir/wrapped/.minecraft/config"
            cp "$src/config/$key" "$dir/overrides/config/"
            cp "$src/config/$key" "$dir/wrapped/.minecraft/config/"
            cp WoolSource/{instance.cfg,mmc-pack.json} "$dir/wrapped/"
            cd "$dir"
            printf '{"formatVersion":1,"game":"minecraft","versionId":"wool1","name":"%s","files":[],"dependencies":{"minecraft":"1.21.1"}}' "$key" > modrinth.index.json
            zip -qr "$key.mrpack" modrinth.index.json overrides
            zip -qr "Wool Pack.zip" wrapped
            printf '%s' '{"schemaVersion":1,"id":"qa_canopy","version":"1.0","name":"QA Canopy","environment":"*","depends":{"fabricloader":"*"}}' > fabric.mod.json
            zip -q Canopy.jar fabric.mod.json
        ''', "Could not build synthetic forwarded archives")
        remember(ui, base)
        cwd = base + 'cd "$dir"\n'
        send(ui, cwd, '--import "Wool Pack.zip" -I "https://example.invalid/Wool.mrpack"')
        dialog = ax.within("creation-dialog")
        # The shared form hides archive paths and URLs from accessibility.
        # Verify the derived name and the availability of the real action.
        def queued_archive(stem):
            print(f"Awaiting forwarded archive draft for {stem}", flush=True)
            dialog.get_by_id("creation-source/import", name="Import, selected").wait_until_visible(30)
            archives.source_field(dialog).run("value", value="")
            archives.name_field(dialog).run("value", value=stem)
            return archives.submit(dialog).wait_until_actionable()

        queued_archive("Wool Pack")
        archives.action(dialog, "creation-import-cancel", "Cancel").click()
        queued_archive("Wool")
        archives.cancel(ax, dialog)
        send(ui, cwd, '-I "sheeplauncher://import?url=https%3A%2F%2Fexample.invalid%2FNext.zip"')
        queued_archive("Next")
        archives.cancel(ax, dialog)
        # Force LaunchServices to start a fresh process with an Apple event
        # while the original launcher owns the data root.
        archives.check(ui, cwd + ENV + r"""
            /usr/bin/open -n -W -a "$rt/SheepLauncher.app" --env "SHEEP_DATA_DIR=$SHEEP_DATA_DIR" \
                --env "DYLD_FRAMEWORK_PATH=$rt/lib" --env "DYLD_LIBRARY_PATH=$rt/lib" \
                "sheeplauncher://import?url=https%3A%2F%2Fexample.invalid%2FNative.zip"
        """, "LaunchServices could not forward the synthetic URL")
        queued_archive("Native")
        archives.cancel(ax, dialog)
        same_process(ui, base)
        print("Queued local and URL imports and native launcher URL cancelled", flush=True)
        print("Awaiting exact forwarded Modrinth project selection", flush=True)
        send(ui, cwd, "-I 'modrinth://modpack/%42YfVnHa7/'")
        dialog.get_by_id("creation-source/modrinth", name="Modrinth, selected").wait_until_visible(25)
        dialog.get_by_id("pack-project-name", name="Simply Optimized").wait_until_visible(50)
        dialog.get_by_id("pack-version/0").wait_until_actionable(45)
        dialog.get_by_id("creation-save-modpack", name="Choose Modpack").wait_until_actionable(45).click()
        dialog.get_by_id("confirm-dialog", name="Create Instance").wait_until_actionable(45)
        archives.action(dialog, "close-dialog", "Cancel").click()
        ax.get_by_id("creation-dialog").expect_absent()
        send(ui, cwd, "-I 'modrinth://modpack//sop'")
        ax.get_by_id(
            "launcher-error", name="Unsupported Modrinth link. Use modrinth://modpack/<project>."
        ).wait_until_visible()
        ax.get_by_id("creation-dialog").expect_absent()
        ax.get_by_id("launcher-error-close").click()
        print("Awaiting forwarded resource-target-file", flush=True)
        send(ui, cwd, "Canopy.jar")
        resource = ax.within("resource-target-dialog")
        resource.get_by_id("resource-target-file", name="File: Canopy.jar").wait_until_visible(30)
        resource.get_by_id("resource-target-cancel", name="Cancel").click()
        ax.get_by_id("resource-target-dialog").expect_absent()
        archives.unchanged(ui, base)
        archives.check(ui, base + 'test ! -e "$src/mods/Canopy.jar"', "Cancel installed a resource")
        same_process(ui, base)
        send(ui, cwd, '"$key.mrpack"')
        submit = queued_archive(key)
        same_process(ui, base)
        submit.click()
        archives.persisted(ui, app, ax, base, key, mrpack=True)


@contextmanager
def launch_fixture(ui, app, *, playable=True):
    with preserve_workspace(ui, app, playable=playable) as root:
        base = root + r'''
            cfg=WoolSource/instance.cfg
            log=WoolSource/.minecraft/logs/latest.log
            world="WoolSource/.minecraft/saves/New World"
            test -f "WoolSource/$tag" && test ! -L "$cfg" || exit 61
        '''
        archives.check(ui, base + r'''
            printf 'OverrideConsole=true\nShowConsole=false\nShowConsoleOnError=false\n' >> "$cfg"
            test ! -e "$log" && test ! -e "$world" || exit 1
        ''', "Launch fixture was not fresh")
        ax = select_instance(ui, app)
        if playable:
            enable_sidebar_actions(ax, "stop")
        remember(ui, base)
        yield base, ax


def forward_launch_validation(ui, app):
    with launch_fixture(ui, app, playable=False) as (base, ax):
        for command, message in (
            ("--launch qa-no-instance", "Launch instance not found."),
            ("-l WoolSource -a qa" + uuid.uuid4().hex[:13], "Launch profile not found."),
        ):
            send(ui, base, command)
            archives.dismiss_launcher_error(ax, message)
            print("Forwarded request validation dialog dismissed", flush=True)
            same_process(ui, base)
            archives.check(ui, base + 'test ! -e "$log"', "Invalid forwarding started Minecraft")
        print("Missing instance and profile rejected in the original window", flush=True)

        game.mark_launch(ui, base)
        send(ui, base, "--launch WoolSource --world qa-no-save")
        deadline = time.monotonic() + 30
        while game.rate_limit(ui, base) != "failed-validation":
            if time.monotonic() >= deadline:
                raise AssertionError("The primary launcher did not reject the missing world")
            time.sleep(.2)
        ax.get_by_id("instance-sidebar", name="Selected instance: WoolSource").wait_until_visible(30)
        expect_console_diagnostic(ax, "Choose an existing world in this instance's saves folder.")
        same_process(ui, base)
        archives.check(ui, base + 'test ! -e "$log"', "Missing world started Minecraft")
        print("Missing save rejected and logged in the original process", flush=True)


def invalidate_instance_root(ui, base):
    # A folder containing instance.cfg cannot be the library root. This is
    # independent of group metadata, which is optional during discovery.
    guard = base + '\nblocker=./instance.cfg\n'
    archives.check(ui, guard + r"""
        test ! -e "$blocker" && test ! -L "$blocker" || exit 73
        mkdir -m 700 "$blocker"
        set -C
        : > "$blocker/$tag"
    """, "Could not isolate the synthetic library failure")
    return guard + r"""
        test ! -L "$blocker" || exit 75
        if test -e "$blocker"; then
            test -d "$blocker" && test -f "$blocker/$tag" && test ! -L "$blocker/$tag" || exit 75
            unlink "$blocker/$tag"
            rmdir "$blocker"
        fi
    """


def failed_startup_recovery(ui, app):
    from ..engine import held_engine
    from ..launcher_settings.engine_preferences import ROOT_ERROR

    with archives.single_pane(ui, app), fixture(ui, app, "failed_startup", unique=True) as base:
        guard = base + ENV + r"""
            marker=../live.check
            version=$("$exe" --version)
            expected=pl$(printf %s "$SHEEP_DATA_DIR-${version#SheepLauncher }" | shasum -a 1 | cut -c1-12)
        """
        # A root that looks like an instance fails engine initialization
        # after the single-instance listener has acquired the data directory.
        archives.check(ui, guard + r"""
            if pgrep -x SheepLauncher >/dev/null; then exit 71; fi
            test ! -e "$marker" && test ! -L "$marker" || exit 72
            set -C
            printf '%s\n' 'touch attempted' 'exit 74' > WoolSource/.minecraft/qa-replay.sh
            printf '%s\n' "uuid=${tag#copy-check-}" OverrideCommands=true \
                'PreLoadCommand=/bin/sh qa-replay.sh' >> WoolSource/instance.cfg
            (cd WoolSource && zip -q unopened.zip instance.cfg)
        """, "Could not isolate the startup failure fixture")
        release = invalidate_instance_root(ui, guard)
        try:
            ax = primary(ui, app, base, "--alive --launch WoolSource")
            panel = ax.within("launcher-error-dialog")
            panel.get_by_id("launcher-error", name=ROOT_ERROR).wait_until_visible(45)
            retry = panel.get_by_id("refresh-library", name="Retry").wait_until_actionable()
            if not {"AXButton", "AXPress", "id"}.issubset(retry.inspect()):
                raise AssertionError("The startup recovery action is inaccessible")
            remember(ui, base)

            def rejected_while_unavailable():
                for command in ("--show WoolSource", "--launch WoolSource", "--import WoolSource/unopened.zip",
                                '--data "$SHEEP_DATA_DIR" --launch "${tag#copy-check-}"'):
                    send(ui, base, command, rejected=True)
                send(ui, base, "")
                same_process(ui, base)

            rejected_while_unavailable()
            with held_engine(ui, operation="startup"):
                retry.wait_until_actionable().click()
                ax.get_by_id("launcher-error-dialog").expect_absent()
                rejected_while_unavailable()
                ax.get_by_id("launcher-error-dialog").expect_absent()
            panel.get_by_id("launcher-error", name=ROOT_ERROR).wait_until_visible(45)
            retry.wait_until_actionable()
            print("With startup failed and while Retry was opening the engine, only activation succeeded.", flush=True)
            archives.check(ui, guard + 'test ! -e "$marker"', "Failed startup wrote the live marker")
            archives.check(ui, release, "Could not restore the tagged library folder")
            retry.click()
            ax.get_by_id("launcher-error-dialog").expect_absent()
            ax.get_by_id("instance/WoolSource").wait_until_actionable(45).click()
            ax.get_by_id("sidebar-launch", name="Launch").wait_until_actionable(20)
            time.sleep(1)
            ax.get_by_id("creation-dialog").expect_absent()
            ax.get_by_id("editor-nav-Notes").expect_absent()
            ax.get_by_id("launcher-error-dialog").expect_absent()
            archives.check(ui, guard + r"""
                test ! -e WoolSource/.minecraft/attempted
                test ! -e WoolSource/.minecraft/logs/latest.log
                test -f "$marker" && test ! -L "$marker" || exit 76
                printf %s "$expected" | cmp -s - "$marker"
            """, "Retry replayed an old launch or lost the requested startup marker")
            send(ui, base, "--show WoolSource")
            ax.get_by_id("editor-nav-Notes", name="Notes").wait_until_actionable(30)
            same_process(ui, base)
            ui.stop(app, menu=False)
            archives.check(ui, base + "test ! -e WoolSource/.minecraft/attempted", "The launch ran after recovery")
        finally:
            try:
                if ui.process and ui.process.poll() is None:
                    ui.stop(app, menu=False)
            finally:
                archives.check(ui, release + r"""
                    if test -f "$marker" && test ! -L "$marker" && printf %s "$expected" | cmp -s - "$marker"; then
                        unlink "$marker"
                    fi
                """, "Failed to clean up the tagged startup fixture")
        print("Startup failure rejected pending work, retained activation and honored --alive after Retry.", flush=True)


def failed_launch_recovery(ui, app):
    from ..launcher_settings.engine_preferences import ROOT_ERROR
    from ..instance_management.group_icon import groups
    from ..launching.restart import wait_for_marker

    with archives.single_pane(ui, app), groups(ui, app) as (base, _):
        base += r'''
            cfg=WoolSource/instance.cfg
            game=WoolSource/.minecraft
            test -f "$cfg" && test ! -L "$cfg" && test ! -L "$game" || exit 1
        '''
        archives.check(ui, base + r'''
            set -C
            cat > "$game/qa-recovery.sh" <<'SCRIPT'
set -eu
if test -f fresh; then echo fresh; else echo stale; fi >> attempts
exit 73
SCRIPT
            printf '%s\n' 'OverrideCommands=true' 'PreLoadCommand=/bin/sh qa-recovery.sh' \
                'OverrideConsole=true' 'ShowConsole=false' 'ShowConsoleOnError=false' >> "$cfg"
            test ! -e "$game/attempts" && test ! -e "$game/fresh" || exit 1
            cp "$groups" "WoolSource/groups-$tag"
        ''', "Could not prepare the forwarded launch recovery fixture")
        ax = select_instance(ui, app)
        remember(ui, base)
        release = invalidate_instance_root(ui, base)
        try:
            send(ui, base, "--launch WoolSource")
            wait_for_marker(ui, base, (
                "grep -Fq 'Cancelled pending instance requests after library load failed.' "
                "../logs/SheepLauncher-0.log"
            ), "The original launcher did not reject the pending launch request", timeout=30)
            archives.dismiss_launcher_error(ax, ROOT_ERROR)
            same_process(ui, base)
            archives.check(ui, base + r'''
                test -f "./instance.cfg/$tag" && test ! -L ./instance.cfg || exit 75
                cmp -s "WoolSource/groups-$tag" "$groups"
                test ! -e "$game/attempts"
                sed -i '' 's/^name=WoolSource$/name=Recovered orchard/' "$cfg"
            ''', "The rejected launch ran or changed the fixture")
        finally:
            archives.check(ui, release, "Could not restore the tagged library folder")
        ax.get_by_id("new-tab").click()
        card = ax.get_by_id("instance/WoolSource", name="Recovered orchard")
        card.wait_until_actionable(30).click()
        ax.get_by_id("instance-sidebar", name="Selected instance: Recovered orchard").wait_until_visible()
        ax.get_by_id("sidebar-launch", name="Launch").wait_until_actionable()
        same_process(ui, base)
        archives.check(ui, base + r'''
            test ! -e "$game/attempts" && test ! -e "$game/logs/latest.log" || exit 1
            set -C
            echo ready > "$game/fresh"
        ''', "A repaired library replayed the rejected launch")
        game.mark_launch(ui, base)
        send(ui, base, "--launch WoolSource")
        wait_for_marker(ui, base, 'test -s "$game/attempts"', "The new request did not reach pre-load", timeout=60)
        deadline = time.monotonic() + 30
        while game.rate_limit(ui, base) != "failed-preparation":
            if time.monotonic() >= deadline:
                raise AssertionError("Fresh request did not finish in the pre-load phase")
            time.sleep(.2)
        archives.check(ui, base + r'''
            printf 'fresh\n' | cmp -s - "$game/attempts"
            test ! -e "$game/logs/latest.log"
            cmp -s "WoolSource/groups-$tag" "$groups"
        ''', "The fresh request ran more than once or launched the game")
        same_process(ui, base)
        ax.get_by_id("instance-sidebar", name="Selected instance: Recovered orchard").wait_until_visible(30)
        print("Recovered instance selected after exactly one fresh pre-load failure.", flush=True)
        expect_console_diagnostic(ax, "Pre-Load command failed with code 73.")
        same_process(ui, base)
        ui.stop(app, menu=False)
        archives.check(ui, base + r'''
            printf 'fresh\n' | cmp -s - "$game/attempts"
            test ! -e "$game/logs/latest.log"
            cmp -s "WoolSource/groups-$tag" "$groups"
        ''', "Expected exactly one fresh attempt with unchanged groups and no game")
        print("A failed launch stayed cancelled through repair, refresh and selection until a new request", flush=True)


def forward_launch(ui, app, *, temporary=False):
    with launch_fixture(ui, app) as (base, ax):
        # Only the guest resolves and compares the secondary profile name.
        game.mark_launch(ui, base)
        send(ui, base + game.profile_settings(True), '--launch WoolSource --profile "$player"')
        game.wait_for(ui, base, r'''grep -q 'Setting user: ' "$log" &&
            /usr/sbin/lsof -a -c java -t "$log" 2>/dev/null | grep -q .''',
                      "Forwarded profile launch did not start Minecraft", 600, starting=True)
        ui.wait("Singleplayer", timeout=180)
        game.check_player(ui, base, True)
        same_process(ui, base)
        print("Forwarded profile matched the running game", flush=True)
        game.create_world(ui)
        joined = r'''test -s "$world/level.dat" && grep -q 'joined the game' "$log" &&
            /usr/sbin/lsof -a -c java -t "$world/session.lock" 2>/dev/null | grep -q .'''
        game.wait_for(ui, base, joined, "The synthetic world did not start", 240)
        game.leave_world(ui, base)
        quit_game(ui, base)
        ax.get_by_id("instance/WoolSource").wait_until_visible(30)
        archives.check(ui, base + 'mv "$log" "WoolSource/first-$tag.log"', "Could not isolate initial game log")

        name = "qa" + uuid.uuid4().hex[:12] if temporary else None
        game.mark_launch(ui, base)
        send(ui, base, '-l WoolSource -w "New World"' + (f" -o {name}" if name else ""))
        game.wait_for(ui, base, joined, "The forwarded world was not entered and locked", 240, starting=True)
        same_process(ui, base)
        if name:
            archives.check(ui, base + f'''grep -q 'Setting user: {name}$' "$log"''',
                           "The forwarded world did not use the temporary player")
        else:
            game.check_player(ui, base, False)
        pause_failure = None
        try:
            game.leave_world(ui, base)
        except TimeoutError as error:
            # Keep the visual failure, but collect the separate server-priority
            # and persistence checks after a verified, graceful client exit.
            from ..modpacks.import_launch import request_client_quit

            pause_failure = error
            print(f"Quick Play visual check blocked. {error}", flush=True)
            request_client_quit(ui, base)
            game.wait_for(ui, base, r'''grep -q 'Stopping!' "$log" &&
                test -s "$world/level.dat" &&
                ! /usr/sbin/lsof -t "$world/session.lock" "$log" >/dev/null 2>&1''',
                "The game did not stop cleanly and release its world.", 30)
        else:
            quit_game(ui, base)
        ax.get_by_id("instance/WoolSource").wait_until_visible(30)
        if name:
            check_temporary_name(ui, base, name)
        print("Forwarded player, world and save lock release confirmed", flush=True)

        # The server has priority over an invalid world. Only use a closed
        # loopback port in the guest and never join a public server.
        archives.check(ui, base + r'''
            mv "$log" "WoolSource/world-$tag.log"
            ! /usr/sbin/lsof -nP -iTCP:1 -sTCP:LISTEN -t >/dev/null 2>&1 || exit 62
        ''', "Loopback fixture unavailable")
        game.mark_launch(ui, base)
        arguments = "--launch WoolSource --world qa-no-save --server 127.0.0.1:1"
        server_name = "qa" + uuid.uuid4().hex[:12] if temporary else None
        send(ui, base, arguments + (f" --offline {server_name}" if server_name else ""))
        game.wait_for(ui, base, r'''grep -Eq 'Connecting to 127\.0\.0\.1, 1$' "$log" &&
            /usr/sbin/lsof -a -c java -t "$log" 2>/dev/null | grep -q .''',
                      "The forwarded launch did not target the synthetic loopback server", 180, starting=True)
        if server_name:
            archives.check(ui, base + f'''grep -q 'Setting user: {server_name}$' "$log"''',
                           "The forwarded server did not use the temporary player")
        else:
            game.check_player(ui, base, False)
        same_process(ui, base)
        archives.check(ui, base + r'''
            /usr/sbin/lsof -a -c java -t "$log" > "WoolSource/owner-$tag"
            test "$(wc -l < "WoolSource/owner-$tag")" -eq 1
        ''', "Expected one Minecraft process")
        ax.get_by_id("toggle-instance-sidebar", name="Show Instance Sidebar").click(20)
        ax.get_by_id("sidebar-stop", name="Stop Game").click(20)
        ax.within("stop-game-dialog").get_by_id("stop-game-confirm").click()
        game.wait_for(ui, base, r'''! /usr/sbin/lsof -a -c java -t "$log" >/dev/null 2>&1 &&
            ! kill -0 "$(head -1 "WoolSource/owner-$tag")" 2>/dev/null''', "Game did not exit", 60)
        ax.get_by_id("instance/WoolSource").wait_until_visible(30)
        same_process(ui, base)
        ui.stop(app, menu=False)
        archives.check(ui, base + r'''
            ! grep -Eq '^(InstanceAccountId|JoinWorldOnLaunch|JoinServerOnLaunchAddress)=.' "$cfg" || exit 63
            test -s "$world/level.dat"
        ''', "Forwarding changed instance preferences or removed the synthetic world")
        if temporary:
            check_temporary_name(ui, base, name)
            check_temporary_name(ui, base, server_name)
        print("Loopback server took precedence and the game exited", flush=True)
        if pause_failure is not None:
            raise pause_failure
