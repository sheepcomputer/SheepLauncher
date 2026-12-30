# SPDX-License-Identifier: GPL-3.0-only
"""Vary one copy setting at a time and inspect the committed files."""
import subprocess
from functools import partial
from .copy import destination, fixture, open_copy

CONTENT = {
    "playtime": ("keepPlaytime", ()),
    "mods": ("copyMods", ("mods/check", "config/check", "coremods/check")),
    "resource_packs": ("copyResourcePacks", ("resourcepacks/check", "texturepacks/check")),
    "shader_packs": ("copyShaderPacks", ("shaderpacks/check",)),
    "options_file": ("copyGameOptions", ("options.txt",)),
    "servers": ("copyServers", ("servers.dat", "servers.dat_old", "server-resource-packs/check")),
    "worlds": ("copySaves", ("saves/Example/check",)),
    "screenshots": ("copyScreenshots", ("screenshots/check",)),
}
LINKS = {
    "link": "Share a directory when recursive linking and save protection are off",
    "link_recursive": "Link individual files, including the disposable save",
    "exclude_save_links": "Keep saves independent while sharing other files",
}


def cases(scenario):
    for option in (*CONTENT, *LINKS):
        yield scenario("instance_management.copy_" + option,
                       LINKS.get(option, f"Omit only {option} and verify the remaining copy"),
                       partial(exercise, option=option), manages_app=True)


def exercise(ui, app, option):
    with fixture(ui, app, "options", unique=True) as root:
        name = destination(root)
        if option == "link":
            ui.shell(root + r"""
                test -f "WoolSource/$tag" && test ! -L WoolSource || exit 60
                mkdir WoolSource/exports WoolSource/patches WoolSource/libraries WoolSource/.minecraft/empty WoolSource/.minecraft/bin
                printf stale > WoolSource/.minecraft/bin/minecraft.jar
                printf shared > WoolSource/.minecraft/bin/other
                printf original > WoolSource/exports/old.zip
                printf '{}' > WoolSource/patches/qa.json
            """)
        ax = open_copy(ui, app, name)
        if option in CONTENT:
            toggle = ax.get_by_id("copy-content/" + CONTENT[option][0])
            toggle.expect_checked()
            toggle.click()
        else:
            links = ax.get_by_id("copy-symbolic-links")
            links.click()
            links.expect_checked()
            protect = ax.get_by_id("copy-protect-saves")
            recursive = ax.get_by_id("copy-recursive")
            protect.expect_checked()
            recursive.expect_checked()
            if option != "exclude_save_links":
                protect.click()
                recursive.wait_until_actionable()
                if option == "link_recursive":
                    recursive.click()
                    recursive.expect_checked()
        ui.key("enter")
        ax.get_by_id("instance/" + name).wait_until_visible(25)
        ui.stop(app, menu=False)
        verify(ui, root, option)


def verify(ui, root, option):
    checks = [r'''
        test -f "wooltwin/$tag"
        src=WoolSource/.minecraft
        dst=wooltwin/.minecraft
        grep -qx name=wooltwin wooltwin/instance.cfg
        grep -qx name=WoolSource WoolSource/instance.cfg
        grep -qx totalTimePlayed=123 WoolSource/instance.cfg
        [[ ! wooltwin/instance.cfg -ef WoolSource/instance.cfg ]] || exit 54
        test -f wooltwin/mmc-pack.json
        test ! -L "$dst" && test ! -e "$src/allowed_symlinks.txt" || exit 57
        [[ ! wooltwin/mmc-pack.json -ef WoolSource/mmc-pack.json ]] || exit 54
    ''']
    if option == "playtime":
        checks.append("if grep -Eq '^totalTimePlayed=[1-9]' wooltwin/instance.cfg; then exit 51; fi")
    else:
        checks.append("grep -qx totalTimePlayed=123 wooltwin/instance.cfg")
    if option in LINKS:
        checks.append(r'''
            allowed="$dst/allowed_symlinks.txt"
            [[ -f "$allowed" && ! -L "$allowed" ]] || exit 58
            printf '%s\n' "$PWD/$src" | cmp -s - "$allowed" || exit 58
            [[ $(sed -n '/^linkedInstances=/p' wooltwin/instance.cfg) == 'linkedInstances=[\"WoolSource\"]' ]] || exit 59
            if grep -q '^linkedInstances=' WoolSource/instance.cfg; then exit 59; fi
        ''')
    for kind, (_, paths) in CONTENT.items():
        for path in paths:
            checks.append(f'a="$src/{path}"; b="$dst/{path}"; test "$(cat "$a")" = original')
            if kind == option:
                checks.append('[[ ! -e "$b" && ! -L "$b" ]] || exit 52')
                continue
            checks.append('cmp -s "$a" "$b" || exit 53')
            if option not in LINKS or (kind == "worlds" and option == "exclude_save_links"):
                checks.append('[[ ! -L "$b" && ! "$a" -ef "$b" ]] || exit 54')
            elif option == "link":
                checks.append('[[ "$a" -ef "$b" ]] || exit 55')
            else:
                checks.append('[[ -L "$b" && "$a" -ef "$b" ]] || exit 56')
    if option == "link":
        checks.append(r"""
            [[ -L "$dst/mods" && ! -L "$dst/empty" ]] || exit 57
            [[ ! -L "$dst/bin" && ! -L "$dst/bin/minecraft.jar" && -L "$dst/bin/other" ]] || exit 60
            [[ ! "$dst/bin/minecraft.jar" -ef "$src/bin/minecraft.jar" ]] || exit 60
            [[ "$dst/bin/other" -ef "$src/bin/other" ]] || exit 60
            cmp -s "$dst/bin/minecraft.jar" "$src/bin/minecraft.jar" || exit 60
            for dir in exports patches libraries; do
                [[ ! -L "wooltwin/$dir" ]] || exit 60
            done
            for file in exports/old.zip patches/qa.json; do
                [[ -L "wooltwin/$file" && "wooltwin/$file" -ef "WoolSource/$file" ]] || exit 60
            done
            unlink wooltwin/exports/old.zip
            set -C
            printf new > wooltwin/exports/new.zip
            [[ ! -e WoolSource/exports/new.zip && ! -L WoolSource/exports/new.zip ]] || exit 61
            [[ ! -e wooltwin/exports/old.zip && ! -L wooltwin/exports/old.zip ]] || exit 61
            [[ "$(cat WoolSource/exports/old.zip)" == original && "$(cat wooltwin/exports/new.zip)" == new ]] || exit 61
            [[ "$(find WoolSource/exports -mindepth 1 | wc -l)" -eq 1 ]] || exit 61
        """)
    if option == "exclude_save_links":
        checks.append('echo changed > "$dst/saves/Example/check"; grep -qx original "$src/saves/Example/check"')
    try:
        ui.shell(root + "\n".join(checks).replace("wooltwin", destination(root)))
    except subprocess.CalledProcessError as error:
        reason = {51: "playtime", 52: "excluded file", 53: "included file", 54: "independence",
                  55: "sharing", 56: "recursive symlink", 57: "directory link",
                  58: "symbolic link allowlist", 59: "linked instance IDs",
                  60: "shallow folder ownership", 61: "source export preservation"}
        raise AssertionError(f"Copy {option} mismatch in {reason.get(error.returncode, 'metadata or source')}") from None
