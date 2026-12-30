# SPDX-License-Identifier: GPL-3.0-only
"""Isolate the original cache before clearing it from Launcher Settings."""
import uuid

from ..launcher_settings import open_page


def recover_interrupted(ui):
    result = ui.shell(r'''
        set -eu
        cd "$HOME/SheepQA"
        test -f .guest-only && test ! -L .guest-only && test ! -L sheep || exit 71
        if test ! -L sheep/meta; then exit 0; fi
        cd sheep
        link=$(readlink meta)
        backup=${link%/target}
        backup=${backup##*/}
        [[ "$backup" =~ ^\.qa-meta-[0-9a-f]{32}$ ]] || exit 0
        test "$link" = "$PWD/$backup/target" || exit 0
        for dir in "$backup" "$backup/target" "$backup/meta"; do
            test -d "$dir" && test ! -L "$dir" || exit 72
        done
        for file in "$backup/target/keep" "$backup/metacache" metacache; do
            test -f "$file" && test ! -L "$file" || exit 73
        done
        printf 'keep\n' | cmp -s - "$backup/target/keep" || exit 74
        grep -q 'qa-unrelated\.jar' metacache || exit 75
        for item in "$backup/check-index" "$backup/check-link"; do
            test ! -e "$item" && test ! -L "$item" || exit 76
        done
        original=$(stat -f '%d:%i' "$backup/meta" "$backup/metacache")
        recover_cache_swap() {
            if [[ ! -e meta && ! -L meta && -L "$backup/check-link" ]]; then
                mv "$backup/check-link" meta
            fi
            if [[ ! -e metacache && ! -L metacache && -f "$backup/check-index" ]]; then
                mv "$backup/check-index" metacache
            fi
        }
        trap recover_cache_swap EXIT
        mv metacache "$backup/check-index"
        mv meta "$backup/check-link"
        mv "$backup/meta" meta
        mv "$backup/metacache" metacache
        test ! -L meta && test ! -L metacache || exit 77
        test "$(stat -f '%d:%i' meta metacache)" = "$original" || exit 78
        trap - EXIT
        sync
        echo recovered
    ''')
    if result == "recovered":
        print("Restored the original guest cache after an interrupted linked-root check", flush=True)


def retry_engine(ui, app):
    from .single_instance import primary
    from .lifetime import wait_for_windows

    guard = r"""
        set -eu
        cd "$HOME/SheepQA/sheep"
        test -f ../.guest-only && test ! -L logs || exit 71
    """ + "backup=.qa-logs-" + uuid.uuid4().hex + "\n"
    ui.shell(guard + r"""
        mkdir "$backup"
        if test -d logs; then mv logs "$backup/"; fi
        set -C
        printf '%s' "$backup" > logs
    """)
    restore = guard + r"""
        if test -d "$backup"; then
            test -f logs && test "$(cat logs)" = "$backup" || exit 1
            unlink logs
            if test -d "$backup/logs"; then mv "$backup/logs" logs; fi
            rmdir "$backup"
        fi
    """
    try:
        ax = primary(ui, app, "", "--show Seed")
        dialog = ax.within("launcher-error-dialog")
        dialog.get_by_id("launcher-error").wait_until_visible(45)
        retry = dialog.get_by_id("refresh-library", name="Retry")
        if not {"AXButton", "id", "AXPress"}.issubset(retry.wait_until_actionable().inspect()):
            raise AssertionError("Retry must expose an accessible button")
        ui.shell(restore)
        retry.click()
        ax.get_by_id("launcher-error-dialog").expect_absent()
        ax.get_by_id("instance/Seed").wait_until_visible(45)
        ax.get_by_id("pane/0/library").wait_until_actionable()
        ax.get_by_id("editor-nav-Notes").expect_absent()
        wait_for_windows(ui, 1)
    finally:
        if ui.process and ui.process.poll() is None:
            ui.stop(app, menu=False)
        ui.shell(restore)


