# SPDX-License-Identifier: GPL-3.0-only
"""Test a separate managed runtime root and its native confirmation dialog."""

from contextlib import contextmanager
import uuid

from ax import AXError

from .global_installation import dismiss_error, native_picker, persisted, preferences
from .instance_detect import guest_check
from ..launcher_settings import open_page
from ..settings_paths import browse_path
from ..launcher_settings.service_settings import isolated_settings, seed


@contextmanager
def managed_folder(ui, app, *, active=True):
    token = "WoolRuntime" + uuid.uuid4().hex
    with isolated_settings(ui, app, ("JavaDir", "JavaDirBookmark", "AutomaticJavaHashes", "AutomaticJavaHashFolders")) as settings:
        base = settings + f"root={token}\n" + r'''
            folder="$root/Fixture"
            exe="$folder/bin/java"
        '''
        guest_check(ui, base + r'''
            mkdir "$root"
            touch "$root/$token"
            mkdir "$root/keep"
            printf '%s' "$token" > "$root/keep/sibling"
        ''')
        try:
            seed(ui, settings, "JavaDir=" + (token if active else "java") + "\n")
            yield base, token
        finally:
            if ui.process and ui.process.poll() is None:
                ui.stop(app, menu=False)
            guest_check(ui, base + r'''
                test -d "$root" && test ! -L "$root" && test -f "$root/$token" || exit 71
                test ! -L "$root/keep" && test "$(cat "$root/keep/sibling")" = "$token" || exit 72
                rm -rf -- "$root"
            ''')


def action(control):
    if not {"AXButton", "id", "AXPress"}.issubset(control.wait_until_actionable(45).inspect()):
        raise AssertionError("Missing managed Java button semantics")
    return control


def install(ui, app):
    with managed_folder(ui, app) as (base, root):
        guest_check(ui, base + r'''
            sed -En '/^(JavaPath|AutomaticJavaSwitch)=/p' "$cfg" | LC_ALL=C sort > "$root/keep/selection"
        ''')
        ax = preferences(ui, app)
        ax.get_by_id("managed-java-empty").wait_until_visible(45)
        action(ax.get_by_id("manage-java-download", name="Download…")).click()
        catalog = ax.within("java-download-catalog")
        catalog.get_by_id("java-catalog-refresh").wait_until_actionable(90)
        catalog.get_by_id("java-catalog-provider/mojang", name="Mojang, selected").expect_disabled()
        major = catalog.get_by_id("java-catalog-major/21")
        major.click(45)
        catalog.get_by_id("java-catalog-major/21", name="Java 21, selected").expect_disabled()
        catalog.get_by_id("java-catalog-release/0").click(90)
        download = action(catalog.get_by_id("java-catalog-download"))
        download.click()
        ax.get_by_id("java-catalog-abort").wait_until_visible(45)
        download.expect_disabled()
        ax.get_by_id("managed-java/0").wait_until_visible(240)
        ax.get_by_id("java-download-catalog").expect_absent()
        ax.get_by_id("managed-java/1").expect_absent()
        details = guest_check(ui, base + r'''
            set -- "$PWD/$root"/*/.sheep-installed
            test "$#" -eq 1 && test -f "$1" && test ! -L "$1" || exit 81
            installed=$(dirname "$1")/bin/java
            test -x "$installed"
            jar="$HOME/SheepQA/runtime/SheepLauncher.app/Contents/MacOS/jars/JavaCheck.jar"
            probe=$("$installed" -jar "$jar")
            version=$(printf '%s\n' "$probe" | sed -n 's/^java.version=//p')
            arch=$(printf '%s\n' "$probe" | sed -n 's/^os.arch=//p')
            [[ "$version" = 21 || "$version" = 21.* || "$version" = 21+* ]] && test -n "$arch" || exit 82
            printf 'Java %s · %s · %s' "$version" "$arch" "$installed"
        ''')
        ax.get_by_id("managed-java/0", name=details).wait_until_visible(45)
        ui.stop(app, menu=False)
        ax = preferences(ui, app)
        ax.get_by_id("managed-java/0", name=details).wait_until_visible(45)
        action(ax.get_by_id("remove-managed-java/0"))
        ui.stop(app, menu=False)
        persisted(ui, base, "JavaDir", root)
        guest_check(ui, base + r'''
            sed -En '/^(JavaPath|AutomaticJavaSwitch)=/p' "$cfg" | LC_ALL=C sort | cmp -s - "$root/keep/selection"
        ''')


