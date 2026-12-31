# SPDX-License-Identifier: GPL-3.0-only
"""Check runtime preferences on the signed-in guest using synthetic values."""
from contextlib import contextmanager
import shlex

from . import open_page
from .network_settings import saved, stop
from ..instance_content.world_refresh import guest_check
from ..launching.stop import preserve_workspace
from ..modpacks.archives import checked

LEGACY = "Enable online fixes (experimental)"
NATIVES = ("GLFW", "OpenAL", "SDL")


@contextmanager
def global_fixture(ui, app, seeds, *, mirrored=False, playable=False):
    with preserve_workspace(ui, app, playable=playable) as root:
        keys = "^(" + "|".join(seeds) + ")="
        base = root + f"""
            cfg=../sheeplauncher.cfg
            keys={shlex.quote(keys)}
            test -f "WoolSource/$tag" && test ! -L "WoolSource/$tag" && test ! -L WoolSource || exit 1
            test -f "$cfg" && test ! -L "$cfg" || exit 1
            test "$(head -1 "$cfg")" = '[General]'
        """
        guest_check(ui, base + """
            set -C
            sed -En "/$keys/p" "$cfg" > WoolSource/runtime-original
        """, "Could not preserve the global preferences")
        if mirrored:
            local = base + f"""
                local_cfg="$HOME/Library/Application Support/SheepLauncher/workspace/library/launcher.cfg"
                local_keys={shlex.quote("^(" + "|".join((*seeds, "PrismSettingsMigrated")) + ")=")}
                test -f "$local_cfg" && test ! -L "$local_cfg" || exit 1
            """
            guest_check(ui, local + """
                set -C
                sed -En "/$local_keys/p" "$local_cfg" > WoolSource/runtime-local-original
            """, "Could not preserve the mirrored preferences")
        try:
            guest_check(ui, base + f"""
            printf '%s\\n' {" ".join(shlex.quote(f"{key}={value}") for key, value in seeds.items())} > WoolSource/runtime-seeds
            sed -E -i '' "/$keys/d" "$cfg"
            sed -i '' '1r WoolSource/runtime-seeds' "$cfg"
            """, "Could not prepare the synthetic global preferences")
            if mirrored:
                guest_check(ui, local + r"""
                    sed -E -i '' "/$local_keys/d" "$local_cfg"
                    cat WoolSource/runtime-seeds >> "$local_cfg"
                    printf '%s\n' PrismSettingsMigrated=true >> "$local_cfg"
                """, "Could not prepare the mirrored console preferences")
            yield base
        finally:
            stop(ui, app)
            guest_check(ui, base + r"""
                test -f WoolSource/runtime-original && test ! -L WoolSource/runtime-original || exit 1
                sed -E -i '' "/$keys/d" "$cfg"
                sed -i '' '1r WoolSource/runtime-original' "$cfg"
                sed -En "/$keys/p" "$cfg" | cmp -s - WoolSource/runtime-original
            """, "Could not restore the original global preferences")

            if mirrored:
                guest_check(ui, local + r"""
                    test -f WoolSource/runtime-local-original && test ! -L WoolSource/runtime-local-original || exit 1
                    sed -E -i '' "/$local_keys/d" "$local_cfg"
                    cat WoolSource/runtime-local-original >> "$local_cfg"
                    sed -En "/$local_keys/p" "$local_cfg" | cmp -s - WoolSource/runtime-local-original
                """, "Could not restore the mirrored console preferences")


def select_section(ui, ax, query):
    ax.get_by_id("launcher-settings-search").fill(query)
    ax.get_by_id("preferences-navigation/Minecraft", name="Minecraft").click()


def open_runtime(ui, app, query):
    ui.launch(app)
    ax = ui.ax(app)
    ax.get_by_id("instance/WoolSource").wait_until_visible(45)
    open_page(ui, app, "Minecraft")
    select_section(ui, ax, query)
    return ax


def set_switch(ax, key, label, current):
    toggle = ax.get_by_id("preferences-toggle/" + key, name=label).wait_until_actionable()
    if not {"AXCheckBox", "id", "AXPress"}.issubset(toggle.inspect()):
        raise AssertionError("Missing accessible switch for " + key)
    checked(toggle, current)
    toggle.click()
    checked(toggle, not current)


