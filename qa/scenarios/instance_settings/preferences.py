# SPDX-License-Identifier: GPL-3.0-only
"""Per-instance Minecraft preferences on disposable, signed-in guest fixtures."""

from contextlib import contextmanager
import json
import shlex
import struct

from ..accounts.instance_profile import select_instance
from ..instance_management.copy import fixture
from ..launcher_settings.playtime import check_saved_playtime, check_settings_absence, clean_playtime_settings
from ..launcher_settings.runtime_parity import global_fixture
from ..modpacks.archives import action, checked, single_pane
from .window_size import guest_check, wait_for_saved_settings


OVERRIDE = "Override launcher settings"
LOADERS = (
    ("neoforge", "NeoForge"),
    ("forge", "Forge"),
    ("liteloader", "LiteLoader"),
    ("fabric", "Fabric"),
    ("quilt", "Quilt"),
    ("babric", "Babric"),
    ("bta-babric", "BTA (Babric)"),
    ("legacy-fabric", "Legacy Fabric"),
    ("ornithe", "Ornithe"),
    ("rift", "Rift"),
)
LIBRARIES = ("GLFW", "OpenAL", "SDL")
CONSOLE = (
    ("ShowConsole", "Show the console when the game launches", False),
    ("ShowConsoleOnError", "Show the console when the game crashes", True),
    ("AutoCloseConsole", "Hide the console when the game quits", False),
)


@contextmanager
def _instance(ui, app, *, defaults=None):
    # Seed only the relevant guest defaults. The shared fixture restores those
    # keys and the workspace even when a control or persistence check fails.
    source = (global_fixture(ui, app, defaults) if defaults
              else fixture(ui, app, "instance_preferences", unique=True))
    with single_pane(ui, app), source as root:
        base = root + r"""
            cfg=WoolSource/instance.cfg
            test ! -L WoolSource && test -f "WoolSource/$tag" && test ! -L "WoolSource/$tag" || exit 1
            test -f "$cfg" && test ! -L "$cfg" || exit 1
        """
        guest_check(ui, base + r"""
            printf '%s\n' 'ConfigVersion=1.3' >> "$cfg"
        """, "Could not prepare the tagged instance preferences")
        try:
            yield base
        finally:
            if ui.process and ui.process.poll() is None:
                ui.stop(app, menu=False)
            guest_check(ui, base + r"""
                test ! -e WoolSource/.minecraft/logs/latest.log
                test ! -e WoolSource/minecraft/logs/latest.log
            """, "The preference fixture unexpectedly launched a game")


def _open(ui, app, section):
    ax = select_instance(ui, app)
    ax.get_by_id("sidebar-overview").click()
    if section:
        ax.get_by_id("editor-settings-search", name="Search instance settings").fill(section)
    action(ax, "editor-nav-Minecraft", "Minecraft").click()
    ax.get_by_id("editor-nav-Minecraft", name="Minecraft, selected").wait_until_visible()
    return ax


def _restart(ui, app, section):
    ui.stop(app, menu=False)
    return _open(ui, app, section)


def _saved(ui, base, *, absent=(), **values):
    # Compare complete encoded lines in the guest. Never return config data.
    checks = []
    for key, value in values.items():
        if isinstance(value, (list, dict, bool)):
            value = json.dumps(value, separators=(",", ":"), sort_keys=True, ensure_ascii=False)
        quote = any(char in value for char in ";=,#")
        value = value.replace("\\", "\\\\").replace('"', r'\"')
        if quote:
            value = '"' + value + '"'
        checks.append(f'grep -Fxq -- {shlex.quote(key + "=" + value)} "$cfg"')
    checks.extend(f'! grep -q "^{key}=" "$cfg"' for key in absent)
    wait_for_saved_settings(ui, base, " && ".join(checks))


def _switch(ax, key, label, state, *, enabled=True):
    item = ax.get_by_id(key, name=label).wait_until_visible()
    if enabled:
        item.wait_until_actionable()
    else:
        item.expect_disabled()
    expected = {"AXCheckBox", "id", "AXPress"} if enabled else {"AXCheckBox", "id"}
    if not expected.issubset(item.inspect()):
        raise AssertionError(f"Missing switch role or action for {key}")
    checked(item, state)
    return item


def _field(ax, key, label, value, *, enabled=True):
    field = ax.get_by_id(key, name=label).wait_until_visible()
    if not {"AXTextField", "id"}.issubset(field.inspect()):
        raise AssertionError(f"Missing text field role for {key}")
    if not enabled:
        field.expect_disabled()
    field.run("value", value=value)
    return field


