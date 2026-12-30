# SPDX-License-Identifier: GPL-3.0-only
"""Exercise both theme ZIP pickers with disposable Sheep packs."""
from contextlib import contextmanager
import hashlib
import uuid
import zipfile

from .appearance_packs import field, gallery, guest, packs
from .theme_controls import press
from ..modpacks.archives import native
from ..zip_fixtures import encoded_zip


def contents(icons):
    if icons:
        return {
            "sheep-icons.json": b'{"name":"Wool Zip Icons","directories":["scalable"],"inherits":["workspace"]}',
            "scalable/java.svg": (b'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16">'
                                  b'<rect width="16" height="16" fill="#22ce99"/></svg>'),
        }
    return {"theme.json": (b'{"format":"sheep-theme-v1","name":"Wool Zip Night",'
                           b'"colors":{"Window":"#2b103c","Base":"#2b103c"}}')}


@contextmanager
def sample(ui, app, base, icons):
    token = "WoolZip" + uuid.uuid4().hex[:10]
    directory = "iconthemes" if icons else "themes"
    key = "IconTheme" if icons else "DarkTheme"
    files = contents(icons)
    files["fixture-id"] = token.encode("ascii")
    method = zipfile.ZIP_LZMA if icons else zipfile.ZIP_BZIP2
    packed = encoded_zip((token + "/" + path, payload, method) for path, payload in files.items())
    root = base + f"""
        folder={directory}/{token}
        source=/tmp/{token}
        test ! -L "$folder" && test ! -L "$source" || exit 71
    """
    check = root + f'grep -qx "{key}={token}" "$localcfg" || exit 72\n'
    for path, payload in files.items():
        digest = hashlib.sha256(payload).hexdigest()
        check += f'test ! -L "$folder/{path}" && test "$(shasum -a 256 "$folder/{path}" | cut -d" " -f1)" = {digest} || exit 73\n'
    previous = getattr(ui, "qa_fixture_blocked", False)
    ui.qa_fixture_blocked = True
    guest(ui, root + f"""
        test ! -e "$folder" || exit 74
        mkdir -m 700 "$source"
        touch "$source/$tag"
        printf %s "{packed}" | /usr/bin/base64 -D > "$source/input.zip"
    """)
    try:
        yield token, check
    finally:
        if ui.process and ui.process.poll() is None:
            ui.stop(app, menu=False)
        guest(ui, root + f"""
            test -f "$source/$tag" && test ! -L "$source/$tag" || exit 75
            if test -e "$folder"; then
                test -d "$folder" && test -f "$folder/fixture-id" && test ! -L "$folder/fixture-id" || exit 76
                test "$(cat "$folder/fixture-id")" = "{token}" || exit 77
                rm -rf -- "$folder"
            fi
            rm -- "$source/input.zip" "$source/$tag"
            rmdir "$source"
        """)
        ui.qa_fixture_blocked = previous


def select_zip(ui, ax, path, icons):
    if icons:
        press(ax.within("launcher-settings-page"), "icon-theme-more", "More")
        item = ax.within("icon-theme-menu").get_by_id("icon-theme-menu/import", name="Import Theme…")
        if not {"AXMenuItem", "id", "AXPress"}.issubset(item.wait_until_actionable().inspect()):
            raise AssertionError("Missing accessible icon theme import action")
        item.click()
    else:
        field(ax, "launcher-settings-search", "Search launcher settings").fill("Import Theme")
        ui.click("Appearance", leftmost=True, exact=True)
        press(ax, "import-theme", "Import Theme…")
    chooser = ax.get_by_role("AXButton", name="Open")
    native(ui, path, chooser=chooser)
    chooser.expect_absent()


def exercise(ui, app):
    with packs(ui, app) as base:
        for icons in (False, True):
            name = "Wool Zip Icons" if icons else "Wool Zip Night"
            scope = "icon-theme-options" if icons else "dark-theme-options"
            prefix = "icon-theme/" if icons else "theme-card/"
            with sample(ui, app, base, icons) as (token, check):
                ax, _ = gallery(ui, app, icons)
                select_zip(ui, ax, f"/tmp/{token}/input.zip", icons)
                if not icons:
                    field(ax, "launcher-settings-search", "Search launcher settings").fill("Dark Mode")
                    ui.click("Appearance", leftmost=True, exact=True)
                for restart in (False, True):
                    if restart:
                        ax, _ = gallery(ui, app, icons)
                    card = ax.within(scope).get_by_id(prefix + token, name=name).wait_until_actionable(30)
                    if not {"AXStaticText", "id", "AXPress"}.issubset(card.inspect()):
                        raise AssertionError("Missing installed theme card semantics")
                    card.expect_selected()
                    ui.stop(app, menu=False)
                    guest(ui, check)
            print("Verified imported ZIP contents and persistent selection for " + name, flush=True)
