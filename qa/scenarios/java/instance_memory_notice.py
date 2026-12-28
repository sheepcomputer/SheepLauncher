# SPDX-License-Identifier: GPL-3.0-only
"""Check instance memory advice, automatic saving, and saved limits in Sheep."""

import subprocess

from ax import AXError

from ..instance_management.copy import fixture
from ..instance_settings.window_size import wait_for_saved_settings


ADVICE = {
    "near-capacity": "Maximum memory allocation is close to your system memory capacity.",
    "at-capacity": "Maximum memory allocation meets or exceeds your system memory capacity.",
    "reversed": "Maximum memory is below minimum memory.",
}


def guest_check(ui, command):
    try:
        return ui.shell(command)
    except subprocess.CalledProcessError as error:
        raise AssertionError(f"Guest memory fixture check failed ({error.returncode}).") from None


def open_java(ui, app):
    ui.launch(app)
    ax = ui.ax(app)
    ax.get_by_id("instance/WoolSource").click(45)
    ax.get_by_id("instance-sidebar", name="Selected instance: WoolSource").wait_until_visible()
    ax.get_by_id("sidebar-overview").click()
    ax.get_by_id("editor-nav-Java").click()
    ax.get_by_id("editor-nav-Java", name="Java, selected").wait_until_visible()
    return ax


def expect_unchecked(locator):
    try:
        locator.run("checked", 0)
    except AXError as error:
        if error.reason == "unchecked":
            return
        raise
    raise AssertionError("Expected the memory switch to be off.")


def expect_advice(ax, expected=None):
    if expected:
        control = ax.get_by_id("instance-memory-" + expected, name=ADVICE[expected])
        control.wait_until_visible()
        if control.inspect() != ["AXGroup", "id"]:
            raise AssertionError("Expected a non-interactive accessibility status for memory advice.")
    for state in ADVICE:
        if state != expected:
            ax.get_by_id("instance-memory-" + state).expect_absent()


def saved(ui, base, minimum, maximum, low_warning):
    wait_for_saved_settings(ui, base, f'''
        grep -iqx 'OverrideMemory=true' "$cfg" || exit 61
        grep -qx 'MinMemAlloc={minimum}' "$cfg" || exit 62
        grep -qx 'MaxMemAlloc={maximum}' "$cfg" || exit 63
        grep -iqx 'LowMemWarning={low_warning}' "$cfg" || exit 64
    ''')


