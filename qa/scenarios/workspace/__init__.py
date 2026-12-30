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
            ui.stop(app)
        ui.launch(app)
        ax.get_by_id("pane/0/library").wait_until_visible(45)
        open_page(ui, app, "General")
        ui.screen.mouseMove(*editor_close_position(ui, preferences=True))
        ui.screen.mousePress(1)
        ax.get_by_id("launcher-settings-search").expect_absent(20)
        ax.get_by_id("pane/0/library").wait_until_visible(20)
        open_page(ui, app, "General")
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
        x, y = ui.wait("General", exact=True, leftmost=True)
        offsets, sizes = range(26, 61), range(13, 26)
    else:
        x, y = library_tab_center(ui)
        offsets, sizes = range(42, 93), [20]
    frame = Image.open(BytesIO(ui.frame)).convert("L")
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


def glyph_slot(ui, center, scale):
    from io import BytesIO
    from PIL import Image
    x, y = center
    half = 11 * scale
    frame = Image.open(BytesIO(ui.frame)).convert("RGB")
    return frame.crop((x-half, y-half, x+half, y+half)).resize((22, 22), Image.Resampling.BOX)


def plain_glyph(ui, label, center, *, danger=False, scale=1):
    """Inspect the 20px glyph slot in memory. A solid tile must not fill the slot."""
    area = glyph_slot(ui, center, scale)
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
    x, y = ui.wait("Java", exact=True, leftmost=True)
    plain_glyph(ui, "Java " + scheme, (x-31, y))


def check_download(ui, x, y, scale=1):
    """Compare the visible arrow, shaft and tray to the bundled 17px Lucide download."""
    from PIL import Image, ImageDraw
    crop = glyph_slot(ui, (x, y), scale)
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
    defaults = ("launch", "overview", "screenshots", "minecraft-folder",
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
    ax.get_by_id("sidebar-content").expect_absent(0)
    for removed in ("sidebar-content", "sidebar-notes", "page/overview"):
        ax.get_by_id("sidebar-component/" + removed).expect_absent(0)
    sections = (
        ("launch", "Launch", ("sidebar-launch", "sidebar-launch-demo", "sidebar-launch-offline",
                              "sidebar-profiler", "sidebar-restart", "sidebar-stop")),
        ("instance", "Instance", ("sidebar-group", "sidebar-copy", "sidebar-delete",
                                  "sidebar-overview", "sidebar-export-instance",
                                  "sidebar-memory", "sidebar-rename")),
        ("pages", "Instance Settings", ("page/console", "page/mods", "page/notes", "page/worlds")),
        ("folders", "Folders", ("sidebar-config-folder", "sidebar-instance-folder",
                                "sidebar-minecraft-folder", "sidebar-mods-folder",
                                "sidebar-screenshots", "sidebar-worlds")),
        ("miscellaneous", "Miscellaneous", ("sidebar-create-shortcut", "divider")),
    )
    previous = None
    for key, title, widgets in sections:
        heading = ax.get_by_id("sidebar-component-section/" + key, name=title).frame()
        positions = [heading] + [ax.get_by_id("sidebar-component/" + widget).frame() for widget in widgets]
        for x, y, _, _ in positions:
            if previous is not None and (y, x) <= previous:
                raise AssertionError("Unexpected section or component order in " + title)
            previous = (y, x)
    picker = ax.get_by_id("instance-sidebar-customization")
    left, top, width, height = picker.frame()
    x, y, title_width, title_height = ax.get_by_id("instance-sidebar-picker-header", name="Components").frame()
    done_x, done_y, done_width, done_height = ax.get_by_id("instance-sidebar-customize-done").frame()
    if title_width >= width / 2 or done_x + done_width < left + width - 16 or done_y + done_height < top + height - 16:
        raise AssertionError("Expected a title-sized drag handle and a bottom-right Done button")
    scale = pointer_scale(ui)
    start_x, start_y = round((x + title_width / 2) * scale), round((y + title_height / 2) * scale)
    offset = -24 if left > 40 else 24
    ui.screen.mouseMove(start_x, start_y)
    ui.screen.mouseDown(1)
    try:
        time.sleep(.15)
        for step in range(1, 7):
            ui.screen.mouseMove(start_x + round(offset * scale * step / 6), start_y)
            time.sleep(.05)
    finally:
        ui.screen.mouseUp(1)
    time.sleep(.25)
    if abs(picker.frame()[0] - left - offset) > 2:
        raise AssertionError("Dragging the Components title did not move the picker")
    # Leave room for the ten icon samples in the guest's short window.
    for key in ("launch", "overview", "screenshots", "rename", "copy", "export-instance", "delete"):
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
        ("copy", "Copy Instance", "confirm-dialog", "Copy Instance"),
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
    from io import BytesIO
    from PIL import Image

    # AX frames use points, while the VNC pointer and pixels use framebuffer units.
    left, top, width, height = ax.get_by_id("instance-sidebar").frame()
    delete = sidebar.get_by_id("sidebar-delete")
    for direction in (5, 4):
        _, y, _, row_height = delete.frame()
        if top <= y and y + row_height <= top + height:
            break
        ui.screen.mouseMove(round((left + width / 2) * scale), round((top + height / 2) * scale))
        for _ in range(8):
            ui.screen.mousePress(direction)
            time.sleep(.12)
        time.sleep(.4)
    ui.screen.mouseMove(round((left - 12) * scale), round(top * scale))
    time.sleep(.3)
    ui.words()
    frame = Image.open(BytesIO(ui.frame)).convert("RGB")

    def row_bounds(key):
        x, y, _, h = sidebar.get_by_id("sidebar-" + key).frame()
        if y < top or y + h > top + height:
            raise AssertionError("Sidebar row is outside the visible area: " + key)
        return x, y + h / 2

    centers = [row_bounds(key)[1] for key, _, _, _ in rows]
    if any(abs(b - a - 28) > 1 for a, b in zip(centers, centers[1:])):
        raise AssertionError("Unexpected spacing of sidebar management rows")
    x, y = row_bounds("delete")
    text = frame.crop((round((x+36)*scale), round((y-10)*scale),
                       round((x+90)*scale), round((y+10)*scale)))
    red_rows = sum(any(r > max(g, b) + 35 for r, g, b in text.crop((0, row, text.width, row+1)).getdata())
                   for row in range(text.height))
    if red_rows < 5 * scale:
        raise AssertionError("Missing red Delete label")

    for key, label, _, _ in rows:
        x, y = row_bounds(key)
        center = (round((x + (16.5 if key == "export-instance" else 18)) * scale), round(y * scale))
        ink = plain_glyph(ui, label, center, danger=key == "delete", scale=scale)
        if key == "rename":
            for name in folders:
                x, y = row_bounds(name.lower() + "-folder")
                center = (round((x + 17) * scale), round(y * scale))
                folder = plain_glyph(ui, name + " Folder", center, scale=scale)
                if max(abs(a-b) for a, b in zip(ink, folder)) > 15:
                    raise AssertionError(f"{name} Folder ink {folder} differs from Rename {ink}")
        if key == "export-instance":
            check_download(ui, *center, scale=scale)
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
    for key in ("launch", "overview", "screenshots"):
        ax.get_by_id("sidebar-" + key).expect_absent()
    for key in ("change-icon", "config-folder", "group", "create-shortcut"):
        ax.get_by_id("sidebar-" + key).wait_until_actionable()
    if ui.instance_name(app) != "WoolTest":
        raise AssertionError("Canceled action changed the seed")
    ui.stop(app, menu=False)
