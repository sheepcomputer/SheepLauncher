# SPDX-License-Identifier: GPL-3.0-only
"""Real vanilla client checks. Only fixed status codes or row indexes leave the guest."""
import re
import subprocess
import time

# Shortcut choices follow the saved account order. Resolve a non-default
# profile inside the guest for secondary-account checks.
PROFILE = r'''
    store=../accounts.json
    test -s "$store" && test ! -L "$store" || exit 51
    i=0
    active=
    other=
    while kind=$(plutil -extract "accounts.$i.type" raw "$store" 2>/dev/null); do
        test "$kind" = MSA || exit 51
        if [[ $(plutil -extract "accounts.$i.active" raw "$store" 2>/dev/null) == true ]]; then
            test -z "$active" || exit 51
            active=$i
        elif [[ -z "$other" ]]; then
            other=$i
        fi
        i=$((i+1))
    done
    test -n "$active" || exit 51
    row=$active
    if [[ "$secondary" == true ]]; then
        test -n "$other" || exit 52
        row=$other
    fi
    profile=$(plutil -extract "accounts.$row.profile.id" raw "$store" | tr A-F a-f)
    player=$(plutil -extract "accounts.$row.profile.name" raw "$store")
    [[ -n "$profile" && -n "$player" ]] || exit 51
    if [[ "$secondary" == true ]]; then
        default_id=$(plutil -extract "accounts.$active.profile.id" raw "$store" | tr A-F a-f)
        test "$profile" != "$default_id" || exit 52
    fi
'''


def profile_settings(secondary):
    return 'secondary=' + ('true' if secondary else 'false') + '\n' + PROFILE


def account_row(ui, base, secondary):
    try:
        return int(ui.shell(base + profile_settings(secondary) + 'echo "$row"'))
    except subprocess.CalledProcessError as exc:
        if exc.returncode == 52:
            raise RuntimeError("Enroll a second Microsoft account in Sheep and keep the original default.") from None
        raise RuntimeError("Could not resolve a saved QA profile inside the guest.") from None


def launch_command(base):
    return base + '''
        cd "$HOME/SheepQA/runtime"
        export DYLD_FRAMEWORK_PATH="$PWD/lib" DYLD_LIBRARY_PATH="$PWD/lib"
        exec "$script"
    '''


def wait_before_launch(ui):
    # Each cold launcher validates the saved session with the account service.
    pause = getattr(ui, "next_game_launch", 0) - time.monotonic()
    if pause > 0:
        print(f"Spacing signed-in launch checks by another {pause:.0f} seconds.", flush=True)
        time.sleep(pause)


def mark_launch(ui, base):
    # Do not pause a second launch in the same running app. Concurrency and
    # forwarding scenarios depend on those requests arriving together.
    process = getattr(ui, "process", None)
    if process is None or process is not getattr(ui, "last_game_launcher", None) or process.poll() is not None:
        wait_before_launch(ui)
    # Retain only offsets in the tagged guest instance. Logs never leave Tart.
    ui.shell(base + r'''
        offsets="WoolSource/start-$tag"
        test -f "WoolSource/$tag" && test ! -L "$offsets" || exit 55
        : > "$offsets"
        for report in ../logs/*-0.log; do
            test -f "$report" && test ! -L "$report" || continue
            stat -f '%i %z' "$report" >> "$offsets"
        done
    ''')
    ui.last_game_launcher = process
    ui.next_game_launch = time.monotonic() + 90


