# SPDX-License-Identifier: GPL-3.0-only
"""Verify the two deletion outcomes before fixture cleanup is allowed to run."""
import subprocess
import time

from ..engine import held_engine


def recover_interrupted_delete(ui, base):
    """Only clean uniquely tagged test artifacts after their instance was removed."""
    command = base + r"""
        test -f ../../.guest-only && test ! -L ../../.guest-only && test ! -L "$HOME/Desktop" || exit 60
        if pgrep -x SheepLauncher >/dev/null; then exit 61; fi
        launcher="$HOME/SheepQA/runtime/SheepLauncher.app/Contents/MacOS/SheepLauncher"
        count=0
        for marker in "$HOME"/Desktop/wool-guard-*.txt; do
            [[ -f "$marker" && ! -L "$marker" ]] || continue
            token=${marker##*/wool-guard-}
            token=${token%.txt}
            [[ "$token" =~ ^[0-9a-f]{32}$ ]] || continue
            printf '%s' "$token" | cmp -s - "$marker" || continue
            label="WoolDelete${token:0:12}"
            test ! -e "$label" && test ! -L "$label" || exit 62
            registered="$HOME/Desktop/$label.app"
            moved="$HOME/Desktop/WoolMoved-$token.app"
            for related in WoolRemoved WoolLate WoolBefore; do
                path="$HOME/Desktop/$related-$token.app"
                test ! -e "$path" && test ! -L "$path" || exit 69
            done
            # Older checks only created the registered app. Its removal
            # can leave just the exact token file if the runner is stopped.
            if test -e "$moved" || test -L "$moved"; then
                pair=("$moved")
                if test -e "$registered" || test -L "$registered"; then pair+=("$registered"); fi
            elif test -e "$registered" || test -L "$registered"; then
                pair=("$registered")
            else
                unlink "$marker"
                count=$((count+1))
                continue
            fi
            for bundle in "${pair[@]}"; do
                root="$bundle/Contents"
                script="$root/MacOS/Run.command"
                [[ -d "$bundle" && ! -L "$bundle" && -d "$root" && ! -L "$root" ]] || exit 63
                [[ -d "$root/MacOS" && ! -L "$root/MacOS" && -d "$root/Resources" && ! -L "$root/Resources" ]] || exit 64
                for file in "$script" "$root/Info.plist" "$root/Resources/Icon.icns"; do
                    [[ -f "$file" && ! -L "$file" ]] || exit 65
                done
                test "$(find "$bundle" -mindepth 1 | wc -l)" -eq 6 || exit 66
                expected="$label"
                if [[ "$bundle" == "$moved" ]]; then expected="WoolRemoved-$token"; fi
                test "$(plutil -extract CFBundleName raw -o - "$root/Info.plist")" = "$expected" || exit 67
                test "$(plutil -extract CFBundleExecutable raw -o - "$root/Info.plist")" = Run.command || exit 67
                test "$(head -c 4 "$root/Resources/Icon.icns")" = icns || exit 67
                printf '#!/bin/bash\nexec "%s" "--launch" "%s" "--data" "%s"\n' \
                    "$launcher" "$token" "$HOME/SheepQA/sheep" | cmp -s - "$script" || exit 68
            done
            for bundle in "${pair[@]}"; do
                root="$bundle/Contents"
                unlink "$root/MacOS/Run.command"
                unlink "$root/Info.plist"
                unlink "$root/Resources/Icon.icns"
                rmdir "$root/MacOS" "$root/Resources" "$root" "$bundle"
            done
            unlink "$marker"
            count=$((count+1))
        done
        printf '%s' "$count"
    """
    try:
        count = ui.shell(command)
    except subprocess.CalledProcessError as error:
        raise RuntimeError(f"Tagged shortcut recovery guard failed ({error.returncode}).") from None
    if not count.isdecimal():
        raise AssertionError("Unknown interrupted shortcut fixture count")
    print("Verified and removed interrupted shortcut fixtures", count, flush=True)


