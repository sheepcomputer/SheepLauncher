# SPDX-License-Identifier: GPL-3.0-only
"""Check Interface preferences and Compact split controls with a disposable library."""
from io import BytesIO
from contextlib import contextmanager
import time

from PIL import Image, ImageChops

from . import open_page
from .sorting import preferences
from ..launching.stop import preserve_workspace


@contextmanager
def plain_background(ui, app, base):
    """Keep custom and animated guest library artwork out of pixel checks."""
    from ..fixture_files import cleanup_guard

    # The preference guard owns this backup directory until the test exits.
    base += r'''
        cd "$HOME/SheepQA/sheep/instances"
        backgrounds="$prefs/backgrounds"
        test -f "WoolSource/$tag" && test -f "$backup/local-original" || exit 71
        test ! -L "$backgrounds" && test ! -L "$backup/backgrounds" || exit 72
    '''
    with cleanup_guard(ui):
        ui.shell(base + r'''
            test ! -e "$backup/backgrounds" || exit 72
            if test -d "$backgrounds"; then mv "$backgrounds" "$backup/backgrounds"; fi
            mkdir "$backgrounds"
            touch "$backgrounds/$tag"
        ''')
    try:
        yield
    finally:
        with cleanup_guard(ui):
            if ui.process and ui.process.poll() is None:
                ui.stop(app, menu=False)
            ui.shell(base + r'''
                test -f "$backgrounds/$tag" && test ! -L "$backgrounds/$tag" || exit 73
                test "$(find "$backgrounds" -mindepth 1 -maxdepth 1 | wc -l)" -eq 1 || exit 74
                rm "$backgrounds/$tag"
                rmdir "$backgrounds"
                if test -d "$backup/backgrounds"; then mv "$backup/backgrounds" "$backgrounds"; fi
            ''')


def start(ui, app):
    ui.launch(app)
    ax = ui.ax(app)
    ax.get_by_id("instance/WoolSource").wait_until_visible(45)
    return ax


def saved(ui, base, key, value):
    deadline = time.monotonic() + 6
    while time.monotonic() < deadline:
        if ui.shell(base + f'if grep -qx "{key}={value}" "$localcfg"; then echo saved; fi') == "saved":
            return
        time.sleep(.25)
    raise AssertionError(f"Interface did not persist {key}={value}")


def settings(ui, app):
    with preserve_workspace(ui, app, playable=False) as root, preferences(ui, app, root) as base:
        # An old toolbar Hover value must not affect independent pane-header hover.
        prepare_toolbar(ui, base)
        ui.shell(base + """sed -i '' 's/^ToolbarBehavior=.*/ToolbarBehavior=hover/' "$localcfg" """)
        ax = start(ui, app)
        ax.get_by_id("workspace-tab/0").wait_until_visible()
        open_page(ui, app, "Interface")
        for value in ("hidden", "always"):
            ax.get_by_id("ToolbarBehavior").click()
            ax.get_by_id("ToolbarBehavior/hover").expect_absent()
            ax.get_by_id("ToolbarBehavior/always").wait_until_actionable()
            ax.get_by_id("ToolbarBehavior/hidden").wait_until_actionable()
            ax.get_by_id("ToolbarBehavior/" + ("always" if value == "hidden" else "hidden")).expect_checked()
            ax.get_by_id("ToolbarBehavior/" + value).click()
            saved(ui, base, "ToolbarBehavior", value)
        choices = {
            "PaneStyle": ("compact", "comfortable", "compact"),
            "PaneAnimation": ("snappy", "natural", "off"),
            "ToolbarLayout": ("left", "right", "above", "below"),
        }
        for key, values in choices.items():
            for value in values:
                option = ax.get_by_id(f"preferences-appearance/{key}/{value}")
                option.click()
                option.expect_checked()
                saved(ui, base, key, value)
            print("Checked Interface choices for", key, flush=True)
        for value in ("never", "always", "hover"):
            ax.get_by_id("PaneHeaderBehavior").click()
            ax.get_by_id("PaneHeaderBehavior/" + value).click()
            saved(ui, base, "PaneHeaderBehavior", value)
        ui.stop(app, menu=False)
        ax = start(ui, app)
        open_page(ui, app, "Interface")
        for key, values in choices.items():
            ax.get_by_id(f"preferences-appearance/{key}/{values[-1]}").expect_checked()
        saved(ui, base, "PaneHeaderBehavior", "hover")
        saved(ui, base, "ToolbarBehavior", "always")


