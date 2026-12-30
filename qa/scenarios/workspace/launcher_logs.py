# SPDX-License-Identifier: GPL-3.0-only
"""Exercise Settings log controls without exporting any guest log contents."""
from contextlib import contextmanager
import time
import uuid

from ..instance_content.online_resource_common import confirm_prompt
from ..instance_content.world_refresh import guest_check, set_filter
from ..launcher_settings import open_settings
from ..modpacks.archives import checked

ACTIVE = "SheepLauncher-0.log"


@contextmanager
def logs(ui, app, *, host=None):
    tag = "qa-" + uuid.uuid4().hex[:12]
    name = tag + ".log"
    # Compare only the file identity from the preceding signed launch.
    prior = ui.shell(f'stat -f %i "$HOME/SheepQA/sheep/logs/{ACTIVE}"')
    if not prior.isdecimal():
        raise AssertionError("Expected a current log after signed-in preflight")
    if host is None:
        ui.launch(app)
        ax = ui.ax(app)
    else:
        from ..instance_content.screenshot_upload import launch_mock
        ax = launch_mock(ui, app, host)
    ax.get_by_id("instance/Seed").wait_until_visible(45)
    base = f"""
        set -eu
        cd "$HOME/SheepQA/sheep"
        test -f ../.guest-only && test -d logs && test ! -L logs || exit 60
        cd logs
        item={name}
        active={ACTIVE}
        test -f "$active" && test ! -L "$active" || exit 61
        test "$(stat -f %i SheepLauncher-1.log)" = {prior} || exit 63
    """
    guest_check(ui, base + """
        set -C
        test ! -e "$item" && test ! -L "$item" || exit 62
        printf 'Initial synthetic marker\\n' > "$item"
    """, "Could not prepare the tagged launcher archive")
    try:
        open_settings(ui, ax)
        row = ax.get_by_id("preferences-navigation/Launcher Logs", name="Launcher Logs")
        row.wait_until_actionable()
        if row.frame()[1] <= ax.get_by_id("preferences-navigation/Proxy").frame()[1]:
            raise AssertionError("Launcher Logs should follow Proxy in the sidebar")
        search = ax.get_by_id("launcher-settings-search")
        search.fill("Launcher Logs")
        ax.get_by_id("preferences-navigation/Proxy").expect_absent()
        row.wait_until_actionable()
        search.fill("")
        row.click()
        ax.get_by_id("launcher-settings-page", name="Launcher Logs").wait_until_visible()
        ax.get_by_role("AXButton", name=f"View {name}").wait_until_visible()
        yield ax, base, name
    finally:
        guest_check(ui, base + """
            for file in "$item" "$item.parked"; do
                if test -f "$file" && test ! -L "$file"; then
                    rm -- "$file"
                fi
            done
        """, "Could not clean the tagged log fixture")
        if ui.process and ui.process.poll() is None:
            ui.stop(app, menu=False)


def check_log_copy(ui, base):
    guest_check(ui, base + r"""
        grep -Fq '(Session ID is WoolFixture)' "$item" || exit 74
        /usr/bin/pbpaste | cmp -s - <(sed 's/(Session ID is WoolFixture)/(Session ID is <SESSION_TOKEN>)/g' "$item")
    """, "Copy Log must mask the synthetic session and leave the archive intact")