def choose_folder(ui, app):
    with managed_folder(ui, app, active=False) as (base, root):
        def general():
            ui.launch(app)
            ax = ui.ax(app)
            ax.get_by_id("instance/Seed").wait_until_visible(45)
            open_page(ui, app, "General")
            return ax

        ax = general()
        folder = "preferences-folder/JavaDir"
        browse = browse_path(ax, folder + "/browse", "Browse for Java", folder, "java")
        native_picker(ui, ax, browse)
        persisted(ui, base, "JavaDir", "java")
        ax.get_by_id(folder, name="java").wait_until_visible()
        native_picker(ui, ax, browse, "~/SheepQA/sheep/" + root)
        ax.get_by_id(folder, name=root).wait_until_visible(30)
        persisted(ui, base, "JavaDir", root)
        ui.stop(app, menu=False)
        ax = general()
        browse_path(ax, folder + "/browse", "Browse for Java", folder, root)
        ui.stop(app, menu=False)
        persisted(ui, base, "JavaDir", root)


def dialog(ui, ax, *, remove, before_confirm=None):
    action(ax.get_by_id("remove-managed-java/0", name="Remove…")).click()
    ui.wait("Remove this Java installation?")
    if before_confirm:
        before_confirm()
    label = "Remove" if remove else "Cancel"
    try:
        ax.get_by_role("AXButton", name=label).click(4)
    except AXError as error:
        if error.reason not in {"missing", "unsupported", "window"}:
            raise
        ui.click(label, exact=True)
        print("Confirmed native Java sheet using its visible button because AXPress was unavailable", flush=True)


def installations(ui, app):
    with managed_folder(ui, app) as (base, root):
        first, sibling = "a" * 40, "b" * 40
        both = r'AutomaticJavaHashes="{\"Fixture\":\"%s\",\"Sibling\":\"%s\"}"' % (first, sibling)
        remaining = r'AutomaticJavaHashes={\"Sibling\":\"%s\"}' % sibling
        seed(ui, base, f"JavaDir={root}\n{both}\n")

        def hashes(expected):
            guest_check(ui, base + f"""grep '^AutomaticJavaHashes=' "$cfg" | grep -Fxq '{expected}'""")

        ax = preferences(ui, app)
        empty = ax.get_by_id("managed-java-empty", name="No managed Java versions are installed.")
        refresh = ax.get_by_id("manage-java-refresh", name="Refresh Installations")
        empty.wait_until_visible(45)
        ax.get_by_id("remove-managed-java/0").expect_absent()
        path = guest_check(ui, base + r'''
            test -f "$root/$token" && test ! -L "$root" || exit 74
            mkdir -p "$folder/bin"
            cat > "$exe" <<'PROBE'
#!/bin/bash
[[ "$#" = 2 && "$1" = -jar && "$2" = */JavaCheck.jar ]] || exit 1
printf 'os.arch=aarch64\njava.version=17.0.13\njava.vendor=Sheep QA\n'
PROBE
            chmod 700 "$exe"
            cp -p "$exe" "$root/expected"
            printf '%s' "$PWD/$exe"
        ''')
        row = ax.get_by_id("managed-java/0", name=f"Java 17.0.13 · aarch64 · {path}")
        action(refresh).click()
        if row.wait_until_visible(45).inspect()[:2] != ["AXGroup", "id"]:
            raise AssertionError("Managed Java version, architecture and path were not grouped.")
        empty.expect_absent()
        ax.get_by_id("managed-java-path/0", name="java").wait_until_visible()

        def check_copied_path():
            action(ax.get_by_id("copy-managed-java-path/0", name="Copy Path")).click()
            guest_check(ui, base + r'''
                test "$(pbpaste)" = "$PWD/$exe"
                printf '' | pbcopy
            ''')

        check_copied_path()
        remove = ax.get_by_id("remove-managed-java/0", name="Remove…")
        remove.expect_disabled()
        guest_check(ui, base + r'''
            touch "$folder/.sheep-installed"
            ln -s Fixture "$root/current"
            test "$root/current/bin/java" -ef "$exe"
        ''')
        action(refresh).click()
        action(remove)
        row.wait_until_visible()
        ax.get_by_id("managed-java/1").expect_absent()
        check_copied_path()
        dialog(ui, ax, remove=False)
        action(remove)
        guest_check(ui, base + r'''
            cmp -s "$exe" "$root/expected"
            test -L "$root/current" && test "$(readlink "$root/current")" = Fixture || exit 75
            test "$root/current/bin/java" -ef "$exe"
        ''')

        hashes(both)

        def replace():
            guest_check(ui, base + r'''
                mv "$folder" "$root/keep/original"
                mkdir -p "$folder/bin"
                cp -p "$root/expected" "$exe"
                touch "$folder/.sheep-installed"
            ''')

        dialog(ui, ax, remove=True, before_confirm=replace)
        dismiss_error(ax, "The selected installation changed. Refresh Installations and try again.")
        hashes(both)
        guest_check(ui, base + r'''
            cmp -s "$exe" "$root/expected"
            cmp -s "$root/keep/original/bin/java" "$root/expected"
            printf '\n' >> "$exe"
        ''')
        action(refresh).click()
        dialog(ui, ax, remove=True)
        empty.wait_until_visible(45)
        row.expect_absent()
        ui.stop(app, menu=False)
        ax = preferences(ui, app)
        ax.get_by_id("managed-java-empty").wait_until_visible(45)
        ax.get_by_id("remove-managed-java/0").expect_absent()
        ui.stop(app, menu=False)
        persisted(ui, base, "JavaDir", root)
        guest_check(ui, base + r'''
            test ! -e "$folder" && test ! -L "$folder" || exit 1
            test -L "$root/current" && test "$(readlink "$root/current")" = Fixture || exit 2
            test ! -e "$root/current" || exit 3
            cmp -s "$root/keep/original/bin/java" "$root/expected"
            test "$(cat "$root/keep/sibling")" = "$token"
        ''')
        print("Managed Java exposed one real path and preserved its alias through cancellation and removal.", flush=True)
        hashes(remaining)
        guest_check(ui, base + r'''
            test -z "$(find "$root" -name '.sheep-java-remove-*')" || exit 86
            mkdir "$folder" "$folder/bin"
            cp -p "$root/expected" "$exe"
            touch "$folder/.sheep-installed"
            stat -f '%d:%i' "$folder" "$exe" > "$root/replacement"
        ''')
        ax = preferences(ui, app)
        ax.get_by_id("managed-java/0", name=f"Java 17.0.13 · aarch64 · {path}").wait_until_visible(45)
        action(ax.get_by_id("remove-managed-java/0", name="Remove…"))
        ui.stop(app, menu=False)
        hashes(remaining)
        guest_check(ui, base + r'''
            stat -f '%d:%i' "$folder" "$exe" | cmp -s - "$root/replacement"
            cmp -s "$exe" "$root/expected"
        ''')
        print("Confirmed removal retired only its own automatic update record through manual reinstall.", flush=True)
        cleanup_warning(ui, app, base, path)
        hashes(remaining)


