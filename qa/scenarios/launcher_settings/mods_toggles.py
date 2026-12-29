# SPDX-License-Identifier: GPL-3.0-only
"""Verify settings switches in the signed-in guest and restore its fixture settings."""

import time
import uuid

from ax import AXError
from . import open_page
from .playtime import guest
from ..modpacks.archives import checked
from ..workspace import pointer_scale

DISABLED = {
    "DownloadsDirWatchRecursive": ("Check subfolders for blocked mods", True),
    "MoveModsFromDownloadsDir": ("Move blocked mods instead of copying them", False),
}
CREATION_DOWNLOADS = "DownloadGameFilesDuringInstanceCreation"
ENABLED = {
    "ModMetadataDisabled": "Disable mod metadata",
    "ModDependenciesDisabled": "Disable automatic mod dependencies",
    "ShowModIncompat": "Show incompatible mods",
    "SkipModpackUpdatePrompt": "Skip modpack update prompts",
    CREATION_DOWNLOADS: "Disable game file downloads when creating an instance",
}


def open_toggles(ui, app):
    ui.launch(app)
    ax = ui.ax(app)
    ax.get_by_id("instance/Seed").wait_until_visible(45)
    open_page(ui, app, "General")
    ax.get_by_id("launcher-settings-search").fill("Mods and Modpacks")
    ax.get_by_id("preferences-navigation/General", name="General").click()
    return ax


def switch(ax, key, name):
    return ax.get_by_id(f"preferences-toggle/{key}", name=name).wait_until_visible()


def click_switch(ui, item, label):
    ui.wait(label, exact=True)
    scale = pointer_scale(ui)
    left, top, width, height = item.frame()
    x, y = left + width // 2, top + height // 2
    ui.screen.mouseMove(x * scale, y * scale)
    time.sleep(.25)
    # Negative checks on disabled switches only count if the click lands on the control.
    px, py, down, window, _, _ = ui.shell(
        '"$HOME/SheepQA/runtime/window-bounds" sheep-grid-pointer'
    ).split()
    if down != "0" or int(window) <= 0 or max(abs(int(px) - x), abs(int(py) - y)) > 2:
        raise AssertionError("The guest pointer did not reach the settings switch")
    left, top, width, height = item.frame()
    if not (left <= int(px) < left + width and top <= int(py) < top + height):
        raise AssertionError("The settings switch moved away from the pointer")
    ui.screen.mousePress(1)
    time.sleep(.25)
    print(f"Confirmed a pointer click on the switch at {scale}× display scale", flush=True)


def persisted(ui, base, key, on):
    expected = str(on).lower()
    deadline = time.monotonic() + 8
    while True:
        if guest(ui, base + f"\nsed -n 's/^{key}=//p' \"$cfg\"") == expected:
            return
        if time.monotonic() >= deadline:
            raise AssertionError(f"{key} did not persist as {expected}")
        time.sleep(.2)


def exercise(ui, app):
    token = "sheep-mod-toggles-" + uuid.uuid4().hex
    switch_keys = "|".join((*DISABLED, *ENABLED))
    base = f'token={token}\nkeys="^({switch_keys})="\n' + r"""
        set -eu
        umask 077
        cd "$HOME/SheepQA/sheep"
        test -f ../.guest-only
        cfg=sheeplauncher.cfg
        backup="/tmp/$token"
        test -f "$cfg" && test ! -L "$cfg" || exit 1
        test "$(head -1 "$cfg")" = '[General]'
    """
    guest(ui, base + r"""
        mkdir -m 700 "$backup"
        sed -En "/$keys/p" "$cfg" > "$backup/saved"
    """)
    try:
        initial = {key: on for key, (_, on) in DISABLED.items()}
        initial.update(dict.fromkeys(ENABLED.keys() - {CREATION_DOWNLOADS}, False))
        values = "\\n".join(f"{key}={str(on).lower()}" for key, on in initial.items())
        guest(ui, base + f"""
            sed -E -i '' "/$keys/d" "$cfg"
            printf '%b\n' '{values}' > "$backup/fixture"
            sed -i '' "1r $backup/fixture" "$cfg"
        """)
        ax = open_toggles(ui, app)
        for key, (name, expected) in DISABLED.items():
            item = switch(ax, key, name)
            checked(item, expected)
            item.expect_disabled()
            if item.inspect() != ["AXCheckBox", "id"]:
                raise AssertionError(f"{key} exposed an action or unexpected role")
            for attempt in (item.click, item.focus):
                try:
                    attempt(timeout=0)
                except AXError as error:
                    if error.reason != "disabled":
                        raise
                else:
                    raise AssertionError(f"{key} accepted an AX action")
            click_switch(ui, item, name)
            checked(item, expected)
            persisted(ui, base, key, expected)
            ui.key("space")
            checked(item, expected)
            persisted(ui, base, key, expected)
            print(f"{key}: disabled AX switch rejected press and focus; pointer/space left it unchanged", flush=True)

        pointer_key = "ModMetadataDisabled"
        pointer_switch = switch(ax, pointer_key, ENABLED[pointer_key])
        pointer_switch.wait_until_actionable()
        checked(pointer_switch, False)
        persisted(ui, base, pointer_key, False)
        click_switch(ui, pointer_switch, ENABLED[pointer_key])
        persisted(ui, base, pointer_key, True)
        checked(pointer_switch, True)
        print("Verified pointer activation on the enabled metadata switch", flush=True)
        ui.key("space")
        persisted(ui, base, pointer_key, False)
        checked(pointer_switch, False)
        print("Verified Space activation on the enabled metadata switch", flush=True)

        for key, name in ENABLED.items():
            item = switch(ax, key, name).wait_until_actionable()
            if not {"AXCheckBox", "id", "AXPress"}.issubset(item.inspect()):
                raise AssertionError(f"{key} is missing an accessible switch action")
            inverted = key == CREATION_DOWNLOADS
            checked(item, False)
            item.click()
            checked(item, True)
            persisted(ui, base, key, not inverted)
            print(f"{key}: checked and saved through AX", flush=True)

        ui.stop(app, menu=False)
        ax = open_toggles(ui, app)
        for key, (name, expected) in DISABLED.items():
            item = switch(ax, key, name)
            item.expect_disabled()
            checked(item, expected)
        for key, name in ENABLED.items():
            item = switch(ax, key, name)
            inverted = key == CREATION_DOWNLOADS
            checked(item, True)
            item.click()
            checked(item, False)
            persisted(ui, base, key, inverted)
            print(f"{key}: reopened checked, then unchecked and saved through AX", flush=True)
    finally:
        if ui.process and ui.process.poll() is None:
            ui.stop(app, menu=False)
        guest(ui, base + r"""
            test -f "$backup/saved" && test ! -L "$backup/saved" || exit 1
            sed -E -i '' "/$keys/d" "$cfg"
            sed -i '' "1r $backup/saved" "$cfg"
            sed -En "/$keys/p" "$cfg" | cmp -s - "$backup/saved"
            rm -f -- "$backup/fixture" "$backup/saved"
            rmdir "$backup"
        """)