def legacy(ui, app):
    with global_fixture(ui, app, {"OnlineFixes": "false"}) as base:
        ax = open_runtime(ui, app, "Legacy Versions")
        set_switch(ax, "OnlineFixes", LEGACY, False)
        saved(ui, base, "OnlineFixes", "true")
        stop(ui, app)
        ax = open_runtime(ui, app, "Legacy Versions")
        set_switch(ax, "OnlineFixes", LEGACY, True)
        saved(ui, base, "OnlineFixes", "false")
        print("Legacy online fixes persisted on restart and could be switched off again.", flush=True)


def native(ui, app):
    seeds = {key: value for library in NATIVES for key, value in (
        (f"UseNative{library}", "false"), (f"Custom{library}Path", ""),
    )}
    with global_fixture(ui, app, seeds) as base:
        ax = open_runtime(ui, app, "Native Libraries")
        for library in NATIVES:
            field = ax.get_by_id(f"Custom{library}Path", name=f"{library} library path")
            field.expect_absent()
            set_switch(ax, f"UseNative{library}", f"Use the system installation of {library}", False)
            if not {"AXTextField", "id"}.issubset(field.wait_until_visible().inspect()):
                raise AssertionError("Missing native library path field for " + library)
            field.run("value", value="")
            path = f"/tmp/qa-{library.lower()}.dylib"
            field.fill(path)
            saved(ui, base, f"UseNative{library}", "true")
            saved(ui, base, f"Custom{library}Path", path)
        stop(ui, app)
        ax = open_runtime(ui, app, "Native Libraries")
        for library in NATIVES:
            field = ax.get_by_id(f"Custom{library}Path", name=f"{library} library path")
            path = f"/tmp/qa-{library.lower()}.dylib"
            field.run("value", value=path)
            set_switch(ax, f"UseNative{library}", f"Use the system installation of {library}", True)
            field.expect_absent()
            saved(ui, base, f"UseNative{library}", "false")
            saved(ui, base, f"Custom{library}Path", path)
        print("All three native library switches gated their path fields and saved across restart.", flush=True)


def env_disk(ui, base, *required, absent=()):
    predicates = [f'grep -Fq -- {shlex.quote(item)} "$snapshot"' for item in required]
    predicates.extend(f'! grep -Fq -- {shlex.quote(item)} "$snapshot"' for item in absent)
    expression = " && ".join(predicates)
    guest_check(ui, base + f"""
        snapshot=WoolSource/runtime-env
        for attempt in {{1..40}}; do
            sed -n '/^Env=/p' "$cfg" > "$snapshot"
            if {expression}; then exit 0; fi
            sleep .2
        done
        exit 83
    """, "The environment settings did not persist as expected")