def exercise(ui, app):
    with fixture(ui, app, "java_memory_notice", unique=True) as root:
        base = root + '''
            cfg=WoolSource/instance.cfg
            test -f "WoolSource/$tag" && test ! -L "WoolSource/$tag" && test -f "$cfg" && test ! -L "$cfg" || exit 1
        '''
        total = int(guest_check(ui, '''
            bytes=$(/usr/sbin/sysctl -n hw.memsize) || exit 60
            printf '%s' "$((bytes / 1048576))"
        '''))
        if not 4096 <= total < 1_048_576:
            raise RuntimeError("The guest memory fixture cannot exercise both capacity thresholds.")
        threshold = total * 9 // 10

        guest_check(ui, base + r'''
            printf 'OverrideMemory=true\nMinMemAlloc=4096\nMaxMemAlloc=512\nLowMemWarning=false\n' >> "$cfg"
        ''')
        ax = open_java(ui, app)
        ax.get_by_id("instance-memory-minimum").run("value", value="512")
        maximum = ax.get_by_id("instance-memory-maximum")
        maximum.run("value", value="4096")
        saved(ui, base, 4096, 512, "false")
        maximum.fill("2048")
        saved(ui, base, 512, 2048, "false")
        ui.stop(app, menu=False)

        ax = open_java(ui, app)
        saved(ui, base, 512, 2048, "false")
        override = ax.get_by_id("instance-memory-override")
        warning = ax.get_by_id("instance-memory-low-warning")
        minimum = ax.get_by_id("instance-memory-minimum")
        maximum = ax.get_by_id("instance-memory-maximum")
        override.expect_checked()
        expect_unchecked(warning)
        for toggle in (override, warning):
            if not {"AXCheckBox", "id", "AXPress"}.issubset(toggle.inspect()):
                raise AssertionError("Expected an actionable accessibility switch.")
        for field, preset in ((minimum, "512"), (maximum, "2048")):
            field.run("value", value=preset)
            if field.inspect()[:2] != ["AXTextField", "id"]:
                raise AssertionError("Expected an identified accessibility text field.")
        print("Editing only the maximum preserved the displayed minimum after restart.", flush=True)
        ax.get_by_id("save-settings").expect_absent()
        ax.get_by_id("revert-settings").expect_absent()
        expect_advice(ax)

        for limit, advice in ((threshold, None), (threshold + 1, "near-capacity"),
                              (total, "at-capacity"), (total + 1, "at-capacity")):
            maximum.fill(str(limit))
            expect_advice(ax, advice)
            saved(ui, base, 512, limit, "false")
            maximum.run("value", value=str(limit))
            expect_advice(ax, advice)
        print("Instance memory capacity thresholds and automatic persistence verified.", flush=True)

        maximum.fill("7")
        expect_advice(ax)
        ax.get_by_id(
            "settings-feedback",
            name="MaxMemAlloc: Enter a whole number between 8 and 1048576 MiB.",
        ).wait_until_visible()
        saved(ui, base, 512, total + 1, "false")
        maximum.fill(str(total))
        saved(ui, base, 512, total, "false")
        expect_advice(ax, "at-capacity")
        ax.get_by_id("settings-feedback").expect_absent()
        ui.stop(app, menu=False)
        ax = open_java(ui, app)
        minimum = ax.get_by_id("instance-memory-minimum")
        maximum = ax.get_by_id("instance-memory-maximum")
        minimum.run("value", value="512")
        maximum.run("value", value=str(total))
        expect_advice(ax, "at-capacity")
        saved(ui, base, 512, total, "false")
        print("The invalid limit was rejected and the corrected limit survived restart.", flush=True)
        maximum.fill("1024")
        saved(ui, base, 512, 1024, "false")
        minimum.fill("2048")
        expect_advice(ax, "reversed")
        saved(ui, base, 1024, 2048, "false")
        minimum.run("value", value="1024")
        maximum.run("value", value="2048")
        expect_advice(ax)
        warning = ax.get_by_id("instance-memory-low-warning")
        warning.click()
        warning.expect_checked()
        saved(ui, base, 1024, 2048, "true")
        ui.stop(app, menu=False)
        print("Reversed limits were normalized and saved with the low-memory warning.", flush=True)

        ax = open_java(ui, app)
        override = ax.get_by_id("instance-memory-override")
        override.expect_checked()
        ax.get_by_id("instance-memory-low-warning").expect_checked()
        ax.get_by_id("instance-memory-minimum").run("value", value="1024")
        ax.get_by_id("instance-memory-maximum").run("value", value="2048")
        expect_advice(ax)
        override.click()
        ax.get_by_id("instance-memory-minimum").expect_absent()
        ax.get_by_id("instance-memory-maximum").expect_absent()
        ax.get_by_id("instance-memory-low-warning").expect_absent()
        expect_unchecked(override)
        wait_for_saved_settings(ui, base, '''
            if grep -Eiq '^(OverrideMemory=true|MinMemAlloc=|MaxMemAlloc=|LowMemWarning=)' "$cfg"; then
                exit 65
            fi
        ''')
        ui.stop(app, menu=False)
        ax = open_java(ui, app)
        override = ax.get_by_id("instance-memory-override")
        override.wait_until_visible()
        expect_unchecked(override)
        ax.get_by_id("instance-memory-maximum").expect_absent()
        expect_advice(ax)
        ui.stop(app, menu=False)
        print("Instance memory inheritance restored and verified after restart.", flush=True)