def confirm(ui, app, base, name="WoolSource", *, cancel):
    # The fixture must be the only instance by this name. Require that the
    # destructive confirmation itself names it, not just the library behind it.
    ui.shell(base + r'''
        display=${display:-WoolSource}
        test -f "$display/$tag" && test ! -L "$display" || exit 55
        grep -Fxq "uuid=$id" "$cfg"
        test "$(grep -ilx "name=$display" ./*/instance.cfg | wc -l)" -eq 1
        grep -Fq "$id" "$script"
    ''')
    ax = ui.ax(app)
    ax.get_by_id("instance/" + name).click(timeout=45)
    ax.get_by_id("instance-sidebar", name="Selected instance: " + name).wait_until_visible()
    ax.get_by_id("sidebar-delete").click()
    dialog = ax.within("delete-instance-dialog")
    ax.get_by_id("delete-instance-dialog", name="Remove Instance: " + name).wait_until_visible()
    dialog.get_by_id("delete-instance-cancel" if cancel else "delete-instance-confirm").click()


def replace_during_cleanup(ui, app, base, name):
    initial = ui.shell(base + 'grep "^shortcuts=" "$cfg" | grep -Fq -- "$late" && fingerprint "$late"')
    with held_engine(ui, operation="shortcut-cleanup"):
        confirm(ui, app, base, name, cancel=False)
        replacement = ui.shell(base + r"""
            pid=$(pgrep -x SheepLauncher)
            [[ "$pid" =~ ^[1-9][0-9]*$ ]] || exit 59
            run="$late/Contents/MacOS/Run.command"
            for attempt in {1..60}; do
                if /usr/sbin/lsof -a -p "$pid" -t "$run" | grep -qx "$pid"; then break; fi
                sleep .1
            done
            /usr/sbin/lsof -a -p "$pid" -t "$run" | grep -qx "$pid" || exit 59
            test -f "$display/$tag" && test ! -L "$display" && test ! -L "$cfg" || exit 59
            grep -Fxq "uuid=$id" "$cfg" || exit 59
            test ! -e "$prior" && test ! -L "$prior" || exit 59
            fingerprint "$late" > /dev/null
            mv "$late" "$prior"
            ditto "$prior" "$late"
            [[ ! "$late" -ef "$prior" ]] || exit 59
            fingerprint "$late"
        """, timeout=30)
        if initial == replacement or ui.shell(base + 'fingerprint "$prior"') != initial:
            raise AssertionError("The replacement fixture did not preserve the original shortcut.")
    dismiss_warning(ui.ax(app), "The instance was deleted, but some registered shortcuts could not be removed.")
    return initial, replacement


def dismiss_warning(ax, message):
    warning = ax.within("launcher-error-dialog")
    alert = warning.get_by_id("launcher-error", name=message).wait_until_visible(30)
    close = warning.get_by_id("launcher-error-close", name="Done").wait_until_actionable()
    if not {"id", "AXGroup"}.issubset(alert.inspect()):
        raise AssertionError("The library warning has no accessible alert group.")
    if not {"id", "AXButton", "AXPress"}.issubset(close.inspect()):
        raise AssertionError("The library warning cannot be dismissed by accessibility.")
    close.click()
    ax.get_by_id("launcher-error-dialog").expect_absent()


