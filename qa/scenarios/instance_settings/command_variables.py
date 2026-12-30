# SPDX-License-Identifier: GPL-3.0-only
"""Verify the read-only custom-command variable reference in Sheep."""

from contextlib import contextmanager
import subprocess
import time

from ax import AXError

from ..instance_management.copy import fixture


VARIABLES = {
    "name": "$INST_NAME — Instance name",
    "id": "$INST_ID — Instance ID (its folder name)",
    "dir": "$INST_DIR — Absolute path to the instance folder",
    "mc-dir": "$INST_MC_DIR — Absolute path to the Minecraft game folder",
    "java": "$INST_JAVA — Java executable used for launch",
    "java-args": (
        "$INST_JAVA_ARGS — Space-separated Java arguments. "
        "Arguments that contain spaces may split incorrectly."
    ),
}


def guest_check(ui, command, failure):
    try:
        ui.shell(command)
    except subprocess.CalledProcessError as error:
        raise AssertionError(f"{failure} (guest status {error.returncode}).") from None


def check_reference(ui, ax, enabled):
    ax.get_by_id("sidebar-overview").click()
    search = ax.get_by_id("editor-settings-search", name="Search instance settings")
    search.wait_until_visible()
    if search.inspect()[:2] != ["AXTextField", "id"]:
        raise AssertionError("Settings search must expose an identified text field.")
    try:
        search.run("value", timeout=0, value="")
    except AXError as error:
        if error.reason != "different":
            raise
        search.run("value", value="command variables")
        search.fill("")
    ax.get_by_id("editor-nav-Version").wait_until_visible()
    search.fill("command variables")
    ax.get_by_id("editor-nav-Version").expect_absent()
    ax.get_by_id("editor-nav-Minecraft").click()
    search.run("value", value="command variables")
    print("Opened the commands reference using the visible instance settings search.", flush=True)

    group_id = "instance-command-variables"
    group = ax.get_by_id(group_id, name="Command variables")
    if enabled:
        group.wait_until_visible()
        if group.inspect() != ["AXGroup", "id"]:
            raise AssertionError("Expected a read-only, identified command variables group.")
        for suffix, expected in VARIABLES.items():
            label = ax.within(group_id).get_by_id("instance-command-var-" + suffix, name=expected)
            label.wait_until_visible()
            if label.inspect() != ["AXStaticText", "id"]:
                raise AssertionError("Expected static text for the command variable.")

    else:
        group.expect_absent()

    field = ax.get_by_role("AXTextField", name="Pre-load command")
    if enabled:
        field.run("value", value="qa-command-fixture")
    else:
        field.wait_until_visible().expect_disabled()
    ax.get_by_id("save-settings").expect_absent()


def exercise(ui, app):
    with fixture(ui, app, "command_variables", unique=True) as root:
        base = root + '''
            test -d WoolSource && test ! -L WoolSource && test -f "WoolSource/$tag" && test ! -L "WoolSource/$tag" || exit 1
            cfg=WoolSource/instance.cfg
            baseline=WoolSource/config-before-view
            test -f "$cfg" && test ! -L "$cfg" && test ! -L "$baseline" || exit 1
        '''
        for enabled in (False, True):
            state = "true" if enabled else "false"
            guest_check(ui, base + f'''
                sed -i '' '/^OverrideCommands=/d; /^PreLoadCommand=/d' "$cfg"
                printf '%s\\n' 'OverrideCommands={state}' 'PreLoadCommand=qa-command-fixture' >> "$cfg"
            ''', "Could not set the synthetic command override")
            ui.launch(app)
            ax = ui.ax(app)
            ax.get_by_id("instance/WoolSource").click(45)
            ax.get_by_id("instance-sidebar", name="Selected instance: WoolSource").wait_until_visible()
            guest_check(ui, base + f'''
                grep -iqx 'OverrideCommands={state}' "$cfg"
                cp "$cfg" "$baseline"
            ''', "Could not capture the synthetic instance configuration before viewing")
            check_reference(ui, ax, enabled)
            ui.stop(app, menu=False)
            guest_check(ui, base + 'cmp -s "$cfg" "$baseline"',
                        "Viewing the command variables changed the synthetic instance configuration")
            print(f"Command variables and unchanged configuration verified with override {state}.",
                  flush=True)


