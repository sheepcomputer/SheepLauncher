# SPDX-License-Identifier: GPL-3.0-only
"""Check Services URL defaults and disposable overrides in Sheep."""

from contextlib import contextmanager
import shlex
import time
import uuid

from ax import AXError

from ..java.instance_detect import guest_check
from . import open_page
from ..workspace import pointer_scale


PASTE_KEYS = ("PastebinType", "PastebinURL", "PastebinCustomAPIBase")
DEFAULT_URL = "https://api.mclo.gs"
CUSTOM_URL = "https://paste-fixture.invalid/api"


@contextmanager
def isolated_settings(ui, app, keys=PASTE_KEYS):
    token = "WoolServices" + uuid.uuid4().hex
    if "ResourceURLOverride" in keys and "ResourceURL" not in keys:
        keys = (*keys, "ResourceURL")
    key_pattern = "|".join(keys)
    commands = f"token={token}\nkeys='^({key_pattern})='\n" + r"""
        set -eu
        umask 077
        cd "$HOME/SheepQA/sheep"
        test -f ../.guest-only
        cfg=sheeplauncher.cfg
        backup=".$token"
        test -f "$cfg" && test ! -L "$cfg" || exit 1
        test "$(head -1 "$cfg")" = '[General]'
    """
    guest_check(ui, commands + r"""
        mkdir "$backup"
        sed -En "/$keys/p" "$cfg" > "$backup/saved"
    """)
    try:
        yield commands
    finally:
        if ui.process and ui.process.poll() is None:
            ui.stop(app, menu=False)
        guest_check(ui, commands + r"""
            test -f "$backup/saved" && test ! -L "$backup/saved" || exit 1
            sed -Ei '' "/$keys/d" "$cfg"
            sed -i '' "1r $backup/saved" "$cfg"
            sed -En "/$keys/p" "$cfg" | cmp -s - "$backup/saved"
            rm "$backup/saved"
            rm -f "$backup/fixture"
            rmdir "$backup"
        """)


def seed(ui, commands, lines):
    guest_check(ui, commands + f"""
        printf '%s' {shlex.quote(lines)} > "$backup/fixture"
        sed -Ei '' "/$keys/d" "$cfg"
        sed -i '' "1r $backup/fixture" "$cfg"
    """)


def open_services(ui, app):
    ui.launch(app)
    open_page(ui, app, "Services")
    return ui.ax(app)


def open_pastebin(ui, app):
    ax = open_services(ui, app)
    field = ax.get_by_id("PastebinCustomAPIBase", name="Base URL").wait_until_visible()
    return ax, field


def expect_saved_value(ui, commands, expected, *, key="PastebinCustomAPIBase"):
    deadline = time.monotonic() + 12
    while True:
        saved = guest_check(ui, commands + f"""
            sed -n 's/^{key}=//p' "$cfg"
        """)
        if saved == expected:
            return
        if time.monotonic() >= deadline:
            raise AssertionError("The saved Services value did not match the fixture.")
        time.sleep(.2)


def base_url(ui, app):
    with isolated_settings(ui, app) as commands:
        seed(ui, commands, "")
        ax, field = open_pastebin(ui, app)
        field.fill("file:///unusable")
        error = ax.within("preferences-status-dialog").get_by_name("Base URL must be an HTTP or HTTPS URL.")
        error.wait_until_visible()
        expect_saved_value(ui, commands, "")
        field.fill(CUSTOM_URL)
        expect_saved_value(ui, commands, CUSTOM_URL)
        ax.get_by_id("preferences-status-dialog").expect_absent()
        ui.stop(app, menu=False)
        _, field = open_pastebin(ui, app)
        field.run("value", value=CUSTOM_URL)


def base_default(ui, app):
    with isolated_settings(ui, app) as commands:
        seed(ui, commands, f"PastebinType=3\nPastebinCustomAPIBase={CUSTOM_URL}\n")
        ax, field = open_pastebin(ui, app)
        field.run("value", value=CUSTOM_URL)
        ax.get_by_id("paste-base-use-default", name="Use Default").click()
        expect_saved_value(ui, commands, "")
        ui.stop(app, menu=False)
        ax, field = open_pastebin(ui, app)
        field.run("value", value="")
        ax.get_by_id("paste-base-use-default").expect_disabled()
        # The default is presentation-only. Use in-memory OCR to verify it is visible.
        ui.wait(DEFAULT_URL)