def exercise(ui, app, base, name, *, replace=False):
    base += '''
        guard="$HOME/Desktop/wool-guard-$id.txt"
        old="$HOME/Desktop/WoolRemoved-$id.app"
        moved="$HOME/Desktop/WoolMoved-$id.app"
        late="$HOME/Desktop/WoolLate-$id.app"
        prior="$HOME/Desktop/WoolBefore-$id.app"
        test -f ../../.guest-only
        fingerprint() {
            test -d "$1" && test ! -L "$1" || exit 58
            run="$1/Contents/MacOS/Run.command"
            test -x "$run" && test ! -L "$run" && grep -Fq "$id" "$run" || exit 58
            stat -f %i "$1" "$run"
            shasum -a 256 < "$run"
        }
    '''
    # Other QA copies can link to the fixed source ID, which protects that
    # folder from deletion. Relocate only our tagged, UUID-matched fixture.
    # The shared fixture cleanup also finds renamed folders by their tag.
    base += f'display={name}\n'
    original = ui.shell(base + 'fingerprint "$old"')

    replaced = None

    def check_moved():
        if replaced is not None:
            actual = ui.shell(base + 'fingerprint "$prior"'), ui.shell(base + 'fingerprint "$late"')
            if actual != replaced:
                raise AssertionError("Deleting the instance changed the original or replacement shortcut.")
        if ui.shell(base + 'test ! -e "$old" && test ! -L "$old" && fingerprint "$moved"') != original:
            raise AssertionError("Deleting the instance changed the shortcut moved by the user.")

    ui.shell(base + r"""
        test -f "WoolSource/$tag" && test ! -L WoolSource && test ! -L "$cfg" || exit 55
        grep -Fxq "uuid=$id" "$cfg"
        grep '^shortcuts=' "$cfg" | grep -Fq -- "$old"
        test ! -e "$moved" && test ! -L "$moved" || exit 55
        mv "$old" "$moved"
        test "$display" = "WoolDelete${id:0:12}" && test ! -e "$display" && test ! -L "$display" || exit 55
        sed -i '' "s/^name=WoolSource$/name=$display/" "$cfg"
        mv WoolSource "$display"
        test -f "$display/$tag" && test ! -L "$display" || exit 55
        set -C
        printf "%s" "$id" > "$guard"
    """)
    base += 'cfg="$display/instance.cfg"\n'
    try:
        ui.launch(app)
        confirm(ui, app, base, name, cancel=True)
        ui.ax(app).get_by_id("delete-instance-dialog").expect_absent()
        ui.shell(base + '''
            test -f "$display/$tag" && test -x "$script" || exit 56
            grep '^shortcuts=' "$cfg" | grep -Fq -- "$bundle" || exit 56
            grep '^shortcuts=' "$cfg" | grep -Fq -- "$old" || exit 56
        ''')
        check_moved()
        if replace:
            replaced = replace_during_cleanup(ui, app, base, name)
        else:
            confirm(ui, app, base, name, cancel=False)
        deadline = time.monotonic() + 25
        while time.monotonic() < deadline:
            if ui.shell(base + 'if [[ ! -e "$display" && ! -e "$bundle" ]]; then echo gone; fi') == "gone":
                break
            time.sleep(.5)
        else:
            raise AssertionError("The instance or its registered Desktop app survived confirmed deletion.")
        check_moved()
        ui.ax(app).get_by_id("delete-instance-dialog").expect_absent()
        ui.ax(app).get_by_id("launcher-error-dialog").expect_absent()
        ui.stop(app, menu=False)
        ui.launch(app)
        ui.ax(app).get_by_id("instance/Seed").wait_until_visible(45)
        ui.ax(app).get_by_id("instance/" + name).expect_absent()
        check_moved()
        ui.stop(app, menu=False)
        ui.shell(base + '''
            test ! -e "$display" && test ! -L "$display" && test ! -e "$bundle" && test ! -L "$bundle" && test -f Seed/instance.cfg || exit 57
            test -f "$guard" && test "$(cat "$guard")" = "$id" || exit 57
        ''')
    except subprocess.CalledProcessError as error:
        if error.returncode in (56, 57):
            raise AssertionError("Cancel, persisted deletion or preservation of unrelated files failed.") from None
        raise RuntimeError("Unable to verify synthetic shortcut ownership in the guest.") from None
    finally:
        ui.shell(base + '''
            if [[ -f "$guard" && ! -L "$guard" && "$(cat "$guard")" == "$id" ]]; then rm -- "$guard"; fi
        ''')
