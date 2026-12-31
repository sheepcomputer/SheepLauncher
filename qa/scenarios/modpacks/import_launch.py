# SPDX-License-Identifier: GPL-3.0-only
"""Launch a disposable public import with the saved Sheep account."""

from io import BytesIO
import re
import subprocess
import time
import traceback

from PIL import Image, ImageStat

from ax import AXError

from ..instance_management.creation_flow import identified
from ..instance_management.shortcut_game import profile_settings
from ..workspace import enable_sidebar_actions


class LaunchBlocked(RuntimeError):
    """Abort the signed-in run when another launch would be unsafe."""


def present(locator):
    try:
        locator.wait_until_visible(0)
    except AXError as error:
        if error.reason not in {"missing", "window", "starting"}:
            raise
        return False
    return True


# Check the original imports before prepare() makes these guest-only changes.
def fixture(name):
    if not re.fullmatch(r"wool[a-z0-9]{12,48}", name):
        raise ValueError("Expected a tagged public import fixture.")
    return f"name={name}\n" + r'''
        set -euo pipefail
        umask 077
        cd "$HOME/SheepQA/sheep/instances"
        [[ -f ../../.guest-only && ! -L ../../.guest-only && ! -L ../instances && -d "$name" && ! -L "$name" ]] || exit 70
        cfg="$name/instance.cfg"
        pack="$name/mmc-pack.json"
        [[ -f "$cfg" && ! -L "$cfg" && -f "$pack" && ! -L "$pack" ]] || exit 70
        grep -Fxq "name=$name" "$cfg"
        game="$name/minecraft"
        if [[ ! -e "$game" && -d "$name/.minecraft" ]]; then game="$name/.minecraft"; fi
        [[ -d "$game" && ! -L "$game" && ! -L "$game/logs" ]] || exit 70
        log="$game/logs/latest.log"
        manifest="$game/packwiz.json"
        offsets="$name/.qa-launch-offsets"
        [[ ! -L "$log" && ! -L "$manifest" && ! -L "$offsets" && ! -L ../logs ]] || exit 70
        boot="$game/packwiz-installer-bootstrap.jar"
        cwd_java() { /usr/sbin/lsof -a -c java -d cwd -t "$game" 2>/dev/null | sort -u || :; }
        config_value() {
            /usr/bin/perl -0777 -ne '
                my @values = /^\Q$ENV{QA_CFG_KEY}\E=([^\r\n]*)\r?$/gim;
                die "duplicate instance setting" if @values > 1;
                if (@values) {
                    my $value = $values[0];
                    $value =~ s/\A"(.*)"\z/$1/s;
                    $value =~ s/\\(["\\])/$1/g;
                    print $value;
                }
            ' "$cfg"
        }
    '''


def guest(ui, base, command, failure):
    try:
        return ui.shell(base + command, timeout=25)
    except (subprocess.CalledProcessError, subprocess.TimeoutExpired):
        raise RuntimeError(failure) from None