def _refused(ui, ax, base, message):
    status = ax.get_by_id("settings-feedback", name=message).wait_until_visible()
    if not {"AXGroup", "id"}.issubset(status.inspect()):
        raise AssertionError("The rejected edit did not expose an identified notification")
    guest_check(ui, base + 'cmp -s "$cfg" WoolSource/before-edit',
                "A rejected edit changed the saved instance")
    action(ax, "instance-settings-dismiss", "Close").click()
    status.expect_absent()


def _loader_buttons(ax, selected, *, enabled):
    items = {}
    for index, (key, label) in enumerate(LOADERS):
        identifier = f"instance-loader-filter/{index}"
        item = ax.get_by_id(identifier, name=label).wait_until_visible()
        if enabled:
            item.wait_until_actionable()
            if not {"AXCheckBox", "id", "AXPress"}.issubset(item.inspect()):
                raise AssertionError(f"Missing filter action for {label}")
        else:
            item.expect_disabled()
            if not {"AXCheckBox", "id"}.issubset(item.inspect()):
                raise AssertionError(f"Missing inherited filter for {label}")
        checked(item, key in selected)
        items[key] = item
    return items


def loader_filters(ui, app):
    section = "Mod Download Filters"
    gate = "OverrideModDownloadLoaders"
    inferred = ["fabric", "quilt"]
    with _instance(ui, app) as base:
        # The local Quilt component also supports Fabric. No network queries
        # or loader installation are needed to compute the inherited filter.
        guest_check(ui, base + r"""
            printf '%s\n' '{"formatVersion":1,"components":[
                {"uid":"net.minecraft","version":"1.20.1","important":true},
                {"uid":"org.quiltmc.quilt-loader","version":"0.26.0"}
            ]}' > WoolSource/mmc-pack.json
            cp WoolSource/mmc-pack.json WoolSource/original.json
        """, "Could not prepare a synthetic Quilt profile")
        ax = _open(ui, app, section)
        override = _switch(ax, gate, OVERRIDE, False)
        _loader_buttons(ax, inferred, enabled=False)
        override.click()
        _saved(ui, base, OverrideModDownloadLoaders=True, ModDownloadLoaders=inferred)
        _switch(ax, gate, OVERRIDE, True)
        buttons = _loader_buttons(ax, inferred, enabled=True)
        selected = inferred.copy()
        for key in inferred:
            buttons[key].wait_until_actionable().click()
            selected.remove(key)
            _saved(ui, base, OverrideModDownloadLoaders=True, ModDownloadLoaders=selected)
        for key, _ in LOADERS:
            buttons[key].wait_until_actionable().click()
            buttons[key].expect_checked()
            selected.append(key)
            _saved(ui, base, OverrideModDownloadLoaders=True, ModDownloadLoaders=selected)

        ax = _restart(ui, app, section)
        override = _switch(ax, gate, OVERRIDE, True)
        buttons = _loader_buttons(ax, selected, enabled=True)
        for key, _ in LOADERS:
            buttons[key].wait_until_actionable().click()
            selected.remove(key)
            _saved(ui, base, OverrideModDownloadLoaders=True, ModDownloadLoaders=selected)
        _loader_buttons(ax, [], enabled=True)
        override.wait_until_actionable().click()
        _saved(ui, base, OverrideModDownloadLoaders=False, absent=("ModDownloadLoaders",))
        ax = _restart(ui, app, section)
        _switch(ax, gate, OVERRIDE, False)
        _loader_buttons(ax, inferred, enabled=False)
        guest_check(ui, base + "cmp -s WoolSource/mmc-pack.json WoolSource/original.json",
                    "Changing the filter changed the installed components")
    print("All ten loader IDs persisted independently. Disabling the override restored Quilt and Fabric.", flush=True)


def _channel(ax, current):
    key = "UseLatestMinecraftVersionType"
    trigger = action(ax, key, "Channel").wait_until_actionable()
    trigger.click()
    options = ax.within(key + "-options")
    choices = {}
    for value, label in (("release", "Releases"), ("any", "Include snapshots")):
        option = action(options, key + "/" + value, label, "AXRadioButton")
        checked(option, current == value)
        choices[value] = option
    return trigger, choices