def provider(ui, app):
    with isolated_settings(ui, app) as commands:
        old_settings = [
            f"PastebinType={provider}\nPastebinCustomAPIBase={CUSTOM_URL}\n"
            for provider in (0, 1, 2, "bad", 4)
        ]
        for values in (*old_settings, f"PastebinURL={CUSTOM_URL}\n"):
            seed(ui, commands, values)
            ax, field = open_pastebin(ui, app)
            field.run("value", value="")
            ax.get_by_name("Paste service type").expect_absent()
            expect_saved_value(ui, commands, "")
            expect_saved_value(ui, commands, "", key="PastebinType")
            ui.stop(app, menu=False)
        for provider in ("PastebinType=3\n", ""):
            seed(ui, commands, f"{provider}PastebinCustomAPIBase={CUSTOM_URL}\n")
            _, field = open_pastebin(ui, app)
            field.run("value", value=CUSTOM_URL)
            expect_saved_value(ui, commands, CUSTOM_URL)
            ui.stop(app, menu=False)


def saved_server_urls(ui, app):
    servers = (
        ("MetaURLOverride", "Metadata server URL"),
        ("ResourceURLOverride", "Assets server URL"),
        ("LegacyFMLLibsURLOverride", "Legacy FML libraries server URL"),
    )
    keys = ("ResourceURL", *(key for key, _ in servers))
    with isolated_settings(ui, app, keys) as commands:
        for assets in ("ResourceURL=file:///unusable\n",
                       "ResourceURLOverride=https://bad.invalid:65536\nResourceURL=https://old.invalid/\n"):
            seed(ui, commands, f"MetaURLOverride=invalid\n{assets}LegacyFMLLibsURLOverride=ftp://fixture.invalid/\n")
            ax = open_services(ui, app)
            for key, label in servers:
                ax.get_by_id(key, name=label).run("value", value="")
                ax.get_by_id(f"{key}/use-default").expect_disabled()
            ui.stop(app, menu=False)
            for key in keys:
                expect_saved_value(ui, commands, "", key=key)

        alias = "http://127.0.0.1:1/legacy-assets/"
        seed(ui, commands, f"ResourceURL={alias}\n")
        ax = open_services(ui, app)
        ax.get_by_id("ResourceURLOverride", name="Assets server URL").run("value", value=alias)
        ax.get_by_id("ResourceURLOverride/use-default", name="Use Default").click()
        expect_saved_value(ui, commands, "", key="ResourceURL")
        expect_saved_value(ui, commands, "", key="ResourceURLOverride")
        ui.stop(app, menu=False)
        ax = open_services(ui, app)
        ax.get_by_id("ResourceURLOverride", name="Assets server URL").run("value", value="")
        ax.get_by_id("ResourceURLOverride/use-default").expect_disabled()


def server_default(ui, app, key, label, default):
    override = "http://127.0.0.1:1/placeholder/"
    with isolated_settings(ui, app, (key,)) as commands:
        seed(ui, commands, f"{key}={override}\n")
        ax = open_services(ui, app)
        ax.get_by_id(key, name=label).run("value", value=override)
        ax.get_by_id(f"{key}/use-default", name="Use Default").click()
        expect_saved_value(ui, commands, "", key=key)
        ui.stop(app, menu=False)
        ax = open_services(ui, app)
        ax.get_by_id(key, name=label).run("value", value="")
        ax.get_by_id(f"{key}/use-default").expect_disabled()
        ui.wait(default)


def server_override(ui, app, key, label, url):
    with isolated_settings(ui, app, (key,)) as commands:
        seed(ui, commands, "")
        ax = open_services(ui, app)
        field = ax.get_by_id(key, name=label).wait_until_visible()
        field.fill("file:///unusable")
        ax.within("preferences-status-dialog").get_by_name(
            f"{label} must be an HTTP or HTTPS URL."
        ).wait_until_visible()
        expect_saved_value(ui, commands, "", key=key)
        field.fill(url)
        normalized = url.replace("http://fixture.invalid", "https://fixture.invalid") + "/"
        expect_saved_value(ui, commands, normalized, key=key)
        ax.get_by_id("preferences-status-dialog").expect_absent()
        ui.stop(app, menu=False)
        ax = open_services(ui, app)
        ax.get_by_id(key, name=label).run("value", value=normalized)
        ax.get_by_id(f"{key}/use-default", name="Use Default").wait_until_actionable()


