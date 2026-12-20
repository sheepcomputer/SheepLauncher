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
            sed -Ei '' '/^(PaneStyle|PaneHeaderBehavior|PaneAnimation|ToolbarLayout)=/d' "$localcfg"
            printf '\nPaneStyle=compact\nPaneHeaderBehavior=always\nPaneAnimation=off\nToolbarLayout=above\n' >> "$localcfg"
        """)
        ax = start(ui, app)
        controls = {
            "zoom_pane": "Zoom Pane", "move_pane_to_new_tab": "Move Pane to New Tab",
            "split_pane_right": "Split Right", "split_pane_down": "Split Down", "close_pane": "Close Pane",
        }
        for key in ("zoom_pane", "move_pane_to_new_tab"):
            ax.get_by_id(key, name=controls[key]).expect_disabled()
        ax.get_by_id("split_pane_right", name="Split Right").click()
        for index in (0, 1):
            ax.get_by_id(f"pane/{index}/instance/WoolSource").wait_until_visible()
            for key, label in controls.items():
                control = ax.get_by_id(key if index == 0 else key + "/1", name=label)
                if not {"AXButton", "id", "AXPress"}.issubset(control.wait_until_actionable().inspect()):
                    raise AssertionError("Expected an identified pane button with AXPress")
        print("Verified disabled single-pane actions and ten unique split actions", flush=True)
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
