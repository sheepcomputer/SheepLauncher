# SPDX-License-Identifier: GPL-3.0-only
"""Exercise a synthetic animated background in a disposable library."""
from base64 import b64encode
from io import BytesIO
import time

from PIL import Image

from . import open_page
from .interface import saved, start
from .sorting import preferences
from ..java.instance_download import editor_close_position
from ..launching.stop import preserve_workspace
from ..workspace import library_menu, pointer_scale


def fixture():
    first = Image.new("RGB", (32, 32), "red")
    second = Image.new("RGB", first.size, "blue")
    animation, poster = BytesIO(), BytesIO()
    first.save(animation, "GIF", save_all=True, append_images=[second], loop=0, duration=[340, 460])
    first.save(poster, "PNG")
    return [b64encode(file.getvalue()).decode() for file in (animation, poster)]


def check_playback(ui, bounds, *, playing, stage):
    x, y, width, height = bounds
    scale = pointer_scale(ui)
    left = (x + width * 2 // 3) * scale
    top = (y + height // 2) * scale
    colors = set()
    deadline = time.monotonic() + 3
    while time.monotonic() < deadline:
        sample = BytesIO()
        sample.name = "frame.png"
        ui.screen.captureScreen(sample)
        with Image.open(sample) as image:
            red, _, blue = image.convert("RGB").crop((left, top, left + 24, top + 24)).resize((1, 1)).getpixel((0, 0))
        if abs(red - blue) > 80:
            colors.add(red > blue)
        if playing and len(colors) == 2:
            return
        time.sleep(.12)
    if len(colors) != (2 if playing else 1):
        raise AssertionError(f"{stage}: expected {'two colors' if playing else 'one color'}, observed {len(colors)}")


def check_unfocused(ui, bounds, *, playing):
    ui.shell("""osascript -l JavaScript -e 'ObjC.import("AppKit");
        $.NSRunningApplication.runningApplicationsWithBundleIdentifier("com.apple.finder")
        .firstObject.activateWithOptions(2)' >/dev/null""")
    try:
        time.sleep(.6)
        check_playback(ui, bounds, playing=playing, stage="Unfocused")
    finally:
        ui.shell("""osascript -l JavaScript -e '
            ObjC.import("AppKit");
            const apps = $.NSWorkspace.sharedWorkspace.runningApplications;
            const path = ObjC.unwrap($.NSHomeDirectory()) + "/SheepQA/runtime/SheepLauncher.app/Contents/MacOS/SheepLauncher";
            for (let i = 0; i < apps.count; i++) {
                const app = apps.objectAtIndex(i);
                if (ObjC.unwrap(app.executableURL.path) === path) app.activateWithOptions(2);
            }' >/dev/null""")


def close_settings(ui, ax):
    ui.screen.mouseMove(*editor_close_position(ui, preferences=True))
    time.sleep(.2)
    ui.screen.mousePress(1)
    ax.get_by_id("launcher-settings-search").expect_absent()


def exercise(ui, app):
    with preserve_workspace(ui, app, playable=False) as root, preferences(ui, app, root) as base:
        animation, poster = fixture()
        base += r'''
            backgrounds="$prefs/backgrounds"
            test ! -L "$backgrounds" && test -f "WoolSource/$tag" || exit 70
        '''
        ui.shell(base + r'''
            if test -d "$backgrounds"; then mv "$backgrounds" "$backup/backgrounds"; fi
            mkdir "$backgrounds"
        ''')
        try:
            ui.shell(base + f'''
                sed -i '' '/^PauseAnimatedBackgrounds=/d; /^PaneAnimation=/d' "$localcfg"
                printf 'PaneAnimation=natural\n' >> "$localcfg"
                cd "$backgrounds" || exit 70
                id=00000000-0000-4000-8000-000000000001
                printf %s '{animation}' | base64 -D > "$id.gif"
                printf %s '{poster}' | base64 -D > "$id.png"
                cp "$id.png" active.png
                printf '%s' '{{"active":"00000000-0000-4000-8000-000000000001","enabled":true,
                    "records":[{{"id":"00000000-0000-4000-8000-000000000001","name":"QA GIF",
                    "photo":true,"gif":true,"effect":"none","preset":0,"params":{{}},"fade":0}}]}}' > library.json
            ''')
            ax = start(ui, app)
            pane = ax.get_by_id("pane/0/library")
            bounds = pane.frame()
            library_menu(ax, "customize-background", "Customize background")
            ax.get_by_id("background-editor").wait_until_visible()
            ax.get_by_id("background-enabled").expect_checked()
            ax.get_by_id("background-done").click()
            ax.get_by_id("background-editor").expect_absent()
            print("Background editor closed after Done", flush=True)
            check_playback(ui, bounds, playing=True, stage="Focused")
            check_unfocused(ui, bounds, playing=True)
            open_page(ui, app, "Appearance")
            pause = ax.get_by_id("preferences-toggle/PauseAnimatedBackgrounds",
                                 name="Pause unfocused animated background")
            editor = ax.get_by_id("preferences-customize-background", name="Customize background")
            if pause.frame()[1] >= editor.frame()[1]:
                raise AssertionError("Expected the pause switch above Customize background")
            pause.click()
            pause.expect_checked()
            saved(ui, base, "PauseAnimatedBackgrounds", "true")
            close_settings(ui, ax)
            print("Settings closed with pause enabled", flush=True)
            check_unfocused(ui, bounds, playing=False)
            check_playback(ui, bounds, playing=True, stage="Focused")
            ui.stop(app, menu=False)
            start(ui, app)
            open_page(ui, app, "Appearance")
            pause.expect_checked()
            close_settings(ui, ax)
            check_unfocused(ui, pane.frame(), playing=False)
        finally:
            if ui.process and ui.process.poll() is None:
                ui.stop(app, menu=False)
            ui.shell(base + r'''
                mv "$backgrounds" "$backup/fixture"
                if test -d "$backup/backgrounds"; then mv "$backup/backgrounds" "$backgrounds"; fi
                rm -rf -- "$backup/fixture"
            ''')