def exercise(ui, app):
    with logs(ui, app) as (ax, base, name):
        current = ax.get_by_role("AXButton", name=f"View {ACTIVE}")
        archived = ax.get_by_role("AXButton", name=f"View {name}")
        selected = ax.get_by_role("AXCheckBox", name=f"Select {name}")
        delete = ax.get_by_id("archived-logs-delete-selected", name="Delete Selected")
        query = ax.get_by_id("instance-content-filter", name="Filter items")
        current.wait_until_actionable()
        ax.get_by_role("AXButton", name=f"Delete {ACTIVE}").expect_disabled()
        ax.get_by_role("AXCheckBox", name=f"Select {ACTIVE}").expect_disabled()
        delete.expect_disabled()
        set_filter(ui, query, "", ACTIVE)
        archived.expect_absent()
        ax.get_by_id("logs-select-all").expect_disabled()
        delete.expect_disabled()
        set_filter(ui, query, ACTIVE, name)
        current.expect_absent()
        selected.click()
        selected.expect_checked()
        delete.wait_until_actionable()
        selected.click()
        delete.expect_disabled()
        set_filter(ui, query, name, "")
        print("Verified launcher table query, selection and protected active log.", flush=True)
        reload = ax.get_by_id("archived-log-reload", name="Reload")
        follow = ax.get_by_id("console-follow", name="Pause")
        back = ax.get_by_id("history-back", name="Back")
        previous = ax.get_by_role("AXCheckBox", name="Select SheepLauncher-1.log")
        previous.click()
        previous.expect_checked()
        previous.click()
        delete.expect_disabled()
        ax.get_by_role("AXButton", name="View SheepLauncher-1.log").click()
        reload.wait_until_actionable()
        ax.get_by_id("archived-log-error").expect_absent()
        back.click()
        print("Rotation preserved the previous file identity and its viewer opened.", flush=True)
        current.click()
        reload.wait_until_actionable().click()
        reload.wait_until_actionable()
        follow.expect_checked()
        follow.click()
        time.sleep(2.3)
        follow.click()
        follow.expect_checked()
        back.click()
        archived.click()
        reload.wait_until_actionable()
        search = ax.get_by_id("archived-log-filter", name="Find in console")
        find = ax.get_by_id("console-next")
        search.fill("synthetic revision")
        find.click()
        ax.get_by_id("console-search-status", name="No matching log lines.").wait_until_visible()
        guest_check(ui, base + """printf 'New synthetic revision\\n' >> "$item" """,
                    "Could not update the synthetic archive")
        reload.click()
        reload.wait_until_actionable()
        find.click()
        match = ax.get_by_id("console-search-status", name="Match 1 of 1")
        match.wait_until_visible()
        guest_check(ui, base + 'mv "$item" "$item.parked"', "Could not park the synthetic archive")
        reload.click()
        error = ax.get_by_id("archived-log-error")
        error.wait_until_visible()
        guest_check(ui, base + 'mv "$item.parked" "$item"', "Could not recover the synthetic archive")
        reload.click()
        error.expect_absent()
        reload.wait_until_actionable()
        search.run("value", value="synthetic revision")
        follow.expect_checked()
        follow.click()
        guest_check(ui, base + """printf 'New follow marker (Session ID is WoolFixture)\\n' >> "$item" """,
                    "Could not extend the synthetic archive")
        time.sleep(3)
        follow.click()
        follow.expect_checked()
        search.fill("follow marker")
        find.click()
        match.wait_until_visible()
        ax.get_by_id("archived-log-bottom", name="Bottom").click()
        ax.get_by_id("console-copy", name="Copy Log").click()
        check_log_copy(ui, base)
        print("Verified reload, missing-file recovery, follow, find and full log copy.", flush=True)
        ax.get_by_id("archived-log-upload", name="Upload Log").click()
        confirm = ax.get_by_id("instance-upload-confirm")
        confirm.wait_until_visible()
        ax.get_by_id("instance-upload-cancel", name="Cancel").click()
        confirm.expect_absent()
        back.click()
        archived.wait_until_actionable()
        ax.get_by_role("AXButton", name=f"Delete {name}").click()
        confirm_prompt(ui, ax, "Cancel")
        check_log_copy(ui, base)
        selected.click()
        selected.expect_checked()
        delete.click()
        confirm_prompt(ui, ax, "Move to Trash")
        archived.expect_absent(15)
        current.wait_until_actionable()
        guest_check(ui, base + 'test ! -e "$item"', "The selected synthetic archive remained on disk")
        print("Upload cancelled, delete cancelled, then only the tagged archive removed.", flush=True)