def minecraft_updates(ui, app):
    section = "Minecraft Updates"
    gate = "UseLatestMinecraftVersion"
    label = "Update Minecraft on launch"
    with _instance(ui, app) as base:
        ax = _open(ui, app, section)
        enable = _switch(ax, gate, label, False)
        ax.get_by_id("UseLatestMinecraftVersionType", name="Channel").wait_until_visible().expect_disabled()
        enable.click()
        _saved(ui, base, UseLatestMinecraftVersion=True, UseLatestMinecraftVersionType="release")
        trigger, _ = _channel(ax, "release")
        trigger.click()
        ax.get_by_id("UseLatestMinecraftVersionType-options").expect_absent()
        _saved(ui, base, UseLatestMinecraftVersion=True, UseLatestMinecraftVersionType="release")
        _, choices = _channel(ax, "release")
        choices["any"].click()
        _saved(ui, base, UseLatestMinecraftVersion=True, UseLatestMinecraftVersionType="any")

        ax = _restart(ui, app, section)
        _switch(ax, gate, label, True)
        _, choices = _channel(ax, "any")
        choices["release"].click()
        _saved(ui, base, UseLatestMinecraftVersion=True, UseLatestMinecraftVersionType="release")
        ax = _restart(ui, app, section)
        enable = _switch(ax, gate, label, True)
        trigger, _ = _channel(ax, "release")
        trigger.click()
        enable.click()
        _saved(ui, base, UseLatestMinecraftVersion=False, UseLatestMinecraftVersionType="release")
        ax = _restart(ui, app, section)
        _switch(ax, gate, label, False)
        ax.get_by_id("UseLatestMinecraftVersionType", name="Channel").wait_until_visible().expect_disabled()
    print("Verified both update channels across restart, menu dismissal and the disabled update setting.", flush=True)


def _switch_group(ui, app, section, gate, fields):
    defaults = {key: str(initial).lower() for key, _, initial in fields}
    with _instance(ui, app, defaults=defaults) as base:
        ax = _open(ui, app, section)
        override = _switch(ax, gate, OVERRIDE, False)
        for key, label, initial in fields:
            _switch(ax, key, label, initial, enabled=False)
        override.click()
        expected = {gate: True, **{key: initial for key, _, initial in fields}}
        _saved(ui, base, **expected)
        _switch(ax, gate, OVERRIDE, True)
        for key, label, initial in fields:
            _switch(ax, key, label, initial).click()
            expected[key] = not initial
            _saved(ui, base, **expected)

        ax = _restart(ui, app, section)
        override = _switch(ax, gate, OVERRIDE, True)
        for key, label, initial in fields:
            _switch(ax, key, label, not initial)
        override.click()
        _saved(ui, base, absent=tuple(expected.keys() - {gate}), **{gate: False})
        ax = _restart(ui, app, section)
        _switch(ax, gate, OVERRIDE, False)
        for key, label, initial in fields:
            _switch(ax, key, label, initial, enabled=False)
    print(f"{section} overrides persisted independently and reverted to inherited values.", flush=True)


def console(ui, app):
    _switch_group(ui, app, "Console Window", "OverrideConsole", CONSOLE)


def playtime(ui, app):
    with _instance(ui, app) as base, clean_playtime_settings(ui, app, base):
        for _ in range(2):
            ax = _open(ui, app, None)
            check_settings_absence(ax, instance=True)
            ax.get_by_id("editor-nav-Overview").click()
            ax.get_by_id("overview-playtime", name="Time played 2min 3s").wait_until_visible()
            ui.stop(app, menu=False)
            check_saved_playtime(ui, base, "WoolSource/instance.cfg", 123)
    print("Verified that instance Game Time overrides are absent across restart.", flush=True)


def legacy(ui, app):
    _switch_group(ui, app, "Legacy Versions", "OverrideLegacySettings",
                  (("OnlineFixes", "Enable online fixes (experimental)", False),))


def _reopen_legacy_override(ui, app, base, section, aliases):
    ui.stop(app, menu=False)
    rules = ";".join(f"s/^{key}=/{alias}=/" for key, alias in aliases.items())
    checks = " && ".join(f'grep -q "^{alias}=" "$cfg"' for alias in aliases.values())
    guest_check(ui, base + f"""
        sed -i '' '{rules}' "$cfg"
        {checks}
    """, "Could not prepare the legacy Prism setting names")
    return _open(ui, app, section)


