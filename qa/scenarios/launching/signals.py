# SPDX-License-Identifier: GPL-3.0-only
"""Verify signal delivery to the primary launcher with synthetic workloads."""

from ..accounts.instance_profile import select_instance
from ..instance_management import shortcut_game as game
from ..instance_settings.command_variables import guest_check
from .restart import command_fixture, wait_for_marker


OWNER = r'''
    test -f "$HOME/SheepQA/.guest-only" && test ! -L "$HOME/SheepQA/sheep" || exit 70
    test -f "WoolSource/$tag" && test ! -L "WoolSource/$tag" && test ! -L WoolSource || exit 71
    exe="$HOME/SheepQA/runtime/SheepLauncher.app/Contents/MacOS/SheepLauncher"
    lock=../.sheep-frontend.lock
    test -f "$lock" && test ! -L "$lock" && test -x "$exe" && test ! -L "$exe" || exit 72
    pid=$(/usr/bin/pgrep -x SheepLauncher)
    [[ "$pid" =~ ^[1-9][0-9]*$ ]] || exit 73
    test "$(/usr/sbin/lsof -a -p "$pid" -t "$exe")" = "$pid" || exit 74
    test "$(/usr/sbin/lsof -a -p "$pid" -t "$lock")" = "$pid" || exit 75
    /usr/bin/perl -MFcntl=:flock -MErrno=EWOULDBLOCK -e '
        open my $lock, "<", $ARGV[0] or die;
        die if flock($lock, LOCK_EX | LOCK_NB) || $! != EWOULDBLOCK;
    ' "$lock"
'''


def send(ui, base, signal, *, repeat=False):
    if signal not in ("TERM", "INT", "HUP"):
        raise ValueError("Unexpected shutdown signal")
    if ui.process.poll() is not None:
        raise AssertionError("The primary launcher exited before the check")
    primary = r'''
        test -f "WoolSource/owner-$tag" && test ! -L "WoolSource/owner-$tag" || exit 76
        test "$(cat "WoolSource/owner-$tag")" = "$pid" || exit 77
    ''' if repeat else r'''
        set -C
        printf '%s\n' "$pid" > "WoolSource/owner-$tag"
    '''
    guest_check(ui, base + OWNER + primary + f'\nkill -{signal} "$pid"\n',
                f"Could not confirm the original owner and deliver SIG{signal}")


def verify_exit(ui, app, base):
    # Never treat a subsequent menu quit as evidence of signal handling.
    ui.process.wait(timeout=35)
    ui.stop(app, menu=False)
    guest_check(ui, base + r'''
        ! /usr/bin/pgrep -x SheepLauncher >/dev/null || exit 78
        test -f ../.sheep-frontend.lock && test ! -L ../.sheep-frontend.lock || exit 79
        /usr/bin/perl -MFcntl=:flock -e '
            open my $lock, "<", $ARGV[0] or die;
            flock($lock, LOCK_EX | LOCK_NB) or die;
        ' ../.sheep-frontend.lock
        grep -q '] SheepLauncher stopped$' ../logs/SheepLauncher-0.log
    ''', "Sheep did not finish shutdown and release the library lock")


def prepare_game(ui, base):
    guest_check(ui, base + r'''
        printf '%s\n' 'OverrideGameTime=true' 'RecordGameTime=true' \
            'WrapperCommand=/bin/sh ../waiting.sh' >> "$instance"
        set -C
        cat > WoolSource/waiting.sh <<'SCRIPT'
set -eu
exec 3<&0
"$@" <&3 3<&- &
child=$!
printf '%s\n' "$child" > ../wrapped-game
wait "$child"
SCRIPT
        cat >> WoolSource/after-game.sh <<'SCRIPT'
for try in $(seq 1 80); do
    if test -f ../finish-post; then
        touch ../post-complete
        exit 0
    fi
    sleep .1
done
exit 1
SCRIPT
    ''', "Could not prepare the waiting wrapper and held post-exit command")


def shutdown_game(ui, app, base):
    guest_check(ui, base + r'''
        cmp -s "$owner" WoolSource/wrapped-game
        test ! -e WoolSource/finish-post
    ''', "The wrapper did not identify the running JVM")
    send(ui, base, "TERM")
    try:
        wait_for_marker(ui, base, 'test -f "$marker"', "SIGTERM skipped post-exit", timeout=25)
        send(ui, base, "INT", repeat=True)
        send(ui, base, "HUP", repeat=True)
    finally:
        guest_check(ui, base + r'''
            set -C
            printf 'done\n' > WoolSource/finish-post
        ''', "Could not release the post-exit command")
    verify_exit(ui, app, base)
    guest_check(ui, base + r'''
        test -f WoolSource/post-complete
        last=$(sed -n 's/^lastTimePlayed=//p' "$instance")
        total=$(sed -n 's/^totalTimePlayed=//p' "$instance")
        test "$last" -gt 0 && test "$total" -eq "$((last + 123))" || exit 80
    ''', "Sheep skipped the held command or failed to save the complete session time")
    select_instance(ui, app)
    guest_check(ui, base + OWNER, "A clean reopening did not claim the library")
    ui.stop(app, menu=False)


def exercise(ui, app):
    from .stop import post_exit

    for signal in ("INT", "HUP"):
        with command_fixture(ui, app, "exec /bin/sleep 60") as (fixture, ax):
            base = fixture + "\ncd ..\n"
            game.mark_launch(ui, base)
            ax.get_by_id("sidebar-launch", name="Launch").click()
            wait_for_marker(ui, fixture, "test -s .minecraft/qa-attempts", "Pre-launch did not start")
            send(ui, base, signal)
            verify_exit(ui, app, base)
    post_exit(ui, app, signal_shutdown=True)
    print("Signals canceled pending commands and preserved a live game's post-exit work and playtime.", flush=True)
