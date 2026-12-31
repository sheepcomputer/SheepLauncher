# SPDX-License-Identifier: GPL-3.0-only
"""Check the installed instance grid using only disposable guest data."""

from contextlib import contextmanager
from io import BytesIO
import time

from ..launching.stop import preserve_workspace
from . import shortcut_game


def frame_in_points(ui, scale):
    from PIL import Image

    image = Image.open(BytesIO(ui.frame)).convert("RGB")
    if scale == 1:
        return image
    return image.resize((image.width // scale, image.height // scale), Image.Resampling.BOX)


def grid_icon(ui, scale, item):
    from pathlib import Path
    from PIL import Image, ImageChops, ImageDraw, ImageStat

    center, baseline = ui.wait("Azalea", leftmost=True)
    center, baseline = center // scale, baseline // scale
    image = frame_in_points(ui, scale)
    left, top, width, height = item.frame()
    if not (left <= center <= left + width and top <= baseline <= top + height):
        raise AssertionError("Grid title recognition did not match the tagged card frame.")
    asset = Path(__file__).resolve().parents[3] / "launcher/resources/grass.png"
    with Image.open(asset) as source:
        original = source.convert("RGB")
    gray = image.convert("L").load()

    # Check all four edges and the center mark before comparing the entire image.
    probes = ((0, 40), (79, 40), (40, 0), (40, 79),
              (36, 38), (42, 38), (40, 44), (40, 32))
    candidates = []
    for size in range(97, min(226, baseline - 2, image.width + 1)):
        template = original.resize((size, size), Image.Resampling.LANCZOS)
        pixels = template.convert("L").load()
        samples = [(a, b, pixels[a, b]) for a, b in
                   ((int(u * size / 80), int(v * size / 80)) for u, v in probes)]
        for y in range(max(0, baseline - size - 29), min(image.height - size, baseline - size - 3) + 1):
            for x in range(max(0, center - 80), min(image.width - size, center - 4) + 1):
                error = sum(abs(gray[x + dx, y + dy] - tone) for dx, dy, tone in samples)
                error += sum(abs(gray[a, b] - gray[x, y]) for a, b in
                             ((x + size - 1, y), (x, y + size - 1), (x + size - 1, y + size - 1)))
                candidates.append((error, x, y, size))
    # Include the exact layout and adjacent rounded pixel positions in the
    # full-image comparisons, even if the subtitle spans multiple OCR lines.
    expected = min(120, width - 16)
    choices = {(x, y, size) for _, x, y, size in sorted(candidates)[:32]}
    choices.update((left + dx, top + dy, size) for dx in (7, 8, 9) for dy in (7, 8, 9)
                   for size in range(expected - 1, expected + 2) if 97 <= size <= 225)
    matches = []
    for x, y, size in sorted(choices):
        template = original.resize((size, size), Image.Resampling.LANCZOS)
        alpha = Image.new("L", (size, size))
        ImageDraw.Draw(alpha).rounded_rectangle((0, 0, size - 1, size - 1), radius=8, fill=255)
        region = image.crop((x, y, x + size, y + size))
        surface = Image.new("RGB", region.size, region.getpixel((0, 0)))
        target = Image.composite(template, surface, alpha)
        score = max(ImageStat.Stat(ImageChops.difference(target, region)).mean)
        matches.append((score, x, y, size, region))
    if not matches:
        raise AssertionError("No room for a sheep icon above the grid title")
    score, x, y, size, region = min(matches, key=lambda match: match[0])
    if score > 9:
        raise AssertionError(f"The grid icon did not match the sheep artwork (pixel error {score:.1f})")
    if size > 121:
        raise AssertionError(f"Grid artwork exceeded the 120-point cap: {size} points")

    # Sample the pane outside the icon so a square image cannot be its own reference.
    pane = image.getpixel((x - 3, y + size // 2))
    tile = region.getpixel((size // 2, 0))
    if max(abs(a - b) for a, b in zip(tile, pane)) <= 45:
        raise AssertionError("Expected the grid icon to contrast with the light pane")
    corners = [max(abs(a - b) for a, b in zip(region.getpixel((u, v)), pane))
               for u in (1, size - 2) for v in (1, size - 2)]
    if max(corners) > 8:
        raise AssertionError(
            f"Expected rounded grid icon corners (scale {scale}, tile {size}, "
            f"inset {(x - left, y - top)}, width {width}, differences {corners})"
        )
    ink = ImageChops.difference(region, Image.new("RGB", region.size, tile)).convert("L")
    inset = size // 8
    center = ink.crop((inset, inset, size - inset, size - inset))
    bounds = center.point(lambda value: 255 if value > 50 else 0).getbbox()
    if not bounds or abs(bounds[2] - bounds[0] - size / 2) > 2:
        raise AssertionError(f"Expected a sheep spanning half the tile, got {bounds} at {size} points")
    return image, x, y, size


def verify_selection(ui, app, root):
    from ..launcher_settings.sorting import preferences

    # Use a contrasting pane and put the measured tile after the pinned seed,
    # clear of the window's left-edge shading. Restore both settings on exit.
    with preferences(ui, app, root) as base:
        ui.shell(base + r"""
            sed -Ei '' '/^(ColorScheme|LightTheme|Theme|IconTheme|InterfaceStyle|InstSortMode|InstanceCardSize)=/d' "$localcfg"
            printf '\n%s\n' ColorScheme=light LightTheme=bright Theme=bright IconTheme=workspace \
                InterfaceStyle=classic InstSortMode=Name >> "$localcfg"
            sed -i '' '/^InstSortMode=/d' ../sheeplauncher.cfg
        """)
        verify_card_sizes(ui, app)
        verify_grid(ui, app, root)


def verify_card_sizes(ui, app):
    from ..launcher_settings import open_page

    def check_width(expected):
        card = ax.get_by_id("instance/Seed").wait_until_visible(45)
        deadline = time.monotonic() + 5
        while abs(card.frame()[2] - expected) > 1:
            if time.monotonic() >= deadline:
                raise AssertionError(f"Expected a {expected}-point instance card")
            time.sleep(.1)

    def control(size):
        return ax.get_by_id("InstanceCardSize", name="Instance card size · " + size).wait_until_actionable()

    ui.launch(app)
    ax = ui.ax(app)
    check_width(136)
    for previous, choice, width in (("Medium", "Small", 104), ("Small", "Large", 176), ("Large", "Medium", 136)):
        open_page(ui, app, "General")
        button = control(previous)
        if not {"AXButton", "id", "AXPress"}.issubset(button.inspect()):
            raise AssertionError("Instance card size control missing action or role")
        button.click()
        ax.get_by_id("InstanceCardSize/" + choice.lower()).click()
        control(choice)
        ui.command_key("w")
        ax.get_by_id("launcher-settings-search").expect_absent(20)
        check_width(width)
        ui.stop(app, menu=False)
        ui.launch(app)
        ax = ui.ax(app)
        check_width(width)
    ui.stop(app, menu=False)


def verify_grid(ui, app, root):
    from PIL import ImageChops
    from ..launcher_settings.environment_routing import windows

    label = "ZZZ Azalea Valley Orchard With Snowy Mountain Peaks"
    ui.shell(root + f"""test -f "WoolSource/$tag" && sed -i '' 's/^name=WoolSource$/name={label}/' WoolSource/instance.cfg""")
    ui.launch(app)
    ax = ui.ax(app)
    ax.get_by_id("instance/Seed").click(45)
    item = ax.get_by_id("instance/WoolSource", name=label).wait_until_actionable()
    if not {"id", "AXButton", "AXPress"}.issubset(item.inspect()):
        raise AssertionError("Missing accessible grid item")
    from ..workspace import pointer_scale
    scale = pointer_scale(ui)

    def move(x, y):
        ui.screen.mouseMove(x * scale, y * scale)

    move(78, 14)
    image, x, y, size = grid_icon(ui, scale, item)
    print("Grid scale and measured artwork width in points", scale, size, flush=True)
    ax.get_by_id("library-total-playtime").expect_absent()
    for title, _, _ in ui.labels + ui.enlarged_words():
        if any(s in title.casefold() for s in ("installed instances", "prism backend", "sheep backend", "total play time")):
            raise AssertionError("Library still shows the removed summary")
    bg = image.getpixel((x + size + 5, y + size // 2))

    def contrast(a, b):
        return max(abs(c - d) for c, d in zip(image.getpixel((a, b)), bg))

    if any(contrast(a, y + size // 2) > 8 for a in range(x + size + 2, x + size + 5)):
        raise AssertionError("Grid has a card border or background beside the icon")
    rows = [b for b in range(y + size + 4, y + size + 46)
            if any(contrast(a, b) > 45 for a in range(x, x + size))]
    if not rows or max(rows) - min(rows) < 18:
        raise AssertionError("Long instance title did not wrap below its icon")
    left = min(a for b in rows[:8] for a in range(x, x + size) if contrast(a, b) > 45)
    if left > x + 4:
        raise AssertionError("Instance title is not left aligned with its icon")
    if any(contrast(a, b) > 45 for b in rows for a in range(x + size + 1, x + size + 10)):
        raise AssertionError("Instance title extends past the right edge of its icon")
    print("Grid background, wrapping and alignment verified", flush=True)
    # The same hover surface should extend from the icon padding to the title.
    points = [(x - 6, y + size // 2), (x + size + 5, y + size // 2),
              (x + size // 2, y - 6), (x - 6, y + size + 12)]
    for pointer_y in (y + size // 2, y + size + 12, None):
        if pointer_y is None:
            # Stay inside the window so the menu bar cannot swallow the exit move.
            move(x + size + 12, y + size // 2)
        else:
            move(x + size // 2, pointer_y)
        deadline = time.monotonic() + 4
        while True:
            time.sleep(0.25)
            ui.words()
            frame = frame_in_points(ui, scale)
            deltas = [max(abs(c - d) for c, d in zip(image.getpixel(point), frame.getpixel(point)))
                      for point in points]
            if all((delta > 2) == (pointer_y is not None) for delta in deltas):
                break
            if time.monotonic() >= deadline:
                raise AssertionError(f"Instance hover did not cover the tile or clear on mouse exit: {deltas}")
    print("Grid hover and exit verified", flush=True)
    item.click()
    ax.get_by_id("instance-sidebar", name="Selected instance: " + label).wait_until_visible()
    ui.wait("Azalea", leftmost=True)
    selected = frame_in_points(ui, scale)
    # Color and focus underlines may change, but existing glyphs must stay put.
    for line in range(2):
        top = y + size + 4 + line * 20
        ink = [(a, b) for b in range(top, top + 20) for a in range(x, x + size)
               if contrast(a, b) > 80]
        remaining = sum(max(abs(c - d) for c, d in zip(selected.getpixel(point), bg)) > 24
                        for point in ink)
        if not ink or remaining < 0.95 * len(ink):
            raise AssertionError("Selecting the instance moved or rewrapped its title")
    # Compare the straight parts of the two-pixel perimeter where an outline would appear.
    edges = (
        (x + 16, y, x + size - 16, y + 2),
        (x + 16, y + size - 2, x + size - 16, y + size),
        (x, y + 16, x + 2, y + size - 16),
        (x + size - 2, y + 16, x + size, y + size - 16),
    )
    for edge in edges:
        diff = ImageChops.difference(image.crop(edge), selected.crop(edge))
        if any(high > 8 for _, high in diff.getextrema()):
            raise AssertionError("Selecting the instance changed its icon outline")
    print("Grid selection preserved title placement and artwork", flush=True)
    # Pressing and releasing must leave the hovered background and icon unchanged.
    # Keep the delayed tooltip outside the artwork and background sample points.
    target = (x + size - 10, y + size - 10)
    move(*target)
    region = (x + 12, y + 12, x + size - 12, y + size - 12)

    workspace, = windows(ui)
    fallback = set()

    def pointer(pressed):
        deadline = time.monotonic() + 2
        while True:
            a, b, down, window, hit, visible = ui.shell(
                '"$HOME/SheepQA/runtime/window-bounds" sheep-grid-pointer'
            ).split()
            if max(abs(int(a) - target[0]), abs(int(b) - target[1])) > 2 or int(down) != pressed:
                break
            if int(window) == workspace:
                if hit != "sheep":
                    fallback.add(hit)
                return
            if hit != "unknown" or time.monotonic() >= deadline:
                break
            time.sleep(.12)
        raise AssertionError(f"Unexpected grid pointer state {(a, b, down, hit, visible)} for {target}, button {pressed}")

    # Verify that this exact pointer coordinate reaches this tile. The
    # macOS window list can include a transparent, full-screen Dock layer.
    ax.get_by_id("instance/Seed").click()
    ax.get_by_id("instance-sidebar", name="Selected instance: " + label).expect_absent()
    left, top, width, height = item.wait_until_actionable().frame()
    if not (left <= target[0] < left + width and top <= target[1] < top + height):
        raise AssertionError("Grid press is outside the accessible card")
    move(*target)
    time.sleep(.2)
    pointer(0)
    ui.screen.mousePress(1)
    ax.get_by_id("instance-sidebar", name="Selected instance: " + label).wait_until_visible()
    if item.frame() != (left, top, width, height):
        raise AssertionError("Grid card moved after the pointer selected it")
    pointer(0)
    print("The real pointer selected the matching accessible tile.", flush=True)
    time.sleep(.65)
    deadline = time.monotonic() + 8
    previous = None
    while True:
        time.sleep(.25)
        ui.words()
        hovered = frame_in_points(ui, scale)
        samples = [hovered.getpixel(point) for point in points]
        if samples == previous and all(max(abs(c - d) for c, d in zip(pixel, image.getpixel(point))) > 2
                                       for point, pixel in zip(points, samples)):
            break
        if time.monotonic() >= deadline:
            raise AssertionError("Selected tile did not settle into its hover state")
        previous = samples
    diff = ImageChops.difference(selected.crop(region), hovered.crop(region))
    if any(high > 8 for _, high in diff.getextrema()):
        raise AssertionError("The selected card changed before its pointer press")
    # A timed-out capture can replace the VNC proxy. Press at the verified
    # position on the current connection instead of its default origin.
    move(*target)
    pointer(0)
    screen = ui.screen
    screen.mouseDown(1)
    try:
        time.sleep(0.1)
        pointer(1)
        ui.words()
        if screen is not ui.screen:
            raise AssertionError("Display reconnected while the grid press was held")
        pressed = frame_in_points(ui, scale)
        for point in points:
            if max(abs(c - d) for c, d in zip(hovered.getpixel(point), pressed.getpixel(point))) > 2:
                delta = [max(abs(c - d) for c, d in zip(hovered.getpixel(p), pressed.getpixel(p))) for p in points]
                raise AssertionError(f"Pressing the instance changed its hover background: {delta}")
        diff = ImageChops.difference(hovered.crop(region), pressed.crop(region))
        if any(high > 8 for _, high in diff.getextrema()):
            raise AssertionError("Pressing the instance changed its icon appearance")
    finally:
        if screen is not ui.screen:
            move(*target)
        ui.screen.mouseUp(1)
    time.sleep(0.1)
    pointer(0)
    ui.words()
    released = frame_in_points(ui, scale)
    move(78, 14)
    for point in points:
        if max(abs(c - d) for c, d in zip(hovered.getpixel(point), released.getpixel(point))) > 2:
            raise AssertionError("Releasing the instance did not restore the hover background")
    ax.get_by_id("instance-sidebar", name="Selected instance: " + label).wait_until_visible()
    print("Grid press and release verified. Pointer routing fallbacks", sorted(fallback), flush=True)
    ax.get_by_id("split_pane_right", name="Split Right").click()
    ax.get_by_id("pane/0/instance/WoolSource", name=label).wait_until_visible()
    ax.get_by_id("pane/1/instance/WoolSource", name=label).click()
    ax.get_by_id("instance-sidebar", name="Selected instance: " + label).wait_until_visible()
    ui.wait("Azalea", leftmost=True)
    print("Verified scaled grid art, stable two-line title alignment, no summary or outline, and split selection.", flush=True)
    ui.stop(app, menu=False, timeout=35)


@contextmanager
def activation(ui, app, edit):
    from ..modpacks.archives import single_pane

    with single_pane(ui, app), preserve_workspace(ui, app) as root:
        base = root + r'''
            cfg="${settings%/*}/library/launcher.cfg"
            guard="../.activation-$tag"
            log=WoolSource/.minecraft/logs/latest.log
            test -f "$cfg" && test ! -L "$cfg" || exit 1
        '''
        ui.shell(base + r'''
            test ! -e "$log" && test ! -L "$log" || exit 1
            if grep -Fqx "name=Amber Reef" ./*/instance.cfg; then exit 76; fi
            test -f "WoolSource/$tag" && test ! -L "WoolSource/$tag" && test ! -L WoolSource || exit 1
            mkdir -m 700 "$guard"
            cp -p "$cfg" "$guard/original"
            cmp -s "$cfg" "$guard/original"
        ''')
        try:
            ui.shell(base + 'value=' + ('true' if edit else 'false') + r'''
                sed -i '' '/^EditInstanceOnDoubleClick=/d' "$cfg"
                printf '\nEditInstanceOnDoubleClick=%s\n' "$value" >> "$cfg"
                grep -Fxq "EditInstanceOnDoubleClick=$value" "$cfg"
                printf 'OverrideConsole=true\nShowConsole=false\n' >> WoolSource/instance.cfg
            ''')
            ui.shell(base + """sed -i '' 's/^name=WoolSource$/name=Amber Reef/' WoolSource/instance.cfg""")
            ui.launch(app)
            ax = ui.ax(app)
            ax.get_by_id("instance/Seed").click(45)
            ax.get_by_id("instance/WoolSource", name="Amber Reef").wait_until_actionable()
            x, y = ui.wait("Amber Reef", exact=True, leftmost=True)
            ui.screen.mouseMove(x, y - 50)
            time.sleep(.25)
            ui.screen.mousePress(1)
            ax.get_by_id("instance-sidebar", name="Selected instance: Amber Reef").wait_until_visible()
            ui.shell(base + 'test "$(plutil -extract selected_instance raw "$settings")" = WoolSource')
            print("Activation card selected and saved", flush=True)
            if not edit:
                shortcut_game.mark_launch(ui, base)
            time.sleep(.8)
            ui.screen.mousePress(1)
            time.sleep(.08)
            ui.screen.mousePress(1)
            print("Activation double-click sent", flush=True)
            yield ax, base
        finally:
            try:
                if ui.process and ui.process.poll() is None:
                    ui.stop(app, menu=False)
            finally:
                ui.shell(base + r'''
                    test -f "$guard/original" && test ! -L "$guard/original" || exit 1
                    cp -p "$guard/original" "$cfg"
                    cmp -s "$guard/original" "$cfg"
                    rm -- "$guard/original"
                    rmdir "$guard"
                ''')
                print("Restored the exact original workspace preferences.", flush=True)


def edit_on_activate(ui, app):
    """Double-click the icon to edit without starting the game."""
    with activation(ui, app, True) as (ax, base):
        ax.get_by_id("editor-nav-Minecraft").wait_until_visible()
        ax.get_by_id("editor-nav-Version").wait_until_actionable()
        ui.wait("Amber Reef")
        ui.stop(app, menu=False)
        ui.shell(base + 'test ! -e "$log" && test -f "WoolSource/$tag"')


def activate_card(ui, app):
    """Launch the tagged game by double-click and verify the player and clean exit."""
    from ..launching.console_lifecycle import quit_from_title

    with activation(ui, app, False) as (ax, base):
        shortcut_game.wait_for(ui, base, r'''grep -q 'Setting user: ' "$log" &&
            /usr/sbin/lsof -a -c java -t "$log" >/dev/null 2>&1''', "No signed-in client", 600, starting=True)
        print("Activation client owns the fixture log", flush=True)
        shortcut_game.wait_title(ui)
        print("Activation title and Quit Game visible", flush=True)
        try:
            shortcut_game.check_player(ui, base, False)
            print("Activation player verified", flush=True)
        finally:
            print("Activation cleanup used", quit_from_title(ui, base), flush=True)
        ax.get_by_id("instance/WoolSource").click(30)
        ax.get_by_id("sidebar-launch").wait_until_actionable()
        print("Activation returned to the launch control", flush=True)
