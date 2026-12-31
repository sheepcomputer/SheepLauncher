# SPDX-License-Identifier: GPL-3.0-only
"""Temporary Minecraft identity and launch-time account recovery in signed-in Tart."""
from contextlib import contextmanager
from ax import AXError
import subprocess
import time
import uuid

from . import expect_quiet_abort
from ..accounts.instance_profile import select_instance
from ..instance_management import shortcut_game as game
from ..instance_management.copy import fixture
from ..instance_settings.command_variables import guest_check
from .stop import preserve_workspace
from ..workspace import enable_sidebar_actions, pointer_scale


def button(scope, identifier, label=None):
    control = scope.get_by_id(identifier, name=label).wait_until_actionable(20)
    if not {"AXButton", "id", "AXPress"}.issubset(control.inspect()):
        raise AssertionError("Missing button semantics for " + identifier)
    return control


def dialog(ax, identifier, label):
    card = ax.get_by_id(identifier, name=label).wait_until_visible(30)
    if card.inspect()[:2] != ["AXWindow", "id"]:
        raise AssertionError("Missing dialog semantics for " + identifier)
    return ax.within(identifier)


def unchecked(control):
    try:
        control.expect_checked(0)
    except AXError as error:
        if error.reason == "unchecked":
            return
        raise
    raise AssertionError("Allow invalid usernames unexpectedly checked")


def allow_invalid(scope, mode):
    control = scope.get_by_id(f"launch-{mode}-allow-invalid", name="Allow invalid usernames")
    control.run("actionable", role="AXCheckBox")
    unchecked(control)
    scope.get_by_id(f"launch-{mode}-name-hint").expect_absent()
    return control


