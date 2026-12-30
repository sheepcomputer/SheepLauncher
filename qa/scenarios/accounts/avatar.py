# SPDX-License-Identifier: GPL-3.0-only
"""Read-only account avatar presentation and synthetic pixel probe."""
from .launch_account import stop
from . import verify_profiles


def exercise(ui, app):
    probe = ui.shell(r'''
        set -eu
        cd "$HOME/SheepQA/runtime"
        test -f ../.guest-only
        if test -x ./engine-checks; then
            export DYLD_FRAMEWORK_PATH="$PWD/lib" DYLD_LIBRARY_PATH="$PWD/lib"
            result=$(./engine-checks --exact backend::integration::account_avatars_use_prism_faces 2>&1) || {
                echo synthetic-failed
                printf '%s\n' "$result" | sed -nE 's|^.*integration.rs:([0-9]+):.*$|line \1|p'
                exit 0
            }
            if [[ "$result" == *"test result: ok. 1 passed"* ]]; then echo passed; else echo synthetic-failed; fi
        fi
    ''', timeout=60)
    if probe.startswith("synthetic-failed"):
        raise AssertionError("Synthetic avatar test failed " + probe.removeprefix("synthetic-failed").strip())
    if probe != "passed":
        raise AssertionError("Missing or incomplete synthetic avatar check")
    print("PASS Sheep avatar synthetic engine to GPUI pixel and cache checks", flush=True)
    status = ui.shell(r'''
        set -eu
        cd "$HOME/SheepQA/sheep"
        test -f ../.guest-only && test -f accounts.json && test ! -L accounts.json
        i=0
        while plutil -extract "accounts.$i.type" raw accounts.json >/dev/null 2>&1; do
            if [[ $(plutil -extract "accounts.$i.active" raw accounts.json 2>/dev/null || true) == true ]]; then
                if plutil -extract "accounts.$i.profile.skin.data" raw accounts.json 2>/dev/null | grep -q '^iVBOR'; then
                    echo skin
                else
                    echo default
                fi
                break
            fi
            i=$((i+1))
        done
    ''')
    assert status in ('skin', 'default'), "No active profile to check"
    description = 'Profile avatar' if status == 'skin' else 'Default account icon'
    count = int(ui.shell(r"""
        set -eu
        cd "$HOME/SheepQA/sheep"
        test -f ../.guest-only && test -f accounts.json && test ! -L accounts.json
        i=0
        while plutil -extract "accounts.$i.type" raw accounts.json >/dev/null 2>&1; do
            i=$((i+1))
        done
        echo "$i"
    """))
    if not count:
        raise AssertionError("Expected at least one signed-in profile")
    for attempt in range(2):
        ui.launch(app)
        try:
            ax = ui.ax(app)
            button = ax.get_by_id('account-manager', name=description).wait_until_actionable(45)
            assert 'AXButton' in button.inspect(), "Account control must remain a button"
            button.click()
            ax.get_by_id('account-manager/manage', name='Manage Accounts').click()
            ax.get_by_role('AXButton', 'Signed In, Default Account').wait_until_actionable(20)
            for key, label in (("add-account", "Add Account"), ("add-offline-account", "Add Offline Profile")):
                add = ax.get_by_id(key, name=label).wait_until_actionable(30)
                if not {"AXButton", "id", "AXPress"}.issubset(add.inspect()):
                    raise AssertionError("Account manager has no accessible add action")
            for index in range(count):
                row = ax.get_by_id(f"account-profile/{index}").wait_until_actionable(30)
                if not {"AXButton", "id", "AXPress"}.issubset(row.inspect()):
                    raise AssertionError("Saved profile row lacks an identified action")
            ax.get_by_id(f"account-profile/{count}").expect_absent()
        finally:
            stop(ui)
        verify_profiles(ui)
    print("PASS Sheep toolbar " + description + " and account controls after restart", flush=True)
