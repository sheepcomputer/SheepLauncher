# SPDX-License-Identifier: GPL-3.0-only
"""Check instance Java autosave, inheritance and the packaged checker on disposable data."""

from contextlib import contextmanager
import shlex
import time

from .global_installation import isolated_installation, native_picker
from .instance_memory_notice import guest_check, open_java
from ..instance_management.copy import fixture
from ..modpacks.archives import action, checked, single_pane
from ..settings_paths import placeholder

INSTALL = ("instance-java-override", "Override launcher Java installation")
MEMORY = ("instance-memory-override", "Override launcher settings")
ARGUMENTS = ("OverrideJavaArgs", "Override launcher settings")
SKIP = ("IgnoreJavaCompatibility", "Skip Java compatibility checks")
EXECUTABLE = ("instance-java-executable", "Java executable")
MINIMUM = ("instance-memory-minimum", "Minimum memory usage (MiB)")
MAXIMUM = ("instance-memory-maximum", "Maximum memory usage (MiB)")
JVM = ("instance-jvm-arguments", "JVM arguments")
DEFAULT_ARGS = "-Dsheep.qa.java=true"
LOCAL_ARGS = "-Dsheep.qa.local=true"
JAVA = "../runtime/java17/bin/java"
PROBE = "instances/WoolSource/qa-java"
MEMORY_ERROR = (
    'You tried to manually set a JVM memory option (using "-XX:PermSize", "-XX-MaxHeapSize", '
    '"-XX:InitialHeapSize", "-Xmx" or "-Xms").\n'
    "There are dedicated boxes for these in the settings (Java tab, in the Memory group at the top).\n"
    "This message will be displayed until you remove them from the JVM arguments."
)
VERSION_ERROR = (
    'You tried to pass required Java version argument to the JVM (using "-version:xxx"). '
    "This is not safe and will not be allowed.\n"
    "This message will be displayed until you remove this from the JVM arguments."
)


@contextmanager
def _instance(ui, app, *, java=JAVA, initial="", global_args=DEFAULT_ARGS):
    with single_pane(ui, app), fixture(ui, app, "java_preferences", unique=True) as root:
        with isolated_installation(ui, app, JavaPath=java, IgnoreJavaWizard="true", JvmArgs=global_args) as (settings, _):
            base = settings + root + r'''
                test ! -L WoolSource && test -f "WoolSource/$tag" || exit 61
                test ! -L ../../.guest-only && test ! -L "$guard" && test -f "$guard/saved" || exit 62
                cfg=WoolSource/instance.cfg
                global=../sheeplauncher.cfg
                test -f "$cfg" && test ! -L "$cfg" && test ! -L "$global" || exit 63
                test -x "$HOME/SheepQA/runtime/java17/bin/java" || exit 64
                set -o pipefail
            '''
            # Start with an existing instance identity. First discovery otherwise
            # generates the missing UUID and rewrites the file before any edit.
            guest_check(ui, base + f'''
                printf 'uuid=%s\\n' "${{tag#copy-check-}}" >> "$cfg"
                printf '%s' {shlex.quote(initial)} >> "$cfg"
                sed -En "/$keys/p" "$global" | LC_ALL=C sort > WoolSource/global-before
                cp "$cfg" WoolSource/original.cfg
            ''')
            try:
                yield base
            finally:
                if ui.process and ui.process.poll() is None:
                    ui.stop(app, menu=False)
                guest_check(ui, base + r'''
                    sed -En "/$keys/p" "$global" | LC_ALL=C sort | cmp -s - WoolSource/global-before
                    test ! -e WoolSource/.minecraft/logs/latest.log
                ''')


def _toggle(ax, control, state):
    item = action(ax, *control, "AXCheckBox").wait_until_actionable()
    checked(item, state)
    return item