def save_on_quit(ui, app):
    from ..accounts.instance_profile import select_instance
    from ..engine import quit_during_save

    with fixture(ui, app, "command_variables", unique=True) as root:
        base = root + r'''
            test -f "WoolSource/$tag" && test ! -L "WoolSource/$tag" && test ! -L WoolSource || exit 1
            cfg=WoolSource/instance.cfg
            test -f "$cfg" && test ! -L "$cfg" || exit 1
        '''
        guest_check(ui, base + r'''
            printf 'OverrideCommands=true\n' >> "$cfg"
        ''', "Could not enable synthetic command overrides")

        def open_wrapper():
            ax = select_instance(ui, app)
            ax.get_by_id("sidebar-overview").click()
            ax.get_by_id("editor-settings-search").fill("Wrapper command")
            ax.get_by_id("editor-nav-Minecraft").click()
            field = ax.get_by_id("instance-wrapper-command", name="Wrapper command")
            field.wait_until_visible()
            if field.inspect()[:2] != ["AXTextField", "id"]:
                raise AssertionError("The instance wrapper must expose an identified text field")
            return field

        field = open_wrapper()
        field.run("value", value="")
        command = "/usr/bin/env -i"
        quit_during_save(ui, lambda: field.run("fill", value=command))
        guest_check(ui, base + f'grep -Fxq "WrapperCommand={command}" "$cfg"',
                    "Quitting discarded a valid instance edit")
        field = open_wrapper()
        field.run("value", value=command)
        print("A valid instance edit persisted on immediate quit and restart.", flush=True)

        def replace_during_save():
            field.run("fill", value="/usr/bin/env")
            time.sleep(.8)
            guest_check(ui, base + r'''
                next="WoolSource/replacement-$tag"
                test ! -e "$next" && test ! -L "$next" || exit 81
                grep -qx 'WrapperCommand=/usr/bin/env -i' "$cfg"
                grep -Eq '^uuid=[a-f0-9]{32}$' "$cfg"
                sed '/^uuid=/d' "$cfg" > "$next"
                printf 'uuid=%s\n' "${tag#copy-check-}" >> "$next"
                cp "$next" "$next.tmp"
                mv "$next.tmp" "$cfg"
            ''', "Could not replace the synthetic instance while holding an edit.")

        quit_during_save(ui, replace_during_save)
        guest_check(ui, base + 'cmp -s "$cfg" "WoolSource/replacement-$tag"',
                    "An edit from a previous instance reached the replacement.")
        open_wrapper().run("value", value=command)
        ui.stop(app, menu=False)
        print("A replacement with the same folder name rejected the prior editor's draft.", flush=True)


def pre_load(ui, app):
    from ..instance_management import shortcut_game
    from ..accounts.instance_profile import select_instance
    from ..launching import expect_console_diagnostic
    from ..launching.restart import command_fixture, wait_for_marker

    setup = r'''
        sed -E -i '' '/^(PreLoadCommand|OverrideJavaArgs|JvmArgs|OverrideMemory|MinMemAlloc|MaxMemAlloc)=/d' instance.cfg
        printf '%s\n' OverrideJavaArgs=true JvmArgs=-Dsheep.check=early \
            OverrideMemory=true MinMemAlloc=384 MaxMemAlloc=1152 >> instance.cfg
        cat > .minecraft/qa-preload.sh <<'SCRIPT'
set -eu
test "$#" -eq 3 && test "$1" = "$INST_JAVA_ARGS" || exit 81
test "$2" = "$INST_MC_DIR" && test "$2" = "$(pwd -P)" || exit 82
test "$3" = '$INST_NAME_SUFFIX' && test "$INST_NAME" = WoolSource || exit 83
for arg in -Dsheep.check=early -Xms384m -Xmx1152m -Xdock:icon=icon.png; do
    case " $1 " in *" $arg "*) ;; *) exit 84 ;; esac
done
test ! -e qa-attempts && test ! -e qa-preload-observed || exit 85
touch qa-preload-observed
exit 73
SCRIPT
    '''
    command = "/bin/sh qa-preload.sh $INST_JAVA_ARGS $INST_MC_DIR $INST_NAME_SUFFIX"
    with command_fixture(ui, app, "exit 79", extra_setup=setup) as (base, ax):
        ax.get_by_id("sidebar-overview").click()
        ax.get_by_id("editor-settings-search").fill("Pre-load command")
        ax.get_by_id("editor-nav-Minecraft").click()
        field = ax.get_by_id("instance-pre-load-command", name="Pre-load command")
        if field.wait_until_visible().inspect()[:2] != ["AXTextField", "id"]:
            raise AssertionError("Expected an identified pre-load text field")
        field.run("value", value="")
        field.fill(command)
        field.run("value", value=command)
        saved = f"grep -Fqx 'PreLoadCommand={command}' instance.cfg"
        wait_for_marker(ui, base, saved, "The pre-load edit did not persist.", timeout=20)
        ui.stop(app, menu=False)
        ax = select_instance(ui, app)
        shortcut_game.mark_launch(ui, base + "\ncd ..\n")
        ax.get_by_id("sidebar-launch", name="Launch").click()
        wait_for_marker(ui, base, "test -f .minecraft/qa-preload-observed",
                        "The early command did not receive the expected effective JVM arguments.", timeout=60)
        expect_console_diagnostic(ax, "Pre-Load command failed with code 73.")
        ui.stop(app, menu=False)
        guest_check(ui, base + saved + " && test ! -e .minecraft/qa-attempts && test ! -e .minecraft/logs/latest.log",
                    "The command did not persist or its failure allowed later launch phases")
        print("Verified saved pre-load arguments, working directory and abort before pre-launch.", flush=True)