def check_username_hint(ui, control):
    scale = pointer_scale(ui)
    x, y, w, h = control.frame()
    region = tuple(v * scale for v in (x - 100, y, x + w + 150, y + 180))

    def visible():
        ui.words()
        words = ui.labels + ui.enlarged_words(region)
        text = " ".join(s.lower() for s, _, _ in words)
        if "english letters" in text or "numbers or underscores" in text:
            raise AssertionError("Username tooltip repeated the input rules")
        return all(term in text for term in ("servers", "singleplayer"))

    def wait_for_hint(expected, message):
        deadline = time.monotonic() + 5
        while visible() != expected:
            if time.monotonic() >= deadline:
                raise AssertionError(message)
            time.sleep(.2)

    ui.screen.mouseMove((x + 12) * scale, (y + h // 2) * scale)
    wait_for_hint(True, "Hover did not show the multiplayer/singleplayer warning")
    ui.screen.mouseMove((x + 12) * scale, (y - 16) * scale)
    wait_for_hint(False, "Username tooltip did not clear on pointer exit")
    print("Verified username warning on hover and pointer exit", flush=True)


def check_override(ui, scope, field, mode):
    print(f"Checking {mode} username validation and hover warning", flush=True)
    control = allow_invalid(scope, mode)
    submit = scope.get_by_id(f"launch-{mode}-submit")
    warning = scope.get_by_id(f"launch-{mode}-invalid-name", name="Invalid username")
    warning.expect_absent()
    check_username_hint(ui, control)
    field.fill("Q7")
    warning.expect_absent()
    submit.click()
    warning.wait_until_visible()
    field.wait_until_visible()
    field.fill("Q8")
    warning.expect_absent()
    submit.click()
    warning.wait_until_visible()
    control.click()
    control.expect_checked()
    warning.expect_absent()
    submit.wait_until_actionable()
    field.fill("")
    submit.expect_disabled()
    ui.key("enter")
    field.wait_until_visible()
    field.fill("invalid name")
    submit.wait_until_actionable()
    control.click()
    unchecked(control)
    warning.expect_absent()
    submit.click()
    warning.wait_until_visible()
    field.fill("")
    submit.expect_disabled()
    warning.expect_absent()
    field.fill("Player")
    warning.expect_absent()
    field.fill("invalid name")
    submit.wait_until_actionable()
    warning.expect_absent()
    ui.words()
    if any("this name applies only" in label.casefold() or "letters, numbers or underscores" in label.casefold()
           for label, _, _ in ui.labels):
        raise AssertionError("Obsolete temporary-name note remained visible")


def offline_dialog(ax):
    enable_sidebar_actions(ax, "launch-offline", "stop", "restart")
    button(ax, "sidebar-launch-offline", "Launch Offline").click()
    scope = dialog(ax, "launch-offline-dialog", "Launch Offline")
    field = scope.get_by_id("launch-offline-name", name="Offline player name").wait_until_visible()
    if not {"AXTextField", "id"}.issubset(field.inspect()):
        raise AssertionError("Missing offline player field semantics")
    field.run("value", value="")
    scope.get_by_id("launch-offline-submit", name="Launch Offline").expect_disabled()
    allow_invalid(scope, "offline")
    return scope, field


def check_saved(ui, base, name, pin=None):
    guest_check(ui, base + f"pin={pin or ''}\nname={name}\n" + r'''
        if test -n "$pin"; then
            grep -iqx UseAccountForInstance=true WoolSource/instance.cfg || exit 63
            grep -Fqx "InstanceAccountId=$pin" WoolSource/instance.cfg || exit 64
        elif grep -Eiq '^(UseAccountForInstance=true|InstanceAccountId=.)' WoolSource/instance.cfg; then exit 63; fi
        set -- ../accounts.json WoolSource/instance.cfg
        if test -e "$settings"; then set -- "$@" "$settings"; fi
        pattern=$name
        # Short names may occur inside opaque tokens. Match a complete identifier.
        if test "${#name}" -eq 2; then pattern="(^|[^a-zA-Z0-9_])${name}([^a-zA-Z0-9_]|$)"; fi
        for file in "$@"; do
            test ! -L "$file" && test -s "$file" || exit 61
            if grep -Eq "$pattern" "$file"; then exit 62; else test "$?" = 1; fi
        done
    ''', "A temporary player name was saved or the instance profile changed")


def validation(ui, app):
    name = "qa" + uuid.uuid4().hex[:14]
    with preserve_workspace(ui, app) as base:
        ax = select_instance(ui, app)
        scope, field = offline_dialog(ax)
        check_override(ui, scope, field, "offline")
        submit = scope.get_by_id("launch-offline-submit")
        warning = scope.get_by_id("launch-offline-invalid-name", name="Invalid username")
        field.fill(name[:2])
        warning.expect_absent()
        submit.wait_until_actionable()
        ui.key("enter")
        field.wait_until_visible()
        warning.wait_until_visible()
        field.fill(name[:3])
        warning.expect_absent()
        submit.wait_until_actionable()
        field.fill(name[:3] + " ")
        warning.expect_absent()
        submit.click()
        warning.wait_until_visible()
        field.fill(name)
        submit.wait_until_actionable()
        field.fill(name + "x")
        warning.expect_absent()
        submit.click()
        warning.wait_until_visible()
        allow_invalid(scope, "offline").click()
        submit.wait_until_actionable()
        ui.key("esc")
        field.expect_absent()
        scope, field = offline_dialog(ax)
        field.fill(name)
        button(scope, "launch-offline-cancel", "Cancel").click()
        field.expect_absent()
        ax.get_by_id("sidebar-launch").wait_until_actionable()
        ui.stop(app, menu=False)
        ui.shell(base + 'test ! -e WoolSource/.minecraft/logs/latest.log')
        check_saved(ui, base, name)


def missing_libraries(ui, app):
    name = "qa" + uuid.uuid4().hex[:12]
    with preserve_workspace(ui, app) as base:
        ui.shell(base + r"""
            printf 'OverrideConsole=true\nShowConsole=false\nShowConsoleOnError=false\n' >> WoolSource/instance.cfg
            cd WoolSource
            mkdir patches
            cat > patches/net.minecraft.json <<'JSON'
{"formatVersion":1,"uid":"net.minecraft","name":"Minecraft","version":"1.20.1",
 "compatibleJavaMajors":[17],"mainClass":"qa.unused.Main",
 "mainJar":{"name":"qa:client:1","MMC-hint":"local"},
 "libraries":[{"name":"qa:runtime:1","MMC-hint":"local"}]}
JSON
            cp patches/net.minecraft.json before
        """)
        ax = select_instance(ui, app)
        scope, field = offline_dialog(ax)
        field.fill(name)
        game.mark_launch(ui, base)
        button(scope, "launch-offline-submit", "Launch Offline").click()
        field.expect_absent()
        ax.get_by_id("sidebar-launch-offline").wait_until_actionable(60)
        if game.rate_limit(ui, base) != "failed-downloads":
            raise AssertionError("Offline launch did not stop at the library check")
        expect_quiet_abort(ax)
        button(ax, "sidebar-overview", "Edit Instance").click()
        ax.get_by_id("editor-nav-Console").click()
        for message in ("Missing libraries:", "runtime-1.jar", "client-1.jar",
                        "This instance cannot be launched because some libraries are missing"):
            ax.get_by_id("console-search").fill(message)
            ax.get_by_id("console-next").click()
            ax.get_by_id("console-search-status", name="Match 1 of 1").wait_until_visible()
        ui.stop(app, menu=False)
        ui.shell(base + r"""
            cd WoolSource
            cmp -s patches/net.minecraft.json before
            for file in libraries/client-1.jar libraries/runtime-1.jar .minecraft/logs/latest.log; do
                test ! -e "$file" && test ! -L "$file" || exit 64
            done
        """)
        check_saved(ui, base, name)
        print("Offline launch listed both missing runtime jars without starting Minecraft", flush=True)


def missing_metadata(ui, app):
    name = "qa" + uuid.uuid4().hex[:12]
    with preserve_workspace(ui, app) as base:
        ui.shell(base + r"""
            test ! -e ../meta/net.minecraft/qa-uninstalled.json
            printf 'OverrideConsole=true\nShowConsole=false\nShowConsoleOnError=false\n' >> WoolSource/instance.cfg
            printf '%s\n' '{"formatVersion":1,"components":[{"uid":"net.minecraft","version":"qa-uninstalled","important":true}]}' > WoolSource/mmc-pack.json
        """)
        ax = select_instance(ui, app)
        scope, field = offline_dialog(ax)
        field.fill(name)
        game.mark_launch(ui, base)
        button(scope, "launch-offline-submit", "Launch Offline").click()
        field.expect_absent()
        reason = ("Instance update failed because: Minecraft component metadata is missing or invalid. "
                  "Launch online first, then try offline again.")
        ax.get_by_id("sidebar-launch-offline").wait_until_actionable(60)
        expect_quiet_abort(ax)
        button(ax, "sidebar-overview", "Edit Instance").click()
        ax.get_by_id("editor-nav-Console").click()
        ax.get_by_id("console-search").fill("[Launcher] " + reason)
        ax.get_by_id("console-next").click()
        ax.get_by_id("console-search-status", name="Match 1 of 1").wait_until_visible()
        ui.stop(app, menu=False)
        ui.shell(base + r"""
            test ! -e ../meta/net.minecraft/qa-uninstalled.json
            test ! -e WoolSource/.minecraft/logs/latest.log
        """)
        check_saved(ui, base, name)
        print("Missing offline metadata rejected without starting Minecraft", flush=True)


def open_menu(ui, ax):
    card = ax.get_by_id("instance/WoolSource")
    menu = ax.get_by_id("pane/0/instance-context-menu")
    try:
        card.focus(1)
    except AXError as error:
        if error.reason != "unsupported":
            raise
        left, top, width, height = ax.get_by_id("pane/0/library").frame()
        print("Card focus unavailable through AX, using its frame before Shift-F10", flush=True)
        scale = pointer_scale(ui)
        ui.screen.mouseMove((left + width // 2) * scale, (top + height // 2) * scale)
        for _ in range(20):
            x, y, w, h = card.frame()
            if top + 10 < y + h // 2 < top + height - 10:
                ui.screen.mouseMove((x + w // 2) * scale, (y + h // 2) * scale)
                ui.screen.mousePress(1)
                break
            for _ in range(min(40, max(1, abs(y - top) // 45))):
                ui.screen.mousePress(5 if y > top else 4)
            time.sleep(.3)
        else:
            raise AssertionError("The synthetic card did not scroll into view")
    ui.key("shift-f10")
    try:
        menu.wait_until_visible(3)
    except AXError as error:
        if error.reason != "missing":
            raise
        # A recently dismissed sidebar picker can retain keyboard focus.
        # Target this fixture's card and still check the actual menu via AX.
        try:
            card.run("show-menu", timeout=1)
        except AXError as unsupported:
            if unsupported.reason != "unsupported":
                raise
            print("Card AXShowMenu unavailable. Using the labelled instance frame.", flush=True)
            left, top, width, height = ax.get_by_id("pane/0/library").frame()
            x, y, w, h = card.frame()
            x += w // 2
            y += h // 2
            if not (left < x < left + width and top < y < top + height):
                raise AssertionError("Synthetic card is outside the library")
            scale = pointer_scale(ui)
            ui.screen.mouseMove(x * scale, y * scale)
            ui.screen.mousePress(3)
        menu.wait_until_visible()
    ax.within("pane/0/instance-context-menu").get_by_role("AXMenuItem", name="Launch").wait_until_visible()
    return menu


def demo_dialog(ui, ax):
    enable_sidebar_actions(ax, "launch-demo", "stop", "restart")
    button(ax, "sidebar-launch-demo", "Launch Demo").click()
    scope = dialog(ax, "launch-demo-dialog", "Launch Demo")
    field = scope.get_by_id("launch-demo-name").wait_until_visible()
    scope.get_by_id("launch-demo-name", name="Demo player name").run("visible", role="AXTextField")
    field.run("value", value="")
    scope.get_by_id("launch-demo-submit").expect_disabled()
    check_override(ui, scope, field, "demo")
    field.fill("bad name")
    warning = scope.get_by_id("launch-demo-invalid-name", name="Invalid username")
    warning.expect_absent()
    scope.get_by_id("launch-demo-submit").wait_until_actionable()
    ui.key("enter")
    warning.wait_until_visible()
    field.wait_until_visible()
    allow_invalid(scope, "demo").click()
    button(scope, "launch-demo-cancel", "Cancel").click()
    field.expect_absent()
    open_menu(ui, ax)
    ax.within("pane/0/instance-context-menu").get_by_role("AXMenuItem", name="Launch Demo").expect_absent()
    ui.key("esc")
    ui.key("meta-alt-o")
    scope = dialog(ax, "launch-demo-dialog", "Launch Demo")
    field = scope.get_by_id("launch-demo-name").wait_until_visible()
    field.run("value", value="")
    scope.get_by_id("launch-demo-submit").expect_disabled()
    return scope, field


def demo_menu_label(label):
    return "".join(c for c in label.casefold() if c.isalpha())


def has_demo_button(image, words, anchor, threshold=205):
    qx, qy = anchor
    for label, x, y in words:
        value = demo_menu_label(label)
        if not (value == "laydemoworld" or value[1:] == "laydemoworld") or y >= qy:
            continue
        # In the vanilla test client the main button is centered 51 GUI units
        # left and 84 above Quit Game, independent of framebuffer resolution.
        scale = round((qy - y) / 84)
        if (scale < 1 or abs(qx - x - 51 * scale) > 14 * scale
                or abs(qy - y - 84 * scale) > 12 * scale):
            continue
        if value == "playdemoworld":
            return True
        # Vision sometimes reads the blocky P as F. Verify its closed bowl
        # and vertical stem before accepting an ambiguous first letter.
        x = qx - 51 * scale
        area = (x - 52 * scale, y - 6 * scale, x + 2 * scale, y + 6 * scale)
        line = image.crop(area).point(lambda p: 255 if p > threshold else 0)
        if not line.getbbox():
            continue
        left = line.getbbox()[0]
        glyph = line.crop((left, 0, left + 5 * scale, line.height))
        top = glyph.getbbox()[1]
        if top + 7 * scale > glyph.height:
            continue

        def ink(col, row):
            return bool(glyph.getpixel((col * scale + scale // 2, top + row * scale + scale // 2)))

        stem = all(ink(0, row) for row in range(7))
        bowl = any(all(ink(col, row) for col in range(4) for row in (0, bottom))
                   and all(ink(4, row) and not ink(2, row) for row in range(1, bottom))
                   for bottom in (2, 3, 4))
        if stem and bowl and not any(ink(col, 6) for col in range(1, 5)):
            return True
    return False


def caption_digests(ui):
    # Only the widths and digests of the two fixed captions leave the guest.
    result = ui.shell(r"""
    set -euo pipefail
    cd "$HOME/SheepQA/sheep"
    jar=libraries/com/mojang/minecraft/1.20.1/minecraft-1.20.1-client.jar
    test -f ../.guest-only && test -f "$jar" && test ! -L "$jar" || exit 71
    captions=$(/usr/bin/unzip -p "$jar" assets/minecraft/textures/font/ascii.png | /usr/bin/osascript -l JavaScript -e '
        ObjC.import("AppKit");
        const input = $.NSFileHandle.fileHandleWithStandardInput.readDataToEndOfFile;
        const atlas = $.NSBitmapImageRep.imageRepWithData(input);
        if (Number(atlas.pixelsWide) !== 128 || Number(atlas.pixelsHigh) !== 128) throw Error("Unexpected font size");
        function render(label) {
            const lines = Array(8).fill("");
            for (const c of label) {
                const ch = c.charCodeAt(0);
                const left = 8 * (ch % 16);
                const top = 8 * Math.floor(ch / 16);
                let advance = c === " " ? 4 : 0;
                const rows = [];
                for (let y = 0; y < 8; y++) {
                    let row = "";
                    for (let x = 0; x < 8; x++) {
                        const lit = c !== " " && atlas.colorAtXY(left + x, top + y).alphaComponent > 0;
                        if (lit) advance = Math.max(advance, x + 2);
                        row += lit ? "1" : "0";
                    }
                    rows.push(row + "0");
                }
                if (!advance) throw Error("Missing character");
                for (let y = 0; y < 8; y++) lines[y] += rows[y].slice(0, advance);
            }
            return lines.map(row => row.slice(0, -1)).join("");
        }
        render("Play Demo World") + ":" + render("Quit Game");
    ')
    for pixels in "${captions%:*}" "${captions#*:}"; do
        [[ "$pixels" =~ ^[01]+$ ]] || exit 72
        printf '%d ' "$(( ${#pixels} / 8 ))"
        printf '%s' "$pixels" | /usr/bin/shasum -a 256 | cut -d' ' -f1
    done
    """)
    demo_width, demo, quit_width, quit_game = result.split()
    if not (40 <= int(demo_width) <= 120 and 24 <= int(quit_width) <= 72 and len(demo) == len(quit_game) == 64):
        raise ValueError("Invalid demo caption reference")
    return (int(demo_width), demo), (int(quit_width), quit_game)


def matches_caption(image, center, scale, reference):
    import hashlib

    width, digest = reference
    x, y = center
    left, top = x - (width // 2 + 9) * scale, y - 9 * scale
    stride = (width + 18) * scale
    line = image.crop((left, top, left + stride, top + 18 * scale))
    # Sample the complete eight-row label at GUI resolution. Try each
    # possible pixel alignment around the center reported by Vision.
    for cutoff in (219, 188, 240):
        bits = line.point(lambda p: 49 if p > cutoff else 48).tobytes()
        for dy in range(10 * scale + 1):
            rows = [bits[row * stride:(row + 1) * stride] for row in range(dy, dy + 8 * scale, scale)]
            for dx in range(18 * scale + 1):
                label = b"".join(row[dx:dx + width * scale:scale] for row in rows)
                if hashlib.sha256(label).hexdigest() == digest:
                    return True
    return False


def verify_demo_menu(ui):
    from io import BytesIO
    from PIL import Image

    anchor = ui.wait("Quit Game", timeout=180, exact=True)
    saw_reset = False
    reference = None
    found_anchor = in_bounds = False
    for attempt in range(3):
        words = ui.words()
        anchor = next(((x, y) for label, x, y in words if demo_menu_label(label) == "quitgame"), anchor)
        qx, qy = anchor
        image = Image.open(BytesIO(ui.frame)).convert("L")
        if has_demo_button(image, words, anchor):
            print("Demo action identified in the full frame", flush=True)
            return
        if any(demo_menu_label(label) == "singleplayer" and y < qy for label, _, y in words):
            raise AssertionError("The client started in normal mode instead of demo mode")
        # Measure GUI scale from Options and Quit Game. When Options is
        # unreadable, check each scale that fits inside the guest frame.
        scales = set(range(1, 1 + min(image.width // 320, image.height // 240)))
        measured = [round((qx - x) / 102) for label, x, y in words
                    if demo_menu_label(label) == "options" and x < qx and abs(y - qy) < 14]
        scales.update(s for s in measured if 1 <= s <= 12)
        if not attempt:
            try:
                reference = caption_digests(ui)
            except (subprocess.SubprocessError, ValueError):
                print("Client font reference unavailable, checking enlarged labels", flush=True)
        for scale in sorted(scales, key=lambda s: (s not in measured, -s)):
            x, y = qx - 51 * scale, qy - 84 * scale
            if reference:
                demo, quit_game = reference
                found_anchor |= matches_caption(image, anchor, scale, quit_game)
                if matches_caption(image, (x, y), scale, demo):
                    print("Verified all demo caption pixels against the guest client font", flush=True)
                    return
            left, top = max(0, x - 77 * scale), max(0, y - 9 * scale)
            right, bottom = min(image.width, x + 77 * scale), min(image.height, y + 9 * scale)
            if left >= right or top >= bottom:
                continue
            in_bounds = True
            region = (left, top, right, bottom)
            original = ui.frame
            try:
                for style, cutoff in (("light", 219), ("normal", 170), ("inverted", 205)):
                    if style == "inverted":
                        buf = BytesIO()
                        image.point(lambda p: 0 if p > cutoff else 255).save(buf, "PNG")
                        ui.frame = buf.getvalue()
                    labels = list(ui.enlarged_words(region, light_text=style == "light"))
                    # This crop contains just the single button. Vision may
                    # return Play, Demo and World as separate observations.
                    parts = sorted((u, word) for word, u, v in labels if abs(v - y) <= 4 * scale)
                    if len(parts) > 1:
                        labels.append((" ".join(word for _, word in parts), x, y))
                    if has_demo_button(image, labels, anchor, cutoff):
                        print("Demo action identified in the enlarged caption", flush=True)
                        return
            finally:
                ui.frame = original
        saw_reset |= any(demo_menu_label(label) == "resetdemoworld" for label, _, _ in words)
        time.sleep(.3)
    print(f"Demo caption check. Font available {bool(reference)}, exit caption matched {found_anchor}, "
          f"crop in bounds {in_bounds}, scale measured {bool(measured)}", flush=True)
    if saw_reset:
        raise AssertionError("Reset Demo World was visible but Play Demo World could not be confirmed")
    raise AssertionError("Play Demo World was not visible above Quit Game in the live client")


def offline(ui, app, *, demo=False):
    if not demo:
        missing_metadata(ui, app)
        missing_libraries(ui, app)
    mode = "demo" if demo else "offline"
    name = "qa" + uuid.uuid4().hex[:12]
    with preserve_workspace(ui, app) as base:
        base += 'log=WoolSource/.minecraft/logs/latest.log\n'
        # Offline launch checks installed dependencies without resolving new
        # ones. Mirror the component list of a prepared vanilla installation.
        ui.shell(base + r'''
            test ! -e "$log" && test ! -L "$log" || exit 1
            test -s ../meta/net.minecraft/1.20.1.json && test -s ../meta/org.lwjgl3/3.3.1.json || exit 67
            cat > WoolSource/mmc-pack.json <<'JSON'
{"formatVersion":1,"components":[
    {"uid":"org.lwjgl3","version":"3.3.1","dependencyOnly":true},
    {"uid":"net.minecraft","version":"1.20.1","important":true}
]}
JSON
            printf 'OverrideConsole=true\nShowConsole=false\nShowConsoleOnError=false\n' >> WoolSource/instance.cfg
        ''')
        pin = None
        if demo:
            pin = str(uuid.uuid4())
            ui.shell(base + f"""
                printf '\\nUseAccountForInstance=true\\nInstanceAccountId={pin}\\n' >> WoolSource/instance.cfg
                sed -i '' 's/1.20.1/1.2.5/g' WoolSource/mmc-pack.json
                if test -f "$settings" && plutil -extract instance_sidebar_components json -o - "$settings" >/dev/null 2>&1; then
                    plutil -remove instance_sidebar_components "$settings"
                fi
            """)
            ax = select_instance(ui, app)
            enable_sidebar_actions(ax, "launch-demo")
            ax.get_by_id("sidebar-launch-demo").expect_absent()
            open_menu(ui, ax)
            ax.within("pane/0/instance-context-menu").get_by_role("AXMenuItem", name="Launch Demo").expect_absent()
            ui.key("esc")
            ui.key("meta-alt-o")
            ax.get_by_id("launch-demo-dialog").expect_absent()
            ui.stop(app, menu=False)
            print("Demo unavailable for 1.2.5", flush=True)
            for version in ("24w33a", "1.20-pre1"):
                guest_check(ui, base + f"""
                    test ! -e "$log"
                    plutil -replace components.1.version -string '{version}' WoolSource/mmc-pack.json
                    plutil -convert json WoolSource/mmc-pack.json
                    cp WoolSource/mmc-pack.json WoolSource/before-demo
                """, f"Could not prepare the {version} demo eligibility check")
                ax = select_instance(ui, app)
                button(ax, "sidebar-launch-demo", "Launch Demo").click()
                scope = dialog(ax, "launch-demo-dialog", "Launch Demo")
                button(scope, "launch-demo-cancel", "Cancel").click()
                ax.get_by_id("launch-demo-dialog").expect_absent()
                ui.key("meta-alt-o")
                scope = dialog(ax, "launch-demo-dialog", "Launch Demo")
                button(scope, "launch-demo-cancel", "Cancel").click()
                ax.get_by_id("launch-demo-dialog").expect_absent()
                ui.stop(app, menu=False)
                guest_check(ui, base + """
                    test ! -e "$log"
                    cmp -s WoolSource/mmc-pack.json WoolSource/before-demo
                """, f"Cancelling the {version} demo prompt changed its profile or started Minecraft")
                print("Demo sidebar and shortcut available for", version, flush=True)
            ui.shell(base + """
                plutil -replace components.1.version -string 1.20.1 WoolSource/mmc-pack.json
                plutil -convert json WoolSource/mmc-pack.json
            """)
        else:
            ui.shell(base + r"""
                cd WoolSource
                mkdir patches
                plutil -insert components.2 -json '{"uid":"qa.cache-check","version":"1"}' mmc-pack.json
                plutil -convert json mmc-pack.json
                cat > patches/qa.cache-check.json <<'JSON'
{"formatVersion":1,"uid":"qa.cache-check","name":"QA cache check","version":"1",
 "mavenFiles":[{"name":"qa:download-only:1","MMC-hint":"local","MMC-filename":"qa-unused.jar"}]}
JSON
                cp patches/qa.cache-check.json before
                test ! -e libraries/qa-unused.jar
            """)
        ax = select_instance(ui, app)
        scope, field = demo_dialog(ui, ax) if demo else offline_dialog(ax)
        if demo:
            # A short name requires the override all the way into Minecraft.
            name = "Q7"
            field.fill(name)
            scope.get_by_id("launch-demo-submit").wait_until_actionable()
            scope.get_by_id("launch-demo-invalid-name").expect_absent()
            allow_invalid(scope, mode).click()
        else:
            field.fill(name)
        game.mark_launch(ui, base)
        button(scope, f"launch-{mode}-submit", "Launch Demo" if demo else "Launch Offline").click()
        field.expect_absent()
        ax.get_by_id("cancel-launch", name="Cancel Launch").wait_until_actionable(30)
        ax.get_by_id("restart-launch", name="Restart Launch").expect_disabled()
        game.wait_for(ui, base, r'''grep -q 'Setting user: ' "$log" &&
            /usr/sbin/lsof -a -c java -t "$log" 2>/dev/null | grep -q .''',
                      "No fresh Minecraft client startup", 360, starting=True)
        # Check the real client identity inside Tart. Singleplayer is
        # replaced by Play Demo World on the demo title screen.
        if ui.shell(base + f'''if grep -q 'Setting user: {name}$' "$log"; then echo matched; fi''') != "matched":
            raise AssertionError("Minecraft did not use the temporary player name")
        print(f"Live {mode} client reported the temporary player", flush=True)
        if demo:
            verify_demo_menu(ui)
            print("Verified Play Demo World in the live client", flush=True)
        else:
            game.wait_title(ui)
        ui.shell(base + r'''
            set -C
            /usr/sbin/lsof -a -c java -t "$log" > "WoolSource/owner-$tag"
            test "$(wc -l < "WoolSource/owner-$tag")" -eq 1
        ''')
        button(ax, "toggle-instance-sidebar", "Show Instance Sidebar").click()
        stop = button(ax, "sidebar-stop", "Stop Game")
        ax.get_by_id("sidebar-launch-offline").expect_absent()
        ax.get_by_id("sidebar-launch-demo").expect_absent()
        ax.get_by_id("sidebar-restart").expect_absent()
        print("Offline launch and restart hidden in active game sidebar", flush=True)
        stop.click()
        ax.get_by_id("stop-game-dialog").wait_until_visible()
        ax.within("stop-game-dialog").get_by_id("stop-game-confirm").click()
        game.wait_for(ui, base, r'''! /usr/sbin/lsof -a -c java -t "$log" >/dev/null 2>&1 &&
            ! kill -0 "$(head -1 "WoolSource/owner-$tag")" 2>/dev/null''', "Offline client failed to stop", 60)
        ax.get_by_id("instance/WoolSource").wait_until_visible(30)
        ax.get_by_id("sidebar-stop").expect_absent()
        ax.get_by_id("instance/WoolSource").click()
        button(ax, f"sidebar-launch-{mode}").click()
        reopened = dialog(ax, f"launch-{mode}-dialog", "Launch Demo" if demo else "Launch Offline")
        allow_invalid(reopened, mode)
        reopened.get_by_id(f"launch-{mode}-name").run("value", value="")
        reopened.get_by_id(f"launch-{mode}-invalid-name").expect_absent()
        reopened.get_by_id(f"launch-{mode}-submit").expect_disabled()
        ui.key("esc")
        ui.stop(app, menu=False)
        check_saved(ui, base, name, pin)
        if not demo:
            ui.shell(base + r"""
                cd WoolSource
                cmp -s patches/qa.cache-check.json before
                plutil -extract components json -o - mmc-pack.json | grep -Fq '"qa.cache-check"'
                test ! -e libraries/qa-unused.jar && test ! -L libraries/qa-unused.jar || exit 68
            """)
        print("Temporary player identity verified in the running client and absent from settings", flush=True)


@contextmanager
def recovery_fixture(ui, app, action):
    from ..modpacks.archives import single_pane

    mode = "shortcut" if action in ("refresh", "profile") else "shortcut_game"
    with single_pane(ui, app), fixture(ui, app, mode) as base:
        start = base + f"export QA_RECOVERY={action}\n" + r'''
            umask 077
            export QA_TAG="$tag"
            printf 'OverrideConsole=true\nShowConsole=false\nShowConsoleOnError=false\n' >> WoolSource/instance.cfg
            exec /bin/bash "$HOME/SheepQA/runtime/guest.sh" sheep
        '''
        ui.app = app
        ui.process = subprocess.Popen([*ui.remote, start], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        ax = ui.ax(app)
        yield ax, base


def check_device_prompt(ax):
    # The QA engine supplies a synthetic challenge. Inspect the public
    # controls only. Never read the code or activate the clipboard action.
    button(ax, "copy-code", "Copy Code")
    image = ax.get_by_id("sign-in-qr", name="Microsoft sign-in QR code")
    image.run("visible", role="AXImage")
    _, _, width, height = image.frame()
    if width != height or width < 1:
        raise AssertionError("Expected a square sign-in QR image")
    ax.get_by_id("sign-in-qr-instruction", name="Scan this QR and enter the code.").run(
        "visible", role="AXStaticText")
    ax.get_by_id("retry-sign-in").expect_absent()


def check_device_prompt_closed(ax):
    for key in ("copy-code", "sign-in-qr", "sign-in-qr-instruction"):
        ax.get_by_id(key).expect_absent()


def recovery(ui, app, action):
    if action == "signIn":
        recovery(ui, app, "empty")
    if action not in ("empty", "signIn", "reauthenticate"):
        raise ValueError("Unknown account recovery action")
    with recovery_fixture(ui, app, action) as (ax, base):
        ax.get_by_id("instance/WoolSource").click(45)
        for accept in (False, True):
            button(ax, "sidebar-launch", "Launch").click()
            title, label = ("Sign in again", "Reauthenticate") if action == "reauthenticate" else ("Microsoft sign-in required", "Sign In")
            reason = ("No signed-in account is available to play Minecraft: Java Edition."
                      if action == "empty" else "Synthetic launch account failure")
            scope = dialog(ax, "launch-recovery-dialog", f"{title}: {reason}")
            submit = button(scope, "launch-recovery-submit", label)
            if accept:
                submit.click()
                if action == "reauthenticate":
                    button(ax, "retry-sign-in", "Try Again").click()
                    check_device_prompt(ax)
                    browser = ax.get_by_id("sign-in-browser", name="Sign In with Microsoft in Browser")
                    browser.wait_until_actionable().click()
                    device = button(ax, "sign-in", "Sign In with Code")
                    check_device_prompt_closed(ax)
                    device.click()
                check_device_prompt(ax)
                button(ax, "cancel-login", "Cancel").click()
                ax.get_by_id("cancel-login").expect_absent()
                check_device_prompt_closed(ax)
                ui.shell(base + r"""
                    for i in {1..50}; do
                        if test -d "WoolSource/cancelled-$tag"; then exit 0; fi
                        sleep .1
                    done
                    exit 66
                """)
            else:
                button(scope, "launch-recovery-cancel", "Cancel").click()
                ax.get_by_id("launch-recovery-dialog").expect_absent()
        ui.stop(app, menu=False)
        ui.shell(base + 'test ! -e WoolSource/.minecraft/logs/latest.log')


def profile_setup(ui, app):
    """Exercise the name popup against a synthetic account with no profile."""
    with recovery_fixture(ui, app, "profile") as (ax, base):
        ax.get_by_id("account-manager").click(45)
        ax.within("account-manager/menu").get_by_id("account-manager/manage", name="Manage Accounts").click()
        for cancel in (True, False):
            button(ax, "add-account", "Add Account").wait_until_actionable().click()
            ax.get_by_id("profile-setup", name="Choose Minecraft name").wait_until_visible()
            print("Profile popup opened, checking dismissal of sign-in window", flush=True)
            ax.get_by_id("sign-in-heading").expect_absent()
            name = ax.get_by_id("profile-setup-name", name="Minecraft name")
            confirm = ax.get_by_id("profile-setup-confirm", name="OK")
            confirm.expect_disabled()
            for value, message in (
                ("ab", "Use 3–16 letters, numbers or underscores."),
                ("WoolTaken", "This Minecraft name is already taken."),
                ("WoolDenied", "This Minecraft name is not allowed."),
            ):
                name.fill(value)
                ax.get_by_id("profile-setup-status", name=message).wait_until_visible()
                confirm.expect_disabled()
            name.fill("WoolNew")
            confirm.wait_until_actionable()
            if cancel:
                print("Cancelling profile setup", flush=True)
                button(ax, "profile-setup-cancel", "Cancel").click()
                ax.get_by_id("account-profile/0").expect_absent()
            else:
                confirm.click()
                ax.get_by_id("account-profile/0", name="Signed In, Default Account").wait_until_visible()
            print("Checking that profile setup closed", flush=True)
            ax.get_by_id("profile-setup").expect_absent()
            ax.get_by_id("accounts-error").expect_absent()
            ax.get_by_id("accounts-status").expect_absent()
        print("Closing Accounts to check profile persistence", flush=True)
        ui.key("alt-w")
        ax.get_by_id("account-profile/0").expect_absent()
        ax.get_by_id("account-manager").click()
        ax.within("account-manager/menu").get_by_id("account-manager/manage", name="Manage Accounts").click()
        ax.get_by_id("account-profile/0", name="Signed In, Default Account").wait_until_visible()
        ui.stop(app, menu=False)
        ui.shell(base + 'test -d "WoolSource/profile-created-$tag" && test -d "WoolSource/profile-cancelled-$tag"')


def refresh_recovery(ui, app):
    """Drive the real account window against two synthetic account snapshots."""
    with recovery_fixture(ui, app, "refresh") as (ax, base):
        ax.get_by_id("account-manager").click(45)
        ax.within("account-manager/menu").get_by_id("account-manager/manage", name="Manage Accounts").click()
        default = ax.get_by_id("account-profile/0", name="Signed In, Default Account")
        default.wait_until_visible()
        secondary = button(ax, "account-profile/1", "WoolSecondary")
        secondary.click()

        def verify_secondary():
            # AXSelected isn't exposed on buttons. With two eligible profiles,
            # Set Default is enabled only while viewing the non-default one.
            default.wait_until_visible()
            ax.get_by_id("account-profile/2").expect_absent()
            ax.get_by_id("account-options", name="Account Options").click()
            option = ax.get_by_id("account-options-menu/set-default", name="Set Default")
            option.wait_until_actionable()
            ui.key("esc")
            option.expect_absent()

        verify_secondary()
        refresh = button(ax, "refresh-account", "Refresh Account")
        position = refresh.frame()
        grid = ax.get_by_id("appearance-grid").wait_until_visible()
        grid_position = grid.frame()

        def state(message):
            status = ax.get_by_id("account-recovery-status", name=message).wait_until_visible()
            if "id" not in status.inspect() or refresh.frame() != position:
                raise AssertionError("Missing recovery status or shifted refresh control")
            if grid.frame() != grid_position:
                raise AssertionError("Account recovery shifted the wardrobe")
            default.wait_until_visible()

        refresh.click()
        ax.get_by_id("accounts-status").expect_absent()
        refresh.expect_disabled()
        button(ax, "cancel-account-refresh", "Cancel Refresh").click()
        ax.get_by_id("accounts-status").expect_absent()
        ax.get_by_id("cancel-account-refresh").expect_absent()
        refresh.wait_until_actionable().click()

        for message, sign_in in (
            ("Check your connection and try again.", False),
            ("Account refresh timed out.", False),
            ("Could not refresh this account.", True),
        ):
            state(message)
            ax.get_by_id("accounts-error", name="Synthetic refresh failure").wait_until_visible()
            button(ax, "accounts-notification/close", "Close").click()
            ax.get_by_id("accounts-error").expect_absent()
            if sign_in:
                button(ax, "reauthenticate", "Sign In Again")
            else:
                ax.get_by_id("reauthenticate").expect_absent()
            button(ax, "retry-account-refresh", "Retry").click()
        ax.get_by_id("account-recovery-status").expect_absent()
        ax.get_by_id("accounts-status").expect_absent()
        refresh.wait_until_actionable().click()

        state("Your Microsoft sign-in has expired.")
        ax.get_by_id("accounts-error", name="Synthetic refresh failure").wait_until_visible()
        button(ax, "accounts-notification/close", "Close").click()
        ax.get_by_id("accounts-error").expect_absent()
        refresh.expect_disabled()
        ax.get_by_id("retry-account-refresh").expect_absent()
        button(ax, "reauthenticate", "Sign In Again").click()
        ax.get_by_id("sign-in-heading", name="Sign In Again").wait_until_visible()
        ax.get_by_id("sign-in-error", name="Synthetic sign-in failure").wait_until_visible()
        check_device_prompt_closed(ax)
        button(ax, "retry-sign-in", "Try Again").click()
        check_device_prompt(ax)
        button(ax, "cancel-login", "Cancel").click()
        state("Your Microsoft sign-in has expired.")
        check_device_prompt_closed(ax)
        button(ax, "reauthenticate", "Sign In Again").click()
        ax.get_by_id("accounts-status").expect_absent()
        refresh.wait_until_actionable()
        verify_secondary()
        ax.get_by_id("account-recovery-status").expect_absent()
        ui.stop(app, menu=False)
        ui.shell(base + 'test -d "WoolSource/recovered-$tag" && test ! -e WoolSource/.minecraft/logs/latest.log')
