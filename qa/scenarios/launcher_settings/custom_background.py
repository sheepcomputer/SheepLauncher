# SPDX-License-Identifier: GPL-3.0-only
"""Exercise a synthetic animated background in a disposable library."""
from base64 import b64encode
from io import BytesIO
import time

from PIL import Image

from . import open_page
from .interface import frame, saved, start
from .sorting import preferences
from ..launching.stop import preserve_workspace
from ..workspace import library_menu, pointer_scale


def fixture():
    first = Image.new("RGB", (32, 32), "red")
    second = Image.new("RGB", first.size, "blue")
    animation, poster = BytesIO(), BytesIO()
    first.save(animation, "GIF", save_all=True, append_images=[second], loop=0, duration=[340, 460])
    first.save(poster, "PNG")
    return [b64encode(file.getvalue()).decode() for file in (animation, poster)]


def check_playback(ui, bounds, *, playing):
    x, y, width, height = bounds
    scale = pointer_scale(ui)
    left = (x + width * 2 // 3) * scale
    top = (y + height // 2) * scale
    colors = set()
    for _ in range(6):
        red, _, blue = frame(ui).crop((left, top, left + 24, top + 24)).resize((1, 1)).getpixel((0, 0))
        if abs(red - blue) > 80:
            colors.add(red > blue)
        if playing and len(colors) == 2:
            return
    if len(colors) != (2 if playing else 1):
        raise AssertionError("Unexpected GIF playback state")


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
            check_playback(ui, bounds, playing=True)
            open_page(ui, app, "Appearance")
            pause = ax.get_by_id("preferences-toggle/PauseAnimatedBackgrounds",
                                 name="Pause unfocused animated background")
            editor = ax.get_by_id("preferences-customize-background", name="Customize background")
            if pause.frame()[1] >= editor.frame()[1]:
                raise AssertionError("Expected the pause switch above Customize background")
            check_playback(ui, bounds, playing=True)
            pause.click()
            pause.expect_checked()
            saved(ui, base, "PauseAnimatedBackgrounds", "true")
            check_playback(ui, bounds, playing=False)
            ui.key("meta-w")
            ax.get_by_id("launcher-settings-search").expect_absent()
            check_playback(ui, bounds, playing=True)
            ui.stop(app, menu=False)
            start(ui, app)
            open_page(ui, app, "Appearance")
            pause.expect_checked()
            check_playback(ui, pane.frame(), playing=False)
        finally:
            if ui.process and ui.process.poll() is None:
                ui.stop(app, menu=False)
            ui.shell(base + r'''
                mv "$backgrounds" "$backup/fixture"
                if test -d "$backup/backgrounds"; then mv "$backup/backgrounds" "$backgrounds"; fi
                rm -rf -- "$backup/fixture"
            ''')
