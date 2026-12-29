# SPDX-License-Identifier: GPL-3.0-only
from subprocess import CalledProcessError
import time


def quit_with_settings(ui, app):
    from ..java.instance_download import editor_close_position
    from ..launcher_settings import open_page

    try:
        ui.shell('"$HOME/SheepQA/runtime/window-kvo"')
    except CalledProcessError as error:
        raise AssertionError(f"AppKit window observation check exited with status {error.returncode}") from None
    ax = ui.ax(app)
    try:
        for page in ("General", "Shortcuts"):
            ui.launch(app)
            ax.get_by_id("pane/0/library").wait_until_visible(45)
            open_page(ui, app, page)
            print(f"Quitting from the application menu with {page} open", flush=True)
            ui.stop(app)
        ui.launch(app)
        ax.get_by_id("pane/0/library").wait_until_visible(45)
        open_page(ui, app, "General")
        position = editor_close_position(ui, preferences=True)
        ui.screen.mouseMove(*position)
        ui.screen.mousePress(1)
        ax.get_by_id("launcher-settings-search").expect_absent(20)
        ax.get_by_id("pane/0/library").wait_until_visible(20)
        open_page(ui, app, "General")
        print("Quitting after closing and reopening General", flush=True)
        ui.stop(app)
    finally:
        if ui.process and ui.process.poll() is None:
            ui.stop(app, menu=False)


def library_menu(ax, item, name, *, pane=0):
    library = ax.get_by_id(f"pane/{pane}/library", name="Installed instances")
    if not {"AXGroup", "id", "AXPress"}.issubset(library.wait_until_actionable(45).inspect()):
        raise AssertionError("Library pane lacks the context-menu accessibility action")
    library.click()
    menu = f"pane/{pane}/library-menu"
    ax.get_by_id(menu).wait_until_visible()
    option = ax.within(menu).get_by_id(f"{menu}/{item}", name=name)
    if not {"AXMenuItem", "id", "AXPress"}.issubset(option.wait_until_actionable().inspect()):
        raise AssertionError("Library menu item lacks accessible action semantics")
    option.click()


def open_creation(ax):
    library_menu(ax, "new-instance", "New Instance")
    ax.get_by_id("creation-dialog", name="Create Instance").wait_until_visible()
    return ax.within("creation-dialog")


def window_controls(ui):
    return tuple(map(int, ui.shell('"$HOME/SheepQA/runtime/window-bounds" fullscreen-control').split()))


def pointer_scale(ui):
    """AppKit reports points, while the guest VNC pointer uses framebuffer pixels."""
    from io import BytesIO
    from PIL import Image

    width, height = map(int, ui.shell('"$HOME/SheepQA/runtime/window-bounds" screen').split())
    ui.words()
    with Image.open(BytesIO(ui.frame)) as frame:
        for scale in (1, 2):
            if frame.size == (width * scale, height * scale):
                return scale
    raise RuntimeError("Guest framebuffer does not match the display bounds")


def native_control_position(ui, x, y, *, fullscreen=False):
    from io import BytesIO
    from PIL import Image

    scale = pointer_scale(ui)
    ui.screen.mouseMove((x + 92) * scale, (y + 8) * scale)
    deadline = time.monotonic() + 8
    while time.monotonic() < deadline:
        time.sleep(.25)
        ui.words()
        image = Image.open(BytesIO(ui.frame)).convert("RGB")
        left, right = (42, 94) if fullscreen else (5, 43)
        candidates = []
        for i in range(max(0, (x+left)*scale), min(image.width, (x+right)*scale)):
            for j in range(max(0, (y+3)*scale), min(image.height, (y+42)*scale)):
                r,g,b = image.getpixel((i,j))
                if (g > 130 and g > r+50 and g > b+30) if fullscreen else (r > 175 and r > g+60 and r > b+60):
                    candidates.append((i,j))
        if len(candidates) >= 12 * scale * scale:
            xs, ys = zip(*candidates)
            if max(xs)-min(xs) <= 19*scale and max(ys)-min(ys) <= 19*scale:
                return round(sum(xs)/len(xs)), round(sum(ys)/len(ys))
    raise AssertionError("Could not identify a unique native window control.")