def window_override(ui, app):
    gate = "instance-window-override"
    label = "Override launcher game window settings"
    quit_label = "Quit the launcher when the game closes"
    defaults = {
        "MinecraftWinWidth": "710", "MinecraftWinHeight": "390", "LaunchMaximized": "false",
        "CloseAfterLaunch": "false", "QuitAfterGameStop": "false",
        "ShowConsole": "false",
    }
    window = {key: value for key, value in defaults.items() if key != "ShowConsole"}
    with _instance(ui, app, defaults=defaults) as base:
        ax = _open(ui, app, None)
        override = _switch(ax, gate, label, False)
        _switch(ax, "OverrideConsole", OVERRIDE, False)
        _switch(ax, "ShowConsole", CONSOLE[0][1], False, enabled=False)
        _switch(ax, "UseLatestMinecraftVersion", "Update Minecraft on launch", False)
        _switch(ax, "instance-global-data-packs", "Enable global data packs", False)
        _field(ax, "instance-window-width", "Window width (pixels)", "710", enabled=False)
        _field(ax, "instance-window-height", "Window height (pixels)", "390", enabled=False)
        _switch(ax, "QuitAfterGameStop", quit_label, False, enabled=False)
        override.click()
        _saved(ui, base, OverrideWindow=True, OverrideMiscellaneous=True, **window)
        _switch(ax, "ShowConsole", CONSOLE[0][1], False, enabled=False)
        _switch(ax, "QuitAfterGameStop", quit_label, False).click()
        _saved(ui, base, OverrideWindow=True, OverrideMiscellaneous=True, **{**window, "QuitAfterGameStop": True})
        ax = _restart(ui, app, None)
        override = _switch(ax, gate, label, True)
        _switch(ax, "QuitAfterGameStop", quit_label, True)
        _field(ax, "instance-window-width", "Window width (pixels)", "710")
        _field(ax, "instance-window-height", "Window height (pixels)", "390")
        aliases = {"MinecraftWinWidth": "MCWindowWidth", "MinecraftWinHeight": "MCWindowHeight",
                   "LaunchMaximized": "MCWindowMaximize"}
        ax = _reopen_legacy_override(ui, app, base, None, aliases)
        _field(ax, "instance-window-width", "Window width (pixels)", "710")
        _field(ax, "instance-window-height", "Window height (pixels)", "390")
        _switch(ax, gate, label, True).click()
        _saved(ui, base, OverrideWindow=False, OverrideMiscellaneous=False, absent=(*window, *aliases.values()))
        ax = _restart(ui, app, None)
        _switch(ax, gate, label, False)
        _switch(ax, "QuitAfterGameStop", quit_label, False, enabled=False)
    print("Verified both window override flags, inherited dimensions and the saved quit preference.", flush=True)


def commands(ui, app):
    section = "Custom Commands"
    fields = (
        ("PreLoadCommand", "instance-pre-load-command", "Pre-load command"),
        ("PreLaunchCommand", "instance-pre-launch-command", "Pre-launch command"),
        ("WrapperCommand", "instance-wrapper-command", "Wrapper command"),
        ("PostExitCommand", "instance-post-exit-command", "Post-exit command"),
    )
    defaults = {key: "" for key, _, _ in fields}
    defaults["PreLaunchCommand"] = "/usr/bin/true"
    defaults.update(OnlineFixes="false", UseNativeGLFW="false", Env="{}")
    with _instance(ui, app, defaults=defaults) as base:
        ax = _open(ui, app, section)
        override = _switch(ax, "OverrideCommands", OVERRIDE, False)
        _switch(ax, "OverrideLegacySettings", OVERRIDE, False)
        _switch(ax, "OnlineFixes", "Enable online fixes (experimental)", False, enabled=False)
        _switch(ax, "OverrideNativeWorkarounds", OVERRIDE, False)
        _switch(ax, "UseNativeGLFW", "Use system GLFW", False, enabled=False)
        _switch(ax, "OverrideEnv", OVERRIDE, False)
        ax.get_by_id("instance-environment-add", name="Add Variable").wait_until_visible().expect_disabled()
        ax.get_by_id("instance-command-variables").expect_absent()
        for key, identifier, label in fields:
            _field(ax, identifier, label, defaults[key], enabled=False)
        override.click()
        expected = {key: defaults[key] for key, _, _ in fields}
        _saved(ui, base, OverrideCommands=True, **expected)
        _switch(ax, "OverrideCommands", OVERRIDE, True)
        ax.get_by_id("instance-command-variables", name="Command variables").wait_until_visible()
        ax.get_by_id("instance-environment-add").expect_disabled()
        field = _field(ax, "instance-pre-launch-command", "Pre-launch command", defaults["PreLaunchCommand"])
        expected["PreLaunchCommand"] = "/usr/bin/true qa-pre-launch"
        field.fill(expected["PreLaunchCommand"])
        _saved(ui, base, OverrideCommands=True, **expected)
        ax = _restart(ui, app, section)
        override = _switch(ax, "OverrideCommands", OVERRIDE, True)
        for key, identifier, label in fields:
            _field(ax, identifier, label, expected[key])
        aliases = {"OverrideCommands": "OverrideLaunchCmd", "PreLoadCommand": "PreLoadCmd",
                   "PreLaunchCommand": "PreLaunchCmd", "PostExitCommand": "PostExitCmd"}
        ax = _reopen_legacy_override(ui, app, base, section, aliases)
        for key, identifier, label in fields:
            _field(ax, identifier, label, expected[key])
        _switch(ax, "OverrideCommands", OVERRIDE, True).click()
        _saved(ui, base, OverrideCommands=False, absent=(*expected, *aliases.values()))
        ax = _restart(ui, app, section)
        _switch(ax, "OverrideCommands", OVERRIDE, False)
        for key, identifier, label in fields:
            _field(ax, identifier, label, defaults[key], enabled=False)
    print("Verified the Minecraft tweaks groups, inherited commands and a saved pre-launch command.", flush=True)