def toolbar_menu(ui, app):
    from ..workspace import pointer_scale, tab_count, window_controls

    with preserve_workspace(ui, app, playable=False) as root, preferences(ui, app, root) as base:
        ui.shell(base + r"""
            sed -Ei '' '/^(ToolbarLayout|ToolbarBehavior|PaneStyle|PaneHeaderBehavior|ShowNewTab|ShowPaneSplitRight|ShowPaneMove|ColorScheme|InterfaceStyle)=/d' "$localcfg"
            printf '\nToolbarLayout=above\nToolbarBehavior=always\nPaneStyle=comfortable\nPaneHeaderBehavior=always\n' >> "$localcfg"
        """)
        ax = start(ui, app)
        ax.get_by_id("workspace-toolbar").wait_until_visible()
        ax.get_by_id("new-tab").wait_until_actionable()
        scale = pointer_scale(ui)

        def row(key, name=None):
            return ax.get_by_id("toolbar-menu/" + key, name=name)

        def menu():
            x, y = window_controls(ui)
            x, y = x + 130, y + 5
            ui.screen.mouseMove(x * scale, y * scale)
            time.sleep(.2)
            ui.screen.mousePress(3)
            row("customize-view", "Customize View").wait_until_actionable()
            return x, y

        def submenu(*path):
            menu()
            for key in ("customize-view", *path):
                row(key).click()
                row(key + "/options").wait_until_visible()

        def choose(*path):
            print("Selecting Customize View", " / ".join(path), flush=True)
            submenu(*path[:-1])
            row(path[-1]).click()

        menu()
        ui.key("down")
        ui.key("right")
        row("color-scheme").wait_until_actionable()
        ui.key("left")
        row("color-scheme").expect_absent()
        ui.key("esc")
        row("new-tab").expect_absent()
        # Hover the second row, then click the backdrop outside both menus.
        x, y = menu()
        ui.screen.mouseMove((x + 80) * scale, (y + 50) * scale)
        row("change-theme").wait_until_actionable()
        ui.screen.mouseMove((x - 40) * scale, (y + 125) * scale)
        ui.screen.mousePress(1)
        row("new-tab").expect_absent()
        tab_count(ui, 1)
        menu()
        row("new-tab", "New Tab").click()
        tab_count(ui, 2)
        ui.click("Tab", exact=True)
        ui.click("Close Tab")
        tab_count(ui, 1)
        submenu("tab-buttons")
        row("ShowNewTab", "New Tab").expect_checked()
        row("ShowNewTab").click()
        saved(ui, base, "ShowNewTab", "false")
        ax.get_by_id("new-tab").expect_absent()
        submenu("pane-buttons")
        row("ShowPaneMove", "Float Pane").expect_checked()
        row("ShowPaneMove").click()
        saved(ui, base, "ShowPaneMove", "false")
        ax.get_by_id("toggle_float_pane").expect_absent()
        submenu("pane-buttons")
        row("ShowPaneMove").click()
        saved(ui, base, "ShowPaneMove", "true")
        ax.get_by_id("toggle_float_pane", name="Float Pane").expect_disabled()
        submenu("pane-buttons")
        row("ShowPaneSplitRight", "Split Right").expect_checked()
        row("ShowPaneSplitRight").click()
        saved(ui, base, "ShowPaneSplitRight", "false")
        ax.get_by_id("split_pane_right").expect_absent()
        ax.get_by_id("split_pane_down").wait_until_actionable()
        choose("color-scheme", "ColorScheme/dark")
        saved(ui, base, "ColorScheme", "dark")
        choose("interface-style", "InterfaceStyle/glass")
        saved(ui, base, "InterfaceStyle", "glass")
        choose("change-theme")
        ax.get_by_id("preferences-appearance/InterfaceStyle/glass").expect_checked()
        ax.get_by_id("preferences-appearance/ColorScheme/dark").expect_checked()
        ui.stop(app, menu=False)
        ax = start(ui, app)
        choose("pane-style", "PaneStyle/compact")
        saved(ui, base, "PaneStyle", "compact")
        submenu("pane-style", "pane-headers")
        row("PaneHeaderBehavior/always").expect_checked()
        row("PaneHeaderBehavior/hover").click()
        saved(ui, base, "PaneHeaderBehavior", "hover")
        submenu("toolbar-layout")
        row("ToolbarLayout/above").expect_checked()
        row("ToolbarBehavior/always").expect_checked()
        row("ToolbarBehavior/hidden").wait_until_actionable()
        row("ToolbarBehavior/hover").expect_absent()
        row("ToolbarLayout/below").click()
        saved(ui, base, "ToolbarLayout", "below")
        ui.stop(app, menu=False)
        ax = start(ui, app)
        ax.get_by_id("workspace-toolbar").wait_until_visible()
        ax.get_by_id("new-tab").expect_absent()
        saved(ui, base, "PaneHeaderBehavior", "hover")
        saved(ui, base, "ShowPaneSplitRight", "false")
        saved(ui, base, "ToolbarLayout", "below")
        ui.stop(app, menu=False)
        ui.shell(base + r"""
            sed -Ei '' '/^(ToolbarLayout|LeftToolbarWidth|ShowNewTab|ShowTabNavigation|ShowCommandPalette|PaneStyle)=/d' "$localcfg"
            printf '%s\n' ToolbarLayout=left LeftToolbarWidth=199 ShowNewTab=true ShowTabNavigation=true \
                ShowCommandPalette=true PaneStyle=comfortable >> "$localcfg"
        """)
        ax = start(ui, app)
        tab_count(ui, 1)
        more = ax.get_by_id("left-toolbar-overflow", name="More Toolbar Actions")
        more.click()
        previous = ax.get_by_id("left-toolbar-overflow/previous-tab", name="Previous Tab")
        previous.expect_disabled()
        ax.get_by_id("left-toolbar-overflow/next-tab", name="Next Tab").expect_disabled()
        ui.key("esc")
        ax.get_by_id("left-toolbar-overflow/menu").expect_absent()
        ax.get_by_id("new-tab").click()
        tab_count(ui, 2)
        more.click()
        if not {"AXMenuItem", "id", "AXPress"}.issubset(previous.wait_until_actionable().inspect()):
            raise AssertionError("Missing accessible overflow action")
        previous.click()
        ax.get_by_id("left-toolbar-overflow/menu").expect_absent()
        ax.get_by_id("workspace-tab/0").expect_checked()


def active_edges(ui, app):
    from ..launching.environments import library_groups

    def customize():
        ax = start(ui, app)
        open_page(ui, app, "Interface")
        ax.get_by_id("preferences-customize-panes").click()
        return ax

    with (preserve_workspace(ui, app, playable=False) as root, library_groups(ui, app, root),
          preferences(ui, app, root) as base,
          plain_background(ui, app, base)):
        ui.shell(base + r"""
            # Measure red intensity against a consistent opaque background.
            sed -Ei '' '/^PaneActiveEdges=/d; /^PaneHighlight/d; /^(InterfaceStyle|ColorScheme|DarkTheme|Theme)=/d' "$localcfg"
            printf '\nInterfaceStyle=classic\nColorScheme=dark\nDarkTheme=dark\nTheme=dark\n' >> "$localcfg"
        """)
        ax = customize()
        toggle = ax.get_by_id("preferences-toggle/PaneActiveEdges")
        for enabled in ("true", "false", "true"):
            toggle.click()
            saved(ui, base, "PaneActiveEdges", enabled)
        for color in ("red", "blue", "green", "yellow", "teal", "purple", "theme", "gray"):
            option = ax.get_by_id("preferences-pane-highlight/" + color)
            option.click()
            option.expect_checked()
            saved(ui, base, "PaneHighlightColor", color)
        for opacity in (0, 100, 55):
            ax.get_by_id("PaneHighlightOpacity").run("fill", value=str(opacity))
            saved(ui, base, "PaneHighlightOpacity", opacity)
        for mode in ("off", "fade", "move"):
            ax.get_by_id("PaneHighlightAnimation").click()
            ax.get_by_id("PaneHighlightAnimation/" + mode).click()
            saved(ui, base, "PaneHighlightAnimation", mode)
        ui.stop(app, menu=False)
        ax = customize()
        ax.get_by_id("preferences-toggle/PaneActiveEdges").expect_checked()
        ax.get_by_id("preferences-pane-highlight/gray").expect_checked()
        saved(ui, base, "PaneHighlightOpacity", 55)
        saved(ui, base, "PaneHighlightAnimation", "move")
        ax.get_by_id("preferences-pane-highlight/red").click()
        ax.get_by_id("PaneHighlightOpacity").run("fill", value="100")
        saved(ui, base, "PaneHighlightOpacity", 100)
        saved(ui, base, "PaneHighlightColor", "red")
        ui.stop(app, menu=False)
        start(ui, app)
        check_edge_focus(ui)