def _field(ax, control, expected=None):
    field = ax.get_by_id(control[0], name=control[1]).wait_until_visible()
    if not {"AXTextField", "id"}.issubset(field.inspect()):
        raise AssertionError("Expected an identified Java input")
    if expected is not None:
        field.run("value", value=expected)
    return field


def _feedback(ax, message):
    status = ax.get_by_id("settings-feedback", name=message).wait_until_visible(30)
    if not {"AXGroup", "id"}.issubset(status.inspect()):
        raise AssertionError("The Java result did not expose an identified status")


def _saved(ui, base, *lines, absent=()):
    # Wait through the two autosave samples and compare complete synthetic
    # values without returning the configuration or any executable path.
    checks = [f'grep -Fxq -- {shlex.quote(line)} "$cfg"' for line in lines]
    checks.extend(f'! grep -q "^{key}=" "$cfg"' for key in absent)
    condition = " && ".join(checks)
    deadline = time.monotonic() + 15
    while time.monotonic() < deadline:
        if guest_check(ui, base + f"\nif {condition}; then echo saved; fi") == "saved":
            return
        time.sleep(.2)
    raise AssertionError("Instance Java settings did not persist the expected values")


def _restart(ui, app):
    ui.stop(app, menu=False)
    return open_java(ui, app)


def _inherited(ax):
    for gate in (INSTALL, MEMORY, ARGUMENTS):
        _toggle(ax, gate, False)
    for control in (EXECUTABLE, SKIP, MINIMUM, MAXIMUM, JVM):
        ax.get_by_id(control[0]).expect_absent()
    action(ax, "test-java", "Test").wait_until_actionable()


def instance_settings(ui, app):
    with _instance(ui, app) as base:
        ax = open_java(ui, app)
        _inherited(ax)
        action(ax, "instance-open-global-settings", "Open Global Settings").wait_until_actionable()
        ax.get_by_id("editor-nav-Minecraft").click()
        ax.get_by_id("editor-nav-Minecraft", name="Minecraft, selected").wait_until_visible()
        ax.get_by_id("test-java").expect_absent()
        ax.get_by_id("editor-nav-Java", name="Java").click()
        ax.get_by_id("editor-nav-Java", name="Java, selected").wait_until_visible()
        _inherited(ax)
        _inherited(_restart(ui, app))
        guest_check(ui, base + 'cmp -s "$cfg" WoolSource/original.cfg')
    print("The Java tab exposed all three inherited groups and Test across navigation and restart.", flush=True)


def instance_installation_override(ui, app):
    with _instance(ui, app) as base:
        ax = open_java(ui, app)
        _toggle(ax, INSTALL, False).click()
        _field(ax, EXECUTABLE, JAVA)
        _toggle(ax, SKIP, False)
        action(ax, "instance-java-browse", "Browse…").wait_until_actionable()
        action(ax, "instance-java-detect", "Detect").wait_until_actionable()
        _saved(ui, base, "OverrideJavaLocation=true", "JavaPath=" + JAVA,
               "IgnoreJavaCompatibility=false", "AutomaticJava=false")
        ax = _restart(ui, app)
        _toggle(ax, INSTALL, True)
        _field(ax, EXECUTABLE, JAVA)
        _toggle(ax, SKIP, False)
        _toggle(ax, INSTALL, True).click()
        ax.get_by_id(EXECUTABLE[0]).expect_absent()
        ax.get_by_id(SKIP[0]).expect_absent()
        _saved(ui, base, "OverrideJavaLocation=false", absent=("JavaPath", "IgnoreJavaCompatibility"))
        _inherited(_restart(ui, app))
    print("The installation override copied the defaults and removed its local keys when disabled.", flush=True)