def pre_load_reload(ui, app):
    """Disable a command during startup and check that the launcher never runs the stale copy."""
    from ..engine import held_engine
    from ..instance_management import shortcut_game
    from ..launching import expect_console_diagnostic
    from ..launching.restart import command_fixture, wait_for_marker

    setup = r"""
        mkdir patches
        printf '%s\n' '{"formatVersion":1,"uid":"net.minecraft","name":"Minecraft","version":"1.20.1","compatibleJavaMajors":[17]}' > patches/net.minecraft.json
        printf '%s\n' 'touch qa-stale' 'exit 79' > .minecraft/qa-stale.sh
        printf '%s\n' 'PreLoadCommand=/bin/sh qa-stale.sh' >> instance.cfg
    """
    with command_fixture(ui, app, "exit 72", extra_setup=setup) as (base, ax):
        root = base + "\ncd ..\n"
        shortcut_game.mark_launch(ui, root)
        with held_engine(ui, operation="launch-settings"):
            ax.get_by_id("sidebar-launch", name="Launch").click()
            deadline = time.monotonic() + 90
            while shortcut_game.rate_limit(ui, root) != "phase-preparation":
                if time.monotonic() >= deadline:
                    raise AssertionError("The signed-in launch did not reach the held settings reload")
                time.sleep(.25)
            guest_check(ui, base + r"""
                test -f "$tag" && test ! -L instance.cfg && test ! -e .minecraft/qa-stale || exit 81
                grep -Fqx 'PreLoadCommand=/bin/sh qa-stale.sh' instance.cfg
                sed -i '' 's|^PreLoadCommand=/bin/sh qa-stale.sh$|PreLoadCommand=|' instance.cfg
                grep -Fqx 'PreLoadCommand=' instance.cfg
                test ! -e .minecraft/qa-attempts
            """, "Could not disable the tagged command before pre-load")
        wait_for_marker(ui, base, 'test -s .minecraft/qa-attempts || test -f .minecraft/qa-stale',
                        "No command followed the settings refresh.", timeout=45)
        expect_console_diagnostic(ax, "Pre-Launch command failed with code 72.")
        ui.stop(app, menu=False, timeout=35)
        guest_check(ui, base + r"""
            test ! -e .minecraft/qa-stale && test ! -e .minecraft/logs/latest.log || exit 82
            test "$(wc -l < .minecraft/qa-attempts)" -eq 1
            grep -Fqx 'PreLoadCommand=' instance.cfg
        """, "Launch ran the disabled command or rewrote its settings")
        print("Launch reloaded the disabled command after authentication and ran pre-launch once.", flush=True)


