# SPDX-License-Identifier: GPL-3.0-only
"""Exercise launch warnings without creating actual memory pressure or starting a game."""

from .global_installation import isolated_installation
from .instance_detect import guest_check
from . import automatic
from ..engine import instance_flag
from ..instance_management.copy import fixture
from ..launcher_settings.console_settings import search_console
from ..launching import expect_console_diagnostic
from ..launching.restart import wait_for_marker
from ..modpacks.archives import action, single_pane


WARNING = "The system is under high memory pressure"
MESSAGES = {
    2: ("The system is under increased memory pressure.\n"
        "This may lead to lag or slowdowns.\n"
        "If possible, close other applications before continuing.\n\nLaunch anyway?"),
    4: ("Your system is under critical memory pressure.\n"
        "This may lead to severe slowdowns, crashes or system instability.\n"
        "It is recommended to close other applications or restart your system.\n\nLaunch anyway?"),
}


def _respond(ui, ax, level, choice):
    dialog = ax.get_by_id("launch-memory-dialog", name="High memory pressure")
    if dialog.wait_until_visible(180).inspect() != ["AXWindow", "id"]:
        raise AssertionError("High memory pressure must be an accessible dialog")
    modal = ax.within("launch-memory-dialog")
    notice = modal.get_by_id("launch-memory-message", name=MESSAGES[level]).wait_until_visible()
    if notice.inspect() != ["AXGroup", "id"]:
        raise AssertionError("The memory warning must be an accessible alert")
    cancel = action(modal, "launch-memory-cancel", "Cancel").wait_until_actionable()
    proceed = action(modal, "launch-memory-continue", "Continue").wait_until_actionable()
    if choice in {"esc", "enter"}:
        ui.key(choice)
    elif choice == "cancel":
        cancel.click()
    else:
        proceed.click()
    dialog.expect_absent(20)


def _attempt(ui, app, base, level, global_warning, local_warning, choice):
    settings = (
        f"level={level}\nglobal={str(global_warning).lower()}\n"
        f"local_warning={str(local_warning).lower()}\n"
    )
    guest_check(ui, base + settings + r'''
        sed -i '' "s/^LowMemWarning=.*/LowMemWarning=$global/" "$cfg"
        sed -Ei '' '/^(LowMemWarning|OverrideMemory)=/d' "$local_cfg"
        if test "$local_warning" = none; then
            echo OverrideMemory=false >> "$local_cfg"
        else
            printf 'OverrideMemory=true\nLowMemWarning=%s\n' "$local_warning" >> "$local_cfg"
        fi
        rm -f "$game/qa-reached"
        test ! -e "$game/logs/latest.log" && test ! -e "$game/crash-reports" || exit 71
    ''')
    ax = automatic.open_for_launch(ui, app)
    instance_flag(ui, base, "pressure", level)
    automatic.start_launch(ui, ax, base)
    try:
        if choice != "auto":
            _respond(ui, ax, level, choice)
        reached = choice in {"auto", "continue"}
        if reached:
            wait_for_marker(ui, base, 'test -f "$game/qa-reached"', "Launch did not reach the wrapper guard.")
            ax.get_by_id("launch-memory-dialog").expect_absent()
            expect_console_diagnostic(ax, "Game crashed.")
            search_console(ax, WARNING, level != 1)
        else:
            expect_console_diagnostic(ax, WARNING)
    except Exception:
        automatic.launch_phase(ui, base)
        raise
    ui.stop(app, menu=False)
    guest_check(ui, base + settings + r'''
        grep -Fxq "LowMemWarning=$global" "$cfg"
        if test "$local_warning" = none; then
            grep -Fxq 'OverrideMemory=false' "$local_cfg"
            if grep -q '^LowMemWarning=' "$local_cfg"; then exit 73; fi
        else
            grep -Fxq 'OverrideMemory=true' "$local_cfg"
            grep -Fxq "LowMemWarning=$local_warning" "$local_cfg"
        fi
        test ! -e "$game/logs/latest.log" && test ! -e "$game/crash-reports" || exit 74
    ''' + ('test -f "$game/qa-reached"' if reached else 'test ! -e "$game/qa-reached"'))
    print(f"Pressure {level}, global={global_warning}, instance={local_warning}, response={choice} verified.",
          flush=True)


def exercise(ui, app, *, instance):
    with single_pane(ui, app), fixture(ui, app, "shortcut_game", unique=True) as setup:
        with isolated_installation(ui, app, IgnoreJavaWizard="true", LowMemWarning="true") as (prefs, _):
            base = prefs + setup + r'''
                test -f "WoolSource/$tag" && test ! -L WoolSource && test ! -L WoolSource/.minecraft || exit 61
                cd ..
                instance=instances/WoolSource
                local_cfg="$instance/instance.cfg"
                game="$instance/.minecraft"
                test -f "$local_cfg" && test ! -L "$local_cfg" && test -f "$cfg" || exit 62
            '''
            guest_check(ui, base + r'''
                printf '%s\n' 'OverrideCommands=true' 'WrapperCommand=/bin/sh qa-stop.sh' \
                    'OverrideConsole=true' 'ShowConsole=false' 'ShowConsoleOnError=false' >> "$local_cfg"
                cat > "$game/qa-stop.sh" <<'WRAPPER'
#!/bin/sh
set -eu
cat >/dev/null
touch qa-reached
exit 75
WRAPPER
            ''')
            if instance:
                attempts = ((2, False, True, "cancel"), (4, False, True, "esc"), (4, True, False, "auto"))
            else:
                attempts = ((1, True, None, "auto"), (2, True, None, "enter"),
                            (4, True, None, "continue"), (2, False, None, "auto"))
            for attempt in attempts:
                _attempt(ui, app, base, *attempt)