def environment(ui, app):
    with global_fixture(ui, app, {"Env": "{}"}) as base:
        ax = open_runtime(ui, app, "Environment Variables")
        def add(name, value):
            ax.get_by_id("launcher-env-add").click()
            ax.get_by_id("launcher-env-name").fill(name)
            # The value is intentionally unavailable through AXValue.
            ax.get_by_id("launcher-env-value").run("fill", value=value)
            ax.get_by_id("launcher-env-save-new", name="Save Variable").click()

        empty = ax.get_by_id("launcher-env-edit-empty", name="Edit")
        empty.click()
        empty.expect_absent()
        ax.get_by_id("launcher-env-name").fill("QA_DISCARDED")
        ax.get_by_id("launcher-env-remove-new", name="Remove").click()
        env_disk(ui, base, "Env={}", absent=("QA_DISCARDED",))
        empty.wait_until_actionable()

        add("QA_ALPHA", "qa-original")
        env_disk(ui, base, "QA_ALPHA", "qa-original")
        empty.expect_absent()
        add("QA_BETA", "qa-other")
        env_disk(ui, base, "QA_BETA", "qa-other")
        ax.get_by_id("launcher-env-edit-0", name="Edit").click()
        active_save = ax.get_by_id("launcher-env-save-0", name="Save Variable")
        active_save.wait_until_actionable()
        ax.get_by_id("launcher-env-remove-0", name="Remove").wait_until_actionable()
        ax.get_by_id("launcher-env-edit-hint").expect_absent()
        ax.get_by_id("launcher-env-edit-0").expect_absent()
        for action in ("add", "clear", "edit-1", "remove-1"):
            ax.get_by_id(f"launcher-env-{action}").expect_disabled()
        ax.get_by_id("launcher-env-name").fill("QA_BETA")
        ui.key("enter")
        duplicate = ax.get_by_id("preferences-status", name="An environment variable named QA_BETA already exists.")
        duplicate.wait_until_visible()
        env_disk(ui, base, "QA_ALPHA", "qa-original", "QA_BETA", "qa-other")
        ax.get_by_id("launcher-env-name").fill("QA_RENAMED")
        ax.get_by_id("launcher-env-value").run("fill", value="qa-updated")
        active_save.click()
        env_disk(ui, base, "QA_RENAMED", "qa-updated", absent=("QA_ALPHA", "qa-original"))
        active_save.expect_absent()
        duplicate.expect_absent()
        stop(ui, app)
        ax = open_runtime(ui, app, "Environment Variables")
        ax.get_by_id("launcher-env-edit-1", name="Edit").click()
        ax.get_by_id("launcher-env-name").run("value", value="QA_RENAMED")
        ax.get_by_id("launcher-env-name").fill("QA_CANCELED")
        ui.key("esc")
        env_disk(ui, base, "QA_RENAMED", "qa-updated", absent=("QA_CANCELED",))
        ax.get_by_id("launcher-env-remove-0", name="Remove").click()
        env_disk(ui, base, "QA_RENAMED", "qa-updated", absent=("QA_BETA", "qa-other"))
        ax.get_by_id("launcher-env-add").click()
        ax.get_by_id("launcher-env-name").fill("QA_TRASH")
        ax.get_by_id("launcher-env-value").run("fill", value="qa-discard")
        ui.key("enter")
        env_disk(ui, base, "QA_TRASH", "qa-discard")
        ax.get_by_id("launcher-env-edit-1", name="Edit").click()
        ax.get_by_id("launcher-env-name").fill("QA_UNSAVED")
        ax.get_by_id("launcher-env-remove-1", name="Remove").click()
        ax.get_by_id("launcher-env-save-1").expect_absent()
        env_disk(ui, base, "QA_RENAMED", "qa-updated", absent=("QA_TRASH", "QA_UNSAVED", "qa-discard"))
        ax.get_by_id("launcher-env-clear").click()
        ax.get_by_id("launcher-env-clear-cancel").click()
        env_disk(ui, base, "QA_RENAMED", "qa-updated")
        ax.get_by_id("launcher-env-clear").click()
        ax.get_by_id("launcher-env-clear-confirm").click()
        env_disk(ui, base, "Env={}", absent=("QA_RENAMED", "qa-updated"))
        ax.get_by_id("launcher-env-clear").expect_disabled()
        print("Global environment add, rename, value edit, remove, clear cancel and confirmed clear persisted.", flush=True)


