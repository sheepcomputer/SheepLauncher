# SPDX-License-Identifier: GPL-3.0-only
"""Temporarily hold new work at the signed-in QA engine's worker boundary."""
from contextlib import contextmanager
import uuid


def instance_flag(ui, setup, flag, value):
    if (flag, value) not in {("pressure", 1), ("pressure", 2), ("pressure", 4),
                              ("no-dependency", 1), ("version-dependency", 1),
                              ("shared-artifact", 1), ("size-fr", 1)}:
        raise ValueError("Unknown guest test flag")
    ui.shell(setup + f"\nflag={flag}\nvalue={value}\n" + r'''
        set -eu
        cd "$HOME/SheepQA"
        test -f .guest-only && test ! -L .guest-only && test ! -L runtime || exit 70
        instance=sheep/instances/WoolSource
        test -f "$instance/$tag" && test ! -L "$instance" || exit 71
        pid=$(pgrep -x SheepLauncher)
        [[ "$pid" =~ ^[1-9][0-9]*$ ]] || exit 72
        exe="$PWD/runtime/SheepLauncher.app/Contents/MacOS/SheepLauncher"
        /usr/sbin/lsof -a -p "$pid" -d txt -t "$exe" | grep -qx "$pid"
        umask 077
        set -C
        printf '%s' "$value" > "$instance/.qa-$flag-$pid"
    ''')


@contextmanager
def held_engine(ui, *, operation="engine"):
    if operation not in ("engine", "startup", "archive-extraction", "shortcut-cleanup", "launch-settings", "resource-published", "resource-added",
                          "resource-replacement",
                          "stage-skin-rename", "stage-instance-export", "stage-mod-metadata-export"):
        raise ValueError("Unknown guest worker boundary")
    token = uuid.uuid4().hex
    guard = r"""
        set -eu
        cd "$HOME/SheepQA"
        test -f .guest-only && test ! -L .guest-only || exit 70
        exe="$PWD/runtime/SheepLauncher.app/Contents/MacOS/SheepLauncher"
        pid=$(pgrep -x SheepLauncher)
        [[ "$pid" =~ ^[1-9][0-9]*$ ]] || exit 72
        /usr/sbin/lsof -a -p "$pid" -d txt -t "$exe" | grep -qx "$pid"
    """
    pid = ui.shell(guard + f'''
        test -d runtime && test ! -L runtime || exit 70
        gate=runtime/.hold-{operation}-$pid
        mkdir "$gate"
        touch "$gate/{token}"
        echo "$pid"
    ''')
    if not pid.isdecimal():
        raise RuntimeError("Could not identify the QA engine process.")
    try:
        yield
    finally:
        ui.shell(f'''
            set -eu
            cd "$HOME/SheepQA"
            gate=runtime/.hold-{operation}-{pid}
            test -f .guest-only && test ! -L .guest-only && test ! -L runtime && test ! -L "$gate" || exit 70
            unlink "$gate/{token}"
            rmdir "$gate"
        ''')


def check_loading(ui, action, status, *, role="AXProgressIndicator"):
    """Observe the real disabled state even for an immediate local read."""
    with held_engine(ui):
        action.click()
        status.run("visible", role=role)
        action.expect_disabled()
    action.wait_until_actionable()
    status.expect_absent()
    print("Observed loading, disabled action and return to ready", flush=True)


def quit_during_save(ui, submit):
    """Hold background dispatch across a real quit, then require a clean exit."""
    import subprocess
    import time

    with held_engine(ui):
        submit()
        ui.request_quit("sheep", menu=False)
        time.sleep(.25)
    try:
        status = ui.process.wait(timeout=20)
    except subprocess.TimeoutExpired:
        raise TimeoutError("Sheep did not finish quitting after the save was released.") from None
    if status:
        raise AssertionError("The launcher did not exit cleanly during the save.")
    ui.process = None
