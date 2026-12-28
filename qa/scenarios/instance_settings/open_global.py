# SPDX-License-Identifier: GPL-3.0-only
"""Open global settings without writing inherited preferences or instance drafts."""
import time
import subprocess
from ..accounts.instance_profile import select_instance
from ..instance_management.copy import fixture
from .command_variables import guest_check


def window_point(ui, base, *, first):
    # Keep the window number inside the guest, returning only the click point.
    script = base + r"""
        result=$("$HOME/SheepQA/runtime/window-bounds" preferences) || exit 73
        set -- $result
        test "$#" = 5 || exit 74
    """ + ('''
        printf '%s' "$1" > WoolSource/preference-window
        printf '%s %s' "$2" "$3"
    ''' if first else '''
        test "$(cat WoolSource/preference-window)" = "$1" || exit 75
        printf '%s %s' "$2" "$3"
    ''')
    try:
        return tuple(map(int, ui.shell(script).split()))
    except subprocess.CalledProcessError as error:
        raise AssertionError(f"Preferences window identity check failed (guest status {error.returncode}).") from None


def click_point(ui, point):
    ui.screen.mouseMove(*point)
    time.sleep(.2)
    ui.screen.mousePress(1)
    time.sleep(.35)


def exercise(ui, app, *, page):
    with fixture(ui, app, "open_global", unique=True) as root:
        base = root + '''
            test -d WoolSource && test ! -L WoolSource && test -f "WoolSource/$tag" && test ! -L "WoolSource/$tag" || exit 1
            cfg=WoolSource/instance.cfg
            test -f "$cfg" && test ! -L "$cfg" || exit 1
        '''
        guest_check(ui, base + r'''
            printf 'OverrideWindow=true\nOverrideMiscellaneous=true\nMinecraftWinWidth=854\nMinecraftWinHeight=480\n' >> "$cfg"
            printf 'OverrideMemory=true\nMinMemAlloc=512\nMaxMemAlloc=2048\n' >> "$cfg"
        ''', "Could not seed the synthetic instance settings")
        ax = select_instance(ui, app)
        ax.get_by_id("sidebar-overview").click()
        ax.get_by_id("editor-nav-" + page).click()
        draft = ax.get_by_id("instance-window-width" if page == "Minecraft" else "instance-memory-maximum")
        # An invalid draft stays local across navigation in the autosaving editor.
        initial, change = ("854", "0") if page == "Minecraft" else ("2048", "7")
        draft.run("value", value=initial)
        guest_check(ui, base + 'cp "$cfg" WoolSource/baseline', "Could not snapshot the synthetic config")

        def unchanged():
            guest_check(ui, base + 'cmp -s "$cfg" WoolSource/baseline', "Opening global preferences wrote the instance draft")

        def open_page(target):
            link = ax.get_by_id("instance-open-global-settings", name="Open Global Settings")
            link.wait_until_actionable()
            if not {"AXButton", "id", "AXPress"}.issubset(link.inspect()):
                raise AssertionError("Global settings link accessibility role or action")
            link.click()
            header = ax.get_by_id("launcher-settings-page", name=target).wait_until_visible(20)
            if header.inspect() != ["AXGroup", "id"]:
                raise AssertionError("Global settings header should identify the active page")
            search = ax.get_by_id("launcher-settings-search", name="Search launcher settings")
            search.run("value", value="")
            unchanged()
            return search

        draft.fill(change)
        validation = ("MinecraftWinWidth: Enter a whole number between 1 and 65536 pixels." if page == "Minecraft"
                      else "MaxMemAlloc: Enter a whole number between 8 and 1048576 MiB.")
        ax.get_by_id("settings-feedback", name=validation).wait_until_visible()
        ax.get_by_id("save-settings").expect_absent()
        search = open_page(page)
        print("Global settings fresh route verified.", flush=True)
        search.fill("synthetic-no-results")
        click_point(ui, window_point(ui, base, first=True))
        ax.get_by_id("instance-open-global-settings").wait_until_visible()
        draft.run("value", value=change)
        unchanged()
        print("Global settings draft retained on return.", flush=True)
        other = "Java" if page == "Minecraft" else "Minecraft"
        ax.get_by_id("editor-nav-" + other).click()
        ax.get_by_id("instance-memory-maximum" if other == "Java" else "instance-window-width").wait_until_visible()
        open_page(other)
        print("Global settings reuse route and cleared query verified.", flush=True)
        editor_point = window_point(ui, base, first=False)
        print("Global settings same native window confirmed.", flush=True)
        click_point(ui, editor_point)
        ax.get_by_id("instance-open-global-settings").wait_until_visible()
        ax.get_by_id("editor-nav-" + page).click()
        draft.run("value", value=change)
        draft.fill(initial)
        draft.run("value", value=initial)
        ax.get_by_id("revert-settings").expect_absent()
        unchanged()
        ui.stop(app, menu=False)
        unchanged()
        print("Global settings navigation left the tagged configuration unchanged.", flush=True)