def upload(ui, app):
    from ..instance_content.screenshot_upload import confirm, mock_upload

    with mock_upload(ui, app, "launcher_log_upload") as (mock, host), logs(ui, app, host=host) as (ax, base, name):
        guest_check(ui, base + r"""
            printf 'Synthetic sky marker\n/%s/SyntheticPrivateName/fixture\n' Users > "$item"
        """, "Could not populate the synthetic launcher archive")
        ax.get_by_role("AXButton", name=f"View {name}").click()
        ax.get_by_id("archived-log-filter").fill("Synthetic sky marker")
        ax.get_by_id("console-next").click()
        ax.get_by_id("console-search-status", name="Match 1 of 1").wait_until_visible()
        action = ax.get_by_id("archived-log-upload", name="Upload Log")
        submit = ax.get_by_id("instance-upload-submit", name="Upload")
        title = f"Upload the archived log to {host}?"

        def approve():
            confirm(ax, title)
            submit.wait_until_actionable()
            confirm(ax, title)
            submit.click()

        action.click()
        confirm(ax, title)
        ax.get_by_id("instance-upload-cancel", name="Cancel").click()
        ax.get_by_id("instance-upload-confirm").expect_absent()
        guest_check(ui, mock + "test ! -e upload-count", "Cancelling a launcher log sent a request")
        action.click()
        confirm(ax, title)
        guest_check(ui, base + r"""printf 'Synthetic edit\n' >> "$item" """, "Could not edit the test log")
        approve()
        ax.get_by_id("instance-upload-result",
                     name="The launcher log changed. Reload it before uploading.").wait_until_visible()
        guest_check(ui, mock + "test ! -e upload-count", "The changed launcher archive reached the mock")
        ax.get_by_id("archived-log-reload", name="Reload").click()
        ax.get_by_id("archived-log-filter").fill("Synthetic edit")
        ax.get_by_id("console-next").click()
        ax.get_by_id("console-search-status", name="Match 1 of 1").wait_until_visible()
        action.click()
        approve()
        ax.get_by_id("instance-upload-result", name="Upload finished. Copied hosted links.").wait_until_visible(20)
        guest_check(ui, mock + f"""
            test "$(cat upload-count)" = paste
            test "$(/usr/bin/pbpaste)" = http://{host}/hosted-paste
        """, "Expected one anonymized launcher archive and the loopback link on the clipboard")
        guest_check(ui, base + r"""
            printf 'Synthetic sky marker\n/%s/SyntheticPrivateName/fixture\nSynthetic edit\n' Users | cmp -s - "$item"
        """, "Uploading changed the synthetic launcher archive")
        print("Launcher archive cancellation, stale preview rejection, redaction and clipboard verified.", flush=True)


def folder(ui, app):
    with logs(ui, app) as (ax, base, name):
        ax.get_by_id("archived-logs-folder", name="Open Folder").click()
        finder = """osascript -l JavaScript -e 'ObjC.import("AppKit");
            ObjC.unwrap($.NSWorkspace.sharedWorkspace.frontmostApplication.bundleIdentifier)
                === "com.apple.finder" ? "finder" : "other"'"""
        deadline = time.monotonic() + 12
        while ui.shell(finder) != "finder":
            if time.monotonic() >= deadline:
                raise AssertionError("Open Folder did not activate Finder")
            time.sleep(.3)
        time.sleep(.6)
        # Select only the tagged file. Compare the full path entirely inside the guest.
        ui.type(name[:-4])
        ui.key("meta-alt-c")
        guest_check(ui, base + 'test "$(pbpaste)" = "$PWD/$item"', "Finder did not select the tagged archive")
        if ui.shell(finder) == "finder":
            ui.command_key("w")
        print("Finder selected the tagged synthetic file in the launcher log directory.", flush=True)


