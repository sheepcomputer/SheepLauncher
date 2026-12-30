# SPDX-License-Identifier: GPL-3.0-only
"""Preserve original settings on the guest before running a disposable fixture."""
from contextlib import contextmanager
import subprocess
import uuid


@contextmanager
def cleanup_guard(ui):
    previous = getattr(ui, "qa_fixture_blocked", False)
    ui.qa_fixture_blocked = True
    yield
    ui.qa_fixture_blocked = previous


# Call from the Sheep data directory with parallel paths and backups arrays.
CHECKED_FILES = r"""
    set -o pipefail
    regular_file() {
        [[ -f "$1" && ! -L "$1" && "$(stat -f %l "$1")" == 1 ]] || return 66
    }
    revision() {
        regular_file "$1" || return 67
        stat -f '%d:%i:%z:%m:%c:%p' "$1" || return 67
        /usr/bin/shasum -a 256 < "$1"
    }
    destination_state() {
        if [[ ! -e "$1" && ! -L "$1" ]]; then echo absent; else revision "$1"; fi
    }
    backup_state() {
        [[ ! -L "$1" && ! -L "$1.absent" ]] || return 68
        if [[ -f "$1.absent" ]]; then
            [[ ! -e "$1" ]] || return 68
            echo absent
            revision "$1.absent"
        else
            [[ ! -e "$1.absent" ]] || return 68
            echo saved
            revision "$1"
        fi
    }
    reserve_backup() {
        for previous in ../WoolCreation* ../WoolArchive* ../runtime/WoolCreation*; do
            [[ ! -e "$previous" && ! -L "$previous" ]] || exit 78
        done
        [[ -f ../.guest-only && ! -L ../.guest-only && ! -L ../sheep && ! -L "$HOME/SheepQA" ]] || exit 69
        if [[ "$guard" == ../WoolWorkspace* ]]; then
            for previous in ../WoolWorkspace*; do
                [[ ! -e "$previous" && ! -L "$previous" ]] || exit 78
            done
        fi
        if [[ "$guard" == ../WoolPane* ]]; then
            for previous in ../WoolPane*; do
                [[ ! -e "$previous" && ! -L "$previous" ]] || exit 78
            done
        fi
        [[ "$guard" =~ ^\.\./Wool(Creation|Archive|Workspace|Pane)[a-f0-9]{12}$ ]] || exit 69
        test "${#paths[@]}" -eq "${#backups[@]}"
        mkdir "$guard"
        for i in "${!paths[@]}"; do
            path="${paths[i]}"
            backup="${backups[i]}"
            before=$(destination_state "$path")
            if [[ "$before" == absent ]]; then
                touch "$backup.absent"
            else
                cp -p "$path" "$backup"
                cmp -s "$path" "$backup"
            fi
            backup_state "$backup" > "$backup.revision"
            test "$(destination_state "$path")" = "$before"
        done
        stat -f '%d:%i' "$guard" > "$guard/prepared"
    }
    check_backup() {
        [[ -d "$guard" && ! -L "$guard" ]] || exit 67
        regular_file "$guard/prepared"
        stat -f '%d:%i' "$guard" | cmp -s - "$guard/prepared"
        for i in "${!paths[@]}"; do
            backup="${backups[i]}"
            regular_file "$backup.revision"
            backup_state "$backup" | cmp -s - "$backup.revision"
            current[i]=$(destination_state "${paths[i]}")
        done
    }
    restore_files() {
        for i in "${!paths[@]}"; do
            path="${paths[i]}"
            backup="${backups[i]}"
            if [[ -f "$backup.absent" ]]; then
                backup_state "$backup" | cmp -s - "$backup.revision"
                test "$(destination_state "$path")" = "${current[i]}"
                if [[ -f "$path" ]]; then unlink "$path"; fi
                test ! -e "$path" && test ! -L "$path" || exit 76
            elif [[ -f "$path" ]] && cmp -s "$backup" "$path"; then
                backup_state "$backup" | cmp -s - "$backup.revision"
                test "$(destination_state "$path")" = "${current[i]}"
            else
                staged=$(mktemp "$path.restore-XXXXXXXX")
                cp -p "$backup" "$staged"
                cmp -s "$backup" "$staged"
                backup_state "$backup" | cmp -s - "$backup.revision"
                test "$(destination_state "$path")" = "${current[i]}"
                mv -fh "$staged" "$path"
                cmp -s "$backup" "$path"
            fi
        done
    }
"""


WAIT_FOR_EXIT = r"""
    for attempt in {1..100}; do
        live=false
        for pid in $(pgrep -x SheepLauncher || :); do
            state=$(ps -p "$pid" -o state= 2>/dev/null || :)
            case "$state" in ""|Z*) ;; *) live=true ;; esac
        done
        if [[ "$live" = false ]] && ! /usr/sbin/lsof -t .sheep-frontend.lock >/dev/null 2>&1; then break; fi
        if [[ "$attempt" = 100 ]]; then exit 70; fi
        sleep .1
    done
"""


@contextmanager
def preserve_workspace(ui, app, *, session=False, config=False, empty_groups=False):
    tag = ("WoolWorkspace" if session else "WoolArchive") + uuid.uuid4().hex[:12]
    base = f"tag={tag}\nconfig={int(config)}\nsession={int(session)}\n" + r"""
        set -euo pipefail
        umask 077
        cd "$HOME/SheepQA/sheep"
        [[ -f ../.guest-only && ! -L ../.guest-only && ! -L ../sheep && ! -L "$HOME/SheepQA" ]] || exit 70
        guard="../$tag"
        app_data="$HOME/Library/Application Support/SheepLauncher"
        for path in "$app_data" "$app_data/workspace"; do
            [[ ! -L "$path" && ( ! -e "$path" || -d "$path" ) ]] || exit 70
        done
        paths=(instgroups.json "$app_data/workspace/launcher-settings.json")
        backups=("$guard/groups" "$guard/settings")
        if [[ "$session" == 1 ]]; then
            paths+=(workspace-session-v1.json)
            backups+=("$guard/session")
        fi
        if [[ "$config" == 1 ]]; then
            paths+=(sheeplauncher.cfg)
            backups+=("$guard/config")
        fi
    """ + WAIT_FOR_EXIT + CHECKED_FILES

    def checked(command):
        try:
            ui.shell(base + command, timeout=60)
        except (subprocess.CalledProcessError, subprocess.TimeoutExpired):
            raise RuntimeError("Could not verify the guest workspace backup or restoration.") from None

    with cleanup_guard(ui):
        if empty_groups:
            checked(r"""
                original=$(destination_state instgroups.json)
                reserve_backup
                sync
                check_backup
                test "$original" = "$(destination_state instgroups.json)"
                if [[ "$original" != absent ]]; then unlink instgroups.json; fi
            """)
        else:
            checked("reserve_backup\nsync")
    try:
        yield
    finally:
        keep = int(getattr(ui, "qa_fixture_blocked", False))
        with cleanup_guard(ui):
            if getattr(ui, "import_launch_fixture", None):
                from .modpacks.import_launch import LaunchBlocked
                raise LaunchBlocked("Shutdown unconfirmed. Preserved the imported fixture and settings backup.")
            if ui.process and ui.process.poll() is None:
                ui.stop(app, menu=False)
            checked(f"keep={keep}\n" + r"""
                check_backup
                restore_files
                sync
                if [[ "$keep" == 0 ]]; then rm -rf -- "$guard"; fi
                sync
            """)
        if session and not keep:
            print("Verified the original guest workspace, selection and groups after shutdown.", flush=True)