def rate_limit(ui, base):
    state = ui.shell(base + r'''
        state=
        for report in ../logs/*-0.log; do
            test -f "$report" && test ! -L "$report" || continue
            inode=$(stat -f '%i' "$report")
            offset=$(awk -v id="$inode" '$1==id {print $2}' "WoolSource/start-$tag")
            offset=${offset:-0}
            if test "$(stat -f '%z' "$report")" -lt "$offset"; then offset=0; fi
            next=$(tail -c "+$((offset+1))" "$report" | awk '
                /Request Rate Limited for/ { terminal=1; limited_phase=phase }
                /Rate Limited!|Retyring Request in|429 Too Many Requests/ { waiting=1 }
                /] Launch phase: (account|account-network|account-timeout|account-refresh|account-signin|account-state|preparation|components|java|downloads|natives|spawn|game)$/ {
                    phase=$NF; failed=0
                }
                /] Component failure: (offline|tls|timeout|http|dns|checksum|filesystem|format|resolution)$/ {
                    phase="components-" $NF
                }
                /] Launch rejected$/ { phase="validation"; failed=1 }
                /] Launch failed$/ && phase { failed=1 }
                END {
                    if (terminal) print (limited_phase ? "terminal-" limited_phase : "terminal")
                    else if (waiting && failed && phase ~ /^account/) print "terminal-" phase
                    else if (failed) print "failed-" phase
                    else if (waiting) print "waiting"
                    else if (phase) print "phase-" phase
                }')
            case "$next" in terminal|terminal-*) state=$next; break ;; esac
            if test -n "$next"; then state="$next"; fi
        done
        echo "$state"
    ''')
    if state == "terminal" or state.startswith("terminal-"):
        phase = state.removeprefix("terminal-")
        if phase in {"account", "account-state", "account-network", "account-refresh",
                     "account-timeout", "account-signin", "preparation", "components",
                     "java", "downloads", "natives", "spawn", "game"}:
            print("Terminal service rate limit during launch phase", phase, flush=True)
        ui.qa_rate_limited = True
        return "terminal"
    if state in {"failed-account", "failed-account-signin", "failed-account-network",
                 "failed-account-timeout", "failed-account-refresh", "failed-account-state"}:
        ui.qa_session_blocked = True
    return state


def check_failed_launch(ui, root):
    # An AX or pre-launch marker timeout can occur before the normal log poll.
    # Inspect only this fixture's marked attempt before its offsets are removed.
    if getattr(ui, "qa_rate_limited", False) or getattr(ui, "qa_session_blocked", False):
        return
    guarded = root + r'''
        test -d WoolSource && test ! -L WoolSource && test -f "WoolSource/$tag" &&
            test ! -L "WoolSource/$tag" && test -f "WoolSource/start-$tag" &&
            test ! -L "WoolSource/start-$tag" || exit 0
    '''
    try:
        state = rate_limit(ui, guarded)
    except (OSError, subprocess.SubprocessError):
        ui.qa_session_blocked = True
        print("Could not verify the interrupted launch in the guest.", flush=True)
        return
    if state == "waiting":
        ui.qa_rate_limited = True
        print("The launch ended during service backoff.", flush=True)


def wait_for(ui, base, condition, failure, timeout, *, starting=False):
    deadline = time.monotonic() + timeout
    limited = False
    phase = None
    while time.monotonic() < deadline:
        if starting and ui.process.poll() is not None:
            raise RuntimeError("The shortcut exited before the Minecraft client started.")
        if ui.shell(base + '\nif test -f "$log" && test ! -L "$log" && ' + condition + '; then echo ready; fi') == "ready":
            return
        if starting:
            state = rate_limit(ui, base)
            if state == "terminal":
                ui.qa_rate_limited = True
                raise RuntimeError("The launcher reported a terminal service rate limit.")
            if state.startswith("failed-"):
                raise AssertionError(f"{failure} during {state.removeprefix('failed-')}")
            if state.startswith("phase-"):
                phase = state.removeprefix("phase-")
            if state == "waiting" and not limited:
                print("Waiting for launcher-managed backoff", flush=True)
                limited = True
        time.sleep(1)
    if limited:
        ui.qa_rate_limited = True
        raise TimeoutError("No game startup during the launcher-managed retry window.")
    raise TimeoutError(f"{failure} during {phase}" if phase else failure)


def check_player(ui, base, secondary):
    # A pinned argument alone doesn't prove which account started Minecraft.
    try:
        ui.shell(base + profile_settings(secondary) + r'''
            test -f "$log" && test ! -L "$log" || exit 53
            awk -v who="$player" '/Setting user: / { seen=($NF==who) } END {exit !seen}' "$log" || exit 54
        ''')
    except subprocess.CalledProcessError as exc:
        if exc.returncode == 54:
            raise AssertionError("The game did not report the expected saved player.") from None
        raise RuntimeError("Unable to check the running player inside the guest.") from None


def wait_title(ui):
    from io import BytesIO
    from PIL import Image
    from ..modpacks.import_launch import labels

    x, y = ui.wait("Singleplayer", timeout=180)
    deadline = time.monotonic() + 30
    while True:
        words = labels(ui)
        if not any("quit game" in text for text, _, _ in words):
            with Image.open(BytesIO(ui.frame)) as frame:
                lower = (max(0, x - 360), y, min(frame.width, x + 360), frame.height)
            words.extend(ui.enlarged_words(lower, light_text=True))
        if any("quit game" in text.casefold() for text, _, _ in words):
            return
        if time.monotonic() >= deadline:
            raise TimeoutError("Could not identify Quit Game below Singleplayer")
        time.sleep(.3)