def prepare(ui, name):
    """Apply local VM runtime settings while Sheep is stopped."""
    result = guest(ui, fixture(name), r'''
        [[ ! -e "$log" && ! -e "$manifest" && ! -e "$offsets" && -z "$(cwd_java)" && -x /usr/sbin/lsof ]] || exit 70
        [[ -z "$(find "$name" -type l -print -quit)" ]] || exit 70
        command=$(QA_CFG_KEY=PreLaunchCommand config_value)
        case "$name" in
            *prism|*multimc)
                [[ -n "$command" && "$(QA_CFG_KEY=OverrideCommands config_value)" == true ]] ||
                    { echo missing; exit; }
                ;;
            *prismskip|*polymc)
                [[ -z "$command" && ! -e "$boot" ]] || { echo unexpected; exit; }
                ;;
            *)
                [[ -z "$command" ]] || { echo unexpected; exit; }
                ;;
        esac
        if [[ -n "$command" ]]; then
            if [[ "$command" == *http://* ]]; then echo insecure; exit; fi
            pattern='^"\$INST_JAVA" -jar packwiz-installer-bootstrap\.jar( -g)? https://raw\.githubusercontent\.com/[^[:space:]]+/pack\.toml$'
            if [[ ! "$command" =~ $pattern ||
                  ! -f "$boot" || -L "$boot" ||
                  "$(shasum -a 256 "$boot" | awk '{print $1}')" != 'a8fbb24dc604278e97f4688e82d3d91a318b98efc08d5dbfcbcbcab6443d116c' ]]; then
                echo unreviewed; exit
            fi
        fi
        for setting in PreLoadCommand PostExitCommand WrapperCommand; do
            value=$(QA_CFG_KEY="$setting" config_value)
            if [[ -n "$value" ]]; then echo unreviewed; exit; fi
        done

        major=$(/usr/bin/perl -MJSON::PP -0777 -ne '
            my ($game) = grep { $_->{uid} eq "net.minecraft" } @{decode_json($_)->{components}};
            my ($minor, $patch) = $game->{version} =~ /\A1\.(\d+)(?:\.(\d+))?\z/;
            print !defined $minor ? 0 : $minor < 17 ? 8 : $minor == 17 ? 16 :
                  $minor < 20 || ($minor == 20 && ($patch // 0) < 5) ? 17 : 21;
        ' "$pack")
        # Avoid the first-run accessibility wizard in the disposable client.
        # Preserve the pack's other options after verifying the original export.
        options="$game/options.txt"
        [[ ! -L "$options" && ( ! -e "$options" || -f "$options" ) ]] || exit 70
        if [[ -f "$options" ]]; then
            sed -i '' '/^onboardAccessibility:/d' "$options"
        fi
        printf '\nonboardAccessibility:false\n' >> "$options"
        java="$HOME/SheepQA/runtime/java$major/bin/java"
        glfw="$HOME/SheepQA/runtime/qa-software-glfw.dylib"
        # Instance-only settings maintain the normal launch, error and exit surfaces.
        sed -i '' -E '/^(OverrideJavaLocation|JavaPath|AutomaticJava|OverrideNativeWorkarounds|UseNativeGLFW|CustomGLFWPath|OverrideMiscellaneous|CloseAfterLaunch|QuitAfterGameStop|OverrideConsole|ShowConsole|ShowConsoleOnError)=/d' "$cfg"
        if [[ "$major" -ne 0 && -x "$java" && ! -L "$java" ]]; then
            printf 'OverrideJavaLocation=true\nJavaPath=%s\nAutomaticJava=false\n' "$java" >> "$cfg"
        fi
        if [[ -f "$glfw" && ! -L "$glfw" && ( "$major" -eq 0 || "$major" -ge 16 ) ]]; then
            printf 'OverrideNativeWorkarounds=true\nUseNativeGLFW=true\nCustomGLFWPath=%s\n' "$glfw" >> "$cfg"
        fi
        printf '%s\n' OverrideMiscellaneous=true CloseAfterLaunch=false QuitAfterGameStop=false \
            OverrideConsole=true ShowConsole=false ShowConsoleOnError=false >> "$cfg"
        echo "ready:$major"
    ''', "Could not prepare the imported instance in the VM.")
    if result == "insecure":
        raise RuntimeError("The archive's HTTP Packwiz installer is blocked from the launch check.")
    if result == "missing":
        raise RuntimeError("The approved Packwiz command or instance override was missing.")
    if result == "unexpected":
        raise RuntimeError("Unexpected Packwiz command or bootstrap in a bundled-only launch.")
    if not re.fullmatch(r"ready:(?:0|8|16|17|21)", result):
        raise RuntimeError("The imported launch command or Packwiz bootstrap did not pass the fixture review.")
    print("Verified the fresh launch fixture and its command policy. Minecraft Java target",
          result.split(":")[1], flush=True)
    # Report only the selection policy. Keep paths, account fields and JVM
    # arguments inside the guest, including when the launch fails before Java.
    policy = guest(ui, fixture(name), r'''
        /usr/bin/awk -F= '
            /^JavaPath=./ { path="configured" }
            /^AutomaticJavaSwitch=(true|false)$/ { auto=$2 }
            /^AutomaticJavaDownload=(true|false)$/ { download=$2 }
            END { print (path ? path : "empty"), (auto ? auto : "default"), (download ? download : "default") }
        ' ../sheeplauncher.cfg
    ''', "Could not check the Java selection policy.")
    if not re.fullmatch(r"(configured|empty) (true|false|default) (true|false|default)", policy):
        raise RuntimeError("Unexpected Java policy response.")
    path, switch, download = policy.split()
    print(f"Original guest Java path {path}, automatic switch {switch}, automatic download {download}.", flush=True)
    return int(result.split(":")[1])


def ensure_stopped(ui, name):
    """Do not remove a fixture still in use by a client or installer."""
    state = guest(ui, fixture(name), r'''
        [[ -x /usr/sbin/lsof ]] || exit 70
        if [[ -n "$(cwd_java)" ]] ||
           { [[ -f "$log" ]] && /usr/sbin/lsof -a -c java -t "$log" >/dev/null 2>&1; }; then
            echo busy
        else
            echo stopped
        fi
    ''', "Could not check the imported instance before cleanup.")
    if state != "stopped":
        raise LaunchBlocked("An imported Java process is still running. Preserved its fixture.")


def align_fabric(ui, name):
    """Run a separate compatibility check without altering the baseline result."""
    if not name.endswith("multimc"):
        raise AssertionError("Expected the disposable MultiMC instance.")
    guest(ui, fixture(name), r'''
        [[ ! -e "$manifest" && ! -e "$log" && -z "$(cwd_java)" ]] || exit 70
        /usr/bin/perl -MJSON::PP -0777 -i -pe '
            my $profile = decode_json($_);
            my @loaders = grep { $_->{uid} eq "net.fabricmc.fabric-loader" } @{$profile->{components}};
            die unless @loaders == 1 && $loaders[0]{version} eq "0.16.10";
            $loaders[0]{version} = "0.19.3";
            $_ = encode_json($profile);
        ' "$pack"
    ''', "Could not align Fabric with the published Packwiz version in the disposable import.")
    print("Testing the separate Fabric 0.19.3 override on the verified MultiMC copy.", flush=True)


def check_loader_update(ui, name):
    if not name.endswith("multimc"):
        raise AssertionError("Unexpected installer update.")
    guest(ui, fixture(name), r'''
        [[ -s "$manifest" && -f "$log" ]] || exit 70
        /usr/bin/perl -MJSON::PP -0777 -ne '
            my %v = map { $_->{uid} => $_->{version} } @{decode_json($_)->{components}};
            die unless $v{"net.minecraft"} eq "1.21.1" && $v{"net.fabricmc.fabric-loader"} eq "0.19.3";
        ' "$pack"
        grep -Eq 'Loading Minecraft 1[.]21[.]1 with Fabric Loader 0[.]19[.]3([[:space:]]|$)' "$log"
    ''', "The persisted profile and first game launch must both use Fabric 0.19.3.")


