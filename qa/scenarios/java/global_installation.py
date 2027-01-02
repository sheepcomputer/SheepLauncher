# SPDX-License-Identifier: GPL-3.0-only
"""Check Java Installation controls with disposable guest preferences and files."""

from contextlib import contextmanager
import shlex
import time
import uuid

from ax import AXError
from .instance_detect import guest_check
from ..launcher_settings import open_page
from ..settings_paths import browse_path, placeholder
from ..modpacks.archives import checked
from ..workspace import pointer_scale

JAVA_KEYS = (
    "JavaPath", "JavaVersion", "JavaArchitecture", "JavaRealArchitecture", "JavaVendor",
    "JavaSignature", "AutomaticJavaSwitch", "AutomaticJavaDownload", "AutomaticJavaUpdate",
    "IgnoreJavaCompatibility", "IgnoreJavaWizard", "MinMemAlloc", "MaxMemAlloc", "LowMemWarning", "JvmArgs",
)


@contextmanager
def isolated_installation(ui, app, **overrides):
    token = "WoolJava" + uuid.uuid4().hex[:12]
    keys = "|".join(JAVA_KEYS)
    base = f"token={token}\nkeys='^({keys})='\n" + r"""
        set -eu
        umask 077
        cd "$HOME/SheepQA/sheep"
        test -f ../.guest-only
        cfg=sheeplauncher.cfg
        guard="/tmp/$token"
        test -f "$cfg" && test ! -L "$cfg" || exit 1
        test "$(head -1 "$cfg")" = '[General]'
    """
    guest_check(ui, base + r"""
        mkdir "$guard"
        sed -En "/$keys/p" "$cfg" > "$guard/saved"
        touch "$guard/plain.txt"
    """)
    try:
        initial = {
            "JavaPath": "",
            "MinMemAlloc": "64",
            "MaxMemAlloc": "512",
            "JvmArgs": "-Dsheep.qa.java=true",
            "AutomaticJavaSwitch": "false",
            "AutomaticJavaDownload": "false",
            "AutomaticJavaUpdate": "false",
            "IgnoreJavaCompatibility": "false",
            "IgnoreJavaWizard": "false",
            **overrides,
        }
        values = "".join(f"{key}={value}\n" for key, value in initial.items())
        guest_check(ui, base + f"""
            sed -Ei '' "/$keys/d" "$cfg"
            printf '%s' {shlex.quote(values)} > "$guard/initial"
            sed -i '' "1r $guard/initial" "$cfg"
        """)
        yield base, f"/tmp/{token}/plain.txt"
    finally:
        if ui.process and ui.process.poll() is None:
            ui.stop(app, menu=False)
        guest_check(ui, base + r"""
            test -f "$guard/saved" && test ! -L "$guard/saved" || exit 1
            sed -Ei '' "/$keys/d" "$cfg"
            sed -i '' "1r $guard/saved" "$cfg"
            sed -En "/$keys/p" "$cfg" | cmp -s - "$guard/saved"
            rm -f "$guard/initial" "$guard/plain.txt" "$guard/saved"
            rmdir "$guard"
        """)


def preferences(ui, app):
    ui.launch(app)
    ax = ui.ax(app)
    ax.get_by_id("instance/Seed", name="WoolTest").wait_until_visible(45)
    open_page(ui, app, "Java")
    ax.get_by_id("java-executable/browse", name="Browse").wait_until_actionable(25)
    return ax


def persisted(ui, base, key, expected):
    deadline = time.monotonic() + 10
    while True:
        value = guest_check(ui, base + f"""sed -n 's/^{key}=//p' "$cfg" """)
        if value == expected:
            return
        if time.monotonic() >= deadline:
            raise AssertionError(f"{key} did not persist the expected fixture value")
        time.sleep(.2)


def dismiss_error(ax, message):
    dialog = ax.within("preferences-status-dialog")
    dialog.get_by_id("preferences-status", name=message).wait_until_visible(30)
    dialog.get_by_id("preferences-status-close", name="Dismiss status").click()
    ax.get_by_id("preferences-status-dialog").expect_absent()