def create_world(ui):
    # Embedded Minecraft can consume the first press to take focus. Keep
    # trying the title action while the fresh frame still shows the title.
    from io import BytesIO
    from PIL import Image
    from ..modpacks.import_launch import click

    deadline = time.monotonic() + 120
    stage = "title"
    origin = None
    setup_frames = 0
    while time.monotonic() < deadline:
        words = ui.words() + ui.enlarged_words()
        if origin is not None:
            # A fresh client can render small, low-contrast setup labels. Read the
            # center column of the same framebuffer around the last title button.
            with Image.open(BytesIO(ui.frame)) as frame:
                x, y = origin
                left, right = max(0, x - 350), min(frame.width, x + 350)
                words.extend(ui.enlarged_words((left, 0, right, frame.height)))
                words.extend(ui.enlarged_words(
                    (left, max(0, y - 40), right, frame.height), light_text=True))
        labels = [(re.sub(r'[^a-z0-9 ]', '', label.casefold()).strip().replace("worid", "world"), x, y)
                  for label, x, y in words]
        def matches(label):
            return [(x, y) for text, x, y in labels if text == label]

        singleplayer = matches("singleplayer") or matches("single player")
        if singleplayer and matches("quit game"):
            setup_frames = 0
            origin = singleplayer[0]
            click(ui, origin)
            time.sleep(.8)
            # Move off the button so the next fresh frame is not highlighted.
            ui.screen.mouseMove(origin[0], max(1, origin[1] - 80))
            continue
        cancel = matches("cancel")
        create = matches("create new world")
        name = matches("world name") or matches("new world")
        tab = matches("world")
        # The tab and Cancel can both be unreadable. A separate name field
        # above a lower creation button distinguishes the button from the title.
        footers = [(x, y) for text, x, y in labels if "create new world" in text]
        if footers:
            x, y = max(footers, key=lambda xy: xy[1])
            if any("new world" in text and "create" not in text and top + 30 < y
                   for text, _, top in labels):
                click(ui, (x, y))
                return
        if (name or tab) and (cancel or create):
            stage = "world setup"
            setup_frames += 1
            # The creation screen has a heading and footer with the same
            # wording. Use only the footer beside the Cancel control.
            for x, y in sorted(create, key=lambda point: point[1], reverse=True):
                if any(x < right and abs(y - row) <= 15 for right, row in cancel):
                    click(ui, (x, y))
                    return
            for center, top in tab:
                for right, row in cancel:
                    if 40 < right - center < 260 and row - top > 80:
                        click(ui, (2 * center - right, row))
                        return
            # The title's Singleplayer button also marks the client center.
            # Match the upper name field and lower right Cancel in that pane.
            if origin is not None:
                center, middle = origin
                for right, row in cancel:
                    target = 2 * center - right
                    if (40 < right - center < 310 and 0 < target < center and row > middle
                            and any(30 < center - x < 340 and top + 100 < row for x, top in name)):
                        click(ui, (target, row))
                        return
            # The footer may read correctly while the Cancel label does not.
            # Require both the World setup tab/name and a lower creation action.
            for x, y in sorted(create, key=lambda point: point[1], reverse=True):
                if any(top + 100 < y for _, top in name) and tab:
                    click(ui, (x, y))
                    return
            if origin is not None and setup_frames >= 3 and not matches("select world"):
                # Minecraft also submits a fresh world with Enter. Leave the
                # subsequent game log, Java owner and save-lock checks mandatory.
                ui.key("enter")
                return
        else:
            setup_frames = 0
            if create and matches("select world"):
                stage = "world picker"
                click(ui, max(create, key=lambda point: point[1]))
        time.sleep(.4)
    raise TimeoutError(f"Could not submit creation of the disposable world from the {stage} screen.")