def packwiz_versions(ui, base):
    """Compare the imported component set before and after setup inside Tart."""
    result = guest(ui, base, r'''
        /usr/bin/perl -MJSON::PP -MDigest::SHA=sha256_hex -0777 -ne '
            my %versions;
            my $resolved_lwjgl = 0;
            for my $component (@{decode_json($_)->{components}}) {
                my $id = $component->{uid};
                die if exists $versions{$id};
                $versions{$id} = $component->{version};
                # Sheep resolves the LWJGL suggested by Minecraft 1.21.1 before
                # running Packwiz. Keep any unexpected library in the digest.
                if ($id eq "org.lwjgl3" && $component->{dependencyOnly}
                    && $component->{version} eq "3.3.3") {
                    $resolved_lwjgl = 1;
                }
            }
            my $game = delete $versions{"net.minecraft"};
            my $loader = delete $versions{"net.fabricmc.fabric-loader"};
            $loader //= "other";
            die unless $game =~ /\A1\.\d{1,2}(?:\.\d{1,2})?\z/ && $loader =~ /\A(?:other|\d{1,2}\.\d{1,2}\.\d{1,2})\z/;
            if ($game eq "1.21.1" && $resolved_lwjgl) {
                delete $versions{"org.lwjgl3"};
            }
            print "$game $loader ", sha256_hex(JSON::PP->new->canonical->encode(\%versions));
        ' "$pack"
    ''', "Could not verify a unique Minecraft and Fabric component profile for Packwiz.")
    if not re.fullmatch(r"1\.\d{1,2}(?:\.\d{1,2})? (?:other|\d{1,2}\.\d{1,2}\.\d{1,2}) [0-9a-f]{64}", result):
        raise RuntimeError("Unexpected Packwiz profile comparison result.")
    return result.split()


def verify_packwiz(ui, base, original, accepted):
    game, loader, other = original
    expected = "0.19.3" if accepted else loader
    if packwiz_versions(ui, base) != [game, expected, other]:
        raise AssertionError("The saved component profile differs outside the reviewed loader and LWJGL changes.")
    if guest(ui, base, r'''
        [[ -s "$manifest" ]] && /usr/bin/perl -MJSON::PP -0777 -ne '
            my $info = decode_json($_);
            exit !(defined $info->{packFileHash} && defined $info->{indexFileHash});
        ' "$manifest" && echo installed
    ''', "Could not verify the installed Packwiz manifest in the VM.") != "installed":
        raise AssertionError("Packwiz did not record completed setup in the imported instance.")
    if expected != "other":
        guest(ui, base, rf'''
            grep -Eq 'Loading Minecraft {re.escape(game)} with Fabric Loader {re.escape(expected)}([[:space:]]|$)' "$log"
        ''', f"The fresh game log did not confirm Minecraft {game} with Fabric Loader {expected}.")
        print(f"Verified the fresh client log with Minecraft {game} and Fabric {expected}.", flush=True)
    print("Verified Packwiz setup and the saved component versions.", flush=True)


def mark_launch(ui, base):
    return guest(ui, base, r'''
        [[ ! -e "$log" && ! -e "$manifest" && -z "$(cwd_java)" && -x /usr/sbin/lsof ]] || exit 70
        report=../logs/SheepLauncher-0.log
        [[ -f "$report" && ! -L "$report" ]] || exit 70
        set -C
        stat -f '%i %z' "$report" > "$offsets"
        if [[ -n "$(QA_CFG_KEY=PreLaunchCommand config_value)" ]]; then echo packwiz; else echo standard; fi
    ''', "The imported instance did not have a fresh launch state.")


def launch_phase(ui, base):
    """Read only allowlisted markers from the current Sheep launch attempt."""
    result = guest(ui, base, r'''
        report=../logs/SheepLauncher-0.log
        [[ -f "$offsets" && ! -L "$offsets" && -f "$report" && ! -L "$report" ]] || exit 70
        read -r inode offset < "$offsets"
        [[ "$inode" == "$(stat -f '%i' "$report")" && "$offset" =~ ^[0-9]+$ ]] || exit 70
        [[ "$(stat -f '%z' "$report")" -ge "$offset" ]] || exit 70
        tail -c "+$((offset+1))" "$report" | awk '
                /] Launch phase: (account|account-state|account-signin|account-refresh|account-timeout|account-network|preparation|components|java|downloads|natives|spawn|game)$/ {
                    phase=$NF; failed=0
                }
                /] Component failure: (offline|tls|timeout|http|dns|checksum|filesystem|format|resolution)$/ {
                    phase="components-" $NF
                }
                /] \[ERROR\] Launch rejected$/ { phase="validation"; failed=1 }
                /] \[ERROR\] Launch failed$/ { failed=1 }
                /Request Rate Limited for/ { terminal=1 }
                /Rate Limited!|Retyring Request in|429 Too Many Requests/ { waiting=1 }
                END {
                    if (terminal || (waiting && failed)) print "terminal"
                    else if (failed) print "failed-" (phase ? phase : "unknown")
                    else if (waiting) print "waiting"
                    else print (phase ? phase : "clear")
                }'
    ''', "Could not observe the launch phase in the VM.")
    if result == "terminal":
        ui.qa_rate_limited = True
        raise LaunchBlocked("The launcher reported a terminal service rate limit.")
    if result.startswith("failed-account"):
        ui.qa_session_blocked = True
        raise LaunchBlocked(f"Saved Microsoft session blocked during {result.removeprefix('failed-')}.")
    return result