def limits_and_arguments(ui, app):
    from .instance_preferences import MEMORY_ERROR, VERSION_ERROR

    def fields(ax, low, high, args, warn):
        values = []
        for key, label, value in (("MinMemAlloc", "Minimum memory usage (MiB)", low),
                                  ("MaxMemAlloc", "Maximum memory usage (MiB)", high),
                                  ("JvmArgs", "JVM arguments", args)):
            control = ax.get_by_id(key, name=label).wait_until_visible()
            if not {"AXTextField", "id"}.issubset(control.inspect()):
                raise AssertionError("Expected an identified global Java text field")
            control.run("value", value=value)
            values.append(control)
        warning = ax.get_by_id("preferences-toggle/LowMemWarning",
                               name="Warn when there is not enough free memory").wait_until_actionable()
        if not {"AXCheckBox", "id", "AXPress"}.issubset(warning.inspect()):
            raise AssertionError("Expected a global memory warning switch")
        checked(warning, warn)
        return (*values, warning)

    with isolated_installation(ui, app, LowMemWarning="true", JvmArgs="-ea") as (base, _):
        ax = preferences(ui, app)
        minimum, maximum, args, warning = fields(ax, "64", "512", "-ea", True)
        dialog = ax.within("preferences-status-dialog")
        minimum.fill("700")
        dialog.get_by_id("launcher-memory-warning", name="Maximum memory is below minimum memory.").wait_until_visible()
        dialog.get_by_id("preferences-status", name="Maximum memory must be greater than or equal to minimum memory.").wait_until_visible()
        persisted(ui, base, "MinMemAlloc", "64")
        persisted(ui, base, "MaxMemAlloc", "512")
        minimum.fill("128")
        persisted(ui, base, "MinMemAlloc", "128")
        ax.get_by_id("preferences-status-dialog").expect_absent()
        maximum.fill("1048576")
        dialog.get_by_id("launcher-memory-warning", name="Maximum memory allocation meets or exceeds your system memory capacity.").wait_until_visible()
        maximum.fill("768")
        persisted(ui, base, "MaxMemAlloc", "768")
        ax.get_by_id("preferences-status-dialog").expect_absent()
        warning.click()
        checked(warning, False)
        persisted(ui, base, "LowMemWarning", "false")
        for value, error in (("-Xmx256m", MEMORY_ERROR), ("-version:17", VERSION_ERROR)):
            args.fill(value)
            dialog.get_by_id("preferences-status", name=error).wait_until_visible()
            persisted(ui, base, "JvmArgs", "-ea")
        args.fill("-Dsheep.qa.heap=valid")
        persisted(ui, base, "JvmArgs", '"-Dsheep.qa.heap=valid"')
        ax.get_by_id("preferences-status-dialog").expect_absent()
        ui.stop(app, menu=False)
        ax = preferences(ui, app)
        fields(ax, "128", "768", "-Dsheep.qa.heap=valid", False)
        ui.stop(app, menu=False)
        persisted(ui, base, "MinMemAlloc", "128")
        persisted(ui, base, "MaxMemAlloc", "768")
        persisted(ui, base, "LowMemWarning", "false")
        persisted(ui, base, "JvmArgs", '"-Dsheep.qa.heap=valid"')

    with isolated_installation(ui, app, JvmArgs=""):
        ax = preferences(ui, app)
        ax.get_by_id("launcher-settings-search").fill("Java Arguments")
        ax.get_by_id("preferences-navigation/Java", name="Java").click()
        placeholder(ui, ax.get_by_id("JvmArgs", name="JVM arguments"), "Enter JVM arguments")