def cancel(ui, app):
    with _instance(ui, app) as base:
        guest_check(ui, base + r"""
            printf '%s\n' OverrideWindow=true OverrideMiscellaneous=true MinecraftWinWidth=710 >> "$cfg"
        """, "Could not seed the disposable window settings")
        ax = _open(ui, app, None)
        _switch(ax, "instance-window-override", "Override launcher game window settings", True)
        width = _field(ax, "instance-window-width", "Window width (pixels)", "710")
        guest_check(ui, base + 'cp "$cfg" WoolSource/before-edit', "Could not snapshot the window settings")
        width.fill("0")
        ax.get_by_id(
            "settings-feedback", name="MinecraftWinWidth: Enter a whole number between 1 and 65536 pixels."
        ).wait_until_visible()
        # The editor's close shortcut opens a native confirmation. Canceling
        # keeps the draft in place. Discarding it must restore the saved value.
        ui.command_key("w")
        ax.get_by_role("AXButton", name="Keep Editing").click()
        width.run("value", value="0")
        ui.command_key("w")
        ax.get_by_role("AXButton", name="Discard Changes").click()
        width.expect_absent()
        guest_check(ui, base + 'cmp -s "$cfg" WoolSource/before-edit',
                    "Discarding an invalid draft changed the saved settings")
        ax = _restart(ui, app, None)
        _switch(ax, "instance-window-override", "Override launcher game window settings", True)
        _field(ax, "instance-window-width", "Window width (pixels)", "710")
        ax.get_by_id("settings-feedback").expect_absent()
    print("Kept and then discarded an invalid window draft using the native close confirmation.", flush=True)


