# SPDX-License-Identifier: GPL-3.0-only
"""Check Interface preferences and Compact split controls with a disposable library."""
from io import BytesIO
import time

from PIL import Image, ImageChops

from . import open_page
from .sorting import preferences
from ..launching.stop import preserve_workspace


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
        ax = start(ui, app)
        open_page(ui, app, "Interface")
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
    def customize():
        ax = start(ui, app)
        open_page(ui, app, "Interface")
        ax.get_by_id("preferences-customize-panes").click()
        return ax

    with preserve_workspace(ui, app, playable=False) as root, preferences(ui, app, root) as base:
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


def red_edge_rows(ui, *, min_width=None):
    # Measure the long red horizontal strokes, ignoring text and icons.
    ui.words()
    active = frame(ui)
    pixels = active.load()
    rows = {}
    for y in range(active.height):
        xs = [x for x in range(active.width)
              if pixels[x, y][0] - max(pixels[x, y][1:]) > 105]
        if len(xs) > (min_width or active.width // 4):
            rows[y] = xs
    if len(rows) != 4:
        raise AssertionError(f"Expected two 2px horizontal edges, got {len(rows)} red rows")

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
    print("Verified 2px edges, dimming and focus recovery", flush=True)


def inactive_opacity(ui, app):
    with preserve_workspace(ui, app, playable=False) as root, preferences(ui, app, root) as base:
        ui.shell(base + r"""
            sed -Ei '' '/^(InterfaceStyle|ColorScheme|DarkTheme|Theme)=/d' "$localcfg"
            printf '\nInterfaceStyle=classic\nColorScheme=dark\nDarkTheme=dark\nTheme=dark\n' >> "$localcfg"
            sed -Ei '' '/^(PaneStyle|PaneHeaderBehavior|ToolbarLayout|ShowPaneSplitRight|ShowPaneClose|PaneActiveEdges|PaneHighlightColor|PaneHighlightOpacity|InactivePaneContentOpacity|InactivePaneSurfaceOpacity)=/d' "$localcfg"
            printf '%s\n' PaneStyle=comfortable PaneHeaderBehavior=always ToolbarLayout=above \
                PaneActiveEdges=true PaneHighlightColor=red PaneHighlightOpacity=100 \
                InactivePaneContentOpacity=10 InactivePaneSurfaceOpacity=100 >> "$localcfg"
        """)
        ax = start(ui, app)
        # Locate the single pane before splitting it evenly. Only sample inside
        # the left pane, away from changing borders, controls and the divider.
        _, rows = red_edge_rows(ui)
        top = min(rows)
        x, right = rows[top][0], rows[top][-1]
        middle = (x + right) // 2
        title = (x + 4, top + 6, x + 125, top + 28)
        card = (x + 12, top + 50, middle - 25, max(rows) - 20)
        ax.get_by_id("split_pane_right").click()
        ax.get_by_id("pane/1/instance/WoolSource").wait_until_visible()

        def focus_header(left):
            ui.screen.mouseMove(left + 30, top + 17)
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
            reset = ax.get_by_id("preferences-reset/" + key)
            reset.click()
            saved(ui, base, key, 100)
            saved(ui, base, keys[1 - index], 45 if index == 0 else 100)
            reset.expect_disabled()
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
        canvas = shaded.getpixel((x + 40, max(rows) + 4))
        header = (x + 8, top + 6, x + 125, top + 28)
        border = (x + 40, top, middle - 40, top + 2)
        body = (x + 12, top + 50, middle - 25, max(rows) - 20)
        header_background = (x + 8, top + 2, middle - 25, top + 5)
        for box in (header_background, border):
            difference = max(max(abs(lo - c), abs(hi - c))
                             for (lo, hi), c in zip(shaded.crop(box).getextrema(), canvas))
            if difference > 10:
                raise AssertionError(f"Inactive header or border differs from canvas (delta {difference})")
        for label, box in (("header content", header), ("library content", body)):
            baseline = contrast(restored.crop(box))
            if baseline < 50 or contrast(shaded.crop(box)) < .9 * baseline:
                raise AssertionError(f"Surface opacity faded the {label}")
        focus_header(middle)
        ax.get_by_id("close_pane/1").click()
        ax.get_by_id("pane-divider/0").expect_absent()


def icon_settings(ui, app):
    with preserve_workspace(ui, app, playable=False) as root, preferences(ui, app, root) as base:
        ax = start(ui, app)
        open_page(ui, app, "Interface")
        ax.get_by_id("launcher-settings-search").fill("tab icon")
        ax.get_by_id("preferences-navigation/Interface").click()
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
    with preserve_workspace(ui, app, playable=False) as root, preferences(ui, app, root) as base:
        ui.shell(base + r"""
            # The ten-action check needs the default button set regardless of prior customization.
            sed -Ei '' '/^(PaneStyle|PaneHeaderBehavior|PaneAnimation|ToolbarLayout|InactivePaneSurfaceOpacity|ShowPaneSplitRight|ShowPaneSplitDown|ShowPaneMove|ShowPaneZoom|ShowPaneClose)=/d' "$localcfg"
            printf '\nPaneStyle=compact\nPaneHeaderBehavior=always\nPaneAnimation=off\nToolbarLayout=above\nInactivePaneSurfaceOpacity=100\n' >> "$localcfg"
        """)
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
            ax.get_by_id(f"pane/{index}/instance/WoolSource").wait_until_visible()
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