def tab_count(ui, expected):
    tabs = ui.ax("sheep").within("workspace-tabs")
    deadline = time.monotonic() + 12
    while time.monotonic() < deadline:
        count = sum(",AXRadioButton,id" in row for row in tabs.tree())
        if count == expected:
            for index in range(expected):
                tabs.get_by_id(f"workspace-tab/{index}", name="Sheep Launcher").wait_until_visible()
            return
        time.sleep(.25)
    raise AssertionError(f"Expected {expected} library tabs, found {count}")


def first_run_appearance(ui, app):
    from ..launcher_settings.interface import saved
    from ..launcher_settings.sorting import preferences
    from ..launching.stop import preserve_workspace

    with preserve_workspace(ui, app, playable=False) as root, preferences(ui, app, root) as base:
        ui.shell(base + r"""
            sed -Ei '' '/^(OnboardingComplete|ColorScheme|LightTheme|DarkTheme|Theme|InterfaceStyle|ToolbarLayout|ToolbarBehavior|ShowCommandPalette)=/d' "$localcfg"
            printf '\n%s\n' OnboardingComplete=false ColorScheme=dark DarkTheme=dark Theme=dark \
                InterfaceStyle=classic ToolbarLayout=above ToolbarBehavior=always ShowCommandPalette=true >> "$localcfg"
        """)
        ui.launch(app)
        ax = ui.ax(app)
        welcome = ax.get_by_id("onboarding", name="Welcome to Sheep Launcher!")
        welcome.wait_until_visible(45)
        ax.get_by_id("onboarding-continue", name="Continue").click()
        for key, value in (("ColorScheme", "light"), ("ColorScheme", "dark"), ("InterfaceStyle", "glass")):
            option = ax.get_by_id(f"preferences-appearance/{key}/{value}")
            if not {"AXRadioButton", "id", "AXPress"}.issubset(option.wait_until_actionable().inspect()):
                raise AssertionError("Missing onboarding choice accessibility action")
            option.click()
            option.expect_checked()
        toolbar = ax.get_by_id("onboarding-toolbar")
        for layout in ("above", "left", "below", "right"):
            option = ax.get_by_id(f"preferences-appearance/ToolbarLayout/{layout}")
            option.click()
            option.expect_checked()
            x, y, width, height = toolbar.frame()
            cx, cy, cw, ch = ax.get_by_id("preferences-appearance/ToolbarLayout").frame()
            if not {"above": y + height <= cy, "left": x + width <= cx,
                    "below": y >= cy + ch, "right": x >= cx + cw}[layout]:
                raise AssertionError(f"Toolbar did not move to {layout} during onboarding")
            if layout in ("left", "right"):
                _, pane_top, _, _ = ax.get_by_id("onboarding-page").frame()
                if abs(pane_top - y) > 10:
                    raise AssertionError("Side toolbar reserved a separate title bar above the pane")
        theme = ax.get_by_id("theme-card/builtin/catppuccin-frappe")
        theme.click()
        theme.expect_selected()
        ax.get_by_id("onboarding-back", name="Back").click()
        welcome.wait_until_visible()
        ax.get_by_id("onboarding-continue").click()
        ax.get_by_id("preferences-appearance/ToolbarLayout/right").expect_checked()
        saved(ui, base, "ToolbarLayout", "above")
        ax.get_by_id("onboarding-continue").click()
        ax.get_by_id("onboarding").expect_absent()
        for key, value in (("OnboardingComplete", "true"), ("InterfaceStyle", "glass"),
                           ("ColorScheme", "dark"), ("Theme", "builtin/catppuccin-frappe"),
                           ("ToolbarLayout", "right"), ("DarkTheme", "builtin/catppuccin-frappe")):
            saved(ui, base, key, value)
        ui.stop(app, menu=False)
        ui.launch(app)
        ax = ui.ax(app)
        ax.get_by_id("toggle-right-sidebar").wait_until_visible(45)
        ax.get_by_id("onboarding").expect_absent()
        ax.get_by_id("open-command-palette").click()
        ax.get_by_id("palette-command-search").fill("onboarding")
        ax.get_by_id("palette-onboarding").click()
        welcome.wait_until_visible()
        ax.get_by_id("onboarding-continue").click()
        ax.get_by_id("preferences-appearance/ToolbarLayout/left").click()
        ax.get_by_id("preferences-appearance/ColorScheme/light").click()
        ax.get_by_id("preferences-appearance/InterfaceStyle/classic").click()
        ax.get_by_id("onboarding-back").click()
        ax.get_by_id("onboarding-skip", name="Skip for now").click()
        ax.get_by_id("onboarding").expect_absent()
        saved(ui, base, "ToolbarLayout", "right")
        saved(ui, base, "ColorScheme", "dark")
        saved(ui, base, "InterfaceStyle", "glass")
        saved(ui, base, "Theme", "builtin/catppuccin-frappe")
        ax.get_by_id("toggle-right-sidebar").wait_until_visible()