@contextmanager
def fatal_workspace(ui, app):
    from ..instance_management.copy import preserve_settings
    from ..launcher_settings.appearance_packs import guest, packs
    from ..modpacks.archives import single_pane

    with single_pane(ui, app), packs(ui, app, playable=True) as settings:
        guest(ui, settings + r"""
            test -f "themes/WoolPack/$tag" && test ! -L themes/WoolPack || exit 75
            plutil -insert logColors -json '{"Error":"#FF5030","Fatal":"#101010","FatalHighlight":"#00FF55","LauncherHighlight":"#304070"}' themes/WoolPack/theme.json
            sed -E -i '' '/^(DarkTheme|Theme|ConsoleAsPane|ConsoleColors)=/d' "$localcfg"
            printf '%s\n' DarkTheme=WoolPack Theme=WoolPack ConsoleAsPane=false ConsoleColors=true >> "$localcfg"
        """)
        root = settings + 'cd "$HOME/SheepQA/sheep/instances"\n'
        with preserve_settings(ui, app, root) as guarded:
            yield guarded


def wrapper_missing(ui, app, *, spawn_failure=False):
    """Distinguish a missing wrapper from an executable that cannot start."""
    import uuid
    from ..instance_content.log_controls import _sample
    from ..instance_management import shortcut_game
    from ..launcher_settings.console_settings import search_console
    from ..launching import expect_console_diagnostic
    from ..launching.restart import command_fixture

    name = "qa-missing-wrapper-" + uuid.uuid4().hex
    if spawn_failure:
        name = "./qa-bad-wrapper"
        setup = r"""
            test ! -e /qa-no-such-interpreter && test ! -L /qa-no-such-interpreter || exit 83
            test ! -L .minecraft && test ! -L .minecraft/qa-bad-wrapper || exit 84
            printf '%s\n' '#!/qa-no-such-interpreter' 'touch qa-invoked' > .minecraft/qa-bad-wrapper
            chmod +x .minecraft/qa-bad-wrapper
            test -x .minecraft/qa-bad-wrapper
        """
    else:
        setup = f"if command -v {name} >/dev/null 2>&1; then exit 83; fi\n"
    setup += f"""
        printf '%s\\n' 'WrapperCommand={name} argument' 'PostExitCommand=/usr/bin/touch qa-post' >> instance.cfg
    """
    with command_fixture(ui, app, "exit 0", extra_setup=setup, workspace=fatal_workspace) as (base, ax):
        root = base + "\ncd ..\n"
        shortcut_game.mark_launch(ui, root)
        ax.get_by_id("sidebar-launch", name="Launch").click()
        deadline = time.monotonic() + 600
        while True:
            phase = shortcut_game.rate_limit(ui, root)
            if phase == "terminal":
                ui.qa_rate_limited = True
                raise RuntimeError("The launcher reported a terminal service rate limit.")
            if phase.startswith("failed-"):
                break
            if (phase == "phase-game" or (phase == "phase-spawn" and not spawn_failure)
                    or time.monotonic() >= deadline):
                raise AssertionError("The wrapper failure did not stop the launch before Minecraft started")
            time.sleep(.5)
        if spawn_failure:
            if phase != "failed-spawn":
                raise AssertionError("The executable failed before the spawn attempt")
            ax.get_by_id("sidebar-launch", name="Launch").wait_until_actionable(60)
            ax.get_by_id("sidebar-overview", name="Edit Instance").click()
            ax.get_by_id("editor-nav-Console", name="Console").click()
            search_console(ax, "[Launcher] Could not launch Minecraft:", True)
        else:
            expect_console_diagnostic(ax, f"""The wrapper command "{name}" couldn't be found.""")
        search_console(ax, "Minecraft process ID:", False)
        search_console(ax, "Running Post-Launch command:", False)
        ax.get_by_id("console-search").fill("")

        def fatal_highlight(image, scale):
            green = sum(g > 200 and r < 80 and b < 155 for r, g, b in image.getdata())
            return green > 600 * scale * scale

        _sample(ui, ax, fatal_highlight, "The wrapper error did not use the custom Fatal highlight.")
        ui.stop(app, menu=False, timeout=35)
        guest_check(ui, base + f"""
            grep -Fqx 'WrapperCommand={name} argument' instance.cfg
            test "$(wc -l < .minecraft/qa-attempts)" -eq 1
            test ! -e .minecraft/logs/latest.log
            test ! -e .minecraft/qa-post && test ! -e .minecraft/qa-invoked
        """, "A wrapper error changed the configured command or reached the game or post-exit hook")
        print("The launch console showed a Fatal wrapper error and kept the saved setting.", flush=True)
