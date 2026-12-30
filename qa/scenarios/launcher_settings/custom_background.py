# SPDX-License-Identifier: GPL-3.0-only
"""Exercise GIFs and animated shaders with disposable library backgrounds."""
from base64 import b64encode
from contextlib import contextmanager
from functools import wraps
from io import BytesIO
import json
import subprocess
import time
from uuid import UUID

from PIL import Image, ImageChops, ImageStat

from ax import AXError

from . import open_page, open_settings
from .engine_preferences import _pick
from .interface import saved, start
from .sorting import preferences
from ..launching.environments import launcher_active
from ..instance_management.group_icon import groups
from ..modpacks.archives import checked, single_pane
from ..settings_scroll import wheel
from ..workspace import library_menu, pointer_scale
from ..workspace.lifetime import wait_for_windows


def fixture():
    first = Image.new("RGB", (256, 256), "red")
    second = Image.new("RGB", first.size, "blue")
    animation, still, invalid = BytesIO(), BytesIO(), BytesIO()
    first.save(animation, "GIF", save_all=True, append_images=[second], loop=0, duration=[340, 460])
    second.save(still, "GIF")
    # A small, decodable GIF that exceeds Sheep's 1,000-frame import limit.
    red, blue = first.resize((1, 1)), second.resize((1, 1))
    red.save(invalid, "GIF", save_all=True, append_images=[blue, red] * 500, duration=100)
    return "".join(
        f"printf %s '{b64encode(file.getvalue()).decode()}' | base64 -D > WoolSource/{name}.gif\n"
        for name, file in (("animated", animation), ("still", still), ("invalid", invalid))
    )