def global_data_packs(ui, app):
    from ..launcher_settings.engine_preferences import _pick

    section = "Global Data Packs"
    gate = "instance-global-data-packs"
    label = "Enable global data packs"
    field_id = "instance-global-data-packs-path"
    field_label = "Data pack directory"
    browse_id = "pick-GlobalDataPacksPath"
    folder = "~/SheepQA/sheep/instances/WoolSource"
    with _instance(ui, app) as base:
        guest_check(ui, base + r"""
            mkdir -p WoolSource/.minecraft/{qa-manual,qa-browse/packs} WoolSource/qa-outside
        """, "Could not create the synthetic data pack folders")
        ax = _open(ui, app, section)
        enable = _switch(ax, gate, label, False)
        _field(ax, field_id, field_label, "", enabled=False)
        ax.get_by_id(browse_id, name="Browse…").wait_until_visible().expect_disabled()
        enable.click()
        _saved(ui, base, GlobalDataPacksEnabled=True, GlobalDataPacksPath="")
        _switch(ax, gate, label, True)
        path = _field(ax, field_id, field_label, "")
        path.fill("qa-manual")
        _saved(ui, base, GlobalDataPacksEnabled=True, GlobalDataPacksPath="qa-manual")
        ax = _restart(ui, app, section)
        _switch(ax, gate, label, True)
        path = _field(ax, field_id, field_label, "qa-manual")
        guest_check(ui, base + 'cp "$cfg" WoolSource/before-edit', "Could not snapshot the saved folder")
        path.fill("../qa-outside")
        _refused(ui, ax, base, "GlobalDataPacksPath: Use a relative data pack path inside the game directory.")
        path.fill("qa-manual")

        browse = action(ax, browse_id, "Browse…").wait_until_actionable()
        _pick(ui, ax, browse)
        browse.wait_until_actionable()
        path.run("value", value="qa-manual")
        guest_check(ui, base + 'cmp -s "$cfg" WoolSource/before-edit', "Cancel changed the data pack folder")
        _pick(ui, ax, browse, folder + "/qa-outside")
        _refused(ui, ax, base, "Choose a folder inside this instance’s game directory.")
        path.run("value", value="qa-manual")
        _pick(ui, ax, browse, folder + "/.minecraft/qa-browse/packs")
        path.run("value", value="qa-browse/packs")
        _saved(ui, base, GlobalDataPacksEnabled=True, GlobalDataPacksPath="qa-browse/packs")
        ax = _restart(ui, app, section)
        _field(ax, field_id, field_label, "qa-browse/packs")
        _switch(ax, gate, label, True).click()
        _saved(ui, base, GlobalDataPacksEnabled=False, absent=("GlobalDataPacksPath",))
        ax = _restart(ui, app, section)
        _switch(ax, gate, label, False)
        _field(ax, field_id, field_label, "", enabled=False)
        ax.get_by_id(browse_id).wait_until_visible().expect_disabled()
    print("Used guest keyboard navigation for the native folder sheet. "
          "Verified cancellation, containment and relative paths.", flush=True)


def _native_field(ax, library, value, *, enabled):
    field_id = f"instance-{library.lower()}-path"
    field = _field(ax, field_id, library + " path", value, enabled=enabled)
    browse = ax.get_by_id("pick-Custom" + library + "Path", name="Browse…").wait_until_visible()
    if enabled:
        action(ax, "pick-Custom" + library + "Path", "Browse…").wait_until_actionable()
    else:
        browse.expect_disabled()
    return field


def native_libraries(ui, app):
    section = "Native Libraries"
    gate = "OverrideNativeWorkarounds"
    defaults = {key: value for lib in LIBRARIES for key, value in (
        ("UseNative" + lib, "false"), ("Custom" + lib + "Path", ""),
    )}
    with _instance(ui, app, defaults=defaults) as base:
        ax = _open(ui, app, section)
        override = _switch(ax, gate, OVERRIDE, False)
        for library in LIBRARIES:
            _switch(ax, "UseNative" + library, "Use system " + library, False, enabled=False)
            _native_field(ax, library, "", enabled=False)
        override.click()
        expected = {gate: True, **defaults}
        _saved(ui, base, **expected)
        for library in LIBRARIES:
            key = "UseNative" + library
            label = "Use system " + library
            toggle = _switch(ax, key, label, False)
            _native_field(ax, library, "", enabled=False)
            toggle.click()
            expected[key] = True
            _saved(ui, base, **expected)
            _switch(ax, key, label, True)
            path = f"qa-{library.lower()}.dylib"
            _native_field(ax, library, "", enabled=True).fill(path)
            expected["Custom" + library + "Path"] = path
            _saved(ui, base, **expected)

        ax = _restart(ui, app, section)
        override = _switch(ax, gate, OVERRIDE, True)
        for library in LIBRARIES:
            key = "UseNative" + library
            label = "Use system " + library
            path = expected["Custom" + library + "Path"]
            toggle = _switch(ax, key, label, True)
            _native_field(ax, library, path, enabled=True)
            toggle.click()
            expected[key] = False
            _saved(ui, base, **expected)
            _switch(ax, key, label, False)
            _native_field(ax, library, path, enabled=False)
        override.click()
        _saved(ui, base, OverrideNativeWorkarounds=False, absent=defaults)
        ax = _restart(ui, app, section)
        _switch(ax, gate, OVERRIDE, False)
        for library in LIBRARIES:
            _native_field(ax, library, "", enabled=False)
    print("Verified separate GLFW, OpenAL and SDL controls, stored paths and inheritance.", flush=True)


def _edit_variable(ax, index, name):
    action(ax, f"instance-env-edit/{index}", "Edit").click()
    field = _field(ax, "instance-env-name", "Name", name)
    value = _field(ax, "instance-env-value", "Value", "")
    save = action(ax, f"instance-env-save/{index}", "Save Variable")
    return field, value, save