def new_tab(ui, app):
    tab_count(ui, 1)
    ui.click("Tab", exact=True)
    ui.click("New Tab")
    tab_count(ui, 2)
    ui.click("Tab", exact=True)
    ui.click("Close Tab")
    tab_count(ui, 1)


def library_tab_center(ui):
    _, top = window_controls(ui)
    ui.words()
    titles = [(x, y) for title, x, y in ui.labels if "sheep launcher" in title.casefold() and abs(y - top) < 14]
    if len(titles) != 1:
        raise RuntimeError("Expected one visible library tab label")
    return titles[0]


def artwork_label(ui, identifier, title):
    control = ui.ax("sheep").get_by_id(identifier, name=title).wait_until_visible(30)
    scale = pointer_scale(ui)
    deadline = time.monotonic() + 12
    while time.monotonic() < deadline:
        x, y, w, h = control.frame()
        region = (x * scale, y * scale, (x + w) * scale, (y + h) * scale)
        ui.words()
        for text, col, row in ui.labels + ui.enlarged_words(region):
            if (title.casefold() in text.casefold()
                    and region[0] <= col < region[2] and region[1] <= row < region[3]):
                return round(col / scale), round(row / scale), scale
    raise TimeoutError("Could not read " + title + " inside the accessible artwork row")