def instance_environment(ui, app):
    with preserve_workspace(ui, app, playable=False) as root:
        base = root + r'''
            cfg=WoolSource/instance.cfg
            test -f "WoolSource/$tag" && test ! -L "WoolSource/$tag" && test -f "$cfg" && test ! -L "$cfg" || exit 1
        '''
        guest_check(ui, base + r'''
            sed -i '' '/^OverrideEnv=/d; /^Env=/d; /^ConfigVersion=/d' "$cfg"
            printf '%s\n' 'ConfigVersion=1.3' 'OverrideEnv=true' 'Env={}' >> "$cfg"
        ''', "Could not prepare a synthetic empty instance environment")

        def open_editor():
            ui.launch(app)
            ax = ui.ax(app)
            ax.get_by_id("instance/WoolSource").click(45)
            ax.get_by_id("sidebar-overview").click()
            ax.get_by_id("editor-settings-search").fill("environment variables")
            ax.get_by_id("editor-nav-Minecraft").click()
            ax.get_by_id("instance-environment-add").wait_until_actionable()
            return ax

        ax = open_editor()
        ax.get_by_id("instance-env-edit-empty", name="Edit").wait_until_actionable()
        ax.get_by_id("instance-environment-add").click()
        ax.get_by_id("instance-env-edit-empty").expect_absent()
        ax.get_by_id("instance-env-name").fill("QA_INSTANCE")
        ax.get_by_id("instance-env-value").run("fill", value="qa-instance-value")
        env_disk(ui, base, "Env={}", absent=("QA_INSTANCE",))
        ui.key("enter")
        env_disk(ui, base, "QA_INSTANCE", "qa-instance-value")
        ax.get_by_id("instance-env-edit/0", name="Edit").click()
        ax.get_by_id("instance-env-name").fill("QA_RENAMED")
        ax.get_by_id("instance-env-value").run("fill", value="qa-updated-value")
        ax.get_by_id("instance-env-remove/0", name="Remove").wait_until_actionable()
        ax.get_by_id("instance-env-save/0", name="Save Variable").click()
        env_disk(ui, base, "QA_RENAMED", "qa-updated-value", absent=("QA_INSTANCE", "qa-instance-value"))
        stop(ui, app)
        ax = open_editor()
        ax.get_by_id("instance-env-edit/0", name="Edit").click()
        ax.get_by_id("instance-env-name").run("value", value="QA_RENAMED")
        ui.key("enter")
        ax.get_by_id("instance-environment-add").click()
        ax.get_by_id("instance-env-name").fill("QA_TRASH")
        ax.get_by_id("instance-env-value").run("fill", value="qa-discard")
        ax.get_by_id("instance-env-remove/1", name="Remove").click()
        ax.get_by_id("instance-env-save/1").expect_absent()
        ax.get_by_id("save-settings").expect_absent()
        env_disk(ui, base, "QA_RENAMED", "qa-updated-value", absent=("QA_TRASH", "qa-discard"))
        ax.get_by_id("instance-env-remove/0", name="Remove").click()
        env_disk(ui, base, "Env={}", absent=("QA_RENAMED",))
        ax.get_by_id("instance-env-edit-empty", name="Edit").wait_until_actionable()
        stop(ui, app)
        ax = open_editor()
        ax.get_by_id("instance-env-edit-empty", name="Edit").wait_until_actionable()
        env_disk(ui, base, "Env={}", absent=("QA_INSTANCE", "QA_RENAMED", "QA_TRASH"))
        print("Environment rows autosaved after editing and removal persisted after restart.", flush=True)


def console_switches(ui, app):
    switches = (
        ("ShowConsole", "Show the console when the game launches", False),
        ("ShowConsoleOnError", "Show the console when the game crashes", True),
        ("AutoCloseConsole", "Hide the console when the game quits", False),
    )
    with global_fixture(ui, app, {key: str(default).lower() for key, _, default in switches}, mirrored=True) as base:
        ax = open_runtime(ui, app, "Console Window")
        for key, label, default in switches:
            set_switch(ax, key, label, default)
            saved(ui, base, key, str(not default).lower())
        stop(ui, app)
        ax = open_runtime(ui, app, "Console Window")
        for key, label, default in switches:
            set_switch(ax, key, label, not default)
            saved(ui, base, key, str(default).lower())
        print("All three global console switches persisted and reloaded.", flush=True)