def focus_world(ui, base):
    from ..modpacks.import_launch import guest

    # A forwarded Quick Play launch skips the menu clicks that normally focus
    # the embedded game. Only activate the client holding both fixture files.
    result = guest(ui, base, r'''
        test -f ../../.guest-only && test -f "WoolSource/$tag" || exit 80
        test -s "$world/level.dat" && test ! -L "$world/session.lock" && test ! -L "$log" || exit 81
        pid=$(/usr/sbin/lsof -a -c java -t "$world/session.lock" | sort -u)
        [[ "$pid" =~ ^[0-9]+$ ]] || exit 82
        test "$pid" = "$(/usr/sbin/lsof -a -c java -t "$log" | sort -u)" || exit 83
        for attempt in {1..12}; do
            state=$(/usr/bin/osascript -l JavaScript - "$pid" <<'JS'
ObjC.import('AppKit')
function run(args) {
    const app = $.NSRunningApplication.runningApplicationWithProcessIdentifier(Number(args[0]))
    if (!app || ObjC.unwrap(app.executableURL.lastPathComponent) !== 'java')
        throw new Error('Unexpected fixture process')
    if ($.NSWorkspace.sharedWorkspace.frontmostApplication.processIdentifier === app.processIdentifier)
        return 'active'
    app.activateWithOptions(2)
    return 'activating'
}
JS
            )
            if test "$state" = active; then
                if test "$attempt" = 1; then echo active; else echo activated; fi
                exit 0
            fi
            sleep .25
        done
        exit 84
    ''', "The tagged Minecraft client could not receive keyboard focus.")
    if result == "activated":
        print("Focused the verified game process before pausing.", flush=True)


def world_window(ui, base):
    from ..modpacks.import_launch import guest

    # Return only synthetic window geometry and fixed state codes. A server
    # join can precede both the first interactive frame and the focus change.
    result = guest(ui, base, r'''
        test -f ../../.guest-only && test -f "WoolSource/$tag" || exit 81
        pid=$(/usr/sbin/lsof -a -c java -t "$world/session.lock" | sort -u)
        [[ "$pid" =~ ^[0-9]+$ ]] || exit 82
        test "$pid" = "$(/usr/sbin/lsof -a -c java -t "$log" | sort -u)" || exit 83
        bounds="$HOME/SheepQA/runtime/window-bounds"
        visibility=$("$bounds" "$pid" order)
        if [[ "$visibility" != above ]]; then echo "$visibility"; exit 0; fi
        if [[ $("$bounds" frontmost) != "$pid" ]]; then echo inactive; exit 0; fi
        "$bounds" "$pid" frame
        grep -cF 'Saving and pausing game' "$log" || :
    ''', "The fixture client no longer owns its world and log.")
    if result in ("hidden", "below", "inactive"):
        return result, None, 0
    x, y, w, h, events = map(int, result.split())
    if w < 320 or h < 240:
        raise AssertionError("The embedded game was too small to display the pause controls.")
    return "above", (x, y, w, h), events