def status(ui, base):
    return guest(ui, base, r'''
        if [[ -f "$log" ]]; then
            owner=$(/usr/sbin/lsof -a -c java -t "$log" 2>/dev/null | sort -u || :)
            if [[ "$owner" =~ ^[0-9]+$ && "$owner" == "$(cwd_java)" ]] && grep -q 'Setting user: ' "$log"; then
                echo client; exit
            fi
            if [[ -z "$owner" && -z "$(cwd_java)" ]]; then
                if grep -q 'Stopping!' "$log"; then echo stopped
                elif grep -Eqi 'GLFW error (65545|65543)|Failed to find a suitable pixel format|Pixel format not accelerated|Could not create (the )?(OpenGL|display)|Failed to create (the )?(OpenGL|display)' "$log"; then echo graphics
                elif grep -Eqi 'UnsatisfiedLinkError|no lwjgl in java.library.path|incompatible architecture|Failed to load (a )?(native )?library' "$log"; then echo natives
                elif grep -Eqi 'org.lwjgl.LWJGLException|org.lwjgl.opengl.MacOSX|org.lwjgl.opengl.Display.create' "$log"; then echo lwjgl
                elif grep -Eqi 'OutOfMemoryError|insufficient memory' "$log"; then echo memory
                elif grep -Eqi 'UnsupportedClassVersionError|Unsupported class file major version' "$log"; then echo version
                elif grep -Eqi 'MissingModsException|Missing mandatory dependencies|Incompatible mods found|Mod resolution failed' "$log"; then echo mods
                elif grep -Eqi 'MixinApplyError|MixinTransformerError|InvalidMixinException' "$log"; then echo mixin
                elif grep -Eqi 'NoClassDefFoundError|ClassNotFoundException|NoSuchMethodError' "$log"; then echo classpath
                elif grep -Eqi 'LoaderException|ModLoadingException|Failed to load mods' "$log"; then echo loader
                else echo exited; fi
                exit
            fi
        fi
        if [[ -n "$(cwd_java)" ]]; then echo java; else echo pending; fi
    ''', "Could not inspect the isolated game process in the VM.")


def startup_diagnostics(ui, base):
    """Count only startup markers and ownership checks, never return log data."""
    result = guest(ui, base, r'''
        if [[ ! -f "$log" || -L "$log" ]]; then echo no-log; exit; fi
        owner=$(/usr/sbin/lsof -a -c java -t "$log" 2>/dev/null | sort -u || :)
        if [[ "$owner" =~ ^[0-9]+$ && "$owner" == "$(cwd_java)" ]]; then
            printf 'owned '
        else
            printf 'unconfirmed '
        fi
        if grep -Fq 'Setting user: ' "$log"; then printf 'player '; else printf 'no-player '; fi
        if grep -Fq 'Loading Minecraft ' "$log"; then printf 'loader '; else printf 'no-loader '; fi
        if grep -Eqi 'error|exception|failed to' "$log"; then echo warning; else echo clear; fi
    ''', "Could not check the startup markers.")
    if not re.fullmatch(r"no-log|(?:owned|unconfirmed) (?:player|no-player) (?:loader|no-loader) (?:warning|clear)", result):
        raise RuntimeError("Unexpected startup marker result.")
    print("Game log diagnostics", result, flush=True)


def game_labels(ui, base):
    """Look for title controls inside the tagged game, outside Sheep's sidebar."""
    from ..workspace import pointer_scale

    bounds = guest(ui, base, r'''
        pid=$(cwd_java)
        [[ "$pid" =~ ^[0-9]+$ && "$pid" == "$(/usr/sbin/lsof -a -c java -t "$log" | sort -u)" ]] || exit 80
        helper="$HOME/SheepQA/runtime/window-bounds"
        order=$("$helper" "$pid" order)
        if [[ "$order" != above ]]; then echo "$order"; exit; fi
        "$helper" "$pid" frame
    ''', "Could not verify the tagged client's native frame.")
    if bounds in ("hidden", "below"):
        print("Game window is", bounds, flush=True)
        return []
    if not re.fullmatch(r"-?\d+ -?\d+ [1-9]\d* [1-9]\d*", bounds):
        raise AssertionError("No valid native game frame.")
    scale = pointer_scale(ui)
    x, y, width, height = (int(value) * scale for value in bounds.split())
    with Image.open(BytesIO(ui.frame)) as frame:
        region = (max(0, x), max(0, y), min(frame.width, x + width), min(frame.height, y + height))
    if region[2] <= region[0] or region[3] <= region[1]:
        raise AssertionError("The tagged game is outside the guest framebuffer.")
    print(f"Visible game size {width // scale}×{height // scale} points.", flush=True)
    # White menu text is easier to distinguish from a moving panorama at high contrast.
    words = ui.enlarged_words(region, light_text=True)
    return [(re.sub(r"^\W+|\W+$", "", word.casefold()), x, y) for word, x, y in words]