def instance_executable(ui, app):
    with _instance(ui, app, initial="OverrideJavaLocation=true\nJavaPath=\nAutomaticJava=true\n") as base:
        ax = open_java(ui, app)
        _toggle(ax, INSTALL, True)
        path = _field(ax, EXECUTABLE, "")
        path.fill("instances/WoolSource/missing-java")
        _feedback(ax, "JavaPath: Choose an existing Java executable.")
        guest_check(ui, base + 'cmp -s "$cfg" WoolSource/original.cfg')
        path.fill(JAVA)
        _saved(ui, base, "JavaPath=" + JAVA, "AutomaticJava=false")
        _field(_restart(ui, app), EXECUTABLE, JAVA)
        _saved(ui, base, "OverrideJavaLocation=true", "JavaPath=" + JAVA, "AutomaticJava=false")
    print("A missing executable was rejected and the explicit Java path survived restart.", flush=True)


def _browse_value(ui, base):
    # Compare the native absolute path in the guest, keeping the home folder
    # out of the response. The AX helper returns only its fixed status.
    guest_check(ui, base + r"""
        path="$HOME/SheepQA/runtime/java17/bin/java"
        status=$(mktemp)
        trap 'rm -f "$status"' EXIT
        query=$(/usr/bin/perl -MJSON::PP -e '
            print encode_json({app=>"sheep",operation=>"value",timeout=>5,
                role=>"AXTextField",id=>"instance-java-executable",name=>"Java executable",value=>$ARGV[0]})
        ' "$path")
        /usr/bin/open -n -g -W --stdout "$status" "$HOME/SheepQA/runtime/SheepAX.app" --args "$query" >/dev/null 2>&1
        grep -Fxq ok "$status"
        for retry in {1..20}; do
            if grep -Fxq "JavaPath=$path" "$cfg"; then exit 0; fi
            sleep .2
        done
        exit 65
    """)


def instance_browse(ui, app):
    with _instance(ui, app, initial="OverrideJavaLocation=true\nJavaPath=\n") as base:
        ax = open_java(ui, app)
        path = _field(ax, EXECUTABLE, "")
        browse = action(ax, "instance-java-browse", "Browse…")
        native_picker(ui, ax, browse)
        path.run("value", value="")
        guest_check(ui, base + 'cmp -s "$cfg" WoolSource/original.cfg')
        native_picker(ui, ax, browse, "~/SheepQA/runtime/java17/bin/java")
        _browse_value(ui, base)
        _saved(ui, base, "AutomaticJava=false")
        _field(_restart(ui, app), EXECUTABLE)
        _browse_value(ui, base)
    print("Canceled the file sheet, selected the trusted guest Java and verified the saved path.", flush=True)


def instance_compatibility_skip(ui, app):
    with _instance(ui, app, initial="OverrideJavaLocation=true\nJavaPath=" + JAVA + "\n") as base:
        ax = open_java(ui, app)
        _toggle(ax, SKIP, False).click()
        _saved(ui, base, "IgnoreJavaCompatibility=true", "JavaPath=" + JAVA)
        ax = _restart(ui, app)
        _toggle(ax, SKIP, True).click()
        _saved(ui, base, "IgnoreJavaCompatibility=false", "JavaPath=" + JAVA)
        ax = _restart(ui, app)
        _toggle(ax, SKIP, False)
        _toggle(ax, INSTALL, True).click()
        _saved(ui, base, "OverrideJavaLocation=false", absent=("JavaPath", "IgnoreJavaCompatibility"))
        _inherited(_restart(ui, app))
    print("Compatibility checking was independently disabled, restored and returned to inheritance.", flush=True)