def resource_management(ui, app):
    """Check the global policy editor without using playback as a persistence proxy."""
    from ax import AXError
    from ..instance_management.creation_flow import identified

    switches = (
        ("MuteBackgroundInstances", "Mute background instances", True),
        ("ResourceManagement", "Manage Minecraft resources", True),
    )
    limits = (
        ("ActiveInstanceFPS", "Active instance FPS", 0, 0, 120),
        ("InactiveInstanceFPS", "Inactive visible instance FPS", 1, 30, 24),
        ("HiddenInstanceFPS", "Hidden instance FPS", 1, 5, 3),
    )
    seeds = {key: str(initial).lower() for key, _, initial in switches}
    seeds.update({key: str(initial) for key, _, _, initial, _ in limits})
    seeds["SuspendBackgroundRendering"] = "true"
    with global_fixture(ui, app, seeds) as base:
        ax = open_runtime(ui, app, "Resource Management")

        def verify_limit(field, key, expected):
            try:
                saved(ui, base, key, expected)
            except AssertionError as failure:
                def probe(control, method, **params):
                    try:
                        control.run(method, 0, **params)
                        return "yes"
                    except AXError as error:
                        return error.reason

                def persisted_limit():
                    return ui.shell(base + f'''
                        value=$(sed -n 's/^{key}=//p' "$cfg")
                        case "$value" in
                            0|1|3|5|24|30|120|1000|1001) echo "$value";;
                            "") echo absent;;
                            *) echo unexpected;;
                        esac
                    ''')

                before = persisted_limit()
                shown = probe(field, "value", value=str(expected))
                status = probe(ax.get_by_id("preferences-status"), "visible")
                stop(ui, app)
                raise AssertionError(f"{failure} Field matched={shown}, alert={status}, "
                                     f"disk before quit={before}, after quit={persisted_limit()}") from failure

        ax.get_by_id("preferences-toggle/SuspendBackgroundRendering").expect_absent()
        ax.get_by_role("AXCheckBox", "Suspend background rendering (experimental)").expect_absent()
        for key in ("resource-management", "active-instance-fps"):
            ax.get_by_id(f"settings-section-info/{key}").run("visible", role="AXImage")
        for key, label, minimum, initial, target in limits:
            field = identified(ax.get_by_id(key, name=label), "AXTextField")
            field.run("value", value=str(initial))
            field.fill("1001")
            ax.within("preferences-status-dialog").get_by_id(
                "preferences-status", name=f"Enter a whole number between {minimum} and 1000 FPS."
            ).wait_until_visible()
            verify_limit(field, key, initial)
            field.fill(str(minimum))
            ax.get_by_id("preferences-status-dialog").expect_absent()
            verify_limit(field, key, minimum)
            ax.get_by_id(f"{key}/Decrease", name=f"Decrease {label}").expect_disabled()
            field.fill("1000")
            verify_limit(field, key, 1000)
            ax.get_by_id(f"{key}/Increase", name=f"Increase {label}").expect_disabled()
            field.fill(str(target))
            verify_limit(field, key, target)
        master = ax.get_by_id("preferences-toggle/ResourceManagement")
        active = ax.get_by_id("ActiveInstanceFPS", name="Active instance FPS")
        active.fill("1001")
        master.click()
        active.expect_disabled()
        active.run("value", value="120")
        saved(ui, base, "ActiveInstanceFPS", "120")
        ax.get_by_id("preferences-status-dialog").expect_absent()
        master.click()
        master.expect_checked()
        active.run("value", value="120")
        for key, label, initial in switches:
            toggle = identified(ax.get_by_id(f"preferences-toggle/{key}", name=label), "AXCheckBox", press=True)
            checked(toggle, initial)
            toggle.click()
            checked(toggle, not initial)
            saved(ui, base, key, str(not initial).lower())
        stop(ui, app)
        ax = open_runtime(ui, app, "Resource Management")
        ax.get_by_id("preferences-toggle/SuspendBackgroundRendering").expect_absent()
        ax.get_by_role("AXCheckBox", "Suspend background rendering (experimental)").expect_absent()
        for key, label, initial in reversed(switches):
            checked(ax.get_by_id(f"preferences-toggle/{key}", name=label), not initial)
        ax.get_by_id("preferences-toggle/MuteBackgroundInstances").expect_disabled()
        ax.get_by_id("settings-section-info/active-instance-fps").run("visible", role="AXImage")
        for key, label, _, _, target in limits:
            field = ax.get_by_id(key, name=label)
            field.expect_disabled()
            field.run("value", value=str(target))
            for direction in ("Decrease", "Increase"):
                ax.get_by_id(f"{key}/{direction}").expect_disabled()
            saved(ui, base, key, str(target))
        stop(ui, app)
        guest_check(ui, base + r"""
            sed -i '' -e 's/^ResourceManagement=false$/ResourceManagement=TrUe/' \
                -e 's/^MuteBackgroundInstances=false$/MuteBackgroundInstances=False/' "$cfg"
            grep -Fxq ResourceManagement=TrUe "$cfg"
            grep -Fxq MuteBackgroundInstances=False "$cfg"
        """, "Could not seed mixed-case resource switches")
        ax = open_runtime(ui, app, "Resource Management")
        for key, label, _ in switches:
            checked(ax.get_by_id(f"preferences-toggle/{key}", name=label), key == "ResourceManagement")
        ax.get_by_id("preferences-toggle/MuteBackgroundInstances").wait_until_actionable()
        for key, label, _, _, target in limits:
            ax.get_by_id(key, name=label).run("value", value=str(target))
            for direction in ("Decrease", "Increase"):
                ax.get_by_id(f"{key}/{direction}").wait_until_actionable()
        print("Resource switches, mixed-case values and frame limits persisted across restart.", flush=True)