def icon_match(ui, light, general=False):
    """Compare only the pixels left of a fixed label. Never save guest frames."""
    from io import BytesIO
    from pathlib import Path
    from PIL import Image, ImageChops, ImageStat

    root = Path(__file__).resolve().parents[3]
    dock = root / "branding/macos/dock"
    paths = (dock / "sky.png", dock / "midnight.png")
    if not light:
        paths = paths[::-1]
    if general:
        x, y, scale = artwork_label(ui, "preferences-navigation/General", "General")
        offsets, sizes = range(26, 61), range(13, 26)
    else:
        tab_count(ui, 1)
        x, y, scale = artwork_label(ui, "workspace-tab/0", "Sheep Launcher")
        offsets, sizes = range(42, 93), [20]
    frame = Image.open(BytesIO(ui.frame)).convert("L")
    if scale != 1:
        frame = frame.resize((frame.width // scale, frame.height // scale), Image.Resampling.LANCZOS)
    if not general:
        brightness = ImageStat.Stat(frame.crop((x-35, y+10, x+35, y+14))).median[0]
        if (brightness > 128) != light:
            raise AssertionError("Library tab has the wrong appearance")
    def best(path, alternate):
        source = Image.open(path).convert("RGBA")
        error, opposite = 255, 255
        other = Image.open(alternate).convert("RGBA")
        if not general:
            source = source.crop(source.getchannel("A").point(lambda a: 255 if a >= 64 else 0).getbbox())
            other = other.crop(other.getchannel("A").point(lambda a: 255 if a >= 64 else 0).getbbox())
        for size in sizes:
            target = source.resize((size, size), Image.Resampling.LANCZOS)
            alpha = target.getchannel("A")
            mask = alpha.point(lambda a: 255 if a > 210 else 0)
            clear = alpha.point(lambda a: 255 if a < 16 else 0)
            if general and ImageStat.Stat(clear).mean[0] < 55:
                raise AssertionError("Expected transparent margins around the Dock icon")
            target = target.convert("L")
            alternate_ink = other.resize((size, size), Image.Resampling.LANCZOS).convert("L")
            for offset in offsets:
                left = int(x - offset - size//2)
                for dy in range(-4, 5):
                    top = int(y + dy - size//2)
                    region = frame.crop((left, top, left+size, top+size))
                    diff = ImageChops.difference(target, region)
                    if general:
                        surface = ImageStat.Stat(region, clear)
                        if surface.stddev[0] > 25 or (surface.median[0] > 128) != light:
                            continue
                    score = ImageStat.Stat(diff, mask).mean[0]
                    if score < error:
                        error = score
                        opposite = ImageStat.Stat(ImageChops.difference(alternate_ink, region), mask).mean[0]
        return error, opposite
    expected, opposite = best(*paths)
    print("Icon comparison", "General" if general else "library", "light" if light else "dark",
          round(expected, 1), round(opposite, 1), flush=True)
    if expected > 45 or expected + 10 >= opposite:
        raise AssertionError("Icon does not clearly match the expected appearance artwork")


def library_icon(ui, app):
    import uuid
    from ..launcher_settings import general
    setup = r'''
        set -eu
        cd "$HOME/Library/Application Support/SheepLauncher/workspace/library"
        test ! -L launcher.cfg && test -f launcher.cfg || exit 61
    ''' + "backup=.qa-theme-" + uuid.uuid4().hex + "\n"
    ui.shell(setup + 'test ! -e "$backup" && test ! -L "$backup" && cp -p launcher.cfg "$backup"')
    try:
        for scheme in ("light", "dark"):
            dock_icon = "sky" if scheme == "light" else "midnight"
            ui.shell(setup + r'''
                test -f "$backup" && test ! -L "$backup" || exit 61
                sed '/^ColorScheme=/d; /^IconTheme=/d; /^DockIcon=/d' "$backup" > launcher.cfg
            ''' + f"printf '\\nIconTheme=workspace\\nColorScheme={scheme}\\nDockIcon={dock_icon}\\n' >> launcher.cfg")
            ui.launch(app)
            try:
                ui.ax(app).get_by_id("instance/Seed", name="WoolTest").wait_until_actionable(45)
                time.sleep(.8)
                icon_match(ui, scheme == "light")
                general(ui, app)
                time.sleep(.6)
                icon_match(ui, scheme == "light", general=True)
                plain_java(ui, scheme)
            finally:
                if ui.process and ui.process.poll() is None:
                    ui.stop(app, menu=False)
    finally:
        ui.shell(setup + 'test -f "$backup" && test ! -L "$backup" && cp -p "$backup" launcher.cfg && cmp -s "$backup" launcher.cfg && rm -- "$backup"')
        print("Original Sheep workspace preferences restored", flush=True)


def plain_glyph(ui, label, center, *, danger=False, scale=1):
    """Inspect the 20px glyph slot in memory. A solid tile must not fill the slot."""
    from io import BytesIO
    from PIL import Image
    x, y = center
    frame = Image.open(BytesIO(ui.frame)).convert("RGB")
    if scale != 1:
        frame = frame.resize((frame.width // scale, frame.height // scale), Image.Resampling.LANCZOS)
    area = frame.crop((x-11, y-11, x+11, y+11))
    background = max(area.getcolors(484))[1]
    ink = [rgb for count, rgb in area.getcolors(484)
           if max(abs(a-b) for a,b in zip(rgb, background)) > 45
           for _ in range(count)]
    red = sum(r > max(g, b) + 35 for r, g, b in ink)
    print("Glyph", label, "contrasting pixels", len(ink), "red", red, flush=True)
    if not 24 <= len(ink) <= 224 or (red >= 15) != danger:
        raise AssertionError("Missing, filled or incorrectly tinted glyph for " + label)
    # Fully covered stroke pixels preserve the foreground despite antialiased edges.
    return max(ink, key=lambda rgb: sum(abs(a-b) for a, b in zip(rgb, background)))


def plain_java(ui, scheme):
    x, y, scale = artwork_label(ui, "preferences-navigation/Java", "Java")
    plain_glyph(ui, "Java " + scheme, (x-31, y), scale=scale)


def check_download(frame, x, y):
    """Compare the visible arrow, shaft and tray to the bundled 17px Lucide download."""
    from PIL import Image, ImageDraw
    crop = frame.crop((x-11, y-11, x+11, y+11))
    bg = max(crop.getcolors(484))[1]
    actual = {(i,j) for i in range(22) for j in range(22)
              if max(abs(a-b) for a,b in zip(crop.getpixel((i,j)), bg)) > 45}
    ref = Image.new("1", (17,17))
    draw = ImageDraw.Draw(ref)
    draw.line([(8,2),(8,10)],1,2)
    draw.line([(5,7),(8,10),(12,7)],1,2)
    draw.line([(2,10),(2,14),(14,14),(14,10)],1,2)
    template = {(i,j) for i in range(17) for j in range(17) if ref.getpixel((i,j))}
    score = max(2*len(actual & {(i+dx,j+dy) for i,j in template})/(len(actual)+len(template))
                for dx in range(-2,8) for dy in range(-2,8))
    print("Export download glyph overlap", round(score, 3), flush=True)
    if score < .55:
        raise AssertionError("Export icon does not match the download arrow and tray")


def open_sidebar_picker(ax):
    sidebar = ax.get_by_id("instance-sidebar").wait_until_visible()
    if "AXShowMenu" in sidebar.inspect():
        sidebar.run("show-menu")
    else:
        print("AXShowMenu unavailable. Right-clicking inside the AX sidebar frame.", flush=True)
        x, y, width, height = sidebar.frame()
        scale = pointer_scale(ax.ui)
        ax.ui.screen.mouseMove(round((x + width / 2) * scale), round((y + height / 2) * scale))
        ax.ui.screen.mousePress(3)
    customize = ax.get_by_id("customize-instance-sidebar", name="Customize")
    if not {"AXMenuItem", "id", "AXPress"}.issubset(customize.wait_until_actionable().inspect()):
        raise AssertionError("Missing accessible Customize action")
    customize.click()
    ax.get_by_id("instance-sidebar-customize-done").wait_until_actionable()


def enable_sidebar_actions(ax, *actions):
    from ax import AXError

    open_sidebar_picker(ax)
    for action in actions:
        toggle = ax.get_by_id("sidebar-component/sidebar-" + action)
        try:
            toggle.expect_checked(0)
        except AXError as error:
            if error.reason != "unchecked":
                raise
            toggle.click()
            toggle.expect_checked()
    ax.get_by_id("instance-sidebar-customize-done").click()
    ax.get_by_id("instance-sidebar-customize-done").expect_absent()


def sidebar_details(ui, app):
    from ..launching.stop import preserve_workspace

    with preserve_workspace(ui, app, playable=False) as root:
        ui.shell(root + r"""
            if test -f "$settings" && plutil -extract instance_sidebar_components json -o - "$settings" >/dev/null 2>&1; then
                plutil -remove instance_sidebar_components "$settings"
            fi
        """)
        check_sidebar_details(ui, app)


def check_sidebar_details(ui, app):
    from ax import AXError
    from ..instance_management.restore_selection import selected
    ui.launch(app)
    ax = ui.ax(app)
    selected(ax, "Seed", "WoolTest", click=True)
    sidebar = ax.within("instance-sidebar")
    defaults = ("launch", "overview", "content", "screenshots", "minecraft-folder",
                "instance-folder", "mods-folder", "rename", "copy", "export-instance", "delete")
    artwork = sidebar.get_by_id("sidebar-change-icon", name="Change Icon").wait_until_actionable()
    positions = [artwork.frame()[1]]
    positions.extend(sidebar.get_by_id("sidebar-" + key).wait_until_visible().frame()[1] for key in defaults)
    if positions != sorted(positions):
        raise AssertionError("Unexpected default sidebar order")
    _, _, panel_width, _ = ax.get_by_id("instance-sidebar").frame()
    _, top, width, height = sidebar.get_by_id("sidebar-change-icon").frame()
    _, launch_top, _, launch_height = sidebar.get_by_id("sidebar-launch").frame()
    _, edit_top, _, _ = sidebar.get_by_id("sidebar-overview").frame()
    _, screenshots_top, _, screenshots_height = sidebar.get_by_id("sidebar-screenshots").frame()
    _, folder_top, _, _ = sidebar.get_by_id("sidebar-minecraft-folder").frame()
    if abs((edit_top - launch_top - launch_height) - (folder_top - screenshots_top - screenshots_height)) > 1:
        raise AssertionError("Launch should have the same spacing as the other sidebar groups")
    if panel_width - width > 12 or abs(height - width * 0.90) > 2:
        raise AssertionError("Change Icon should cover the visible 90% of the square artwork")
    if abs(top + height - launch_top) > 1:
        raise AssertionError("Change Icon should end at the top of Launch")
    open_sidebar_picker(ax)
    ax.get_by_id("sidebar-component/sidebar-change-icon").expect_absent(0)
    for key in defaults:
        ax.get_by_id("sidebar-component/sidebar-" + key).expect_checked()
    for key in ("group", "config-folder", "create-shortcut", "stop", "restart", "profiler", "worlds"):
        ax.get_by_id("sidebar-" + key).expect_absent(0)
        try:
            ax.get_by_id("sidebar-component/sidebar-" + key).expect_checked(0)
        except AXError as error:
            if error.reason != "unchecked":
                raise
        else:
            raise AssertionError("Unexpected enabled sidebar component: " + key)
    first = ("sidebar-group", "sidebar-config-folder", "page/console",
             "sidebar-copy", "sidebar-create-shortcut")
    positions = [ax.get_by_id("sidebar-component/" + key).frame() for key in first]
    if [(y, x) for x, y, _, _ in positions] != sorted((y, x) for x, y, _, _ in positions):
        raise AssertionError("Sidebar picker is not alphabetical")
    for key in ("rename", "copy", "export-instance", "delete"):
        ax.get_by_id("sidebar-component/sidebar-" + key).click()
    ax.get_by_id("sidebar-component/sidebar-config-folder").click()
    ax.get_by_id("sidebar-component/divider", name="Add divider").click()
    for key in ("rename", "group", "copy", "export-instance", "create-shortcut", "delete"):
        toggle = ax.get_by_id("sidebar-component/sidebar-" + key)
        toggle.click()
        toggle.expect_checked()
    ax.get_by_id("instance-sidebar-customize-done").click()
    rows = (
        ("rename", "Rename", "rename-instance-name", "Name"),
        ("group", "Change Group", "instance-overview-group", "Change group"),
        ("copy", "Copy Instance", "copy-instance-dialog", "Copy Instance: WoolTest"),
        ("export-instance", "Export Instance…", "export-instance-dialog", "Export Instance: WoolTest"),
        ("create-shortcut", "Create Shortcut", "shortcut-dialog", None),
        ("delete", "Delete", "delete-instance-dialog", "Remove Instance: WoolTest"),
    )
    folders = ("Minecraft", "Instance", "Mods", "Config")
    actions = [(key, label) for key, label, _, _ in rows]
    actions.extend((name.lower() + "-folder", name + " Folder") for name in folders)
    for key, label in actions:
        button = sidebar.get_by_id("sidebar-" + key, name=label).wait_until_actionable()
        if not {"AXButton", "id", "AXPress"}.issubset(button.inspect()):
            raise AssertionError("Missing sidebar button semantics for " + label)
    check_sidebar_artwork(ui, ax, sidebar, rows, folders)
    check_sidebar_actions(ui, app, ax, sidebar, rows)


def check_sidebar_artwork(ui, ax, sidebar, rows, folders):
    from ax import AXError
    from ..instance_management.grid import frame_in_points

    # Use points for layout and glyph checks. Only guest pointer actions take pixels.
    x, y, scale = artwork_label(ui, "sidebar-rename", "Rename")
    left, top, width, height = ax.get_by_id("instance-sidebar").frame()
    right, lower = left + width, top + height
    print("Glyph sidebar scale", scale, "bounds", x, y, right, lower, flush=True)

    def move(x, y):
        ui.screen.mouseMove(x * scale, y * scale)

    def caption(key, label):
        x, y, current = artwork_label(ui, "sidebar-" + key, label)
        if current != scale:
            raise RuntimeError("The guest display scale changed during the sidebar check")
        return x, y

    start_y = y
    for direction in (5, 4):
        move(x, y)
        time.sleep(.4)
        ui.words()
        hover = frame_in_points(ui, scale).getpixel((x+64,y))
        for _ in range(8):
            ui.screen.mousePress(direction)
            time.sleep(.12)
        time.sleep(.5)
        move(x-120, y)
        time.sleep(.3)
        x, y = caption("rename", "Rename")
        resting = frame_in_points(ui, scale).getpixel((x+64,y))
        print("Glyph wheel", direction, "movement", y-start_y, "hover changed", hover != resting, flush=True)
        if y < start_y:
            break
    if y == start_y:
        move(right-14, y)
        time.sleep(.4)
        ui.screen.mouseDown(1)
        try:
            ui.screen.mouseDrag((right-14) * scale, (lower-18) * scale, step=5 * scale)
        finally:
            ui.screen.mouseUp(1)
        time.sleep(.5)
        x, y = caption("rename", "Rename")
        print("Glyph drag movement", y-start_y, flush=True)
    if y == start_y:
        try:
            sidebar.get_by_id("sidebar-delete").focus(2)
        except AXError as error:
            print("Glyph focus", error.reason, flush=True)
        time.sleep(.5)
        x, y = caption("rename", "Rename")
        print("Glyph focus movement", y-start_y, flush=True)
    # Verify the destructive label by its red foreground. Vision sometimes
    # merges the glyph with "Delete", whose full name is asserted via AX.
    frame = frame_in_points(ui, scale)
    red_rows = []
    for row in range(y+120, min(y+160, frame.height)):
        reds = sum(r > max(g,b) + 35 for r,g,b in
                   frame.crop((x-23,row,x+26,row+1)).getdata())
        if reds >= 2:
            red_rows.append(row)
    print("Glyph destructive text rows", len(red_rows), "vertical space", frame.height-y, flush=True)
    print("Glyph Rename post-scroll", x, y, "red offsets", [r-y for r in red_rows], flush=True)
    if len(red_rows) < 5:
        raise AssertionError("Missing red Delete label")
    _, bottom = caption("delete", "Delete")
    if abs(bottom-y-140)>6 or abs((red_rows[0]+red_rows[-1])/2 - bottom)>5:
        raise AssertionError("Unexpected red Delete text position or sidebar spacing")
    _, shortcut = caption("create-shortcut", "Create Shortcut")
    if abs(shortcut-y-112) > 5:
        raise AssertionError("Unexpected spacing of sidebar management rows")
    for index, (_, label, _, _) in enumerate(rows):
        ink = plain_glyph(ui, label, (x-42, round(y + index*(bottom-y)/5)), danger=index == 5, scale=scale)
        if label == "Rename":
            _, top, _, height = sidebar.get_by_id("sidebar-rename").frame()
            rename_center = top + height / 2
            for name in folders:
                _, top, _, height = sidebar.get_by_id("sidebar-" + name.lower() + "-folder").frame()
                center = (x-43, round(y + top + height / 2 - rename_center))
                folder = plain_glyph(ui, name + " Folder", center, scale=scale)
                if max(abs(a-b) for a, b in zip(ink, folder)) > 15:
                    raise AssertionError(f"{name} Folder ink {folder} differs from Rename {ink}")
        if label == "Export Instance…":
            check_download(frame, x-42, round(y + index*(bottom-y)/5))


def check_sidebar_actions(ui, app, ax, sidebar, rows):
    from ..instance_management.restore_selection import selected

    for key, label, target, name in rows:
        print("Checking sidebar dialog", key, flush=True)
        sidebar.get_by_id("sidebar-" + key, name=label).click()
        if key == "group":
            ax.get_by_role("AXRadioButton", name="Ungrouped").expect_checked()
            print("Glyph group picker confirmed ungrouped Seed", flush=True)
        dialog = ax.get_by_id(target, name=name).wait_until_visible()
        print("Glyph confirmed dialog", key, flush=True)
        if key in ("group", "rename"):
            ui.key("alt-w")
        elif key == "delete":
            ax.get_by_id("delete-instance-cancel").click()
        elif key == "export-instance":
            ax.get_by_id("export-instance-cancel", name="Cancel").click()
        elif key == "create-shortcut":
            ax.get_by_id("shortcut-close").click()
        else:
            ui.key("esc")
        dialog.expect_absent()
        ax.get_by_id("instance-sidebar", name="Selected instance: WoolTest").wait_until_visible()
        print("Opened and canceled", label, flush=True)
    ui.stop(app, menu=False)
    ui.launch(app)
    selected(ax, "Seed", "WoolTest")
    for key in ("change-icon", "config-folder", "group", "create-shortcut"):
        ax.get_by_id("sidebar-" + key).wait_until_actionable()
    if ui.instance_name(app) != "WoolTest":
        raise AssertionError("Canceled action changed the seed")
    ui.stop(app, menu=False)