def instance_memory_override(ui, app):
    with _instance(ui, app, initial="OverrideJavaArgs=true\nJvmArgs=-Dsheep.qa.local=true\n") as base:
        ax = open_java(ui, app)
        _toggle(ax, MEMORY, False).click()
        _field(ax, MINIMUM, "64")
        _field(ax, MAXIMUM, "512")
        _saved(ui, base, "OverrideMemory=true", "MinMemAlloc=64", "MaxMemAlloc=512")
        ax = _restart(ui, app)
        _toggle(ax, MEMORY, True)
        _field(ax, MINIMUM, "64")
        _field(ax, MAXIMUM, "512")
        _toggle(ax, MEMORY, True).click()
        _saved(ui, base, "OverrideMemory=false", "OverrideJavaArgs=true",
               'JvmArgs="-Dsheep.qa.local=true"', absent=("MinMemAlloc", "MaxMemAlloc", "LowMemWarning"))
        ax = _restart(ui, app)
        _toggle(ax, MEMORY, False)
        _toggle(ax, ARGUMENTS, True)
        _field(ax, JVM, LOCAL_ARGS)
        ax.get_by_id(MINIMUM[0]).expect_absent()
        ax.get_by_id(MAXIMUM[0]).expect_absent()
    print("The memory gate inherited the launcher heap limits independently of local JVM arguments.", flush=True)


def _memory_limit(ui, app, *, minimum):
    initial = "OverrideMemory=true\nMinMemAlloc=64\nMaxMemAlloc=512\nLowMemWarning=false\n"
    with _instance(ui, app, initial=initial) as base:
        ax = open_java(ui, app)
        _toggle(ax, MEMORY, True)
        control, key, invalid, value = (
            (MINIMUM, "MinMemAlloc", "7", "8") if minimum
            else (MAXIMUM, "MaxMemAlloc", "1048577", "768")
        )
        field = _field(ax, control, "64" if minimum else "512")
        field.fill(invalid)
        _feedback(ax, key + ": Enter a whole number between 8 and 1048576 MiB.")
        guest_check(ui, base + 'cmp -s "$cfg" WoolSource/original.cfg')
        field.fill(value)
        limits = ("MinMemAlloc=8", "MaxMemAlloc=512") if minimum else ("MinMemAlloc=64", "MaxMemAlloc=768")
        _saved(ui, base, *limits, "LowMemWarning=false")
        ax = _restart(ui, app)
        _toggle(ax, MEMORY, True)
        _field(ax, MINIMUM, "8" if minimum else "64")
        _field(ax, MAXIMUM, "512" if minimum else "768")
        _saved(ui, base, *limits, "LowMemWarning=false")
    print("Rejected an out-of-range heap value and persisted the corrected limit independently.", flush=True)


def instance_minimum_memory(ui, app):
    _memory_limit(ui, app, minimum=True)


def instance_maximum_memory(ui, app):
    _memory_limit(ui, app, minimum=False)


def instance_arguments_override(ui, app):
    with _instance(ui, app) as base:
        ax = open_java(ui, app)
        _toggle(ax, ARGUMENTS, False).click()
        _field(ax, JVM, DEFAULT_ARGS)
        _saved(ui, base, "OverrideJavaArgs=true", 'JvmArgs="-Dsheep.qa.java=true"')
        ax = _restart(ui, app)
        _field(ax, JVM, DEFAULT_ARGS)
        _toggle(ax, ARGUMENTS, True).click()
        ax.get_by_id(JVM[0]).expect_absent()
        _saved(ui, base, "OverrideJavaArgs=false", absent=("JvmArgs",))
        _inherited(_restart(ui, app))
    print("Inherited JVM arguments appeared when enabled and the local copy was removed when disabled.", flush=True)


def instance_jvm_arguments(ui, app):
    with _instance(ui, app, initial="OverrideJavaArgs=true\nJvmArgs=\n") as base:
        ax = open_java(ui, app)
        _toggle(ax, ARGUMENTS, True)
        field = _field(ax, JVM, "")
        placeholder(ui, field, "Enter JVM arguments")
        args = '-Dsheep.qa.first=one -Dsheep.qa.second="two words"'
        field.run("fill", value=args.replace(" -D", "\n-D"))
        field.run("value", value=args)
        _saved(ui, base, r'JvmArgs="-Dsheep.qa.first=one -Dsheep.qa.second=\"two words\""')
        ax = _restart(ui, app)
        _field(ax, JVM, args)
        _toggle(ax, ARGUMENTS, True)
        _saved(ui, base, r'JvmArgs="-Dsheep.qa.first=one -Dsheep.qa.second=\"two words\""')
    print("The single-line field normalized a line break and preserved the quoted property after restart.", flush=True)


