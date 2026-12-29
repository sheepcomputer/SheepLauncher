# SPDX-License-Identifier: GPL-3.0-only
"""Sheep sign-in preflight and manual enrollment in the private VM."""
import subprocess as sp
import time
import uuid
from contextlib import contextmanager


@contextmanager
def preserve_default(ui):
    """Compare the default and optionally the ordered saved profiles inside the guest."""
    if getattr(ui, "_default_profile_guard", None):
        raise RuntimeError("The saved account guard is already active")
    token = uuid.uuid4().hex
    ui._default_profile_guard = token
    try:
        yield
    finally:
        del ui._default_profile_guard
        try:
            ui.shell(f'''set -eu
                cd "$HOME/SheepQA"
                test -f .guest-only && test -d runtime && test ! -L runtime || exit 59
                anchor=runtime/.qa-default-{token}
                if [[ -e "$anchor" || -L "$anchor" ]]; then
                    test -f "$anchor" && test ! -L "$anchor" || exit 59
                    rm -- "$anchor"
                fi
            ''')
        except sp.CalledProcessError:
            raise RuntimeError("Could not remove the saved account comparison inside the guest.") from None


def verify_profiles(ui, apps=("sheep",), *, remember=False, check_profiles=False):
    # Evaluate only non-secret account metadata in the guest. No names, IDs
    # or authentication material are sent back to the runner.
    if tuple(apps) != ("sheep",):
        raise ValueError("The account check only supports Sheep")
    token = getattr(ui, "_default_profile_guard", "")
    if (remember or check_profiles) and not token:
        raise ValueError("Use preserve_default to capture a saved account comparison")
    baseline = f'qa_guard={token}\nqa_remember={str(remember).lower()}\n'
    baseline += f'qa_profiles={str(check_profiles).lower()}\n'
    try:
        ui.shell(baseline + r"""
            set -eu
            cd "$HOME/SheepQA/sheep"
            test -f ../.guest-only
            store=accounts.json
            test -s "$store" && test ! -L "$store" || exit 59
            active=
            if [[ "$qa_profiles" == true ]]; then
                [[ $(plutil -extract sheepDemoSelected raw "$store" 2>/dev/null || true) != true ]] || exit 58
                profiles=("$qa_guard")
            fi
            i=0
            while kind=$(plutil -extract "accounts.$i.type" raw "$store" 2>/dev/null); do
                if [[ "$kind" == MSA && $(plutil -extract "accounts.$i.active" raw "$store" 2>/dev/null) == true ]]; then
                    test -z "$active"
                    active=$(plutil -extract "accounts.$i.profile.id" raw "$store")
                    [[ "$active" =~ ^[a-fA-F0-9]{32}$ ]] || exit 59
                fi
                if [[ "$qa_profiles" == true ]]; then
                    # Ignore session renewal. Keep only the profile identity, name and order.
                    id=$(plutil -extract "accounts.$i.profile.id" raw "$store" 2>/dev/null)
                    name=$(plutil -extract "accounts.$i.profile.name" raw "$store" 2>/dev/null)
                    profiles+=("$kind" "$(printf '%s' "$id" | tr A-F a-f)" "$name")
                fi
                i=$((i+1))
            done
            test -n "$active"
            if [[ -n "$qa_guard" ]]; then
                test -d ../runtime && test ! -L ../runtime || exit 59
                anchor="../runtime/.qa-default-$qa_guard"
                digest=$(printf '%s\n%s\n' "$qa_guard" "$active" | tr A-F a-f | shasum -a 256 | awk '{print $1}')
                test "${#digest}" -eq 64
                if [[ "$qa_profiles" == true ]]; then
                    roster=$(printf '%s\0' "${profiles[@]}" | shasum -a 256 | awk '{print $1}')
                    test "${#roster}" -eq 64
                    digest="$digest $roster"
                fi
                if [[ "$qa_remember" == true ]]; then
                    umask 077
                    set -C
                    printf '%s\n' "$digest" > "$anchor"
                else
                    test -f "$anchor" && test ! -L "$anchor" || exit 59
                    expected=$(cat "$anchor")
                    # Other scenarios and intermediate checks compare just the default.
                    if [[ "$qa_profiles" != true ]]; then expected=${expected%% *}; fi
                    test "$expected" = "$digest" || exit 58
                fi
            fi
        """)
    except sp.CalledProcessError as error:
        if error.returncode == 58:
            if check_profiles:
                raise RuntimeError("Saved Sheep profiles, their order or the default changed.") from None
            raise RuntimeError("The original Sheep launcher default changed during the scenario.") from None
        raise RuntimeError("Choose a signed-in Microsoft profile as the default in Sheep. "
                           "Use --enroll sheep if sign-in is required.") from None


def enroll_account(ui, app):
    if app != "sheep":
        raise ValueError("Enrollment only supports Sheep")
    ui.launch(app)
    print("Sign in to Sheep in the Tart window. Restore the original default if you add a second "
          "account, then quit the launcher.", flush=True)
    if ui.process.wait(timeout=900):
        raise RuntimeError("Enrollment window closed unexpectedly")
    verify_profiles(ui, [app])
    print(f"Default Microsoft profile saved in {app}.")


def account_check(ui, signed_in):
    if signed_in:
        from ax import AXError
        from .launch_account import account_window, stop
        ax = account_window(ui)
        try:
            active = ax.get_by_role("AXButton", "Signed In, Default Account")
            try:
                active.wait_until_visible(15)
            except AXError as error:
                if error.reason != "missing":
                    raise
                for status in ("Refreshing", "Expired", "Sign In Required", "Sign In Unavailable",
                               "Offline", "Timed Out", "Refresh Failed", "No Java Edition license"):
                    try:
                        ax.get_by_role("AXButton", status + ", Default Account").wait_until_visible(0)
                    except AXError as state:
                        if state.reason != "missing":
                            raise
                        continue
                    if status != "Refreshing":
                        raise RuntimeError(f"Sheep saved-session preflight blocked. Account status is {status}.") from None
                    print("Waiting for the saved session to finish refreshing.", flush=True)
                    active.wait_until_visible(45)
                    break
                else:
                    raise
        finally:
            stop(ui)
        print("PASS Sheep account manager with saved sign-in", flush=True)
        return
    ui.launch("sheep")
    from ..workspace import window_controls
    # Move the title bar below the stock guest's notification banner.
    # Measure the actual move because macOS can constrain the window.
    _, top = window_controls(ui)
    ui.screen.mouseMove(860, top)
    ui.screen.mouseDown(1)
    for delta in range(0, 125, 8):
        ui.screen.mouseMove(860, top + delta)
        time.sleep(.04)
    ui.screen.mouseUp(1)
    time.sleep(.4)
    _, top = window_controls(ui)
    # The account avatar is the middle of the three top-right toolbar controls.
    ui.screen.mouseMove(1140, top)
    time.sleep(.4)
    ui.screen.mousePress(1)
    ui.click("Manage Accounts")
    ui.wait("Add Offline Profile")
    ui.shell('test ! -s "$HOME/SheepQA/sheep/accounts.json"')
    ui.stop("sheep")
    print("PASS Sheep account manager (offline UI only)")


def exercise(ui, *, check_profiles=False):
    account_check(ui, signed_in=True)
    verify_profiles(ui, check_profiles=check_profiles)