PROXY_TYPES = {"Default": "Use system settings", "None": "None", "HTTP": "HTTP", "SOCKS5": "SOCKS5"}
PROXY_INPUTS = {"ProxyAddr": "Address", "ProxyPort": "Port", "ProxyUser": "Username", "ProxyPass": "Password"}


def proxy_controls(ui, app, kind):
    ui.launch(app)
    open_page(ui, app, "Proxy")
    ax = ui.ax(app)
    trigger = ax.get_by_id("ProxyType", name="Proxy type · " + PROXY_TYPES[kind]).wait_until_actionable()
    if not {"AXButton", "id", "AXPress"}.issubset(trigger.inspect()):
        raise AssertionError("Missing proxy type action")
    fields = {}
    for key, title in PROXY_INPUTS.items():
        field = ax.get_by_id(key, name=title).wait_until_visible()
        if not {"AXTextField", "id"}.issubset(field.inspect()):
            raise AssertionError(f"Missing proxy field {title}")
        if kind not in ("HTTP", "SOCKS5"):
            field.expect_disabled()
        if key == "ProxyPass":
            field.run("value", value="")
        fields[key] = field
    return ax, trigger, fields


def proxy_mode(ui, app, *, kind):
    previous = "SOCKS5" if kind == "None" else "None"
    aliases = ("ProxyHostName", "ProxyUsername", "ProxyPassword")
    with isolated_settings(ui, app, ("ProxyType", *PROXY_INPUTS, *aliases)) as commands:
        address, user, password = aliases if kind == "HTTP" else ("ProxyAddr", "ProxyUser", "ProxyPass")
        seed(ui, commands, f"ProxyType={previous}\n{address}=127.0.0.1\nProxyPort=1\n{user}=wool\n{password}=canopy\n")
        ax, trigger, _ = proxy_controls(ui, app, previous)
        trigger.click()
        for value, name in PROXY_TYPES.items():
            item = ax.get_by_id("ProxyType/" + value, name=name).wait_until_actionable()
            if not {"AXRadioButton", "id", "AXPress"}.issubset(item.inspect()):
                raise AssertionError("Proxy choices must expose a radio button action")
            if value == previous:
                item.expect_checked()
        if kind is None:
            ui.key("esc")
            ax.get_by_id("ProxyType-options").expect_absent()
            trigger.wait_until_actionable()
            kind = previous
        else:
            ax.get_by_id("ProxyType/" + kind).click()
            ax.get_by_id("ProxyType", name="Proxy type · " + PROXY_TYPES[kind]).wait_until_actionable()
        expect_saved_value(ui, commands, kind, key="ProxyType")
        ui.stop(app, menu=False)
        guest_check(ui, commands + r'''
            grep -Fxq ProxyAddr=127.0.0.1 "$cfg"
            grep -Fxq ProxyPort=1 "$cfg"
            grep -Fxq ProxyUser=wool "$cfg"
            grep -Fxq ProxyPass=canopy "$cfg"
            ! grep -Eq '^(ProxyHostName|ProxyUsername|ProxyPassword)=' "$cfg"
        ''')
        _, trigger, fields = proxy_controls(ui, app, kind)
        for key, value in (("ProxyAddr", "127.0.0.1"), ("ProxyPort", "1"), ("ProxyUser", "wool")):
            fields[key].run("value", value=value)
        trigger.click()
        ax.get_by_id("ProxyType/" + kind).expect_checked()
        ui.key("esc")