def instance_jvm_argument_check(ui, app):
    with _instance(ui, app, initial="OverrideJavaArgs=true\nJvmArgs=-Dsheep.qa.local=true\n") as base:
        ax = open_java(ui, app)
        field = _field(ax, JVM, LOCAL_ARGS)
        for value, error in (("-Xmx256m", MEMORY_ERROR), ("-version:17", VERSION_ERROR)):
            field.fill(value)
            _feedback(ax, "JvmArgs: " + error)
            guest_check(ui, base + 'cmp -s "$cfg" WoolSource/original.cfg')
        field.fill(DEFAULT_ARGS)
        _saved(ui, base, 'JvmArgs="-Dsheep.qa.java=true"')
        _field(_restart(ui, app), JVM, DEFAULT_ARGS)
        _saved(ui, base, "OverrideJavaArgs=true", 'JvmArgs="-Dsheep.qa.java=true"')
    print("Rejected manual heap and version arguments without replacing the saved value, then recovered.", flush=True)


def expect_launch_argument_error(ui, ax, base, name, message):
    from ..instance_management import shortcut_game
    from ..launching import expect_console_diagnostic

    deadline = time.monotonic() + 30
    while True:
        phase = shortcut_game.rate_limit(ui, base)
        if phase == "failed-validation":
            break
        if phase.startswith(("phase-", "failed-")):
            raise AssertionError("Invalid saved JVM arguments passed launch validation")
        if time.monotonic() >= deadline:
            raise TimeoutError("The invalid JVM arguments did not produce a new launch rejection")
        time.sleep(.2)
    ax.get_by_id("instance-sidebar", name="Selected instance: " + name).wait_until_visible(30)
    first, *remaining = message.splitlines()
    expect_console_diagnostic(ax, first)
    for line in remaining:
        ax.get_by_id("console-search").fill(line)
        ax.get_by_id("console-next").click()
        ax.get_by_id("console-search-status", name="Match 1 of 1").wait_until_visible()
    guest_check(ui, base + "test ! -e WoolSource/.minecraft/logs/latest.log")
    print("Verified launch rejection and all", 1 + len(remaining), "diagnostic lines in the console.", flush=True)


def persisted_jvm_arguments(ui, app):
    from ..accounts.instance_profile import select_instance
    from ..instance_management import shortcut_game

    for enabled, message in (("false", VERSION_ERROR), ("true", MEMORY_ERROR)):
        initial = (f"OverrideJavaArgs={enabled}\nJvmArgs=-Xmx64M\n"
                   "OverrideConsole=true\nShowConsole=false\nShowConsoleOnError=false\n"
                   "OverrideCommands=true\nPreLoadCommand=/bin/sh qa-args.sh\n")
        with _instance(ui, app, initial=initial, global_args="-version:17") as base:
            guest_check(ui, base + r"""
                set -C
                printf '%s\n' 'touch qa-started' 'exit 73' > WoolSource/.minecraft/qa-args.sh
                test ! -e WoolSource/.minecraft/qa-started
            """)
            ax = select_instance(ui, app)
            shortcut_game.mark_launch(ui, base)
            action(ax, "sidebar-launch", "Launch").click()
            expect_launch_argument_error(ui, ax, base, "WoolSource", message)
            ui.stop(app, menu=False, timeout=35)
            guest_check(ui, base + r"""
                test ! -e WoolSource/.minecraft/qa-started || exit 77
                cmp -s "$cfg" WoolSource/original.cfg || exit 78
            """)
    print("Inherited and overridden invalid JVM arguments stopped launch before pre-load.", flush=True)