def native_picker(ui, ax, browse, path=None):
    browse.click()
    cancel = ax.get_by_role("AXButton", name="Cancel")
    try:
        cancel.wait_until_actionable(3)
    except AXError as error:
        if error.reason not in ("missing", "unsupported", "window"):
            raise
        ui.wait("Cancel", exact=True)
        if path is None:
            ui.key("esc")
            print("Native Java file sheet cancellation used the keyboard.", flush=True)
            return
    else:
        if path is None:
            cancel.click()
            return
    ui.command_key("shift-g")
    ui.command_key("a")
    if path.startswith("~"):
        ui.key("shift-`")
        path = path[1:]
    ui.type(path)
    time.sleep(.8)
    ui.key("enter")
    time.sleep(.8)
    ui.key("enter")
    print("Native Java file sheet selection used Go to Folder keyboard navigation.", flush=True)


def trusted_runtime(ui):
    path = "~/SheepQA/runtime/java17/bin/java"
    runtime, vendor, version, architecture = guest_check(ui, r"""
        set -eu
        java="$HOME/SheepQA/runtime/java17/bin/java"
        jar="$HOME/SheepQA/runtime/SheepLauncher.app/Contents/MacOS/jars/JavaCheck.jar"
        test -x "$java" && test -f "$jar"
        probe=$("$java" -jar "$jar")
        printf '%s\n' "$java"
        for key in java.vendor java.version os.arch; do
            value=$(printf '%s\n' "$probe" | sed -n "s/^$key=//p")
            test -n "$value"
            printf '%s\n' "$value"
        done
    """).splitlines()
    return path, runtime, vendor, version, architecture


def browse(ui, app):
    path, runtime, *_ = trusted_runtime(ui)
    with isolated_installation(ui, app) as (base, plain):
        ax = preferences(ui, app)
        button = browse_path(ax, "java-executable/browse", "Browse", "java-executable-path", "Automatic")
        automatic = ax.get_by_id("java-executable-path", name="Automatic")
        automatic.wait_until_visible()
        native_picker(ui, ax, button)
        automatic.wait_until_visible()
        persisted(ui, base, "JavaPath", "")
        native_picker(ui, ax, button, plain)
        dismiss_error(ax, "Choose an executable Java binary.")
        automatic.wait_until_visible()
        persisted(ui, base, "JavaPath", "")
        native_picker(ui, ax, button, path)
        ax.get_by_id("java-executable/reset").wait_until_actionable(30)
        persisted(ui, base, "JavaPath", runtime)
        ui.stop(app, menu=False)
        ax = preferences(ui, app)
        browse_path(ax, "java-executable/browse", "Browse", "java-executable-path", "java")
        ax.get_by_id("java-executable/reset").wait_until_actionable()
        persisted(ui, base, "JavaPath", runtime)
        print("Global Java browse cancellation, rejection and persisted selection checked.", flush=True)

    with isolated_installation(ui, app, IgnoreJavaWizard="true") as (base, _):
        guest_check(ui, base + """sed -Ei '' '/^AutomaticJava(Switch|Download|Update)=/d' "$cfg" """)

        def automatic(ax):
            ax.get_by_id("java-pin-auto-detect", name="Auto-detect Java version").expect_checked()
            for setting in ("AutomaticJavaDownload", "AutomaticJavaUpdate"):
                switch = ax.get_by_id("preferences-toggle/" + setting, name=SWITCHES[setting])
                switch.wait_until_actionable().expect_checked()

        ax = preferences(ui, app)
        automatic(ax)
        native_picker(ui, ax, ax.get_by_id("java-executable/browse", name="Browse"), path)
        ax.get_by_id("java-executable/reset").wait_until_actionable(30)
        persisted(ui, base, "JavaPath", runtime)
        automatic(ax)
        ui.stop(app, menu=False)
        ax = preferences(ui, app)
        automatic(ax)
        for setting in ("AutomaticJavaSwitch", "AutomaticJavaDownload", "AutomaticJavaUpdate"):
            persisted(ui, base, setting, "true")
        ax.get_by_id("java-executable/reset", name="Reset to Automatic").click()
        ax.get_by_id("java-executable-path", name="Automatic").wait_until_visible(25)
        persisted(ui, base, "JavaPath", "")
        automatic(ax)
        print("First Java selection, restart and reset retained the implicit automatic preferences.", flush=True)