@contextmanager
def display_updates(ui):
    # Tart can withhold successive frames when animation is correctly paused.
    # Change an 8-point square at the bottom-left, far outside both sample areas.
    command = 'cd "$HOME/SheepQA/runtime" && touch background-running && exec ./background-tick'
    process = subprocess.Popen([*ui.remote, command], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    try:
        time.sleep(.5)
        if process.poll() is not None:
            raise RuntimeError("Could not start the synthetic guest display updates")
        yield
    finally:
        ui.shell('rm -f "$HOME/SheepQA/runtime/background-running"')
        process.wait(timeout=10)


def fresh_samples(check):
    @wraps(check)
    def run(ui, *args, **kwargs):
        for attempt in range(3):
            try:
                return check(ui, *args, **kwargs)
            except TimeoutError:
                # Discard delayed responses and repeat the complete observation.
                ui.screen.disconnect()
                ui.screen = ui.connect()
                if attempt == 2:
                    raise
    return run


def prepare_grid(ax):
    # Match the Library menu fixture. Fold unrelated rows so WoolSource
    # has its own visible row, regardless of the guest's other test cards.
    ungrouped = ax.get_by_id("pane/0/group/", name="Ungrouped")
    header = ax.get_by_id("pane/0/group/WoolGroup", name="WoolGroup")
    _, top, _, height = ungrouped.frame()
    if header.frame()[1] - top > height + 48:
        ungrouped.click()
        time.sleep(.6)
    pane_sample(ax)


def pane_sample(ax, *, wide=False):
    left, top, width, height = ax.get_by_id("pane/0/library").frame()
    x, y, w, h = ax.get_by_id("instance/WoolSource").frame()
    # WoolSource is the only card in the synthetic group.
    sample_x, sample_y = x + w + 24, y + h // 2 - 24
    if (not left + 12 <= sample_x <= left + width - 144
            or not top + 12 <= sample_y <= top + height - 64):
        raise AssertionError(f"Cannot sample beside card {(x,y,w,h)} inside pane {(left,top,width,height)}")
    if wide:
        # A stationary gradient may be uniformly colored in a small patch.
        # Measure the full empty part of the row without touching its borders.
        start = max(y + 12, top + 12)
        end = min(y + h - 12, top + height - 16)
        return sample_x, start, left + width - sample_x - 16, end - start
    return sample_x, sample_y, 128, 48


def sample_image(ui, bounds, *, preview):
    x, y, width, height = bounds
    scale = pointer_scale(ui)
    if preview:
        x, y, width, height = x + width // 2 - 64, y + 85, 128, 48

    def capture():
        sample = BytesIO()
        sample.name = "frame.png"
        ui.screen.captureRegion(sample, x * scale, y * scale, width * scale, height * scale)
        if not sample.tell():
            raise TimeoutError("No fresh frame from the virtual display")
        sample.seek(0)
        with Image.open(sample) as image:
            return image.convert("RGB")

    return capture


@fresh_samples
def check_playback(ui, bounds, *, playing, stage, preview=False, expected=None, fluted=False):
    capture = sample_image(ui, bounds, preview=preview)
    colors = set()
    observed = set()
    first_seen = last_seen = None
    deadline = time.monotonic() + (8 if fluted else 3)
    while time.monotonic() < deadline:
        patch = capture()
        stats = ImageStat.Stat(patch)
        red, _, blue = stats.mean
        # Fluted Glass must add visible bands to both solid frames. A raw GIF
        # fallback also alternates red and blue, but its channels are uniform.
        contrast = max(stats.stddev)
        observed.add(tuple(round(value, 1) for value in (*stats.mean, contrast)))
        if abs(red - blue) > 80 and (not fluted or contrast > 10):
            colors.add("red" if red > blue else "blue")
            last_seen = time.monotonic()
            if first_seen is None:
                first_seen = last_seen
        if playing and len(colors) == 2:
            return
        time.sleep(.12)
    if len(colors) != (2 if playing else 1):
        raise AssertionError(
            f"{stage}: expected {'two colors' if playing else 'one color'}, observed {colors}, "
            f"sample RGB and contrast {sorted(observed)[:4]}..{sorted(observed)[-4:]}"
        )
    if not playing and last_seen - first_seen < 1.6:
        raise AssertionError(f"{stage}: could not observe a still frame across two GIF cycles")
    if expected and colors != {expected}:
        raise AssertionError("The replacement GIF did not display its blue frame")


def check_unfocused(ui, bounds, *, playing, preview=False, mesh=False):
    if not launcher_active(ui):
        raise AssertionError("Expected Sheep to be frontmost before testing focus")
    ui.shell("""osascript -l JavaScript -e 'ObjC.import("AppKit");
        $.NSRunningApplication.runningApplicationsWithBundleIdentifier("com.apple.finder")
        .firstObject.activateWithOptions(2)' >/dev/null""")
    try:
        time.sleep(.6)
        if launcher_active(ui):
            raise AssertionError("Sheep kept focus after activating Finder")
        if mesh:
            check_mesh(ui, bounds, playing=playing, preview=preview)
        else:
            check_playback(ui, bounds, playing=playing, stage="Unfocused", preview=preview)
        if launcher_active(ui):
            raise AssertionError("Sheep regained focus while sampling unfocused playback")
    finally:
        ui.shell("""osascript -l JavaScript -e '
            ObjC.import("AppKit");
            const apps = $.NSWorkspace.sharedWorkspace.runningApplications;
            const path = ObjC.unwrap($.NSHomeDirectory()) +
                "/SheepQA/runtime/SheepLauncher.app/Contents/MacOS/SheepLauncher";
            for (let i = 0; i < apps.count; i++) {
                const app = apps.objectAtIndex(i);
                if (ObjC.unwrap(app.executableURL.path) === path) app.activateWithOptions(2);
            }' >/dev/null""")
    deadline = time.monotonic() + 5
    while not launcher_active(ui):
        if time.monotonic() >= deadline:
            raise AssertionError("Sheep did not regain focus")
        time.sleep(.2)


def close_settings(ui, ax, home):
    # Settings and the library can overlap. Check the focused AX page and native
    # window identities before using the auxiliary window's Command-W shortcut.
    ax.get_by_id("launcher-settings-search").wait_until_visible()
    visible = wait_for_windows(ui, 2)
    if list(visible)[1] != home or not launcher_active(ui):
        raise AssertionError("Settings was not frontmost over the original launcher")
    ui.command_key("w")
    wait_for_windows(ui, 1, foreground=home)
    ax.get_by_id("pane/0/library").wait_until_visible(20)
    ax.get_by_id("launcher-settings-search").expect_absent()


def persisted(ui, base, *, name, fade, source=None, effect="none", params=None, ax=None):
    deadline = time.monotonic() + 8
    while time.monotonic() < deadline:
        data = ui.shell(base + r'''
            if test -f "$backgrounds/library.json"; then cat "$backgrounds/library.json"; fi
        ''')
        if data:
            library = json.loads(data)
            record, = library["records"]
            ident = str(UUID(record["id"]))
            if (library["active"] == ident and library["enabled"] == bool(source or effect != "none")
                    and record["name"] == name and record["fade"] == fade
                    and record["photo"] == record["gif"] == bool(source)
                    and record["effect"] == effect and record["preset"] == 0
                    and all(record["params"].get(k) == v for k, v in (params or {}).items())):
                if not source and effect == "none":
                    return ident
                if ax:
                    check_shader(ax)
                checks = 'test -s "$backgrounds/active.png"'
                if source:
                    comparison = "cmp" if effect == "none" else "! cmp"
                    checks += f''' &&
                        cmp -s WoolSource/{source}.gif "$backgrounds/{ident}.gif" &&
                        test -s "$backgrounds/{ident}.png" &&
                        {comparison} -s "$backgrounds/{ident}.png" "$backgrounds/active.png"'''
                if ui.shell(base + f"if {checks}; then echo saved; fi") == "saved":
                    return ident
        time.sleep(.2)
    raise AssertionError(f"Expected saved background {name}, fade {fade}, image {source}, {effect} {params}")


def import_image(ui, ax, name):
    path = f"~/SheepQA/sheep/instances/WoolSource/{name}.gif" if name else None
    control = reveal(ui, ax, ax.get_by_id("background-image"), direction=4)
    _pick(ui, ax, control, path)
    ax.get_by_id("background-image").wait_until_actionable(20)


def check_invalid_import(ui, ax):
    controls = [ax.get_by_id("background-" + id) for id in ("editor", "reset", "done")]
    before = [control.frame() for control in controls]
    import_image(ui, ax, "invalid")
    notice = ax.get_by_id("background-notice", name="This GIF has too many frames or pixels.")
    notice.run("visible", role="AXStaticText")
    if [control.frame() for control in controls] != before:
        raise AssertionError("The GIF error shifted the editor or footer buttons")


def reveal(ui, ax, control, *, menu=False, direction=5):
    # The editor has a fixed preview and footer. Scroll only its settings or
    # the open filter list when the target is clipped out of the AX tree.
    x, y, width, height = ax.get_by_id("background-editor").frame()
    scale = pointer_scale(ui)
    bottom = ax.get_by_id("background-done").frame()[1] - 8
    top = y + 57 + min((width - 32) // 2, int((bottom - y - 45) * .35))
    point = ((x + 32) * scale, ((top + bottom) // 2) * scale)
    if menu:
        current = 0 if direction == 5 else 4
        left, row, size, depth = ax.get_by_id(f"background-effect-option-{current}").frame()
        point = ((left + size // 2) * scale, (row + depth // 2) * scale)
    downward = 5
    previous = None
    start = None
    count = 1
    stride = 40.
    for attempt in range(30):
        steps = 2
        try:
            _, row, _, depth = control.frame(0)
        except AXError as error:
            if error.reason != "missing":
                raise
            if attempt == 8:
                direction = 9 - direction
        else:
            if menu or (row >= top and row + depth <= bottom):
                return control
            if start is None:
                start = row
            if previous is not None:
                if row != previous:
                    downward = direction if row < previous else 9 - direction
                    stride = max(1., abs(row - previous) / count)
                else:
                    downward = 9 - downward
            previous = row
            direction = 9 - downward if row < top else downward
            distance = max(top - row, row + depth - bottom)
            steps = min(14, max(1, int(distance / stride)))
        count = steps
        wheel(ui, point, direction, count)
    raise AssertionError(
        f"Background control moved from y={start} to {previous} outside {top}..{bottom}"
    )


def select_filter(ui, ax, index, name):
    reveal(ui, ax, ax.get_by_id("background-effect", name="Filter")).click()
    option = ax.get_by_id(f"background-effect-option-{index}", name=name)
    reveal(ui, ax, option, menu=True).click()
    ax.get_by_id("background-reset", name="Reset to Default").wait_until_actionable()
    preset = ax.get_by_id("background-preset-option-0", name="Default")
    reveal(ui, ax, preset).expect_checked()


def check_shader(ax):
    notice = ax.get_by_id("background-notice", name="WebGL is unavailable.")
    try:
        notice.wait_until_visible(0)
    except AXError as error:
        if error.reason != "missing":
            raise
    else:
        raise AssertionError("WebGL is unavailable in this guest")
    ax.get_by_id("background-notice").expect_absent(0)


def check_filtered_gif(ui, ax, base, editor, original):
    select_filter(ui, ax, 4, "Fluted Glass")
    ident = persisted(ui, base, name="QA GIF", fade=0, source="animated", effect="flutedGlass", ax=ax)
    if ident != original:
        raise AssertionError("Filtering replaced the selected GIF")
    # Keep the bands well resolved in both crops. Uniform raw frames have
    # no contrast, even when the red and blue frames alternate correctly.
    params = {"size": .93, "shadows": .8, "highlights": .5}
    for key, value in params.items():
        field = ax.get_by_id("background-param-" + key, name=key.capitalize())
        reveal(ui, ax, field).fill(str(value))
    persisted(ui, base, name="QA GIF", fade=0, source="animated", effect="flutedGlass", params=params, ax=ax)
    check_playback(ui, editor.frame(), playing=True, stage="Fluted preview", preview=True, fluted=True)
    check_shader(ax)
    lock = ax.get_by_id("background-locked-color-colorBack", name="Color Back")
    reveal(ui, ax, lock).expect_disabled()
    key = "background-color-colorBack"
    ax.get_by_id(key, name="Color Back").click()
    ax.get_by_id(key + "-mode-1", name="HSLA").click()
    ax.get_by_id(key + "-mode-1", name="HSLA").expect_checked()
    for channel in ("Hue", "Saturation", "Lightness", "Alpha"):
        ax.get_by_id(key + "-" + channel.lower(), name=channel).run("visible", role="AXSlider")
    ax.get_by_id(key + "-mode-0", name="Palette").click()
    ax.get_by_id(key + "-mode-0").expect_checked()
    ui.key("esc")
    ax.get_by_id(key + "-mode-0").expect_absent()
    editor.wait_until_visible()
    ax.get_by_id("background-done").click()
    editor.expect_absent()
    check_playback(ui, pane_sample(ax), playing=True, stage="Fluted pane", fluted=True)
    library_menu(ax, "customize-background", "Customize background")
    editor.wait_until_visible()
    reveal(ui, ax, ax.get_by_id("background-effect", name="Filter")).click()
    ax.get_by_id("background-effect-option-4", name="Fluted Glass").expect_checked()
    option = ax.get_by_id("background-effect-option-0", name="No filter")
    reveal(ui, ax, option, menu=True, direction=4).click()
    persisted(ui, base, name="QA GIF", fade=0, source="animated")
    ax.get_by_id("background-reset").expect_disabled()
    print("Verified Fluted Glass on both GIF frames in the preview and library", flush=True)


@fresh_samples
def check_hover(ui, control, close=None):
    x, y, width, height = control.frame()
    scale = pointer_scale(ui)
    mid = y + height // 2
    capture = sample_image(ui, (x + width // 2, mid - 2, 4, 4), preview=False)

    def sample(position):
        ui.screen.mouseMove(position * scale, mid * scale)
        time.sleep(.3)
        return capture()

    outside = x - 20
    before = sample(outside)
    points = [x + 32, x + width - 14]
    if close:
        left, _, size, _ = close.frame()
        points.append(left + size // 2)
    for position in points:
        if sample(position).tobytes() == before.tobytes():
            raise AssertionError("Customize background hover did not appear")
    if sample(outside).tobytes() != before.tobytes():
        raise AssertionError("Customize background hover did not clear")


def create_background(ui, ax, base):
    library_menu(ax, "customize-background", "Customize background")
    editor = ax.get_by_id("background-editor", name="Customize background").wait_until_visible()
    enable = ax.get_by_id("background-enabled", name="Enable custom background")
    checked(enable.wait_until_actionable(), False)
    ax.get_by_id("background-reset", name="Reset to Default").expect_disabled()
    original = persisted(ui, base, name="Background 1", fade=100)
    import_image(ui, ax, None)
    if persisted(ui, base, name="Background 1", fade=100) != original:
        raise AssertionError("Cancelling the picker replaced the empty background")
    import_image(ui, ax, "animated")
    enable.expect_checked()
    persisted(ui, base, name="Background 1", fade=100, source="animated")
    check_playback(ui, editor.frame(), playing=True, stage="Preview", preview=True)
    ax.get_by_id("background-name", name="Name").fill("QA GIF")
    fade = ax.get_by_id("background-fade", name="Fade")
    reveal(ui, ax, fade).run("visible", role="AXSlider")
    fade.run("fill", value="0")
    if persisted(ui, base, name="QA GIF", fade=0, source="animated") != original:
        raise AssertionError("Editing replaced the imported background")
    minimize = ax.get_by_id("background-minimize", name="Minimize background editor")
    close = ax.get_by_id("background-close", name="Close background editor")
    check_hover(ui, minimize, close)
    minimize.click()
    enable.expect_absent()
    restore = ax.get_by_id("background-minimize", name="Restore background editor")
    check_hover(ui, restore.wait_until_actionable(), close)
    restore.click()
    ax.get_by_id("background-done").wait_until_actionable()
    reveal(ui, ax, enable, direction=4).expect_checked()
    ax.get_by_id("background-done", name="Done").click()
    editor.expect_absent()
    print("Verified native GIF import, preview, name, fade, minimize, restore and Done", flush=True)


def replace_and_delete(ui, ax, base):
    library_menu(ax, "customize-background", "Customize background")
    editor = ax.get_by_id("background-editor").wait_until_visible()
    ax.get_by_id("background-name").run("value", value="QA GIF")
    original = persisted(ui, base, name="QA GIF", fade=0, source="animated")
    check_unfocused(ui, editor.frame(), playing=False, preview=True)
    check_playback(ui, editor.frame(), playing=True, stage="Resumed preview", preview=True)
    check_invalid_import(ui, ax)
    if persisted(ui, base, name="QA GIF", fade=0, source="animated") != original:
        raise AssertionError("Invalid GIF replaced the current image")
    check_playback(ui, editor.frame(), playing=True, stage="After invalid import", preview=True)
    check_filtered_gif(ui, ax, base, editor, original)
    import_image(ui, ax, "still")
    if persisted(ui, base, name="QA GIF", fade=0, source="still") != original:
        raise AssertionError("Replacing the GIF changed the selected record")
    check_playback(ui, editor.frame(), playing=False, stage="Single-frame GIF", preview=True, expected="blue")
    ax.get_by_id("background-close", name="Close background editor").click()
    editor.expect_absent()
    check_playback(ui, pane_sample(ax), playing=False, stage="Single-frame GIF", expected="blue")
    library_menu(ax, "customize-background", "Customize background")
    ax.get_by_id("background-minimize", name="Minimize background editor").click()
    ax.get_by_id("background-done").expect_absent()
    ax.get_by_id("background-close", name="Close background editor").click()
    editor.expect_absent()
    if persisted(ui, base, name="QA GIF", fade=0, source="still") != original:
        raise AssertionError("Closing the minimized editor changed the selected image")
    library_menu(ax, "customize-background", "Customize background")
    delete = reveal(ui, ax, ax.get_by_id("background-delete", name="Delete background"))
    dialog = ax.get_by_id("background-delete-dialog", name="Delete background?")
    delete.click()
    dialog.wait_until_visible()
    ax.get_by_id("background-cancel", name="Cancel").click()
    dialog.expect_absent()
    if persisted(ui, base, name="QA GIF", fade=0, source="still") != original:
        raise AssertionError("Cancelling deletion changed the selected background")
    delete.click()
    dialog.wait_until_visible()
    ax.get_by_id("background-confirm-delete", name="Delete").click()
    dialog.expect_absent()
    checked(ax.get_by_id("background-enabled"), False)
    if persisted(ui, base, name="Background 1", fade=100) == original:
        raise AssertionError("Deleted background remained selected")
    ui.shell(base + f'''
        test ! -e "$backgrounds/{original}.gif" && test ! -e "$backgrounds/{original}.png" &&
            test ! -e "$backgrounds/active.png"
    ''')
    print("Verified invalid import, single-frame replacement, deletion cancellation and cleanup", flush=True)


@fresh_samples
def check_mesh(ui, bounds, *, playing, preview):
    capture = sample_image(ui, bounds, preview=preview)
    # Compare smoothed RGB patches to reject a single transition or a flickering
    # cursor. A still gradient must remain stable over the same sampling interval.
    previous = None
    changes = 0
    gradient = False
    first_seen = last_seen = None
    started = time.monotonic()
    while time.monotonic() - started < (8 if playing else 3):
        image = capture().resize((32, 12), Image.Resampling.BOX)
        last_seen = time.monotonic()
        if first_seen is None:
            first_seen = last_seen
        stats = ImageStat.Stat(image)
        # A moving gradient can momentarily fill the sample with a single color.
        if max(stats.stddev) >= 3 and max(stats.mean) - min(stats.mean) >= 15:
            gradient = True
        if previous is not None:
            difference = ImageStat.Stat(ImageChops.difference(image, previous)).mean
            if not playing and max(difference) > 1:
                raise AssertionError("The paused gradient changed during the observation")
            if max(difference) > 4:
                changes += 1
                if changes >= 2 and gradient:
                    return
        previous = image
        time.sleep(.25)
    if not gradient:
        raise AssertionError("Expected a colored gradient in the background")
    if playing:
        raise AssertionError("The mesh gradient did not show sustained motion")
    if last_seen - first_seen < 1.6:
        raise TimeoutError("Could not observe the same gradient over a complete interval")


@contextmanager
def background_library(ui, app):
    with (single_pane(ui, app), groups(ui, app) as (root, _),
          preferences(ui, app, root) as base, display_updates(ui)):
        base += r'''
            backgrounds="$prefs/backgrounds"
            test ! -L "$backgrounds" && test -f "WoolSource/$tag" || exit 70
        '''
        ui.shell(base + r'''
            if test -d "$backgrounds"; then mv "$backgrounds" "$backup/backgrounds"; fi
            mkdir "$backgrounds"
        ''')
        try:
            ui.shell(base + r'''
                sed -i '' '/^PauseAnimatedBackgrounds=/d; /^PaneAnimation=/d' "$localcfg"
                printf '\nPaneAnimation=natural\n' >> "$localcfg"
            ''')
            yield base
        finally:
            if ui.process and ui.process.poll() is None:
                ui.stop(app, menu=False)
            ui.shell(base + r'''
                mv "$backgrounds" "$backup/fixture"
                if test -d "$backup/backgrounds"; then mv "$backup/backgrounds" "$backgrounds"; fi
                rm -rf -- "$backup/fixture"
            ''')


def exercise(ui, app):
    with background_library(ui, app) as base:
        ui.shell(base + fixture())
        ax = start(ui, app)
        prepare_grid(ax)
        home, = wait_for_windows(ui, 1)
        create_background(ui, ax, base)
        bounds = pane_sample(ax)
        check_playback(ui, bounds, playing=True, stage="Focused")
        check_unfocused(ui, bounds, playing=True)
        open_page(ui, app, "Appearance")
        pause = ax.get_by_id("preferences-toggle/PauseAnimatedBackgrounds",
                             name="Pause unfocused animated background")
        editor = ax.get_by_id("preferences-customize-background", name="Customize background")
        check_hover(ui, editor.wait_until_actionable())
        checked(pause.wait_until_actionable(), False)
        if pause.frame()[1] >= editor.frame()[1]:
            raise AssertionError("Expected the pause switch above Customize background")
        pause.click()
        pause.expect_checked()
        saved(ui, base, "PauseAnimatedBackgrounds", "true")
        settings, _ = wait_for_windows(ui, 2)
        editor.click()
        if list(wait_for_windows(ui, 2, foreground=home)) != [home, settings]:
            raise AssertionError("Customize background did not foreground the original launcher")
        ax.get_by_id("background-editor", name="Customize background").wait_until_visible()
        ax.get_by_id("background-name").run("value", value="QA GIF")
        ax.get_by_id("background-done", name="Done").click()
        ax.get_by_id("background-editor").expect_absent()
        open_settings(ui, ax)
        wait_for_windows(ui, 2, foreground=settings)
        close_settings(ui, ax, home)
        print("Verified Customize background in Settings foregrounds the library editor", flush=True)
        check_unfocused(ui, bounds, playing=False)
        check_playback(ui, bounds, playing=True, stage="Resumed pane")
        print("Verified default playback, unfocused pause and resume", flush=True)

        ui.stop(app, menu=False)
        ax = start(ui, app)
        prepare_grid(ax)
        home, = wait_for_windows(ui, 1)
        bounds = pane_sample(ax)
        check_playback(ui, bounds, playing=True, stage="Restarted pane")
        open_page(ui, app, "Appearance")
        ax.get_by_id("preferences-toggle/PauseAnimatedBackgrounds").expect_checked()
        saved(ui, base, "PauseAnimatedBackgrounds", "true")
        close_settings(ui, ax, home)
        check_unfocused(ui, bounds, playing=False)
        check_playback(ui, bounds, playing=True, stage="Resumed after restart")
        for mode in ("off", "natural"):
            open_page(ui, app, "Interface")
            option = ax.get_by_id(f"preferences-appearance/PaneAnimation/{mode}")
            option.click()
            option.expect_checked()
            saved(ui, base, "PaneAnimation", mode)
            close_settings(ui, ax, home)
            check_playback(ui, bounds, playing=mode == "natural", stage=f"Pane animation {mode}")
        print("Verified restart, saved pause switch and pane animation Off", flush=True)
        replace_and_delete(ui, ax, base)


def image_dithering(ui, app):
    with background_library(ui, app) as base:
        ui.shell(base + fixture())
        ax = start(ui, app)
        prepare_grid(ax)
        library_menu(ax, "customize-background", "Customize background")
        import_image(ui, ax, "still")
        select_filter(ui, ax, 10, "Image Dithering")
        settings = dict(name="Background 1", fade=100, source="still", effect="imageDithering")
        ident = persisted(ui, base, **settings, params={"size": 2, "originalColors": True}, ax=ax)
        field = ax.get_by_id("background-param-size", name="Size")
        slider = ax.get_by_id("background-slider-size", name="Size")
        reveal(ui, ax, slider).run("visible", role="AXSlider")
        # SheepAX fills text fields with strings. The component slider uses
        # numeric AX values, so focus it through AX and exercise the real keys.
        field.fill("0.2")
        persisted(ui, base, **settings, params={"size": .2}, ax=ax)
        slider.focus()
        ui.key("left")
        ui.key("left")
        field.run("value", value="0.1")
        persisted(ui, base, **settings, params={"size": .1}, ax=ax)
        field.fill("4.9")
        persisted(ui, base, **settings, params={"size": 4.9}, ax=ax)
        slider.focus()
        ui.key("right")
        ui.key("right")
        field.run("value", value="5")
        persisted(ui, base, **settings, params={"size": 5}, ax=ax)
        field.fill("5.1")
        ax.get_by_id("background-done").click()
        ax.get_by_id("background-editor").expect_absent()
        persisted(ui, base, **settings, params={"size": 5})
        ui.stop(app, menu=False)

        # Reopen an older out-of-range selection in the disposable library.
        data = json.loads(ui.shell(base + 'cat "$backgrounds/library.json"'))
        record, = data["records"]
        if record["id"] != ident:
            raise AssertionError("Unexpected background before setting the saved test size")
        record["params"]["size"] = 9
        encoded = b64encode(json.dumps(data).encode()).decode()
        ui.shell(base + f'printf %s "{encoded}" | base64 -D > "$backgrounds/library.json"')
        ax = start(ui, app)
        prepare_grid(ax)
        library_menu(ax, "customize-background", "Customize background")
        field = ax.get_by_id("background-param-size", name="Size")
        reveal(ui, ax, field).run("value", value="5")
        name = ax.get_by_id("background-name", name="Name")
        reveal(ui, ax, name, direction=4).fill("Saved size")
        settings["name"] = "Saved size"
        if persisted(ui, base, **settings, params={"size": 5}, ax=ax) != ident:
            raise AssertionError("Clamping the saved size changed the selected background")
        ax.get_by_id("background-done").click()
        ax.get_by_id("background-editor").expect_absent()
        print("Verified Image Dithering bounds, typed values and clamping after restart", flush=True)


def shader_playback(ui, app):
    with background_library(ui, app) as base:
        ui.shell(base + r'''printf 'PauseAnimatedBackgrounds=true\n' >> "$localcfg"''')
        ax = start(ui, app)
        prepare_grid(ax)
        wait_for_windows(ui, 1)
        library_menu(ax, "customize-background", "Customize background")
        editor = ax.get_by_id("background-editor").wait_until_visible()
        select_filter(ui, ax, 12, "Mesh Gradient")
        fade = ax.get_by_id("background-fade", name="Fade")
        reveal(ui, ax, fade, direction=4).run("fill", value="0")
        defaults = ["#e0eaff", "#241d9a", "#f75092", "#9f50d3"]
        preset = {"speed": 0, "frame": 0, "colors": defaults}
        settings = dict(name="Background 1", fade=0, effect="meshGradient")
        ident = persisted(ui, base, **settings, params=preset, ax=ax)
        check_mesh(ui, editor.frame(), playing=False, preview=True)

        colors = defaults.copy()
        add = ax.get_by_id("background-add-color", name="Add color")
        remove = ax.get_by_id("background-remove-color-colors/1", name="Remove color 2")
        while len(colors) > 1:
            reveal(ui, ax, remove).click()
            colors.pop(1)
            persisted(ui, base, **settings, params={"colors": colors}, ax=ax)
        ax.get_by_id("background-remove-color-colors/0", name="Remove color 1").expect_disabled()
        reveal(ui, ax, add).click()
        persisted(ui, base, **settings, params={"colors": [*colors, "#ffffff"]}, ax=ax)
        ax.get_by_id("background-reset").click()
        persisted(ui, base, **settings, params=preset, ax=ax)
        print("Verified removal order, last color protection and Add color", flush=True)

        color = "background-color-colors/0"
        picker = reveal(ui, ax, ax.get_by_id(color, name="Color 1"))
        picker.click()
        ax.get_by_id(color + "-mode-0", name="Palette").expect_checked()
        swatch = ax.get_by_id(color + "-swatch-1-500", name="#EF4444")
        swatch.click()
        swatch.expect_absent()
        edited = {**preset, "colors": ["#EF4444", *defaults[1:]]}
        persisted(ui, base, **settings, params=edited, ax=ax)
        for key, value in (("frame", 500), ("speed", 4)):
            field = ax.get_by_id("background-param-" + key, name=key.capitalize())
            reveal(ui, ax, field).fill(str(value))
            edited[key] = value
            persisted(ui, base, **settings, params=edited, ax=ax)
        check_mesh(ui, editor.frame(), playing=True, preview=True)
        check_shader(ax)
        ax.get_by_id("background-done").click()
        editor.expect_absent()
        bounds = pane_sample(ax, wide=True)
        check_mesh(ui, bounds, playing=True, preview=False)
        check_unfocused(ui, bounds, playing=False, mesh=True)
        check_mesh(ui, bounds, playing=True, preview=False)
        print("Verified palette, zero speed and animated Mesh Gradient in the preview and library", flush=True)

        ui.stop(app, menu=False)
        ax = start(ui, app)
        prepare_grid(ax)
        wait_for_windows(ui, 1)
        saved(ui, base, "PauseAnimatedBackgrounds", "true")
        if persisted(ui, base, **settings, params=edited) != ident:
            raise AssertionError("Restart changed the selected gradient")
        check_mesh(ui, pane_sample(ax, wide=True), playing=True, preview=False)
        library_menu(ax, "customize-background", "Customize background")
        editor = ax.get_by_id("background-editor").wait_until_visible()
        for key in ("frame", "speed"):
            field = ax.get_by_id("background-param-" + key, name=key.capitalize())
            reveal(ui, ax, field).run("value", value=str(edited[key]))
        ax.get_by_id("background-reset", name="Reset to Default").click()
        if persisted(ui, base, **settings, params=preset, ax=ax) != ident:
            raise AssertionError("Reset changed the selected gradient")
        speed = ax.get_by_id("background-param-speed", name="Speed")
        reveal(ui, ax, speed).run("value", value="0")
        check_mesh(ui, editor.frame(), playing=False, preview=True)
        ax.get_by_id("background-done").click()
        editor.expect_absent()
        check_mesh(ui, pane_sample(ax, wide=True), playing=False, preview=False)
        print("Verified saved gradient after restart and Reset to Default in preview and pane", flush=True)