def labels(ui):
    try:
        words = ui.words() + ui.enlarged_words()
        # The client can render at a smaller GUI scale after a sidebar resize.
        if not any("quit game" in word.casefold() for word, _, _ in words):
            with Image.open(BytesIO(ui.frame)) as frame:
                width, height = frame.size
            words.extend(ui.enlarged_words((width // 6, height // 4, width * 5 // 6, height * 7 // 8)))
    except (TimeoutError, subprocess.SubprocessError):
        raise RuntimeError("Could not read the guest display for the launch check.") from None
    return [(re.sub(r"^\W+|\W+$", "", word.casefold()), x, y) for word, x, y in words]


def position(words, name):
    return next(((x, y) for word, x, y in words if word == name), None)


def click(ui, point):
    ui.screen.mouseMove(*point)
    time.sleep(.2)
    ui.screen.mousePress(1)


def menu(words):
    quit_button = position(words, "quit game")
    if quit_button and any(position(words, name) for name in ("singleplayer", "single player", "multiplayer")):
        return quit_button
    return None


def custom_title(words):
    # Some modded menus replace the text Quit Game button with an icon.
    single = position(words, "singleplayer") or position(words, "single player")
    multi = position(words, "multiplayer")
    other = position(words, "options") or position(words, "mods")
    return bool(single and multi and other and len({single, multi, other}) == 3)


def download_failure_code(dialog):
    for value in ("429", "403", "404", "500", "502", "503", "504", "TimeoutError", "UnknownNetworkError"):
        try:
            if present(dialog.get_by_name(value)):
                return value
        except AXError as error:
            # Several failed files can have the same status. Only a read-only
            # status check may accept multiple matches.
            if error.reason != "ambiguous":
                raise
            return value
    return "unclassified"


def launch_error(ui, ax, phase):
    network = ax.get_by_id("launch-download-failure-dialog")
    if present(network):
        dialog = ax.within("launch-download-failure-dialog")
        dialog.get_by_id("launch-download-reason-0").wait_until_visible()
        code = download_failure_code(dialog)
        dialog.get_by_id("launch-download-failure-close", name="Abort").click()
        network.expect_absent()
        if code == "429":
            ui.qa_rate_limited = True
            raise LaunchBlocked("Rate limited while downloading the required game files.")
        raise AssertionError(f"Sheep reported a download failure during {phase} ({code}).")
    if not present(ax.get_by_id("launcher-error")):
        return
    if phase == "waiting":
        ui.qa_rate_limited = True
        raise LaunchBlocked("A service rate limit interrupted the imported game launch.")
    words = " ".join(label for label, _, _ in labels(ui))
    if phase.startswith("account") or any(term in words for term in (
            "signed in again", "account servers", "verify the microsoft account",
            "microsoft sign-in", "invalid minecraft session")):
        ui.qa_session_blocked = True
        raise LaunchBlocked("The saved Microsoft session could not launch Minecraft.")
    if "pre-launch command failed" in words:
        raise AssertionError("The imported pre-launch command failed.")
    raise AssertionError(f"Sheep displayed a launch error during {phase.removeprefix('failed-')}.")


def java_failure(ui, ax):
    """Classify known Java failures without returning the actual dialog or log."""
    for message, reason in (
        ("Java path is not valid. Select an executable in Java settings.", "no executable"),
        ("The downloaded Java runtime failed its startup check.", "downloaded runtime probe failed"),
        ("The downloaded Java runtime has an unexpected major version.", "wrong downloaded runtime"),
    ):
        if present(ax.get_by_id("launcher-error", name=message)):
            return reason
    words = " ".join(label for label, _, _ in labels(ui))
    for message, reason in (
        ("incompatible java major version", "incompatible version"),
        ("could not download java", "runtime download failed"),
        ("could not load the java runtime list", "runtime catalog failed"),
        ("could not start java", "startup probe failed"),
        ("java path is not valid", "no executable"),
    ):
        if message in words:
            return reason
    return "unclassified"


def packwiz_update(ui, base, words, *, reviewed):
    """Only approve the reviewed transition in the tagged installer window."""
    from ..workspace import pointer_scale

    if "updating multimc versions" not in " ".join(label for label, _, _ in words):
        return False
    if not reviewed:
        raise AssertionError("Packwiz requested an unreviewed component change.")
    scale = pointer_scale(ui)
    expected = ["0.16.10", "0.19.3"]
    origin = None
    identity = None
    seen = set()
    fabric = False
    def installer_frame():
        # Keep the identity in the guest. Only report the geometry and whether
        # this is the same installer process as on the first reading.
        result = guest(ui, base, r"""
            pid=$(cwd_java)
            [[ "$pid" =~ ^[0-9]+$ ]] || exit 70
            helper="$HOME/SheepQA/runtime/window-bounds"
            [[ "$("$helper" frontmost)" == "$pid" ]] || exit 71
            marker="$offsets.installer"
            [[ ! -L "$marker" ]] || exit 72
            if [[ ! -e "$marker" ]]; then
                (set -C; printf '%s\n' "$pid" > "$marker") || exit 73
            fi
            [[ -f "$marker" && "$(cat "$marker")" == "$pid" ]] || exit 74
            "$helper" "$pid" frame
        """, "Could not verify the frontmost Packwiz installer window.")
        return result

    for attempt in range(5):
        bounds = installer_frame()
        if not re.fullmatch(r"-?\d+ -?\d+ [1-9]\d* [1-9]\d*", bounds):
            raise AssertionError("Packwiz returned invalid window geometry.")
        if bounds != identity:
            identity = bounds
            origin = None
        x, y, width, height = (int(v) * scale for v in bounds.split())
        region = (x, y, x + width, y + height)
        ui.words()
        readings = [[(label, a, b) for label, a, b in ui.labels if x <= a < x+width and y <= b < y+height],
                    ui.enlarged_words(region)]
        for reading in readings:
            normalized = [(label.strip().casefold(), a, b) for label, a, b in reading]
            line = " ".join(label for label, _, _ in sorted(normalized, key=lambda item: (item[2], item[1])))
            versions = re.findall(r"(?<![\d.])\d+\.\d+(?:\.\d+)?(?![\d.])", line)
            seen.update(set(versions) & set(expected))
            fabric |= "fabric" in line
            if "updating multimc versions" not in line or "fabric" not in line:
                continue
            if any(word in line for word in ("neoforge", "forge", "quilt")) or (
                    len(versions) >= 2 and versions != expected):
                raise AssertionError("Packwiz displayed an unexpected version change.")
            if versions != expected:
                continue
            updates = [(a, b) for label, a, b in normalized if label == "update"]
            if len(updates) != 1:
                continue
            point = updates[0]
            if origin and max(abs(a - b) for a, b in zip(origin, point)) <= 10 * scale:
                if installer_frame() != identity:
                    raise AssertionError("The Packwiz window changed before the update action.")
                click(ui, point)
                print("Accepted the reviewed Fabric 0.16.10 to 0.19.3 update (visual).", flush=True)
                return True
            origin = point
            break
        time.sleep(.4)
    raise AssertionError(f"Could not confirm the reviewed Fabric prompt twice. "
                         f"Fabric label {fabric}, expected versions recognized {sorted(seen)}.")


def wait_menu(ui, ax, base, *, packwiz, update_loader):
    deadline = time.monotonic() + 720
    waiting = False
    handled = set()
    previous = None
    previous_phase = None
    report = time.monotonic() + 45
    while time.monotonic() < deadline:
        if ui.process.poll() is not None:
            raise RuntimeError("Sheep exited during the imported game launch.")
        phase = launch_phase(ui, base)
        waiting = phase == "waiting" or waiting
        if phase != previous_phase:
            print("Sheep launch phase", phase, flush=True)
            previous_phase = phase
        if phase == "downloads" and time.monotonic() >= report:
            for label in ("Downloading required library files...", "Downloading FML libraries…",
                          "Downloading assets…"):
                if present(ax.get_by_role("AXProgressIndicator", name=label)):
                    print("Current transfer", label, flush=True)
                    break
            else:
                print("No identified transfer status visible during downloads.", flush=True)
            report = time.monotonic() + 60
        if present(ax.get_by_id("launch-account-dialog")):
            ui.qa_session_blocked = True
            raise LaunchBlocked("The saved Microsoft default was unavailable at launch.")
        if packwiz and guest(ui, base, r'''
            if [[ -f "$log" ]] && grep -Eqi 'Incompatible mods found|Mod resolution failed' "$log"; then
                echo incompatible
            fi
        ''', "Could not check Fabric loader status.") == "incompatible":
            raise AssertionError("Fabric reported incompatible mods.")
        state = status(ui, base)
        if state != previous:
            print("Imported launch phase " + {
                "pending": "preparing in Sheep",
                "java": "Java started",
                "client": "Minecraft logged its player",
                "stopped": "Minecraft stopped",
                "exited": "Minecraft exited",
                "graphics": "OpenGL initialization failed",
                "natives": "native library load failed",
                "lwjgl": "legacy LWJGL display failure",
                "memory": "Java memory failure",
                "version": "incompatible Java class version",
                "mods": "missing or incompatible mod dependency",
                "classpath": "missing or incompatible Java class",
                "mixin": "mod mixin failed",
                "loader": "mod loader failed",
            }[state], flush=True)
            previous = state
        if waiting and state in {"graphics", "natives", "lwjgl", "memory", "version", "mods", "classpath",
                                 "mixin", "loader", "exited", "stopped"}:
            ui.qa_rate_limited = True
            raise LaunchBlocked("The client stopped after a service retry.")
        if state == "graphics":
            raise RuntimeError("Tart's OpenGL environment could not start the imported game.")
        if state in {"natives", "lwjgl", "memory", "version", "mods", "classpath", "mixin", "loader"}:
            raise AssertionError(f"The client exited during startup with a {state} failure.")
        if phase == "failed-java":
            raise AssertionError(f"Sheep failed during Java selection ({java_failure(ui, ax)}).")
        launch_error(ui, ax, phase)
        if state in {"exited", "stopped"}:
            raise AssertionError("The imported Minecraft process exited before reaching its title screen.")
        if state == "java" and time.monotonic() >= report:
            startup_diagnostics(ui, base)
            report = time.monotonic() + 60
        if phase.startswith("failed-"):
            raise AssertionError(f"Sheep reported a failed launch during {phase.removeprefix('failed-')}.")

        # This is the sole native launch confirmation from the backend. Other
        # Continue buttons may belong to the installer or an unrelated window.
        if "memory" not in handled and present(ax.get_by_name("High memory pressure")):
            ax.get_by_role("AXButton", name="Continue").wait_until_actionable(5).click()
            handled.add("memory")
            print("Continued Sheep's high-memory-pressure launch prompt via AX.", flush=True)

        if state == "client" or packwiz:
            words = labels(ui)
            if state == "client" and (menu(words) or custom_title(words)):
                return "versions" in handled
            if time.monotonic() > report:
                if state == "client":
                    words += game_labels(ui, base)
                    if menu(words) or custom_title(words):
                        return "versions" in handled
                text = " ".join(label for label, _, _ in words)
                known = ("singleplayer", "multiplayer", "quit game", "options", "continue", "accessibility",
                         "error", "incompatible", "loading", "failed", "warning", "download", "mods", "packwiz",
                         "updating", "installing", "cancel launch", "minecraft forge", "resource reload",
                         "minecraft", "play", "quit", "single", "multipl", "settings", "server", "world",
                         "proceed", "welcome", "dismiss", "press", "confirm", "agree", "report", "resource",
                         "shader", "render", "opengl", "unsupported", "reload", "menu", "lwjgl", "sodium",
                         "fabulously", "optimization", "language", "telemetry", "privacy", "crash", "graphics")
                markers = [label for label in known if label in text]
                print("Visible startup controls and states", markers or ["no recognized labels"], flush=True)
                with Image.open(BytesIO(ui.frame)) as frame:
                    center = frame.crop((frame.width // 4, frame.height // 4,
                                         frame.width * 3 // 4, frame.height * 3 // 4))
                    values = ImageStat.Stat(center.convert("L"))
                    print("Game center", "uniform" if values.stddev[0] < 4 else "varied",
                          "dark" if values.mean[0] < 10 else "lit", flush=True)
                report = time.monotonic() + 60
            if packwiz and state != "client":
                if any(position(words, label) for label in (
                        "continue without installing", "continue without updating", "failed file downloads")):
                    raise AssertionError("Packwiz reported an installation failure.")
                if "versions" not in handled and packwiz_update(ui, base, words, reviewed=update_loader):
                    handled.add("versions")
                if "options" not in handled and position(words, "select optional mods"):
                    point = position(words, "ok")
                    if point:
                        click(ui, point)
                        handled.add("options")
                        print("Accepted Packwiz defaults without selecting optional mods (visual).", flush=True)
            if state == "client" and "onboarding" not in handled:
                if any("accessibility onboarding" in word for word, _, _ in words):
                    point = position(words, "continue")
                    if point:
                        click(ui, point)
                        handled.add("onboarding")
                        print("Dismissed Minecraft's accessibility onboarding (visual).", flush=True)
        time.sleep(1)
    if waiting:
        ui.qa_rate_limited = True
        raise LaunchBlocked("No startup during the launcher-managed service retry window.")
    raise AssertionError(f"No verified title within twelve minutes. Last Sheep phase {previous_phase}, client {previous}.")


def request_client_quit(ui, base):
    # A restored split or modded menu can lose the visual Quit Game click.
    # Only request normal macOS Quit from the owner of this fresh fixture log.
    guest(ui, base, r'''
        test -f ../../.guest-only && test -f "$log" && test ! -L "$log" || exit 80
        pid=$(/usr/sbin/lsof -a -c java -t "$log" | sort -u)
        [[ "$pid" =~ ^[0-9]+$ ]] || exit 81
        test "$pid" = "$(/usr/sbin/lsof -a -c java -d cwd -t "$(dirname "$(dirname "$log")")" | sort -u)" || exit 82
        test "$pid" = "$(/usr/sbin/lsof -a -c java -t "$log" | sort -u)" || exit 83
        /usr/bin/osascript -l JavaScript - "$pid" <<'JS'
ObjC.import('AppKit')
function run(args) {
    const app = $.NSRunningApplication.runningApplicationWithProcessIdentifier(Number(args[0]))
    if (!app || ObjC.unwrap(app.executableURL.lastPathComponent) !== 'java' || !app.terminate)
        throw new Error('The fixture client declined Quit')
}
JS
        for attempt in {1..40}; do
            if ! kill -0 "$pid" 2>/dev/null; then exit 0; fi
            sleep .5
        done
        exit 84
    ''', "Could not confirm graceful macOS Quit of the fixture Java client.")
    print("Verified the fixture client exited after a macOS Quit request.", flush=True)


def stop_control(ax):
    toggle = ax.get_by_id("toggle-instance-sidebar", name="Show Instance Sidebar")
    if present(toggle):
        toggle.click()
    return identified(ax.get_by_id("sidebar-stop", name="Stop Game"), "AXButton", press=True)


def cleanup(ui, ax, base):
    network = ax.get_by_id("launch-download-failure-dialog")
    if present(network):
        dialog = ax.within("launch-download-failure-dialog")
        if download_failure_code(dialog) == "429":
            ui.qa_rate_limited = True
        dialog.get_by_id("launch-download-failure-close", name="Abort").click()
        network.expect_absent()
    if present(ax.get_by_id("launch-account-dialog")):
        ax.within("launch-account-dialog").get_by_id("launch-account-cancel").click()
        return
    cancel = ax.get_by_id("cancel-launch", name="Cancel Launch")
    if present(cancel):
        cancel.click()
    elif status(ui, base) in {"client", "java"}:
        point = menu(labels(ui))
        if point:
            click(ui, point)
            deadline = time.monotonic() + 12
            while time.monotonic() < deadline and status(ui, base) in {"client", "java"}:
                time.sleep(.5)
        if status(ui, base) in {"client", "java"}:
            stop_control(ax).click()
            ax.within("stop-game-dialog").get_by_id("stop-game-confirm").click()
    deadline = time.monotonic() + 35
    while time.monotonic() < deadline:
        if status(ui, base) not in {"client", "java"} and not present(cancel):
            return
        time.sleep(.5)
    raise LaunchBlocked("Could not confirm cleanup of the imported launch in the VM.")


def describe_ax_error(error):
    if isinstance(error, AXError):
        sites = [f"{frame.f_code.co_name}@{line}" for frame, line in traceback.walk_tb(error.__traceback__)
                 if frame.f_code.co_filename == __file__]
        print("AX check", error.reason, " → ".join(sites), flush=True)


def launch(ui, app, ax, name, *, require_update=False):
    """Start, observe and quit the selected imported instance in Sheep."""
    if app != "sheep" or not ui.process or ui.process.poll() is not None:
        raise RuntimeError("The signed-in Sheep build must already be open.")
    if getattr(ui, "qa_rate_limited", False):
        raise LaunchBlocked("A previous launch hit a service rate limit.")
    base = fixture(name)
    packwiz = mark_launch(ui, base) == "packwiz"
    try:
        if packwiz != name.endswith(("prism", "multimc")):
            raise RuntimeError("The Packwiz command changed after the launch review.")
        original = packwiz_versions(ui, base) if packwiz else None
        if name.endswith("multimc") and original[1] == "other":
            raise AssertionError("Expected a Fabric loader in the MultiMC profile.")
        if require_update and (not original or original[:2] != ["1.21.1", "0.16.10"]):
            raise RuntimeError("The archived MultiMC components differ from the reviewed Fabric update.")
        ax.get_by_id("instance-sidebar", name="Selected instance: " + name).wait_until_visible()
        enable_sidebar_actions(ax, "stop")
        button = identified(ax.get_by_id("sidebar-launch", name="Launch"), "AXButton", press=True)
        button.wait_until_actionable().click()
        accepted = wait_menu(ui, ax, base, packwiz=packwiz, update_loader=require_update)
        if require_update and not accepted:
            raise AssertionError("Did not observe the Packwiz loader update prompt.")

        result = guest(ui, base, profile_settings(False) + r'''
            if awk -v who="$player" '/Setting user: / { seen=($NF==who) } END {exit !seen}' "$log"; then
                echo same
            fi
        ''', "Could not verify the saved Microsoft player inside the VM.")
        if result != "same":
            ui.qa_session_blocked = True
            raise AssertionError("The imported game used a different player.")
        if packwiz:
            verify_packwiz(ui, base, original, accepted)
        restore_layout = present(ax.get_by_id("toggle-instance-sidebar", name="Show Instance Sidebar"))
        stop_control(ax)
        ax.get_by_id("sidebar-session-status").expect_absent(0)
        if restore_layout:
            ax.get_by_id("toggle-instance-sidebar", name="Hide Instance Sidebar").click()
            ax.get_by_id("toggle-instance-sidebar", name="Show Instance Sidebar").wait_until_visible()
        print("Sheep AX running state, one Java process and the signed-in Minecraft title screen verified.", flush=True)

        # Recheck coordinates after opening the launcher sidebar: panes can resize.
        deadline = time.monotonic() + 30
        while time.monotonic() < deadline:
            words = labels(ui)
            if not menu(words) and not custom_title(words):
                words += game_labels(ui, base)
            point = menu(words)
            if point:
                click(ui, point)
                break
            time.sleep(.5)
        else:
            if not custom_title(words) or status(ui, base) != "client":
                raise AssertionError("The Minecraft title screen could not be verified again for exit.")
            print("Singleplayer, Multiplayer and Options or Mods visible. Using Sheep Stop Game via AX.", flush=True)
            stop_control(ax).click()
            ax.get_by_id("stop-game-dialog",
                         name=f"Force Stop Minecraft? {name}. Unsaved progress and world data may be lost.").wait_until_visible()
            ax.within("stop-game-dialog").get_by_id("stop-game-confirm").click()
        deadline = time.monotonic() + 60
        retry_at = time.monotonic() + 6
        native_quit = False
        while time.monotonic() < deadline:
            state = status(ui, base)
            if state == "stopped":
                break
            # A resizing or unfocused embedded client can miss the first press.
            # Never reuse coordinates or retry outside the verified title menu.
            if point and state == "client" and time.monotonic() >= retry_at:
                if time.monotonic() > deadline - 42:
                    request_client_quit(ui, base)
                    native_quit = True
                    continue
                current = menu(labels(ui))
                if current:
                    print("Title still visible. Pressing the newly located Quit Game button.", flush=True)
                    click(ui, current)
                retry_at = time.monotonic() + 10
            time.sleep(.5)
        else:
            raise AssertionError(f"Minecraft did not record shutdown and release its process ({state}).")
        ax.get_by_id("instance/" + name).wait_until_visible(30)
        ax.get_by_id("sidebar-stop").expect_absent()
        print("Minecraft recorded shutdown and Sheep returned to the library (macOS Quit)." if native_quit else
              "Minecraft quit normally and Sheep returned to the library (visual Quit Game)." if point else
              "Minecraft recorded shutdown and Sheep returned to the library (AX Stop Game).", flush=True)
    except (Exception, KeyboardInterrupt) as error:
        print("Imported launch interrupted.", type(error).__name__, flush=True)
        describe_ax_error(error)
        if isinstance(error, AssertionError):
            print("Launch check", error, flush=True)
        try:
            cleanup(ui, ax, base)
        except (AssertionError, RuntimeError, TimeoutError) as cleanup_error:
            print("Imported launch cleanup failed", type(cleanup_error).__name__, flush=True)
            describe_ax_error(cleanup_error)
            ui.qa_fixture_blocked = True
            raise LaunchBlocked("The imported launch failed and its cleanup could not be confirmed.") from cleanup_error
        if isinstance(error, AXError):
            raise AssertionError("Sheep's required launch control or state was unavailable.") from None
        raise
    finally:
        # Keep the latest frame and any log offsets out of recorded artifacts.
        ui.frame = None
        ui.labels = []
        guest(ui, base, 'rm -- "$offsets"\nrm -f -- "$offsets.installer"',
              "Could not remove the launch fixture markers from the VM.")