def severity_pixels(ui):
    from io import BytesIO
    from PIL import Image

    # The marker's center anchors the first line. Measure the following line by
    # its actual foreground ink; Vision sometimes merges adjacent console rows.
    x, y = ui.wait("Amber beacon", timeout=10)
    with Image.open(BytesIO(ui.frame)) as frame:
        sample = frame.convert("RGB").crop((x - 65, y - 6, x + 65, y + 60))
    warning = sum(r > g + 20 and g > b + 18 for r, g, b in sample.crop((0, 0, 130, 13)).getdata())
    rows = [row for row in range(18, sample.height) for col in range(sample.width)
            if error_ink(sample.getpixel((col, row)))]
    if warning < 10 or len(rows) < 20:
        raise AssertionError(f"Missing timestamp severity ink (warning {warning}, error {len(rows)})")
    print("Measured distinct warning and error ink on synthetic timestamped lines.", flush=True)
    return x, y - 6 + rows[len(rows) // 2]


def error_ink(pixel):
    red, green, blue = pixel
    return red > green + 20 and blue >= green - 12


def drag_marker(ui, x, y):
    from io import BytesIO
    from PIL import Image, ImageChops

    # Guest VNC and in-memory captures use the same framebuffer pixels.
    region = (x - 40, y - 6, x + 40, y + 7)
    with Image.open(BytesIO(ui.frame)) as raw:
        before = raw.convert("RGB").crop(region)
    ui.screen.mouseMove(x - 38, y)
    time.sleep(.2)
    ui.screen.mouseDown(1)
    try:
        for offset in range(-34, 42, 4):
            ui.screen.mouseMove(x + offset, y)
            time.sleep(.025)
    finally:
        ui.screen.mouseUp(1)
    time.sleep(.35)
    ui.words()
    with Image.open(BytesIO(ui.frame)) as raw:
        after = raw.convert("RGB").crop(region)
    difference = ImageChops.difference(before, after)
    if sum(max(pixel) > 18 for pixel in difference.getdata()) < 150:
        raise AssertionError("No visible selection highlight over the dragged console text")


def keyboard_copy(ui, base, point):
    drag_marker(ui, *point)
    ui.key("alt-c")  # Tart maps VNC Alt to macOS Command.
    guest_check(ui, base + """
        part=$(pbpaste)
        test -n "$part" && test "${#part}" -lt 30 || exit 80
        case "1.200 Critical: Crimson beacon" in *"$part"*) ;; *) exit 81;; esac
    """, "Drag did not copy a proper substring of the synthetic line")
    ui.key("alt-a")
    ui.key("alt-c")
    guest_check(ui, base + 'test "$(pbpaste)" = "$(cat "$item")"', "Select All did not copy the whole test file")
    print("Visible drag highlight, partial copy and full keyboard copy verified.", flush=True)


def verify_view(ui, ax, base, name, enabled, lines):
    ax.get_by_role("AXButton", name=f"View {name}").click()
    pane = ax.get_by_name("Console output")
    inline = ax.get_by_id("archived-log-reload")
    if enabled:
        pane.wait_until_visible()
        if "id" not in pane.inspect():
            raise AssertionError("Console pane lacks an AX identifier")
        inline.expect_absent()
        ax.get_by_id("pane-drag-handle/1", name=f"Focus {name}").wait_until_visible()
        copy = ax.get_by_role("AXButton", name="Copy Log")
        if "id" not in copy.inspect():
            raise AssertionError("Copy Log must expose a pane-specific accessibility identifier")
        follow = ax.get_by_role("AXCheckBox", name="Follow")
        follow.expect_checked()
        empty = "No console output available."
        try:
            ui.wait(empty.rstrip("."), timeout=4)
        except TimeoutError:
            ax.get_by_name(empty).wait_until_visible()
            print("Empty status verified through guest accessibility.", flush=True)
        from ..instance_content.console_empty import artwork
        artwork(ui, ax.get_by_name(empty), "Empty archive pane", pane=ax)
        copy.expect_disabled()
        guest_check(ui, base + lines, "Cannot populate the empty archive")
        copy.wait_until_actionable(12)
        output = ax.get_by_name("Selectable console text").wait_until_visible()
        if "id" not in output.inspect():
            raise AssertionError("Selectable output must have an AX identifier")
        copy.click()
        check_log_copy(ui, base)
        keyboard_copy(ui, base, severity_pixels(ui))
        checked(follow, False)
        if name == "sample.log":
            follow.click()
            follow.expect_checked()
            guest_check(ui, base + 'mv "$item" "$item.parked"', "Could not park the disposable instance file")
            ui.wait("Could not read the selected log file", timeout=10)
            checked(follow, False)
            guest_check(ui, base + 'mv "$item.parked" "$item"', "Could not restore the instance file")
            follow.click()
            follow.expect_checked()
            ui.wait_gone("Could not read the selected log file")
        ax.get_by_name("Find in console").fill("Crimson beacon")
        ax.get_by_role("AXButton", name="Find Next").click()
    else:
        inline.wait_until_actionable()
        ax.get_by_id("console-output", name="Console output").wait_until_visible()
        ax.get_by_name("Selectable console text").expect_absent()
        copy = ax.get_by_id("console-copy")
        severity_pixels(ui)
    copy.click()
    check_log_copy(ui, base)


def routing(ui, app):
    from ..launcher_settings.console_settings import saved_console_preferences, open_console, assert_disk
    from ..instance_management.copy import fixture

    field = ("ConsoleAsPane", "Show the console in a launcher pane")
    lines = """printf '%s\\n' '1.100 Warning: Amber beacon' '1.200 Critical: Crimson beacon' \\
        '(Session ID is WoolFixture)' >> "$item" """
    with saved_console_preferences(ui, app) as settings:
        guest_check(ui, settings + """
            sed -Ei '' '/^(ConsoleAsPane|ConsoleColors|ConsoleFontSize)=/d' "$local_cfg"
            printf '%s\\n' ConsoleAsPane=false ConsoleColors=true ConsoleFontSize=14 >> "$local_cfg"
        """, "Cannot set initial console preference")
        for enabled in (True, False):
            initial = ': > "$item"' if enabled else lines
            ui.launch(app)
            ax = open_console(ui, app)
            toggle = ax.get_by_id("preferences-toggle/" + field[0], name=field[1])
            toggle.wait_until_actionable()
            checked(toggle, not enabled)
            toggle.click()
            checked(toggle, enabled)
            assert_disk(ui, settings, field, str(enabled).lower())
            ax.get_by_id("launcher-settings-search").fill("")
            ax.get_by_id("preferences-navigation/Minecraft").click()
            ax.get_by_id("launcher-settings-page", name="Minecraft").wait_until_visible()
            toggle.expect_absent()
            ui.stop(app, menu=False)
            print("General persisted ConsoleAsPane", enabled, "and Minecraft omits it.", flush=True)
            with logs(ui, app) as (ax, base, name):
                guest_check(ui, base + initial, "Cannot prepare launcher severities")
                verify_view(ui, ax, base, name, enabled, lines)
                print("Launcher archive pane routing", enabled, flush=True)
            with fixture(ui, app, "archive-routing", unique=True) as root:
                name = "sample.log"
                base = root + 'cd WoolSource/.minecraft; item=logs/sample.log\n'
                guest_check(ui, base + 'mkdir logs\n' + initial, "Cannot prepare instance severities")
                ui.launch(app)
                ax = ui.ax(app)
                ax.get_by_id("instance/WoolSource").click(45)
                ax.get_by_id("sidebar-overview").click()
                ax.get_by_id("editor-nav-Other Logs", name="Other Logs").click()
                verify_view(ui, ax, base, name, enabled, lines)
                print("Instance archive pane routing", enabled, flush=True)