def red_edge_rows(ui, *, min_width=None, scale=None):
    from ..workspace import pointer_scale
    from ..workspace.pane_regression import native_frame

    # Keep the guest desktop outside the sample. The wallpaper itself can
    # contain long red bands, particularly on a high-density display.
    if scale is None:
        scale = pointer_scale(ui)
    x, y, width, height = native_frame(ui)
    active = frame(ui)
    left, top = max(0, x * scale), max(0, y * scale)
    right = min(active.width, (x + width) * scale)
    bottom = min(active.height, (y + height) * scale)
    red, green, blue = active.crop((left, top, right, bottom)).split()
    mask = ImageChops.subtract(red, ImageChops.lighter(green, blue)).point(
        lambda channel: 255 if channel > 105 else 0)
    raw = mask.tobytes()
    threshold = min_width * scale if min_width else mask.width // 4
    rows = {}
    for row in range(mask.height):
        start = row * mask.width
        stripe = raw[start:start + mask.width]
        longest = max(stripe.split(b"\x00"), key=len)
        if len(longest) > threshold:
            edge = left + stripe.index(longest)
            rows[top + row] = range(edge, edge + len(longest))
    if len(rows) != 4 * scale:
        raise AssertionError(f"Expected two 2-point horizontal edges at {scale}x, got {len(rows)} red rows")
    stroke = 2 * scale
    if list(rows) != [*range(min(rows), min(rows) + stroke), *range(max(rows) - stroke + 1, max(rows) + 1)]:
        raise AssertionError("Expected two continuous horizontal strokes")

    return active, rows


def check_edge_focus(ui):
    active, rows = red_edge_rows(ui)

    def redness(image):
        pixels = image.load()
        values = [pixels[x, y][0] - max(pixels[x, y][1:]) for y, xs in rows.items() for x in xs]
        return sum(values) / len(values)

    ui.shell("""osascript -l JavaScript -e 'ObjC.import("AppKit");
        $.NSRunningApplication.runningApplicationsWithBundleIdentifier("com.apple.finder")
        .firstObject.activateWithOptions(2)' >/dev/null""")
    time.sleep(.6)
    ui.words()
    ratio = redness(frame(ui)) / redness(active)
    if not .32 < ratio < .68:
        raise AssertionError(f"Unexpected inactive highlight intensity {ratio:.2f}")
    ui.shell("""osascript -l JavaScript -e '
        ObjC.import("AppKit");
        const apps = $.NSWorkspace.sharedWorkspace.runningApplications;
        const path = ObjC.unwrap($.NSHomeDirectory()) + "/SheepQA/runtime/SheepLauncher.app/Contents/MacOS/SheepLauncher";
        for (let i = 0; i < apps.count; i++) {
            const app = apps.objectAtIndex(i);
            if (ObjC.unwrap(app.executableURL.path) === path) app.activateWithOptions(2);
        }' >/dev/null""")
    deadline = time.monotonic() + 6
    while time.monotonic() < deadline:
        restored = redness(frame(ui)) / redness(active)
        if abs(restored - 1) <= .05:
            break
    else:
        raise AssertionError(f"Highlight did not recover after focus returned ({restored:.2f})")
    print("Verified 2-point edges, dimming and focus recovery", flush=True)