def reject_clear(ax):
    ax.get_by_id("clear-metadata", name="Clear Metadata Cache").click()
    dialog = ax.within("preferences-status-dialog")
    dialog.get_by_id(
        "preferences-status",
        name="Could not clear metadata. Close Sheep and check the meta folder and metacache file permissions.",
    ).wait_until_visible()
    close = dialog.get_by_id("preferences-status-close", name="Dismiss status")
    if not {"AXButton", "id", "AXPress"}.issubset(close.wait_until_actionable().inspect()):
        raise AssertionError("The settings error must be dismissible by accessibility")
    close.click()
    ax.get_by_id("preferences-status-dialog").expect_absent()


def exercise(ui, app):
    retry_engine(ui, app)
    base = r'''
        set -eu
        cd "$HOME/SheepQA/sheep"
        test -f ../.guest-only && test -f instances/Seed/instance.cfg || exit 71
    ''' + "backup=.qa-meta-" + uuid.uuid4().hex + "\n"
    ui.shell(base + r'''
        test ! -L meta
        test ! -L metacache
        mkdir "$backup"
        if test -e meta; then mv meta "$backup/"; fi
        if test -e metacache; then mv metacache "$backup/"; fi
    ''')
    try:
        ui.shell(base + r'''
            mkdir -p meta/example
            echo fixture > meta/example/index.json
            cat > metacache <<'INDEX'
{"version":"1","entries":[{"base":"meta","path":"example/index.json"},{"base":"libraries","path":"qa-unrelated.jar"}]}
INDEX
            mkdir "$backup/target"
            echo keep > "$backup/target/keep"
            ln -s "$PWD/$backup/target/keep" meta/link
        ''')
        ui.launch(app)
        ax = ui.ax(app)
        ax.get_by_id("instance/Seed").wait_until_visible(45)
        ui.shell(base + r'''
            test -f metacache && test ! -L metacache || exit 78
            mv metacache "$backup/valid"
            printf '[]\n' > metacache
            stat -f '%d:%i' metacache meta/example/index.json > "$backup/before"
        ''')
        open_page(ui, app, "General")
        reject_clear(ax)
        ui.shell(base + r'''
            test ! -L metacache && test ! -L meta && test -L meta/link || exit 79
            stat -f '%d:%i' metacache meta/example/index.json | cmp -s - "$backup/before"
            printf '[]\n' | cmp -s - metacache
            printf 'fixture\n' | cmp -s - meta/example/index.json
            mv "$backup/valid" metacache
        ''')
        clear = ax.get_by_id("clear-metadata", name="Clear Metadata Cache")
        clear.click()
        clear.wait_until_actionable()
        ax.get_by_id("preferences-status-dialog").expect_absent()
        ui.stop(app, menu=False)
        ui.shell(base + r'''
            test ! -e meta/example && test ! -L meta/link || exit 1
            test "$(cat "$backup/target/keep")" = keep
            test -f metacache
            grep -q qa-unrelated.jar metacache
            if grep -Eq '"base"[[:space:]]*:[[:space:]]*"meta"' metacache; then exit 75; fi
        ''')
        ui.launch(app)
        ax.get_by_id("instance/Seed").wait_until_visible(45)
        ui.shell(base + r'''
            test ! -e meta/example
            mv meta "$backup/empty"
            ln -s "$PWD/$backup/target" meta
        ''')
        open_page(ui, app, "General")
        reject_clear(ax)
        ui.shell(base + 'test -L meta && test "$(cat "$backup/target/keep")" = keep')
    finally:
        try:
            if ui.process and ui.process.poll() is None:
                ui.stop(app, menu=False)
        finally:
            ui.shell(base + r'''
                test -d "$backup" && test ! -L "$backup" || exit 76
                if test -L meta; then
                    test "$(readlink meta)" = "$PWD/$backup/target" || exit 77
                    unlink meta
                elif test -d meta; then
                    mv meta "$backup/disposable"
                fi
                test ! -L metacache
                if test -f metacache; then mv metacache "$backup/index"; fi
                for item in meta metacache; do
                    test ! -L "$backup/$item"
                    if test -e "$backup/$item"; then
                        test ! -e "$item"
                        mv "$backup/$item" .
                        test -e "$item"
                    fi
                    test ! -L "$item"
                done
                rm -rf -- "$backup"
                sync
            ''')