def quit_while_testing(ui, app):
    with isolated_installation(ui, app) as (base, _):
        fixture = base + r'''
            test -f "$guard/saved" && test ! -L "$guard" || exit 87
            probe="$guard/java"
            marker="$guard/checker"
        '''
        try:
            guest_check(ui, fixture + r'''
                test ! -e "$probe" && test ! -L "$probe" && test ! -e "$marker" && test ! -L "$marker" || exit 1
                cat > "$probe" <<'PROBE'
#!/bin/sh
set -euC
case "$*" in *"-jar "*"JavaCheck.jar") ;; *) exit 81 ;; esac
printf '%s\n' "$$" > "$(dirname "$0")/checker"
exec /bin/sleep 45
PROBE
                chmod 700 "$probe"
                sed -i '' "s|^JavaPath=$|JavaPath=$probe|" "$cfg"
                sed -En "/$keys/p" "$cfg" > "$guard/selected"
            ''')
            ax = preferences(ui, app)
            test = ax.get_by_id("test-prism-java", name="Test")
            test.wait_until_actionable().click()
            guest_check(ui, fixture + r'''
                for attempt in {1..80}; do
                    if test -s "$marker"; then break; fi
                    sleep .05
                done
                pid=$(cat "$marker")
                [[ "$pid" =~ ^[1-9][0-9]*$ ]] || exit 82
                test "$(ps -p "$pid" -o ppid= | tr -d ' ')" = "$(pgrep -x SheepLauncher)" || exit 83
                kill -0 "$pid"
            ''')
            test.expect_disabled()
            ui.stop(app, menu=False, timeout=20)
            for restart in (False, True):
                if restart:
                    ax = preferences(ui, app)
                    ax.get_by_id("test-prism-java", name="Test").wait_until_actionable()
                    ax.get_by_id("java-test-result").expect_absent()
                guest_check(ui, fixture + r'''
                    pid=$(cat "$marker")
                    [[ "$pid" =~ ^[1-9][0-9]*$ ]] || exit 84
                    if kill -0 "$pid" 2>/dev/null; then exit 85; fi
                    sed -En "/$keys/p" "$cfg" | cmp -s - "$guard/selected" || exit 86
                ''')
            print("Quit reaped the running Java checker and retained the selected settings.", flush=True)
        finally:
            if ui.process and ui.process.poll() is None:
                ui.stop(app, menu=False)
            guest_check(ui, fixture + 'rm -f "$probe" "$marker" "$guard/selected"')


def test_settings(ui, app):
    _, runtime, *_ = trusted_runtime(ui)
    with isolated_installation(ui, app, JavaPath=runtime) as (base, _):
        ax = preferences(ui, app)
        test = ax.get_by_id("test-prism-java", name="Test")
        test.click()
        dialog = ax.within("preferences-status-dialog")
        result = dialog.get_by_id("java-test-result", name="Java test passed!")
        result.wait_until_visible(30)
        dialog.get_by_id("preferences-status-close", name="Dismiss status").click()
        result.expect_absent()
        test.click()
        result.wait_until_visible(30)
        persisted(ui, base, "JavaPath", runtime)
        ax.get_by_id("java-executable/reset", name="Reset to Automatic").click()
        ax.get_by_id("java-executable-path", name="Automatic").wait_until_visible(25)
        ax.get_by_id("java-test-result").expect_absent()
        test.click()
        dismiss_error(ax, "Select a Java executable before testing.")
        persisted(ui, base, "JavaPath", "")
        print("Global Java test success details and blank path failure checked.", flush=True)