def prism_environment(ui, app):
    section = "Environment Variables"

    def string(value):
        encoded = value.encode("utf-16-be")
        return struct.pack(">I", len(encoded)) + encoded

    entries = {"QA_FIRST": "sheep 🐑", "QA_SECOND": "a=b;c"}
    stream = bytearray(struct.pack(">II", 8, len(entries)))
    for key, value in entries.items():
        stream.extend(string(key) + struct.pack(">I", 10) + string(value))
    encoded = "".join(f"\\x{byte:02x}" for byte in stream)
    with _instance(ui, app) as base:
        guest_check(ui, base + r'''
            sed -i '' '/^uuid=/d; /^ConfigVersion=/d; /^Env=/d; /^OverrideEnv=/d' "$cfg"
            printf '%s\n' ConfigVersion=1.2 OverrideEnv=true \
                uuid=b1f7dd661c6641db91b862ff337bd6e6 \
                'Env=@Variant(%%map%%)' >> "$cfg"
            cp "$cfg" WoolSource/before-edit
        '''.replace("%%map%%", encoded), "Could not prepare the tagged Prism settings map")
        ax = _open(ui, app, section)
        _switch(ax, "OverrideEnv", OVERRIDE, True)
        name, value, save = _edit_variable(ax, 0, "QA_FIRST")
        value.run("value", value="")
        name.fill("QA_RENAMED")
        guest_check(ui, base + 'cmp -s "$cfg" WoolSource/before-edit',
                    "Reading or drafting an edit rewrote the legacy settings")
        save.click()
        updated = {"QA_RENAMED": "sheep 🐑", "QA_SECOND": "a=b;c"}
        _saved(ui, base, OverrideEnv=True, ConfigVersion="1.3", Env=updated)
        ax = _restart(ui, app, section)
        _switch(ax, "OverrideEnv", OVERRIDE, True)
        for index, key in enumerate(sorted(updated)):
            _, value, save = _edit_variable(ax, index, key)
            value.run("value", value="")
            save.click()
        _saved(ui, base, OverrideEnv=True, ConfigVersion="1.3", Env=updated)
        guest_check(ui, base + '''! grep -Fq '@Variant(' "$cfg"''', "A binary map remained after saving")
    print("Verified legacy Prism variables, edit privacy and exact saved values after restart.", flush=True)


def environment(ui, app):
    section = "Environment Variables"
    inherited = {"QA_FIRST": "alpha", "QA_SECOND": "beta"}
    with _instance(ui, app, defaults={"Env": r'"{\"QA_FIRST\":\"alpha\",\"QA_SECOND\":\"beta\"}"'}) as base:
        ax = _open(ui, app, section)
        override = _switch(ax, "OverrideEnv", OVERRIDE, False)
        for index in range(2):
            ax.get_by_id(f"instance-env-edit/{index}", name="Edit").wait_until_visible().expect_disabled()
            ax.get_by_id(f"instance-env-remove/{index}", name="Remove").wait_until_visible().expect_disabled()
        override.click()
        _saved(ui, base, OverrideEnv=True, Env=inherited)
        _switch(ax, "OverrideEnv", OVERRIDE, True)
        guest_check(ui, base + 'cp "$cfg" WoolSource/before-edit', "Could not snapshot inherited variables")
        name, _, save = _edit_variable(ax, 1, "QA_SECOND")
        name.fill("QA_FIRST")
        save.click()
        _refused(ui, ax, base, "Each environment variable needs a unique name without '='.")
        name, _, save = _edit_variable(ax, 1, "QA_FIRST")
        name.fill("QA_THIRD")
        save.click()
        _saved(ui, base, OverrideEnv=True, Env={"QA_FIRST": "alpha", "QA_THIRD": "beta"})

        ax = _restart(ui, app, section)
        _switch(ax, "OverrideEnv", OVERRIDE, True)
        guest_check(ui, base + 'cp "$cfg" WoolSource/before-edit', "Could not snapshot the renamed variable")
        name, _, save = _edit_variable(ax, 1, "QA_THIRD")
        name.fill("QA=INVALID")
        save.click()
        _refused(ui, ax, base, "Each environment variable needs a unique name without '='.")
        name, value, save = _edit_variable(ax, 1, "QA=INVALID")
        name.fill("QA_THIRD")
        # The field accepts AX SetValue but never returns the environment value.
        value.run("fill", value="fixed value")
        value.run("value", value="")
        _saved(ui, base, OverrideEnv=True, Env={"QA_FIRST": "alpha", "QA_THIRD": "beta"})
        save.click()
        _saved(ui, base, OverrideEnv=True, Env={"QA_FIRST": "alpha", "QA_THIRD": "fixed value"})

        ax = _restart(ui, app, section)
        _switch(ax, "OverrideEnv", OVERRIDE, True)
        _, _, save = _edit_variable(ax, 1, "QA_THIRD")
        save.click()
        action(ax, "instance-env-remove/0", "Remove").click()
        ax.get_by_id("instance-env-remove/1").expect_absent()
        _saved(ui, base, OverrideEnv=True, Env={"QA_THIRD": "fixed value"})
        ax = _restart(ui, app, section)
        override = _switch(ax, "OverrideEnv", OVERRIDE, True)
        _, _, save = _edit_variable(ax, 0, "QA_THIRD")
        save.click()
        ax.get_by_id("instance-env-remove/1").expect_absent()
        override.click()
        _saved(ui, base, OverrideEnv=False, absent=("Env",))
        ax = _restart(ui, app, section)
        _switch(ax, "OverrideEnv", OVERRIDE, False)
        for index in range(2):
            ax.get_by_id(f"instance-env-edit/{index}", name="Edit").wait_until_visible().expect_disabled()
    print("Verified inherited variables, rejection of duplicate and invalid names, "
          "rename, private value edit and removal.", flush=True)