def cleanup_warning(ui, app, base, path):
    """Simulate partial cleanup of a confirmed, synthetic Java installation."""
    ax = preferences(ui, app)
    ax.get_by_id("managed-java/0", name=f"Java 17.0.13 · aarch64 · {path}").wait_until_visible(45)
    try:
        guest_check(ui, base + r"""
            test -d "$folder/bin" && test ! -L "$folder/bin" || exit 87
            stat -f '%d:%i' "$folder/bin" > "$root/blocked"
            chmod 500 "$folder/bin"
        """)
        dialog(ui, ax, remove=True)
        ax.get_by_id("preferences-status").wait_until_visible(45)
        name = guest_check(ui, base + r"""
            set -- "$root"/.sheep-java-remove-*
            test "$#" -eq 1 && test -d "$1" && test ! -L "$1" || exit 88
            test ! -e "$folder" && test ! -L "$folder" || exit 89
            stat -f '%d:%i' "$1" "$1/bin/java" | cmp -s - "$root/replacement"
            cmp -s "$1/bin/java" "$root/expected"
            basename "$1"
        """)
        dismiss_error(ax, "Java was removed, but some files remain. "
                          f"Check the managed Java folder for {name}.")
        ax.get_by_id("managed-java-empty").wait_until_visible(45)
        ax.get_by_id("remove-managed-java/0").expect_absent()
        ui.stop(app, menu=False)
        ax = preferences(ui, app)
        ax.get_by_id("managed-java-empty").wait_until_visible(45)
        ax.get_by_id("managed-java/0").expect_absent()
        ui.stop(app, menu=False)
    finally:
        guest_check(ui, base + r"""
            test -d "$root" && test ! -L "$root" && test -f "$root/$token" || exit 90
            for dir in "$folder" "$root"/.sheep-java-remove-*; do
                test -d "$dir/bin" && test ! -L "$dir" && test ! -L "$dir/bin" || continue
                stat -f '%d:%i' "$dir/bin" | cmp -s - "$root/blocked" || continue
                chmod 700 "$dir/bin"
            done
        """)
    print("Partial Java cleanup showed the leftover folder and kept it out of Installations after restart.", flush=True)