def toggle(ui, ax, key, name, *, enabled=True):
    if key in ("AutomaticJavaDownload", "AutomaticJavaUpdate"):
        control = ax.get_by_id("preferences-toggle/" + key, name=name).wait_until_visible()
        traits = set(control.inspect())
        if not {"AXCheckBox", "id"}.issubset(traits):
            raise AssertionError("Expected an identified automatic Java switch")
        if not enabled:
            control.expect_disabled()
        else:
            if "AXPress" not in traits:
                raise AssertionError("The automatic Java switch lacks a press action")
            control.click()
        return control
    control = ax.get_by_role("AXCheckBox", name)
    control.wait_until_visible()
    try:
        control.wait_until_actionable(0)
    except AXError as error:
        if error.reason not in ("unsupported", "disabled"):
            raise
        print(f"{key} requires a pointer fallback for {name} ({error.reason}).", flush=True)
        # The two skip switches expose roles but no AX frames. Their track centers
        # align with the identified update switch in the same Java Installation card.
        scale = pointer_scale(ui)
        _, row = ui.wait(name, exact=True)
        left, _, width, _ = ax.get_by_id("preferences-toggle/AutomaticJavaUpdate").frame()
        ui.screen.mouseMove((left + width // 2) * scale, row)
        time.sleep(.25)
        ui.screen.mousePress(1)
        time.sleep(.25)
    else:
        if not enabled:
            raise AssertionError(f"{key} is actionable while its prerequisite is off")
        control.click()
    return control


SWITCHES = {
    "AutomaticJavaDownload": "Auto-download Mojang Java",
    "AutomaticJavaUpdate": "Auto-update Mojang Java",
    "IgnoreJavaCompatibility": "Skip Java compatibility checks",
    "IgnoreJavaWizard": "Skip Java setup prompt on startup",
}


def setting_toggle(ui, app, key):
    name = SWITCHES[key]
    with isolated_installation(ui, app) as (base, _):
        ax = preferences(ui, app)
        checked(ax.get_by_role("AXCheckBox", name), False)
        checked(toggle(ui, ax, key, name), True)
        persisted(ui, base, key, "true")
        ui.stop(app, menu=False)
        ax = preferences(ui, app)
        checked(ax.get_by_role("AXCheckBox", name), True)
        checked(toggle(ui, ax, key, name), False)
        persisted(ui, base, key, "false")


def dependencies(ui, app):
    detect_key = "AutomaticJavaSwitch"
    download_key = "AutomaticJavaDownload"
    update_key = "AutomaticJavaUpdate"
    download, update = (SWITCHES[key] for key in (download_key, update_key))
    with isolated_installation(ui, app) as (base, _):
        ax = preferences(ui, app)
        detect = ax.get_by_id("java-pin-auto-detect", name="Auto-detect Java version")
        checked(detect, False)
        ax.get_by_id("java-pin-disabled").wait_until_visible()
        checked(toggle(ui, ax, download_key, download, enabled=False), False)
        checked(toggle(ui, ax, update_key, update, enabled=False), False)
        detect.click()
        detect.expect_checked()
        ax.get_by_id("java-pin-edit/17").wait_until_visible(20)
        persisted(ui, base, detect_key, "true")
        checked(toggle(ui, ax, update_key, update, enabled=False), False)
        checked(toggle(ui, ax, download_key, download), True)
        checked(toggle(ui, ax, update_key, update), True)
        for key in (download_key, update_key):
            persisted(ui, base, key, "true")
        ui.stop(app, menu=False)
        ax = preferences(ui, app)
        detect = ax.get_by_id("java-pin-auto-detect")
        detect.expect_checked()
        checked(ax.get_by_role("AXCheckBox", download), True)
        checked(ax.get_by_role("AXCheckBox", update), True)
        checked(toggle(ui, ax, download_key, download), False)
        checked(ax.get_by_role("AXCheckBox", update), False)
        persisted(ui, base, update_key, "false")
        checked(toggle(ui, ax, download_key, download), True)
        checked(toggle(ui, ax, update_key, update), True)
        detect.click()
        checked(detect, False)
        checked(ax.get_by_role("AXCheckBox", download), False)
        checked(ax.get_by_role("AXCheckBox", update), False)
        ax.get_by_id("java-pin-disabled").wait_until_visible()
        for key in (detect_key, download_key, update_key):
            persisted(ui, base, key, "false")