def cases(grouped_checks):
    groups = (
        (loader_filters, (
            ("loader_filter_override", "Override inferred Quilt and Fabric filters and restore inheritance"),
            ("loader_filter_select", "Save an empty, mixed and full loader selection"),
            *((f"loader_filter_{key.replace('-', '_')}", f"Toggle and reload the {label} filter")
              for key, label in LOADERS),
        )),
        (minecraft_updates, (
            ("minecraft_update_enable", "Enable and disable automatic Minecraft updates"),
            ("minecraft_update_release", "Persist the releases channel after canceling the menu"),
            ("minecraft_update_snapshot", "Allow snapshots and verify the chosen channel after restart"),
        )),
        (playtime, (
            ("playtime_override", "Check that instance settings omit the Game Time override across restart"),
            ("playtime_show", "Check that instance settings omit the playtime visibility switch"),
            ("playtime_record", "Check that instance settings omit the recording switch"),
            ("playtime_include_in_total", "Check that instance settings omit the total inclusion switch"),
        )),
        (console, (
            ("console_override", "Override and restore inherited console behavior"),
            ("console_open", "Persist automatic console opening on launch"),
            ("console_error", "Persist automatic console opening on error"),
            ("console_auto_close", "Persist automatic console closing on exit"),
        )),
        (window_override, (
            ("general_tab", "Check inherited general Minecraft settings and independent controls"),
            ("window_override", "Copy and clear the window and miscellaneous overrides"),
            ("quit_launcher", "Persist the quit-after-game preference without launching a game"),
        )),
        (commands, (
            ("tweaks_tab", "Check gated legacy, native, command and environment controls"),
            ("commands_override", "Copy and restore the four inherited custom command fields"),
            ("pre_launch", "Persist a pre-launch command without executing it"),
        )),
        (cancel, (("cancel", "Keep editing or discard an invalid draft and reopen the saved settings"),)),
        (global_data_packs, (
            ("global_data_packs_enable", "Enable and disable the global data pack directory"),
            ("global_data_packs_folder", "Reject a parent path and persist a relative directory"),
            ("global_data_packs_browse", "Cancel, refuse an outside folder and select a nested directory"),
        )),
        (legacy, (("legacy_online_fixes", "Toggle and reload experimental online fixes"),)),
        (native_libraries, (
            *((f"use_system_{lib.lower()}", f"Gate the {lib} path with its system library switch")
              for lib in LIBRARIES),
            *((f"{lib.lower()}_path", f"Persist and clear a custom {lib} path") for lib in LIBRARIES),
        )),
        (prism_environment, (
            ("environment_prism_import", "Read a Prism 1.2 settings map and save both private values intact on edit"),
        )),
        (environment, (
            ("environment_override", "Copy and restore a synthetic inherited environment"),
            ("environment_name", "Reject duplicate and invalid names, then persist a rename"),
            ("environment_value", "Commit a private value edit and verify the exact saved map"),
            ("environment_remove", "Remove one variable while preserving the other across restart"),
        )),
    )
    return tuple(
        case
        for workflow, entries in groups
        for case in grouped_checks(workflow, tuple(("instance_settings." + key, title) for key, title in entries))
    )