def proxy_edit(ui, app, *, key):
    with isolated_settings(ui, app, ("ProxyType", *PROXY_INPUTS)) as commands:
        seed(ui, commands, "ProxyType=HTTP\nProxyAddr=127.0.0.1\nProxyPort=1\nProxyUser=wool\nProxyPass=canopy\n")
        ax, _, fields = proxy_controls(ui, app, "HTTP")
        field = fields[key]
        if key == "ProxyPass":
            try:
                field.focus()
            except AXError as error:
                if error.reason != "unsupported":
                    raise
                x, y, w, h = field.frame()
                scale = pointer_scale(ui)
                ui.screen.mouseMove(round((x + w / 2) * scale), round((y + h / 2) * scale))
                ui.screen.mousePress(1)
                print("Password focus uses pointer input within AX bounds.", flush=True)
            ui.command_key("a")
            ui.type("wintermeadow")
            field.run("value", value="")
            guest_check(ui, commands + r'''
                for i in {1..60}; do
                    if grep -Fxq ProxyPass=wintermeadow "$cfg"; then exit 0; fi
                    sleep .2
                done
                exit 72
            ''')
            print("Synthetic password entered by keyboard. AX value is empty.", flush=True)
        else:
            if key in ("ProxyPort", "ProxyAddr"):
                bad, old, message = (
                    ("65536", "1", "Proxy port must be a whole number from 0 to 65535.")
                    if key == "ProxyPort" else ("", "127.0.0.1", "Enter an address for the proxy.")
                )
                field.fill(bad)
                ax.within("preferences-status-dialog").get_by_name(message).wait_until_visible()
                expect_saved_value(ui, commands, old, key=key)
            value = {"ProxyAddr": "localhost", "ProxyPort": "65535", "ProxyUser": "orchard"}[key]
            field.fill(value)
            expect_saved_value(ui, commands, value, key=key)
            ax.get_by_id("preferences-status-dialog").expect_absent()
        ui.stop(app, menu=False)
        _, _, fields = proxy_controls(ui, app, "HTTP")
        if key == "ProxyPass":
            guest_check(ui, commands + 'grep -Fxq ProxyPass=wintermeadow "$cfg"')
        else:
            fields[key].run("value", value=value)
            guest_check(ui, commands + 'grep -Fxq ProxyPass=canopy "$cfg"')
        if key == "ProxyAddr":
            fields[key].fill("::1")
            expect_saved_value(ui, commands, "::1", key=key)
            ui.stop(app, menu=False)
            _, _, fields = proxy_controls(ui, app, "HTTP")
            fields[key].run("value", value="::1")
        fields["ProxyPass"].run("value", value="")


def open_section(ui, app, section):
    ax = open_services(ui, app)
    ax.get_by_id("launcher-settings-search").fill(section)
    ax.get_by_id("preferences-navigation/Services", name="Services").click()
    return ax


def user_agent_default(ui, app):
    key = "UserAgentOverride"
    override = "WoolFixture/$LAUNCHER_VER"
    with isolated_settings(ui, app, (key,)) as commands:
        seed(ui, commands, "")
        ax = open_section(ui, app, "User Agent")
        field = ax.get_by_id(key, name="Custom user agent")
        field.run("value", value="")
        ui.wait("SheepLauncher/")
        field.fill(override)
        expect_saved_value(ui, commands, override, key=key)
        ui.stop(app, menu=False)
        ax = open_section(ui, app, "User Agent")
        field = ax.get_by_id(key, name="Custom user agent")
        field.run("value", value=override)
        field.fill("")
        expect_saved_value(ui, commands, "", key=key)
        ui.wait("SheepLauncher/")


def services_open(ui, app):
    ax = open_section(ui, app, "API Keys")
    for key, label in (
        ("MSAClientIDOverride", "Microsoft Authentication client ID"),
        ("ModrinthToken", "Modrinth token"),
        ("TechnicClientID", "Technic client ID"),
    ):
        ax.get_by_id(key, name=label).wait_until_visible()
    ui.wait("Optional", exact=True)
    if sum(text.strip() == "Optional" for text, _, _ in ui.words()) != 3:
        if sum(text.strip() == "Optional" for text, _, _ in ui.enlarged_words()) != 3:
            raise AssertionError("Expected three Optional API placeholders.")
    disabled = ax.get_by_id("FlameKeyOverride", name="CurseForge API key")
    disabled.wait_until_visible()
    disabled.expect_disabled()
    ui.wait("Not supported yet")
    ax.get_by_name("Modrinth authentication documentation").expect_absent()
    ui.stop(app, menu=False)