def inactive_opacity(ui, app):
    from ..launching.environments import library_groups
    from ..workspace import pointer_scale

    with (preserve_workspace(ui, app, playable=False) as root, library_groups(ui, app, root),
          preferences(ui, app, root) as base,
          plain_background(ui, app, base)):
        ui.shell(base + r"""
            sed -Ei '' '/^(InterfaceStyle|ColorScheme|DarkTheme|Theme)=/d' "$localcfg"
            printf '\nInterfaceStyle=classic\nColorScheme=dark\nDarkTheme=dark\nTheme=dark\n' >> "$localcfg"
            sed -Ei '' '/^(PaneStyle|PaneHeaderBehavior|ToolbarLayout|ShowPaneSplitRight|ShowPaneClose|PaneActiveEdges|PaneHighlightColor|PaneHighlightOpacity|PaneHighlightAnimation|PaneAnimation|InactivePaneContentOpacity|InactivePaneSurfaceOpacity)=/d' "$localcfg"
            printf '%s\n' PaneStyle=comfortable PaneHeaderBehavior=always ToolbarLayout=above \
                PaneActiveEdges=true PaneHighlightColor=red PaneHighlightOpacity=100 \
                PaneHighlightAnimation=off PaneAnimation=off \
                InactivePaneContentOpacity=10 InactivePaneSurfaceOpacity=100 >> "$localcfg"
        """)
        ax = start(ui, app)
        # Locate the single pane before splitting it evenly. Only sample inside
        # the left pane, away from changing borders, controls and the divider.
        scale = pointer_scale(ui)
        _, rows = red_edge_rows(ui)
        top = min(rows)
        x, right = rows[top][0], rows[top][-1]
        middle = (x + right) // 2
        title = (x + 4*scale, top + 6*scale, x + 125*scale, top + 28*scale)
        card = (x + 12*scale, top + 50*scale, middle - 25*scale, max(rows) - 20*scale)
        ax.get_by_id("split_pane_right").click()
        ax.get_by_id("pane/1/instance/WoolSource").wait_until_visible()

        def focus_header(left):
            ui.screen.mouseMove(left + 30*scale, top + 17*scale)
            ui.screen.mousePress(1)
            ui.screen.mouseMove(5, 5)
            time.sleep(.5)
            ui.words()
            return frame(ui)

        active = focus_header(x)
        inactive = focus_header(middle)
        def contrast(image):
            low, high = image.convert("L").getextrema()
            return high - low

        for label, box in (("header", title), ("content", card)):
            if contrast(active.crop(box)) < 50 or contrast(inactive.crop(box)) >= contrast(active.crop(box)) * .5:
                raise AssertionError(f"Inactive pane {label} did not dim at 10%")
        ax.get_by_id("close_pane/1").click()
        ax.get_by_id("pane-divider/0").expect_absent()
        open_page(ui, app, "Interface")
        ax.get_by_id("preferences-customize-panes").click()
        keys = ("InactivePaneContentOpacity", "InactivePaneSurfaceOpacity")
        for key in keys:
            ax.get_by_id(key).run("fill", value="45")
            saved(ui, base, key, 45)
        ax.get_by_id(keys[0]).run("fill", value="1")
        saved(ui, base, keys[0], 10)
        saved(ui, base, keys[1], 45)
        for index, key in enumerate(keys):
            if index:
                ax.get_by_id(keys[0]).run("fill", value="45")
                saved(ui, base, keys[0], 45)
            ax.get_by_id("preferences-reset/" + key).click()
            for target in keys:
                saved(ui, base, target, 70)
                ax.get_by_id("preferences-reset/" + target).expect_disabled()
        # Isolate the surface slider from content dimming for the pixel comparison.
        ax.get_by_id(keys[0]).run("fill", value="100")
        saved(ui, base, keys[0], 100)
        ax.get_by_id(keys[1]).run("fill", value="0")
        saved(ui, base, keys[1], 0)
        ui.stop(app, menu=False)
        ax = start(ui, app)
        _, rows = red_edge_rows(ui)
        top = min(rows)
        x, right = rows[top][0], rows[top][-1]
        middle = (x + right) // 2
        ax.get_by_id("split_pane_right").click()
        ax.get_by_id("pane/1/instance/WoolSource").wait_until_visible()
        shaded = focus_header(middle)
        ax.get_by_id("close_pane", name="Close Pane").wait_until_actionable()
        restored = focus_header(x)
        ax.get_by_id("pane-divider/0").wait_until_visible()
        canvas = shaded.getpixel((x + 40*scale, max(rows) + 4*scale))
        header = (x + 8*scale, top + 6*scale, x + 125*scale, top + 28*scale)
        border = (x + 40*scale, top, middle - 40*scale, top + 2*scale)
        body = (x + 12*scale, top + 50*scale, middle - 25*scale, max(rows) - 20*scale)
        header_background = (x + 8*scale, top + 2*scale, middle - 25*scale, top + 5*scale)
        for label, box in (("header", header_background), ("border", border)):
            sample = shaded.crop(box)
            difference = max(max(abs(lo - c), abs(hi - c))
                             for (lo, hi), c in zip(sample.getextrema(), canvas))
            if difference > 10:
                raise AssertionError(f"Inactive {label} differs from canvas {canvas} "
                                     f"(range {sample.getextrema()}, delta {difference})")
        for label, box in (("header content", header), ("library content", body)):
            baseline = contrast(restored.crop(box))
            if baseline < 50 or contrast(shaded.crop(box)) < .9 * baseline:
                raise AssertionError(f"Surface opacity faded the {label}")
        focus_header(middle)
        ax.get_by_id("close_pane/1").click()
        ax.get_by_id("pane-divider/0").expect_absent()


def icon_settings(ui, app):
    with preserve_workspace(ui, app, playable=False) as root, preferences(ui, app, root) as base:
        ui.shell(base + """sed -i '' '/^TabUseMinecraftUsername=/d' "$localcfg" """)
        ax = start(ui, app)
        open_page(ui, app, "Interface")
        ax.get_by_id("launcher-settings-search").fill("tab icon")
        ax.get_by_id("preferences-navigation/Interface").click()
        title_toggle = ax.get_by_id("preferences-toggle/TabUseMinecraftUsername")
        title_toggle.click()
        title_toggle.expect_checked()
        saved(ui, base, "TabUseMinecraftUsername", "true")
        for value in ("active-panes", "active-tabs", "always", "never"):
            ax.get_by_id("TabIconColor").click()
            ax.get_by_id("TabIconColor/" + value).click()
            saved(ui, base, "TabIconColor", value)
        slider = ax.get_by_id("TabIconCount", name="Show tab icons")
        slider.run("visible", role="AXSlider")
        for count in (0, 1, 2, 3, 1):
            # The guest helper reads text AXValue only. Check numeric writes on disk.
            slider.run("fill", value=str(count))
            saved(ui, base, "TabIconCount", count)
        ui.stop(app, menu=False)
        ax = start(ui, app)
        open_page(ui, app, "Interface")
        ax.get_by_id("launcher-settings-search").fill("tab icon")
        ax.get_by_id("preferences-navigation/Interface").click()
        saved(ui, base, "TabUseMinecraftUsername", "true")
        title_toggle.expect_checked()
        title_toggle.click()
        saved(ui, base, "TabUseMinecraftUsername", "false")
        saved(ui, base, "TabIconColor", "never")
        slider.focus()
        ui.key("right")
        saved(ui, base, "TabIconCount", 2)


def frame(ui):
    time.sleep(.5)
    ui.words()
    return Image.open(BytesIO(ui.frame)).convert("RGB")