def instance_test(ui, app):
    with _instance(ui, app, java=PROBE) as base:
        # Permit only the packaged Java checker and the two fixed sets of
        # synthetic arguments. No other invocation can reach the runtime.
        guest_check(ui, base + r'''
            cat > WoolSource/qa-java <<'PROBE'
#!/bin/sh
set -eu
test -f instances/WoolSource/qa-owner || exit 80
test "$#" = 5 && test "$4" = -jar || exit 81
test "$5" -ef ../runtime/SheepLauncher.app/Contents/MacOS/jars/JavaCheck.jar || exit 82
case "$1 $2 $3" in
    '-Dsheep.qa.java=true -Xms64m -Xmx512m') result=default ;;
    '-Dsheep.qa.local=true -Xms128m -Xmx768m') result=local ;;
    '-Dsheep.qa.reject=true -Xms128m -Xmx768m')
        printf 'Synthetic Java rejection.' >&2
        exit 83 ;;
    *) exit 84 ;;
esac
printf '%s\n' "$result" > instances/WoolSource/qa-result
exec ../runtime/java17/bin/java "$@"
PROBE
            chmod 700 WoolSource/qa-java
            touch WoolSource/qa-owner
        ''')
        details = guest_check(ui, base + r'''
            probe=$("$HOME/SheepQA/runtime/java17/bin/java" -jar \
                "$HOME/SheepQA/runtime/SheepLauncher.app/Contents/MacOS/jars/JavaCheck.jar")
            for key in java.vendor java.version os.arch; do
                value=$(printf '%s\n' "$probe" | sed -n "s/^$key=//p")
                test -n "$value" || exit 85
                printf '%s\n' "$value"
            done
        ''').splitlines()
        if len(details) != 3 or not details[1].startswith("17."):
            raise AssertionError("The trusted Java 17 checker did not report its expected values")
        success = "Java test passed · " + " · ".join(details)
        ax = open_java(ui, app)
        _inherited(ax)
        test = action(ax, "test-java", "Test")
        test.click()
        _feedback(ax, success)
        guest_check(ui, base + r'''
            grep -Fxq default WoolSource/qa-result
            cmp -s "$cfg" WoolSource/original.cfg
        ''')
        _toggle(ax, MEMORY, False).click()
        _saved(ui, base, "OverrideMemory=true", "MinMemAlloc=64", "MaxMemAlloc=512")
        _field(ax, MINIMUM).fill("128")
        _saved(ui, base, "MinMemAlloc=128")
        _field(ax, MAXIMUM).fill("768")
        _saved(ui, base, "MaxMemAlloc=768")
        _toggle(ax, ARGUMENTS, False).click()
        _saved(ui, base, "OverrideJavaArgs=true", 'JvmArgs="-Dsheep.qa.java=true"')
        field = _field(ax, JVM)
        field.fill("-Dsheep.qa.reject=true")
        _saved(ui, base, "MinMemAlloc=128", "MaxMemAlloc=768", 'JvmArgs="-Dsheep.qa.reject=true"')
        test.wait_until_actionable().click()
        _feedback(ax, "The selected Java executable could not run with these settings.\nSynthetic Java rejection.")
        field.fill(LOCAL_ARGS)
        _saved(ui, base, 'JvmArgs="-Dsheep.qa.local=true"')
        guest_check(ui, base + "rm -f WoolSource/qa-result")
        test.wait_until_actionable().click()
        _feedback(ax, success)
        guest_check(ui, base + "grep -Fxq local WoolSource/qa-result")
        ax = _restart(ui, app)
        _field(ax, JVM, LOCAL_ARGS)
        _field(ax, MINIMUM, "128")
        _field(ax, MAXIMUM, "768")
        ax.get_by_id("settings-feedback").expect_absent()
        _saved(ui, base, "MinMemAlloc=128", "MaxMemAlloc=768", 'JvmArgs="-Dsheep.qa.local=true"')
    print("Test verified inherited and local arguments, heap values, Java details and failure recovery.", flush=True)