def leave_world(ui, base):
    from ..modpacks.import_launch import click, labels, menu

    focus_world(ui, base)
    # The joined log entry precedes the first interactive frame, and the client
    # may already be paused if the launcher took focus. Only toggle Escape when
    # no pause controls are visible. A click can also just focus the client.
    deadline = time.monotonic() + 90
    next_escape = time.monotonic() + 4
    next_click = 0
    clicked = False
    saw_pause = False
    visibility, bounds, pauses = world_window(ui, base)
    presses = 0
    refocused = False
    while time.monotonic() < deadline:
        words = labels(ui)
        now = time.monotonic()
        if clicked and menu(words) and any(name in ("singleplayer", "single player") for name, _, _ in words):
            break
        if bounds and not clicked and presses:
            x, y, w, h = bounds
            # Isolate bright menu text from the scene behind the translucent
            # buttons. All recognition uses the same in-memory guest frame.
            area = (x + w // 5, y + h // 4, x + 4 * w // 5, y + 9 * h // 10)
            words += [(name.casefold().strip(), a, b)
                      for name, a, b in ui.enlarged_words(area, light_text=True)]
        paused = any(name in ("game menu", "back to game", "statistics", "open to lan")
                     for name, _, _ in words)
        saw_pause |= paused
        quit_button = next(((x, y) for label, x, y in words
                            if label.startswith(("save and quit", "save & quit"))
                            or (paused and "quit to title" in label)), None)
        if quit_button:
            if now >= next_click:
                click(ui, quit_button)
                next_click = now + 4
                clicked = True
        elif not paused and not clicked and now >= next_escape:
            visibility, bounds, events = world_window(ui, base)
            if visibility != "above":
                if visibility == "inactive":
                    focus_world(ui, base)
                next_escape = now + 2
                continue
            if events > pauses:
                pauses = events
                next_escape = now + 5
                continue
            if presses >= 2 and not refocused and not pauses:
                # Direct-to-world launches skipped the title-screen click.
                # Give the visible client focus away from the menu buttons.
                x, y, w, h = bounds
                click(ui, (x + w // 12, y + h // 4))
                refocused = True
            ui.screen.keyDown("esc")
            try:
                time.sleep(.18)
            finally:
                ui.screen.keyUp("esc")
            presses += 1
            next_escape = now + 6
        time.sleep(.4)
    else:
        if not saw_pause and not clicked:
            raise TimeoutError(f"No Minecraft pause controls. Window {visibility}, "
                               f"Escape presses {presses}, pause events {pauses}.")
        if not clicked:
            raise TimeoutError("Could not find Save and Quit in the pause menu.")
        raise TimeoutError("Minecraft did not return to its main menu after Save and Quit.")
    wait_for(ui, base, r'''test -s "$world/level.dat" &&
        ! /usr/sbin/lsof -t "$world/session.lock" >/dev/null 2>&1''',
        "The selected save remained locked after leaving it.", 30)


def _quit_shortcut_title(ui, base):
    """Return whether the tagged vanilla client stopped after a visual press."""
    from ..modpacks.import_launch import guest, labels, menu, request_client_quit
    from ..workspace import pointer_scale

    # Keep process and window identifiers inside Tart. Recheck ownership,
    # ordering and focus after the pointer moves, before sending a press.
    probe = r'''
        [[ -f "WoolSource/$tag" && ! -L "WoolSource/$tag" && ! -L WoolSource &&
           ! -L "$game" && ! -L "$game/logs" && -f "$log" && ! -L "$log" ]] || exit 80
        if grep -q 'Stopping!' "$log"; then echo stopping; exit; fi
        pid=$(/usr/sbin/lsof -a -c java -t "$log" | sort -u)
        [[ "$pid" =~ ^[1-9][0-9]*$ ]] || exit 81
        test "$pid" = "$(/usr/sbin/lsof -a -c java -d cwd -t "$game" | sort -u)" || exit 82
        bounds="$HOME/SheepQA/runtime/window-bounds"
        order=$("$bounds" "$pid" order)
        if [[ "$order" != above ]]; then echo "$order"; exit; fi
        if [[ $("$bounds" frontmost) != "$pid" ]]; then
            /usr/bin/osascript -l JavaScript - "$pid" >/dev/null <<'JS'
ObjC.import('AppKit')
function run(args) {
    const app = $.NSRunningApplication.runningApplicationWithProcessIdentifier(Number(args[0]))
    if (!app || ObjC.unwrap(app.executableURL.lastPathComponent) !== 'java')
        throw new Error('Unexpected fixture process')
    app.activateWithOptions(2)
}
JS
            echo inactive
            exit
        fi
        "$bounds" "$pid" frame
    '''
    pointer = r'''
        /usr/bin/osascript -l JavaScript - "$pid" "$scale" "$x" "$y" <<'JS'
ObjC.import('AppKit')
ObjC.import('CoreGraphics')
function run(args) {
    const point = $.NSEvent.mouseLocation
    const frame = $.NSScreen.mainScreen.frame
    const scale = Number(args[1])
    const dx = point.x * scale - Number(args[2])
    const dy = (frame.origin.y + frame.size.height - point.y) * scale - Number(args[3])
    if (Math.max(Math.abs(dx), Math.abs(dy)) > scale) return 'off target'
    const number = $.NSWindow.windowNumberAtPointBelowWindowWithWindowNumber(point, 0)
    const windows = ObjC.deepUnwrap($.CGWindowListCopyWindowInfo(1, 0))
    const hit = windows.find(window => window.kCGWindowNumber === number)
    if (!hit) return 'unresolved'
    return hit.kCGWindowOwnerPID === Number(args[0]) ? 'game' : 'covered'
}
JS
    '''
    scale = pointer_scale(ui)
    deadline = time.monotonic() + 30
    presses = 0
    stage = "waiting for active game"
    while time.monotonic() < deadline and presses < 2:
        frame = guest(ui, base, probe, "Could not verify the shortcut game's owner and frame.")
        if frame == "stopping":
            return presses > 0
        if frame in ("hidden", "below", "inactive"):
            stage = "game " + frame
            time.sleep(.3)
            continue
        if not re.fullmatch(r"-?\d+ -?\d+ [1-9]\d* [1-9]\d*", frame):
            raise AssertionError("The shortcut game did not report a valid native frame.")
        left, top, width, height = (int(value) * scale for value in frame.split())
        words = labels(ui)
        point = menu([(word, x, y) for word, x, y in words
                      if left <= x < left + width and top <= y < top + height])
        if not point or point[0] - 4 * scale < left:
            stage = "title missing inside the active frame"
            time.sleep(.3)
            continue
        x, y = point
        ui.screen.mouseMove(x - 4 * scale, y)
        time.sleep(.12)
        ui.screen.mouseMove(x, y)
        time.sleep(.2)
        hit = guest(ui, base, f"scale={scale} x={x} y={y}\n" + probe + pointer,
                    "Could not verify the shortcut game's pointer target.")
        if hit == "stopping":
            return presses > 0
        if hit != frame + "\ngame":
            stage = "frame or focus changed"
            for status in ("off target", "covered", "unresolved"):
                if hit == frame + "\n" + status:
                    stage = "pointer " + status
            time.sleep(.3)
            continue
        print(f"Active shortcut game, {width}×{height} pixels at {scale}x, pointer on Quit Game.", flush=True)
        try:
            ui.screen.mouseDown(1)
            time.sleep(.18)
        finally:
            ui.screen.mouseUp(1)
        presses += 1
        stage = f"no shutdown after visual press {presses}"
        try:
            wait_for(ui, base, "grep -q 'Stopping!' \"$log\"", stage, 8)
            return True
        except TimeoutError:
            pass
    if guest(ui, base, "if ! grep -q 'Stopping!' \"$log\"; then echo playing; fi",
             "Could not verify the shortcut game's shutdown state.") == "playing":
        print(f"Shortcut title check stopped at {stage}. Requesting macOS Quit for cleanup.", flush=True)
        request_client_quit(ui, base)
        return False
    return presses > 0


def run_game(ui, app, base, mode):
    from ..instance_settings.window_layout_guards import quit_game

    # Never reuse a previous launch's evidence, including on the second world run.
    base += r'''
        game=WoolSource/.minecraft
        log="$game/logs/latest.log"
        world="$game/saves/New World"
        test -f "WoolSource/$tag" && test -x "$script" || exit 55
    '''
    ui.shell(base + r'''
        test -x /usr/sbin/lsof
        test ! -L "$game" && test ! -L "$game/logs" && test ! -L "$log" || exit 55
        if [[ -f "$log" ]]; then
            mv "$log" "WoolSource/previous-$tag.log"
        fi
    ''')
    mark_launch(ui, base)
    ui.process = subprocess.Popen([*ui.remote, launch_command(base)],
                                  stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    # A visible title screen and a fresh game log are both required. Allow
    # vanilla dependency downloads on first use of each independent data root.
    wait_for(ui, base, r'''grep -q 'Setting user: ' "$log" && /usr/sbin/lsof -t "$log" 2>/dev/null | grep -q .''',
             "Minecraft did not reach signed-in client startup within ten minutes.", 600, starting=True)
    if mode != "world":
        wait_title(ui)
    check_player(ui, base, mode == "secondary")
    if mode == "create_world":
        create_world(ui)
    if mode in ("world", "create_world"):
        # A title screen or a generic server-start message alone is insufficient.
        wait_for(ui, base, r'''test -s "$world/level.dat" && grep -q 'joined the game' "$log" &&
            /usr/sbin/lsof -t "$world/session.lock" 2>/dev/null | grep -q .''',
                 "The client did not enter and lock the selected disposable world.", 240)
        leave_world(ui, base)
    clean_exit = r'''grep -q 'Stopping!' "$log" && ! /usr/sbin/lsof -t "$log" >/dev/null 2>&1'''
    visual = None
    if mode == "launch":
        visual = _quit_shortcut_title(ui, base)
        clean_exit += r''' && ! /usr/sbin/lsof -a -c java -d cwd -t "$game" >/dev/null 2>&1'''
    else:
        quit_game(ui, base)
    wait_for(ui, base, clean_exit, "Minecraft did not finish a clean shutdown.", 60)
    ui.stop(app, menu=False)
    if visual is not None:
        if not visual:
            raise AssertionError("The shortcut client exited without a verified visual Quit Game.")
        print("Visual Quit Game recorded normal shutdown and released the shortcut client.", flush=True)