def changed_columns(before, after):
    # Follow the full-height divider. Ignore local changes in text, icons and the clock.
    difference = ImageChops.difference(before, after).convert("L")
    width, height = difference.size
    pixels = difference.load()
    return [x for x in range(width // 4, 3 * width // 4)
            if sum(pixels[x, y] > 3 for y in range(height)) > height // 3]


def compact_split(ui, app):
    from ..instance_settings.window_size import guest_check, window_fixture
    from ..launching.environments import library_groups
    from ..workspace.pane_regression import configure, library

    # The split halves the visible grid. Keep the tagged card in the first
    # row independently of the previous window size and other test instances.
    with (window_fixture(ui, app, playable=False) as root, library_groups(ui, app, root),
          preferences(ui, app, root) as base):
        configure(ui, base, "compact", "always")
        guest_check(ui, base + r"""
            sed -Ei '' '/^(RestoreWorkspace|InactivePaneSurfaceOpacity)=/d' "$localcfg"
            printf '\nRestoreWorkspace=false\nInactivePaneSurfaceOpacity=100\n' >> "$localcfg"
        """, "Could not prepare the compact split")
        ax = start(ui, app)
        controls = {
            "zoom_pane": "Zoom Pane", "toggle_float_pane": "Float Pane",
            "split_pane_right": "Split Right", "split_pane_down": "Split Down", "close_pane": "Close Pane",
        }
        ax.get_by_id("zoom_pane", name="Zoom Pane").expect_disabled()
        ax.get_by_id("toggle_float_pane", name="Float Pane").expect_disabled()
        ax.get_by_id("move_pane_to_new_tab").expect_absent()
        ax.get_by_id("split_pane_right", name="Split Right").click()
        for index in (0, 1):
            library(ax, index).wait_until_visible()
            print("Compact split library visible in pane", index, flush=True)
            ax.get_by_id(f"pane/{index}/instance/WoolSource").wait_until_visible()
            print("Compact split card visible in pane", index, flush=True)
            for key, label in controls.items():
                control = ax.get_by_id(key if index == 0 else key + "/1", name=label)
                role = "AXCheckBox" if key in ("toggle_float_pane", "zoom_pane") else "AXButton"
                if not {role, "id", "AXPress"}.issubset(control.wait_until_actionable().inspect()):
                    raise AssertionError("Expected an identified pane button with AXPress")
        print("Verified single-pane Float and disabled Zoom and ten unique split actions", flush=True)
        divider = ax.get_by_id("pane-divider/0", name="Resize columns")
        divider.run("visible", role="AXSlider")
        divider.focus()
        # Establish keyboard focus styling before comparing the rendered edges.
        ui.key("left")
        ui.key("right")
        before = frame(ui)
        ui.key("right")
        moved = frame(ui)
        ui.key("left")
        restored = frame(ui)
        columns = changed_columns(before, moved)
        restored_columns = changed_columns(before, restored)
        print("Changed columns after resize and restore", len(columns), len(restored_columns), flush=True)
        if not columns or columns[-1] - columns[0] < 20 or restored_columns:
            raise AssertionError("Keyboard resize did not move and restore the Compact divider")
        # The initial split is 50%, and each arrow key changes its ratio by 5%.
        # Compare the AX writes to the corresponding keyboard layouts in memory.
        for percent, reference in ((55, moved), (50, restored)):
            divider.run("fill", value=str(percent))
            if changed_columns(reference, frame(ui)):
                raise AssertionError(f"AX resize disagreed with keyboard layout at {percent}%")
        print("Verified keyboard and AX resize at 50% and 55% in memory", flush=True)
        ax.get_by_id("close_pane/1").click()
        divider.expect_absent()
        ax.get_by_id("pane/1/instance/WoolSource").expect_absent()
        ax.get_by_id("instance/WoolSource").wait_until_visible()
        ax.get_by_id("zoom_pane").expect_disabled()


TOOLBAR_SIDES = ("above", "left", "right", "below")


def prepare_toolbar(ui, base):
    from ..workspace.pane_regression import configure

    configure(ui, base, "compact", "hover")
    ui.shell(base + r"""
        sed -Ei '' '/^(RestoreWorkspace|ToolbarBehavior|LeftToolbarWidth|RightToolbarWidth)=/d' "$localcfg"
        printf '\nRestoreWorkspace=false\nToolbarBehavior=always\nLeftToolbarWidth=225\nRightToolbarWidth=225\n' >> "$localcfg"
    """)


def toolbar_choice(ui, ax, base, scale, key, value, *, anchor=None, checked=None):
    from ..workspace.pane_regression import center

    target = anchor if anchor is not None else ax.get_by_id("workspace-toolbar")
    bar = target.frame()
    point = (bar[0]+180, center(bar)[1]) if bar[2] > 400 else center(bar)
    print("Choosing", key, value, "from toolbar frame", bar, flush=True)
    ui.screen.mouseMove(point[0]*scale, point[1]*scale)
    time.sleep(.35)
    ui.screen.mousePress(3)
    ax.get_by_id("toolbar-menu/customize-view").wait_until_actionable().click()
    ax.get_by_id("toolbar-menu/toolbar-layout").wait_until_actionable().click()
    if checked:
        ax.get_by_id("toolbar-menu/" + checked).expect_checked()
    ax.get_by_id("toolbar-menu/ToolbarBehavior/hover").expect_absent()
    ax.get_by_id(f"toolbar-menu/{key}/{value}").click()
    saved(ui, base, key, value)
    ax.get_by_id("toolbar-menu/customize-view").expect_absent()


def toolbar_edge(host, side):
    x, y, w, h = host
    return {"above": (x+w//2, y+6), "below": (x+3*w//4, y+h-4),
            "left": (x+3, y+h//2), "right": (x+w-4, y+h//2)}[side]


def visible_toolbar(ax, host, side):
    ax.get_by_id("workspace-tab/0").wait_until_visible(5)
    ax.get_by_id("new-tab").wait_until_actionable()
    x, y, w, h = ax.get_by_id("workspace-toolbar").frame()
    ex, ey = toolbar_edge(host, side)
    if not (x <= ex < x+w and y <= ey < y+h and (h > w) == (side in ("left", "right"))):
        raise AssertionError(f"Expected {side} toolbar, measured {(x, y, w, h)} in {host}")
    return x, y, w, h


def traffic_lights(ui, ax, host, scale, visible, centers=None):
    # Use native window coordinates. The guest AX helper does not expose AXSubrole.
    # Detect the active red and green controls, then measure all three discs
    # without depending on hue (Minimize and inactive lights can be gray).
    from ..workspace.pane_regression import guest_pixels

    x, y = host[:2]
    deadline = time.monotonic() + 3
    while True:
        image = guest_pixels(ui).crop((x*scale, y*scale, (x+90)*scale, (y+44)*scale)).resize((90, 44))
        red, green = [], []
        for column in range(6, 82):
            for row in range(6, 36):
                r, g, b = image.getpixel((column, row))
                if r > 170 and r > g+65 and r > b+50:
                    red.append((column, row))
                if g > 135 and g > r+50 and g > b+40:
                    green.append((column, row))

        if visible and min(len(red), len(green)) >= 40:
            left, right = (tuple(round(sum(axis)/len(axis)) for axis in zip(*points))
                           for points in (red, green))
            if 34 <= right[0]-left[0] <= 46 and abs(right[1]-left[1]) <= 1:
                middle = tuple((a+b)//2 for a, b in zip(left, right))
                centers = left, middle, right

        def contrast(cx, cy):
            # Compare the center with the surrounding background on both axes.
            def color(dx, dy):
                return image.getpixel((cx+dx, cy+dy))
            inner = color(0, 0)
            return sorted(max(abs(a-b) for a, b in zip(inner, color(dx, dy)))
                          for dx, dy in ((8, 0), (-8, 0), (0, 8), (0, -8)))[1]

        differences = [contrast(*point) for point in centers] if centers else []
        if visible and differences and min(differences) >= 7:
            break
        # The first side tab or pane heading can occupy the former light positions.
        # Reject a remaining three-disc pattern as well as either active color.
        if not visible and max(len(red), len(green)) < 32 and not all(d >= 7 for d in differences):
            break
        if time.monotonic() >= deadline:
            raise AssertionError(f"Expected traffic lights visible={visible}, red/green counts "
                                 f"{len(red)}/{len(green)}, disc contrasts {differences}")
        time.sleep(.15)
    buttons = sum(row.startswith("1,AXButton,") for row in ax.tree())
    if buttons != (3 if visible else 0):
        raise AssertionError(f"Unexpected native AX button count {buttons} with visible={visible}")
    print("Traffic lights", visible, "disc contrasts", differences, "native AX buttons", buttons, flush=True)
    return centers


def check_side_header(ax, side, bar, host, lights):
    from ..workspace.pane_regression import center, right

    keys = [f"toggle-{side}-sidebar", "open-command-palette", "toggle-instance-sidebar"]
    if side == "right":
        keys.reverse()
    buttons = [ax.get_by_id(key).wait_until_actionable().frame() for key in keys]
    print(side, "toolbar buttons", dict(zip(keys, buttons)), flush=True)
    for button in buttons:
        if not (bar[0] <= button[0] and right(button) <= right(bar)
                and abs(center(button)[1] - (host[1] + lights[0][1])) <= 3):
            raise AssertionError(f"{side} header control outside toolbar or off center: {button}, {bar}")
    for first, second in zip(buttons, buttons[1:]):
        if not -1 <= second[0] - right(first) <= 4:
            raise AssertionError(f"Expected adjacent controls in order {keys}, got {buttons}")
    if side == "right":
        panel = ax.get_by_id("instance-sidebar").wait_until_visible().frame()
        for x, y in lights:
            if not (panel[0] <= host[0]+x < right(panel)
                    and panel[1] <= host[1]+y < panel[1]+panel[3]):
                raise AssertionError(f"Window controls {lights} must sit over the left instance sidebar {panel} in {host}")


def toolbar_layout(ui, app):
    from ..workspace import pointer_scale
    from ..workspace.pane_regression import center, library, native_frame, pixels

    with preserve_workspace(ui, app, playable=False) as root, preferences(ui, app, root) as base:
        prepare_toolbar(ui, base)
        ui.shell(base + """sed -i '' 's/^ToolbarBehavior=.*/ToolbarBehavior=hover/' "$localcfg" """)
        ax = start(ui, app)
        host = native_frame(ui)
        scale = pointer_scale(ui)
        initial = library(ax, 0).frame()
        visible_toolbar(ax, host, "above")
        for side in ("left", "right", "below", "above"):
            toolbar_choice(ui, ax, base, scale, "ToolbarLayout", side, checked="ToolbarBehavior/always")
            ui.screen.mouseMove(*pixels(center(host), scale))
            time.sleep(.6)
            bar = visible_toolbar(ax, host, side)
            lights = traffic_lights(ui, ax, host, scale, True)
            pane = library(ax, 0).frame()
            print("Always toolbar and Library frames", side, bar, pane, flush=True)
            x, y, w, h = bar
            px, py, pw, ph = pane
            if min(x+w, px+pw)-max(x, px) > 2 and min(y+h, py+ph)-max(y, py) > 2:
                raise AssertionError("Always toolbar covered the Library")
            if side in ("left", "right"):
                check_side_header(ax, side, bar, host, lights)
                if side == "right":
                    ax.get_by_id("toggle-instance-sidebar", name="Hide Instance Sidebar").click()
                    ax.get_by_id("instance-sidebar").expect_absent()
                    visible_toolbar(ax, host, side)
                    ax.get_by_id("toggle-instance-sidebar", name="Show Instance Sidebar").click()
                    ax.get_by_id("instance-sidebar").wait_until_visible()
                    check_side_header(ax, side, bar, host, lights)
                toggle = ax.get_by_id(f"toggle-{side}-sidebar")
                toggle.click()
                ax.get_by_id("workspace-tab/0").expect_absent()
                if side == "right" and abs(library(ax, 0).frame()[1] - py) > 1:
                    raise AssertionError("Collapsing the right rail moved the Library vertically")
                toolbar_choice(ui, ax, base, scale, "ToolbarBehavior", "always", anchor=toggle)
                visible_toolbar(ax, host, side)
        if library(ax, 0).frame() != initial:
            raise AssertionError("Switching back to Above did not restore Library geometry")
        toolbar_choice(ui, ax, base, scale, "ToolbarLayout", "below")
        ui.stop(app, menu=False)
        ax = start(ui, app)
        visible_toolbar(ax, native_frame(ui), "below")
        saved(ui, base, "ToolbarLayout", "below")
        from ..workspace.pane_regression import change_appearance
        change_appearance(ui, app, ax, base, style="comfortable", header="always")
        host = native_frame(ui)
        for side in ("below", "above"):
            if side == "above":
                toolbar_choice(ui, ax, base, scale, "ToolbarLayout", side)
            toolbar_choice(ui, ax, base, scale, "ToolbarBehavior", "hidden")
            ui.screen.mouseMove(*pixels(center(host), scale))
            tab = ax.get_by_id("workspace-tab/0")
            tab.expect_absent()
            title = ax.get_by_id("pane-drag-handle/0")
            body = library(ax, 0).frame()
            collapsed = title.frame()
            print(side, "Comfortable hidden title and Library", collapsed, body, flush=True)
            if not (0 <= collapsed[0]-body[0] <= 16 and 0 <= collapsed[1]-host[1] <= 22):
                raise AssertionError("Hidden toolbar left reserved window-control space in the pane heading")
            ui.key("meta-alt-m")
            visible_toolbar(ax, host, side)
            if library(ax, 0).frame() != body:
                raise AssertionError("Focus Tab Bar moved the Comfortable Library")
            ui.key("esc")
            tab.expect_absent()
            if title.frame() != collapsed or library(ax, 0).frame() != body:
                raise AssertionError("Escape did not restore the full pane heading")
            ui.key("meta-alt-m")
            visible_toolbar(ax, host, side)
            toolbar_choice(ui, ax, base, scale, "ToolbarBehavior", "always")
        check_narrow_right(ui, ax, base, scale)


def resize_launcher(ui, scale, width):
    from ..workspace.pane_regression import center, drag, native_frame, right

    before = native_frame(ui)
    start = right(before)-2, center(before)[1]
    drag(ui, start, (before[0]+width-2, start[1]), scale=scale)
    actual = native_frame(ui)
    if abs(actual[2]-width) > 2 or actual[:2] != before[:2]:
        raise AssertionError(f"Launcher resize missed {width}pt target: {before} to {actual}")
    return actual


def check_narrow_right(ui, ax, base, scale):
    from ..workspace.pane_regression import center, library, native_frame, pixels, right

    host = native_frame(ui)
    for side in ("left", "right"):
        toolbar_choice(ui, ax, base, scale, "ToolbarLayout", side)
        bar = visible_toolbar(ax, host, side)
        lights = traffic_lights(ui, ax, host, scale, True)
        check_side_header(ax, side, bar, host, lights)
        # Comfortable has a 34pt heading and a 1pt border around the Library.
        _, y, _, height = library(ax, 0).frame()
        top = y - host[1] - 34 - 1
        bottom = host[1] + host[3] - y - height - 1
        print("Comfortable outer margins", side, top, bottom, flush=True)
        if max(abs(top - 8), abs(bottom - 8), abs(top - bottom)) > 1:
            raise AssertionError(f"Uneven Comfortable {side} margins: top {top}, bottom {bottom}")
    ax.get_by_id("instance/WoolSource").click()
    sidebar = ax.get_by_id("instance-sidebar", name="Selected instance: WoolSource")
    sidebar.wait_until_visible()
    toolbar_choice(ui, ax, base, scale, "ToolbarBehavior", "hidden")
    original = native_frame(ui)
    host = resize_launcher(ui, scale, 640)
    ui.screen.mouseMove(*pixels(center(host), scale))
    time.sleep(.6)
    title = ax.get_by_id("pane-drag-handle/0")

    def geometry():
        return sidebar.frame(), title.frame(), library(ax, 0).frame()

    try:
        check_rail(ax, host, "right", False)
        initial = geometry()
        panel, handle, body = initial
        offsets = tuple(frame[1]-host[1] for frame in initial)
        print("Narrow Hidden Right sidebar/title/body offsets", offsets, "frames", initial, flush=True)
        if not (-2 <= offsets[0] <= 10 and 0 <= offsets[1] <= 22 and 28 <= offsets[2] <= 48):
            raise AssertionError("Hidden Right inserted an extra toolbar row above content")
        if panel[2] < 190 or right(panel) > body[0] or handle[0] < body[0]:
            raise AssertionError("The narrow instance sidebar and pane heading overlap")
        ax.get_by_id("toggle-instance-sidebar").expect_absent()
        ui.key("meta-alt-m")
        check_rail(ax, host, "right", True)
        lights = traffic_lights(ui, ax, host, scale, True)
        check_side_header(ax, "right", visible_toolbar(ax, host, "right"), host, lights)
        artwork = ax.get_by_id("sidebar-change-icon").frame()
        for x, y in lights:
            if not (artwork[0] <= host[0]+x < right(artwork)
                    and artwork[1] <= host[1]+y < artwork[1]+artwork[3]):
                raise AssertionError(f"Window controls must overlay the instance artwork: {lights}, {artwork}")
        if geometry() != initial:
            raise AssertionError("Window controls covered or moved the narrow pane")
        ui.key("esc")
        check_rail(ax, host, "right", False)
        if geometry() != initial:
            raise AssertionError("Dismissing controls changed the narrow layout")
    finally:
        if resize_launcher(ui, scale, original[2]) != original:
            raise AssertionError("Original launcher frame was not restored")


def check_rail(ax, host, side, expanded):
    x, y, width, height = visible_toolbar(ax, host, side)
    for key in ("open-launcher-settings", "account-manager"):
        control = ax.get_by_id(key).wait_until_actionable().frame()
        if not (x <= control[0] < x+width and y+height-70 <= control[1] < y+height):
            raise AssertionError(f"{side} rail lost its bottom {key} button")
    toggle = ax.get_by_id(f"toggle-{side}-sidebar")
    if expanded:
        toggle.wait_until_actionable()
    else:
        toggle.expect_absent()
    slider = ax.get_by_id(f"{side}-sidebar-resize", name=side.title()+" sidebar width")
    slider.run("visible", role="AXSlider")
    return slider


def toolbar_behavior(ui, app):
    from ..instance_settings.window_layout_guards import fixture_paths, set_dimensions
    from ..modpacks.import_launch import request_client_quit
    from ..workspace import pointer_scale
    from ..workspace.pane_regression import center, launch_game, library, live_owner, native_frame, pixels

    with preserve_workspace(ui, app) as root, preferences(ui, app, root) as base:
        prepare_toolbar(ui, base)
        fixture = fixture_paths(base)
        set_dimensions(ui, fixture, 800, 500)
        ui.shell(fixture + r"""printf '\nOverrideJavaArgs=true\nJvmArgs=-XX:TieredStopAtLevel=1\n' >> "$cfg" """)
        ax = start(ui, app)
        scale = pointer_scale(ui)
        x, y, _, _ = library(ax, 0).frame()
        ui.screen.mouseMove((x+25)*scale, (y+18)*scale)
        ax.get_by_id("split_pane_right").wait_until_actionable().click()
        owner = launch_game(ui, ax, fixture, ax.get_by_id("pane/0/instance/WoolSource"))
        try:
            # Activate the launcher from the empty Library area after Java took focus.
            x, y, width, height = library(ax, 1).frame()
            ui.screen.mouseMove((x+width//2)*scale, (y+height-35)*scale)
            ui.screen.mousePress(1)
            time.sleep(.8)
            host = native_frame(ui)
            tab = ax.get_by_id("workspace-tab/0")

            def placement():
                pane, game = library(ax, 1).frame(), native_frame(ui, owner)
                if min(*pane[2:], *game[2:]) < 80:
                    raise AssertionError("Missing Library or tagged Minecraft window")
                return pane, game

            def stable(expected):
                actual = placement()
                if actual != expected:
                    raise AssertionError(f"Temporary toolbar changed pane geometry {expected} to {actual}")

            def away():
                ui.screen.mouseMove(*pixels(center(host), scale))
                time.sleep(.7)

            for side in TOOLBAR_SIDES:
                if side != "above":
                    toolbar_choice(ui, ax, base, scale, "ToolbarLayout", side, checked="ToolbarBehavior/always")
                visible_toolbar(ax, host, side)
                lights = traffic_lights(ui, ax, host, scale, True)
                vertical = side in ("left", "right")

                if side == "right":
                    ax.get_by_id("toggle-instance-sidebar", name="Show Instance Sidebar").click()
                    ax.get_by_id("instance-sidebar").wait_until_visible()
                    away()
                    check_side_header(ax, side, visible_toolbar(ax, host, side), host, lights)
                    expanded = placement()
                    ax.get_by_id("toggle-right-sidebar", name="Hide Right Sidebar").click()
                    tab.expect_absent()
                    away()
                    resized = placement()
                    if any(abs(before[1] - after[1]) > 1 or after[2] <= before[2]
                           for before, after in zip(expanded, resized)):
                        raise AssertionError(f"Right rail collapse moved or failed to widen panes: {expanded} to {resized}")
                    reopen = ax.get_by_id("toggle-right-sidebar", name="Show Right Sidebar")
                    ui.screen.mouseMove(*pixels(center(reopen.wait_until_actionable().frame()), scale))
                    ui.screen.mousePress(1)
                    tab.wait_until_visible()
                    away()
                    stable(expanded)
                    ax.get_by_id("toggle-instance-sidebar", name="Hide Instance Sidebar").click()
                    ax.get_by_id("instance-sidebar").expect_absent()
                    away()

                def collapsed():
                    if vertical:
                        check_rail(ax, host, side, False)
                    else:
                        tab.expect_absent()
                    traffic_lights(ui, ax, host, scale, False, lights)

                toolbar_choice(ui, ax, base, scale, "ToolbarBehavior", "hidden", checked="ToolbarLayout/"+side)
                away()
                collapsed()
                original = placement()
                ui.screen.mouseMove(*pixels(toolbar_edge(host, side), scale))
                time.sleep(.7)
                collapsed()
                stable(original)
                away()
                collapsed()
                stable(original)
                ui.key("meta-alt-m")
                visible_toolbar(ax, host, side)
                lights = traffic_lights(ui, ax, host, scale, True, lights)
                stable(original)
                if vertical:
                    check_rail(ax, host, side, True)
                ui.key("esc")
                collapsed()
                stable(original)
                if vertical:
                    slider = check_rail(ax, host, side, False)
                    for width in (245, 225):
                        slider.run("fill", value=str(width))
                        saved(ui, base, side.title()+"ToolbarWidth", str(width))
                        if visible_toolbar(ax, host, side)[2] != width:
                            raise AssertionError("Side rail did not reflect its saved width")
                        time.sleep(.5)
                        resized = placement()
                        print(side, "hidden rail", width, "content", resized, flush=True)
                        if width == 245 and any(a[2] >= b[2] for a, b in zip(resized, original)):
                            raise AssertionError("A wider hidden-mode rail did not shrink both panes")
                    stable(original)
                if side == "right":
                    narrow = resize_launcher(ui, scale, 640)
                    away()
                    try:
                        small = placement()
                        game = small[1]
                        if game[0]-narrow[0] > 12 or game[1]-narrow[1] > 12:
                            raise AssertionError(f"Game did not occupy the controls area: {game} in {narrow}")
                        check_rail(ax, narrow, side, False)
                        ui.key("meta-alt-m")
                        check_rail(ax, narrow, side, True)
                        traffic_lights(ui, ax, narrow, scale, True)
                        stable(small)
                        ui.key("esc")
                        check_rail(ax, narrow, side, False)
                        stable(small)
                        print("Narrow Hidden Right native and Library frames stable", small, flush=True)
                    finally:
                        if resize_launcher(ui, scale, host[2]) != host:
                            raise AssertionError("Launcher did not recover after narrow game check")
                    stable(original)
                print(side, "hidden", "edge and keyboard checked, stable frames", original, flush=True)
                # Use the revealed toolbar to select the next preference.
                ui.key("meta-alt-m")
                visible_toolbar(ax, host, side)
                toolbar_choice(ui, ax, base, scale, "ToolbarBehavior", "always", checked="ToolbarBehavior/hidden")
                away()
                visible_toolbar(ax, host, side)
            if live_owner(ui, fixture) != owner:
                raise AssertionError("Layout changes replaced the tagged client")
        finally:
            request_client_quit(ui, fixture)
