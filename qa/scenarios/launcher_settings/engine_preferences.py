# SPDX-License-Identifier: GPL-3.0-only
"""Check launcher defaults and their inheritance in a disposable guest library."""

from contextlib import contextmanager
from functools import partial
import json
import shlex
import time
import uuid

from ax import AXError

from . import open_page
from .playtime import check_saved_playtime, check_settings_absence, clean_playtime_settings, title_time
from .runtime_parity import global_fixture
from ..instance_content.world_refresh import guest_check
from ..instance_management.creation_flow import identified
from ..instance_settings.command_variables import VARIABLES
from ..instance_settings.window_size import wait_for_saved_settings
from ..java.global_installation import dismiss_error
from ..modpacks.archives import action, checked, single_pane
from ..settings_paths import browse_path, placeholder


ROOT = "instances/WoolSource/roots"
GUEST_ROOT = "~/SheepQA/sheep/" + ROOT
HOME_TILE = "QAHome"
PRIMARY = "qa-primary"
ALT = "qa-alternate"
EXTRA = "qa-extra"
ROOT_ERROR = "Choose separate, non-linked instance folders inside the Sheep data folder."
DIMENSION_ERROR = "Enter a whole number between 1 and 65536 pixels."
COMMANDS = (
    ("PreLoadCommand", "instance-pre-load-command", "Pre-load command", "/usr/bin/true qa-pre-load"),
    ("PreLaunchCommand", "instance-pre-launch-command", "Pre-launch command", "/usr/bin/true qa-pre-launch"),
    ("WrapperCommand", "instance-wrapper-command", "Wrapper command", "/usr/bin/env qa-wrapper"),
    ("PostExitCommand", "instance-post-exit-command", "Post-exit command", "/usr/bin/true qa-post-exit"),
)


@contextmanager
def _library(ui, app, **defaults):
    # The guest fixture owns WoolSource. Move its instance.cfg aside so that
    # the three isolated library roots have no instance among their ancestors.
    defaults.update(InstanceDir=f"{ROOT}/{PRIMARY}", AdditionalInstanceDirs="[]",
                    InstanceDirBookmark="@ByteArray(synthetic-root)")
    with single_pane(ui, app), global_fixture(ui, app, defaults) as base:
        base += r"""
            test -d WoolSource && test ! -L WoolSource && test -f "WoolSource/$tag" && test ! -L "WoolSource/$tag" || exit 1
            test -f "$cfg" && test ! -L "$cfg" || exit 1
            roots=WoolSource/roots
            test ! -L "$roots"
        """
        guest_check(ui, base + r"""
            mv WoolSource/instance.cfg WoolSource/host-config
            mkdir "$roots"
            for pair in qa-primary:QAHome qa-alternate:QAAlternate qa-extra:QAExtra; do
                name=${pair#*:}
                instance="$roots/${pair%:*}/$name"
                mkdir -p "$instance/.minecraft"
                cp WoolSource/mmc-pack.json "$instance/mmc-pack.json"
                printf '%s\n' '[General]' ConfigVersion=1.3 InstanceType=OneSix "name=$name" \
                    iconKey=grass totalTimePlayed=123 > "$instance/instance.cfg"
                touch "$instance/$tag"
            done
        """, "Could not create the tagged preference library")
        yield base


def _saved(ui, base, **values):
    # Compare entire synthetic settings lines inside the guest. The only
    # response is the success marker from wait_for_saved_settings.
    checks = [f'grep -Fxq -- {shlex.quote(f"{key}={value}")} "$cfg"' for key, value in values.items()]
    wait_for_saved_settings(ui, base, " && ".join(checks))


def _launch(ui, app, *visible):
    ui.launch(app)
    ax = ui.ax(app)
    for name in visible:
        ax.get_by_id("instance/" + name, name=name).wait_until_visible(45)
    for name in (HOME_TILE, "QAAlternate", "QAExtra"):
        if name not in visible:
            ax.get_by_id("instance/" + name).expect_absent()
    return ax


def _open(ui, app, page, section):
    open_page(ui, app, page)
    ax = ui.ax(app)
    ax.get_by_id("launcher-settings-search").fill(section)
    ax.get_by_id("preferences-navigation/" + page, name=page).click()
    return ax


def _restart(ui, app, page, section):
    ui.stop(app, menu=False)
    _launch(ui, app, HOME_TILE)
    return _open(ui, app, page, section)


def _instance_editor(ui, app, section):
    ui.stop(app, menu=False)
    ax = _launch(ui, app, HOME_TILE)
    ax.get_by_id("instance/" + HOME_TILE).click()
    ax.get_by_id("instance-sidebar", name="Selected instance: " + HOME_TILE).wait_until_visible()
    ax.get_by_id("sidebar-overview").click()
    if section:
        ax.get_by_id("editor-settings-search").fill(section)
    action(ax, "editor-nav-Minecraft", "Minecraft").click()
    return ax


def _field(ax, key, label, value, *, disabled=False):
    field = identified(ax.get_by_id(key, name=label), "AXTextField")
    if disabled:
        field.expect_disabled()
    field.run("value", value=value)
    return field


def _toggle(ax, key, label, state):
    control = action(ax, "preferences-toggle/" + key, label, "AXCheckBox").wait_until_actionable()
    checked(control, state)
    return control


def _confirm_picker(ui):
    # A large directory can exceed the AX traversal budget before Cancel is resolved.
    # Require the native button pair in one live frame before sending keyboard input.
    from ..workspace import pointer_scale

    scale = pointer_scale(ui)
    deadline = time.monotonic() + 8
    while time.monotonic() < deadline:
        words = ui.words() + ui.enlarged_words()
        cancel = [(x, y) for text, x, y in words if text.strip() == "Cancel"]
        accept = [(x, y) for text, x, y in words if text.strip() in ("Open", "Choose")]
        if any(40 * scale <= x - a <= 190 * scale and abs(y - b) <= 6 * scale
               for a, b in cancel for x, y in accept):
            if ui.shell('"$HOME/SheepQA/runtime/window-bounds" launcher-active') != "yes":
                raise AssertionError("Sheep lost focus while confirming the native picker")
            print("Confirmed the native picker visually after the AX traversal limit", flush=True)
            return
        time.sleep(.25)
    raise AssertionError("Could not confirm the native picker after the AX traversal limit")


def _pick(ui, ax, control, path=None):
    # Only native file and directory sheets need keyboard navigation.
    control.click()
    cancel = ax.get_by_role("AXButton", name="Cancel")
    try:
        cancel.wait_until_actionable(5)
    except AXError as error:
        # The add-folder row has a second Cancel button behind the sheet.
        if error.reason == "limit":
            _confirm_picker(ui)
        elif error.reason not in ("missing", "unsupported", "window", "ambiguous"):
            raise
        print("Native picker requires keyboard navigation:", error.reason, flush=True)
        if path is None:
            ui.key("esc")
            return
    else:
        if path is None:
            cancel.click()
            return
    ui.command_key("shift-g")
    ui.command_key("a")
    if path.startswith("~"):
        ui.key("shift-`")
    # VNC sends a bare key without Shift for uppercase letters. A case-insensitive
    # volume can resolve the file yet return the wrong spelling for its path.
    for char in path.removeprefix("~"):
        if "A" <= char <= "Z":
            ui.key("shift-" + char.lower())
        else:
            ui.type(char)
    time.sleep(.8)
    ui.key("enter")
    time.sleep(.8)
    ui.key("enter")


def _folder(ax, name, *, extra=False):
    key = "preferences-instance-folder" + ("/0" if extra else "")
    if extra:
        identified(ax.get_by_id(key, name=name), "AXGroup")
    else:
        browse_path(ax, "preferences-folder/InstanceDir/browse", "Browse for Instances", key, name)


def _add_folder(ax):
    action(ax, "add-instance-folder", "Add instance folder").click()
    return action(ax, "choose-instance-folder", "Choose Folder…").wait_until_actionable()


def _check_saved_aliases(ui, app, base):
    check = base + r"""
        primary="$new/qa-primary"
        test -d "$primary" && test ! -L "$primary" && test -f "$primary/QAHome/$tag" || exit 83
        test -d "$new/QA-PRIMARY" && test "$primary" -ef "$new/QA-PRIMARY" || exit 84
        test -f WoolSource/upgrade-roots && test ! -L WoolSource/alias-roots || exit 85
        test ! -e "$primary/child" && test ! -L "$primary/child" || exit 86
    """

    def configure(primary, extra):
        entries = f"main={shlex.quote(primary)}\nextra={shlex.quote(extra)}\n"
        guest_check(ui, check + entries + r"""
            printf '%s\n' "InstanceDir=workspace/$tag/$main" \
                'AdditionalInstanceDirs=[\"workspace/'"$tag/$extra"'\",\"workspace/'"$tag"'/qa-extra\"]' \
                'InstanceDirBookmark=@ByteArray(synthetic-root)' > WoolSource/alias-roots
            sed -E -i '' "/$keys/d" "$cfg"
            sed -i '' '1r WoolSource/alias-roots' "$cfg"
        """, "The synthetic roots need a case-insensitive guest volume")

    unchanged = check + r"""
        sed -En "/$keys/p" "$cfg" | cmp -s - WoolSource/alias-roots
        test -f "$new/qa-extra/QAExtra/$tag"
    """
    for duplicate in ("QA-PRIMARY", "qa-primary"):
        configure("qa-primary", duplicate)
        ax = _launch(ui, app, HOME_TILE, "QAExtra")
        for name in (HOME_TILE, "QAExtra"):
            ax.get_by_id("instance/" + name, name=name).click()
            ax.get_by_id("instance-sidebar", name="Selected instance: " + name).wait_until_visible()
        ui.stop(app, menu=False)
        guest_check(ui, unchanged, "Resolving a duplicate folder reset the roots or bookmark")
    for primary, extra in (("qa-primary", "QA-PRIMARY/child"), ("qa-primary", "qa-primary/child"),
                           ("qa-primary/child", "qa-primary")):
        configure(primary, extra)
        ui.launch(app)
        ax = ui.ax(app)
        dialog = ax.within("launcher-error-dialog")
        message = "The saved instance folders overlap. Choose separate folders in sheeplauncher.cfg and try again."
        dialog.get_by_id("launcher-error", name=message).wait_until_visible(45)
        retry = action(dialog, "refresh-library", "Retry")
        guest_check(ui, unchanged + r"""
            sed -E -i '' "/$keys/d" "$cfg"
            sed -i '' '1r WoolSource/upgrade-roots' "$cfg"
        """, "Rejecting an overlap altered a saved path, bookmark or instance")
        retry.click()
        ax.get_by_id("launcher-error-dialog").expect_absent()
        for name in (HOME_TILE, "QAExtra"):
            ax.get_by_id("instance/" + name, name=name).wait_until_actionable(45)
        ui.stop(app, menu=False)
        guest_check(ui, check + r"""
            sed -En "/$keys/p" "$cfg" | cmp -s - WoolSource/upgrade-roots
            test -f "$new/qa-extra/QAExtra/$tag"
        """, "The corrected roots did not survive retry")
    print("Saved duplicate paths kept the primary. Nested roots preserved the data through Retry.", flush=True)


def _check_folder_access(ui, app, base):
    # Backslash is a legal filename character on macOS. JSON and QSettings
    # each escape it once when the extra folder is written to the file.
    base += r"""
        special="$new/"'qa-extra\local'
        proof=WoolSource/folder-access
        test ! -L "$proof" && test ! -L "$special" && test -d "$new" || exit 83
    """
    intact = r"""
        sed -En "/$keys/p" "$cfg" | cmp -s - WoolSource/upgrade-roots
        test -f "$new/qa-primary/QAHome/$tag" || exit 84
    """
    restore = r"""
        if test -e "$proof"; then
            test -f "$proof" && test -d "$special" && test ! -L "$special" || exit 85
            read -r identity mode < "$proof"
            test "$identity" = "$(stat -f '%d:%i' "$special")" || exit 86
            [[ "$mode" =~ ^[0-7]{3,4}$ ]] || exit 87
            chmod "$mode" "$special"
            test -f "$special/QAExtra/$tag" && test -x "$special" || exit 88
        fi
    """
    try:
        guest_check(ui, base + r"""
            test -d "$new/qa-extra" && test ! -L "$new/qa-extra" && test -f "$new/qa-extra/QAExtra/$tag" || exit 89
            test ! -e "$special" && test ! -e "$proof" || exit 90
            mv "$new/qa-extra" "$special"
            printf '%s\n' "InstanceDir=workspace/$tag/qa-primary" \
                'AdditionalInstanceDirs=[\"workspace/'"$tag"'/qa-extra\\\\local\"]' \
                'InstanceDirBookmark=@ByteArray(synthetic-root)' > WoolSource/upgrade-roots
            sed -E -i '' "/$keys/d" "$cfg"
            sed -i '' '1r WoolSource/upgrade-roots' "$cfg"
            stat -f '%d:%i %Lp' "$special" > "$proof"
            chmod 000 "$special"
            test ! -x "$special" || exit 91
        """, "Could not isolate a temporarily unavailable library folder")
        ui.launch(app)
        ax = ui.ax(app)
        dialog = ax.within("launcher-error-dialog")
        message = "Could not read the instance folders. Check folder access and try again."
        dialog.get_by_id("launcher-error", name=message).wait_until_visible(45)
        retry = action(dialog, "refresh-library", "Retry")
        guest_check(ui, base + intact + restore, "The unavailable folder lost its settings or could not be restored")
        retry.click()
        ax.get_by_id("launcher-error-dialog").expect_absent()
        for reopened in (False, True):
            if reopened:
                ui.launch(app)
            for name in (HOME_TILE, "QAExtra"):
                ax.get_by_id("instance/" + name, name=name).wait_until_actionable(45).click()
                ax.get_by_id("instance-sidebar", name="Selected instance: " + name).wait_until_visible()
            ax = _open(ui, app, "General", "Folders")
            _folder(ax, PRIMARY)
            _folder(ax, r"qa-extra\local", extra=True)
            ui.stop(app, menu=False, timeout=35)
            guest_check(ui, base + intact + r"""
                test -f "$special/QAExtra/$tag"
                cmp -s WoolSource/mmc-pack.json "$special/QAExtra/mmc-pack.json"
            """, "Retry or restart lost an escaped folder, instance, preference or bookmark")
    finally:
        try:
            if ui.process and ui.process.poll() is None:
                ui.stop(app, menu=False, timeout=35)
        finally:
            guest_check(ui, base + restore + r"""
                if test -d "$special"; then
                    test -f "$special/QAExtra/$tag" && test ! -e "$new/qa-extra" && test ! -L "$new/qa-extra" || exit 92
                    mv "$special" "$new/qa-extra"
                fi
            """, "Could not restore the synthetic folder name and permissions")
    print("Retry and restart preserved the escaped folder, both instances and the original bookmark.", flush=True)


def _upgrade_folders(ui, app, base):
    # The previous launcher allowed a folder named "workspace" under a
    # custom data root. It is separate from the actual GPUI workspace.
    ui.stop(app, menu=False, timeout=35)
    base += r"""
        new="../workspace/$tag"
        test ! -L ../workspace && test ! -L "$new" && test ! -L "$roots" || exit 85
        test -f "WoolSource/$tag" && test ! -L WoolSource && test ! -L WoolSource/created-workspace || exit 86
        test -f "$cfg" && test ! -L "$cfg" && test ! -L WoolSource/upgrade-roots || exit 87
    """
    guest_check(ui, base + r"""
        test ! -e "$new" && test ! -e WoolSource/created-workspace && test ! -e WoolSource/upgrade-roots || exit 88
        test -d "$roots" && test -f "$roots/qa-primary/QAHome/$tag" || exit 89
        test -f "$roots/qa-extra/QAExtra/$tag" || exit 90
    """, "Cannot prepare an isolated legacy library")
    try:
        guest_check(ui, base + r"""
            if test ! -e ../workspace; then
                mkdir ../workspace
                touch WoolSource/created-workspace
            fi
            test -d ../workspace && test ! -L ../workspace && test ! -e "$new" && test ! -L "$new" || exit 91
            mv "$roots" "$new"
            printf 'InstanceDir=workspace/%s/qa-primary\nAdditionalInstanceDirs=[\\"workspace/%s/qa-extra\\"]\nInstanceDirBookmark=@ByteArray(synthetic-root)\n' \
                "$tag" "$tag" > WoolSource/upgrade-roots
            sed -E -i '' "/$keys/d" "$cfg"
            sed -i '' '1r WoolSource/upgrade-roots' "$cfg"
        """, "Could not prepare the legacy instance directory settings")
        for _ in range(2):
            ax = _launch(ui, app, HOME_TILE, "QAExtra")
            for name in (HOME_TILE, "QAExtra"):
                ax.get_by_id("instance/" + name, name=name).click()
                ax.get_by_id("instance-sidebar", name="Selected instance: " + name).wait_until_visible()
            ax = _open(ui, app, "General", "Folders")
            _folder(ax, PRIMARY)
            _folder(ax, EXTRA, extra=True)
            ui.stop(app, menu=False, timeout=35)
            guest_check(ui, base + r"""
                sed -En "/$keys/p" "$cfg" | cmp -s - WoolSource/upgrade-roots
                for pair in qa-primary:QAHome qa-alternate:QAAlternate qa-extra:QAExtra; do
                    instance="$new/${pair%:*}/${pair#*:}"
                    test -f "$instance/$tag" && test ! -L "$instance" || exit 82
                    grep -Fxq "name=${pair#*:}" "$instance/instance.cfg"
                    cmp -s WoolSource/mmc-pack.json "$instance/mmc-pack.json"
                done
            """, "A restart changed the legacy library, settings or bookmark")
        _check_saved_aliases(ui, app, base)
        _check_folder_access(ui, app, base)
    finally:
        if ui.process and ui.process.poll() is None:
            ui.stop(app, menu=False, timeout=35)
        guest_check(ui, base + r"""
            if test -d "$new"; then
                test ! -e "$roots" && test -f "$new/qa-primary/QAHome/$tag" || exit 83
                test -f "$new/qa-extra/QAExtra/$tag" || exit 84
                mv "$new" "$roots"
            fi
            if test -f WoolSource/created-workspace; then rmdir ../workspace; fi
        """, "Could not restore the tagged test library")
    print("Two launches preserved both legacy roots, tagged instances and the bookmark.", flush=True)


def folders(ui, app):
    page, section = "General", "Folders"
    primary, alternate, extra = (f"{ROOT}/{item}" for item in (PRIMARY, ALT, EXTRA))
    # Compare the escaped quotes on disk, as well as the decoded rows on restart.
    extra_dirs = rf'[\"{extra}\"]'
    with _library(ui, app) as base:
        _launch(ui, app, HOME_TILE)
        ax = _open(ui, app, page, section)
        _folder(ax, PRIMARY)
        ax.get_by_id("preferences-instance-folder/0").expect_absent()
        browse = action(ax, "preferences-folder/InstanceDir/browse", "Browse for Instances")
        _pick(ui, ax, browse)
        _folder(ax, PRIMARY)
        _saved(ui, base, InstanceDir=primary, AdditionalInstanceDirs="[]",
               InstanceDirBookmark="@ByteArray(synthetic-root)")

        _pick(ui, ax, browse, f"{GUEST_ROOT}/{ALT}")
        _folder(ax, ALT)
        _saved(ui, base, InstanceDir=alternate, AdditionalInstanceDirs="[]")
        guest_check(ui, base + '! grep -q "^InstanceDirBookmark=" "$cfg"',
                    "The selected root retained the previous instance directory bookmark")
        ui.stop(app, menu=False)
        _launch(ui, app, "QAAlternate")
        ax = _open(ui, app, page, section)
        _folder(ax, ALT)
        _add_folder(ax)
        action(ax, "cancel-instance-folder", "Cancel").click()
        ax.get_by_id("choose-instance-folder").expect_absent()
        _pick(ui, ax, _add_folder(ax))
        ax.get_by_id("choose-instance-folder").expect_absent()
        _saved(ui, base, InstanceDir=alternate, AdditionalInstanceDirs="[]")

        _pick(ui, ax, _add_folder(ax), f"{GUEST_ROOT}/{ALT}")
        dismiss_error(ax, "This instance folder is already in the list.")
        _saved(ui, base, InstanceDir=alternate, AdditionalInstanceDirs="[]")
        _pick(ui, ax, action(ax, "choose-instance-folder", "Choose Folder…"), f"{GUEST_ROOT}/{EXTRA}")
        _folder(ax, EXTRA, extra=True)
        _saved(ui, base, InstanceDir=alternate, AdditionalInstanceDirs=extra_dirs)
        ui.stop(app, menu=False)
        _launch(ui, app, "QAAlternate", "QAExtra")
        ax = _open(ui, app, page, section)
        _folder(ax, ALT)
        _folder(ax, EXTRA, extra=True)
        _pick(ui, ax, _add_folder(ax), f"{GUEST_ROOT}/{EXTRA}")
        dismiss_error(ax, "This instance folder is already in the list.")
        _saved(ui, base, InstanceDir=alternate, AdditionalInstanceDirs=extra_dirs)
        action(ax, "cancel-instance-folder", "Cancel").click()
        action(ax, "remove-instance-folder/0", "Remove " + GUEST_ROOT + "/" + EXTRA).click()
        ax.get_by_id("preferences-instance-folder/0").expect_absent()
        _saved(ui, base, InstanceDir=alternate, AdditionalInstanceDirs="[]")

        ui.stop(app, menu=False)
        _launch(ui, app, "QAAlternate")
        ax = _open(ui, app, page, section)
        _folder(ax, ALT)
        ax.get_by_id("preferences-instance-folder/0").expect_absent()
        browse = action(ax, "preferences-folder/InstanceDir/browse", "Browse for Instances")
        # An instance directory cannot itself become a library root.
        _pick(ui, ax, browse, f"{GUEST_ROOT}/{ALT}/QAAlternate")
        dismiss_error(ax, ROOT_ERROR)
        _saved(ui, base, InstanceDir=alternate, AdditionalInstanceDirs="[]")
        _pick(ui, ax, browse, f"{GUEST_ROOT}/{PRIMARY}")
        _folder(ax, PRIMARY)
        _saved(ui, base, InstanceDir=primary, AdditionalInstanceDirs="[]")
        ui.stop(app, menu=False)
        _launch(ui, app, HOME_TILE)
        guest_check(ui, base + r"""
            for pair in qa-primary:QAHome qa-alternate:QAAlternate qa-extra:QAExtra; do
                instance="$roots/${pair%:*}/${pair#*:}"
                test -f "$instance/$tag" && test -f "$instance/instance.cfg" || exit 82
            done
        """, "Changing the library roots moved or removed an instance")
        _upgrade_folders(ui, app, base)
    print("Native folders used Go to Folder. Verified cancellation, duplicate refusal, root validation and reload.",
          flush=True)


AUXILIARY_FOLDERS = (
    ("mods_folder", "CentralModsDir", "Mods"),
    ("instance_icons_folder", "IconsDir", "Icons"),
    ("downloads_folder", "DownloadsDir", "Downloads"),
    ("skins_folder", "SkinsDir", "Skins"),
    ("template_folder", "TemplateDir", "Instance templates"),
)


def general_settings(ui, app, query):
    ui.launch(app)
    ui.ax(app).get_by_id("instance/WoolSource").wait_until_visible(45)
    return _open(ui, app, "General", query)


def auxiliary_folder(ui, app, *, key, label):
    root = "instances/WoolSource"
    original = root + "/qa-original"
    target = root + "/qa-chosen"
    bookmark = key + "Bookmark"
    seeds = {key: original, bookmark: r"@ByteArray(\0\xffsynthetic)"}
    with single_pane(ui, app), global_fixture(ui, app, seeds, mirrored=key == "IconsDir") as base:
        guest_check(ui, base + r"""
            mkdir WoolSource/qa-original WoolSource/qa-chosen
            printf %s "$tag" > WoolSource/qa-original/marker
            printf %s "$tag" > WoolSource/qa-chosen/marker
        """, "Could not reserve both synthetic preference directories")
        ax = general_settings(ui, app, "Folders")
        path = "preferences-folder/" + key
        browse = browse_path(ax, path + "/browse", "Browse for " + label, path, "qa-original")
        _pick(ui, ax, browse)
        browse.wait_until_actionable()
        identified(ax.get_by_id(path, name="qa-original"), "AXGroup")
        _saved(ui, base, **seeds)
        _pick(ui, ax, browse, "~/SheepQA/sheep/" + target)
        identified(ax.get_by_id(path, name="qa-chosen"), "AXGroup")
        _saved(ui, base, **{key: target})
        ui.stop(app, menu=False)
        ax = general_settings(ui, app, "Folders")
        browse_path(ax, path + "/browse", "Browse for " + label, path, "qa-chosen")
        _saved(ui, base, **{key: target})
        guest_check(ui, base + f'! grep -q "^{bookmark}=" "$cfg"',
                    "A changed preference kept the bookmark for the previous directory")
        guest_check(ui, base + r"""
            test "$(cat WoolSource/qa-original/marker)" = "$tag"
            test "$(cat WoolSource/qa-chosen/marker)" = "$tag"
        """, "Changing a folder setting moved or overwrote the tagged content")
        print("Verified native folder cancellation and selection with Go to Folder for", key, flush=True)


def relocated_template(ui, app):
    from ..instance_management.creation_icon import open_form

    token = "woolmove" + uuid.uuid4().hex[:14]
    seeds = {
        "TemplateDir": "instances/WoolSource",
        "TemplateDirBookmark": "@ByteArray(synthetic)",
        "LastUsedInstDirForNewInstance": "",
        "DownloadGameFilesDuringInstanceCreation": "false",
        "QABinary": r'"@ByteArray(\0\xfe;=)"',
        "QAList": 'One, "Two, Three"',
    }
    with single_pane(ui, app), global_fixture(ui, app, seeds) as root:
        base = root + f"token={token}\n" + r"""
            guard="$HOME/SheepQA/$token"
            first="$guard/qa-source"
            moved="$guard/qa-moved"
            test -f ../../.guest-only && test ! -L "$guard" || exit 81
            test ! -L "$token" && test ! -L "$first" && test ! -L "$moved" || exit 82
            test ! -L WoolSource/instance.cfg && test -f "WoolSource/$tag" || exit 83
        """
        guest_check(ui, base + r"""
            test ! -e "$guard" && test ! -e "$token" || exit 84
            mkdir -m 700 "$guard"
            touch "$guard/$tag"
        """, "Could not reserve an external template fixture")
        try:
            guest_check(ui, base + r"""
                mkdir "$first" "$first/config"
                printf '%s\n' "$token" > "$first/config/qa.txt"
                grep -E '^QA(Binary|List)=' WoolSource/runtime-seeds > "$guard/fields"
                test "$(wc -l < "$guard/fields")" -eq 2
                if grep -q '^uuid=' WoolSource/instance.cfg; then exit 85; fi
                printf '%s\n' ConfigVersion=1.3 >> WoolSource/instance.cfg
                cat "$guard/fields" >> WoolSource/instance.cfg
                printf '%s\n' '[%25Template]' 'Layout=@ByteArray(first)' \
                    '[25Template]' 'Layout=@ByteArray(second)' >> WoolSource/instance.cfg
            """, "Could not seed the typed settings and external template")
            ax = general_settings(ui, app, "Folders")
            path = "preferences-folder/TemplateDir"
            browse = action(ax, path + "/browse", "Browse for Instance templates")
            _pick(ui, ax, browse, "~/SheepQA/" + token + "/qa-source")
            identified(ax.get_by_id(path, name="qa-source"), "AXGroup")
            ui.stop(app, menu=False)
            intact = base + r"""
                test -f "$guard/$tag" && test ! -L "$guard/fields" || exit 86
                while IFS= read -r field; do
                    grep -Fxq "$field" "$cfg" && grep -Fxq "$field" WoolSource/instance.cfg || exit 87
                done < "$guard/fields"
                grep -Eq '^uuid=[a-f0-9]{32}$' WoolSource/instance.cfg || exit 88
                awk '
                    /^\[/ {section=$0}
                    section=="[%25Template]" && $0=="Layout=@ByteArray(first)" {first++}
                    section=="[25Template]" && $0=="Layout=@ByteArray(second)" {second++}
                    END {exit !(first==1 && second==1)}
                ' WoolSource/instance.cfg || exit 98
                grep -Eq '^TemplateDirBookmark=@ByteArray\(\\x[0-9a-f]{2}' "$cfg" || exit 89
            """
            guest_check(ui, intact + r"""
                grep -Fxq "TemplateDir=$first" "$cfg" || exit 90
                grep '^TemplateDirBookmark=' "$cfg" > "$guard/bookmark"
                grep '^uuid=' WoolSource/instance.cfg > "$guard/identity"
                mv "$first" "$moved"
            """, "First discovery or saving a directory changed a typed value or omitted the bookmark")

            ui.launch(app)
            ax.get_by_id("instance/WoolSource").wait_until_visible(45)
            submit = open_form(ui, ax, token)
            template = ax.get_by_id("creation-use-template", name="Use instance template")
            template.wait_until_actionable().expect_checked()
            submit.click()
            ax.get_by_id("instance/" + token, name=token).wait_until_visible(60)
            ui.stop(app, menu=False)
            verified = intact + r"""
                grep -Fxq "TemplateDir=$moved" "$cfg" && test ! -e "$first" || exit 91
                grep '^uuid=' WoolSource/instance.cfg | cmp -s - "$guard/identity" || exit 92
                copy="$token/minecraft/config/qa.txt"
                test -f "$copy" && test ! -L "$copy" && test ! "$copy" -ef "$moved/config/qa.txt" || exit 93
                cmp -s "$copy" "$moved/config/qa.txt" && grep -Fxq "$token" "$copy" || exit 94
            """
            guest_check(ui, verified + r"""
                if grep '^TemplateDirBookmark=' "$cfg" | cmp -s - "$guard/bookmark"; then exit 95; fi
                grep '^TemplateDirBookmark=' "$cfg" > "$guard/refreshed"
            """, "The renamed external template did not supply an independent game file")
            ax = general_settings(ui, app, "Folders")
            identified(ax.get_by_id(path, name="qa-moved"), "AXGroup")
            ui.stop(app, menu=False)
            guest_check(ui, verified + r"""
                grep '^TemplateDirBookmark=' "$cfg" | cmp -s - "$guard/refreshed"
            """, "The refreshed bookmark, original settings or template copy changed on restart")
            guest_check(ui, verified + r"""
                sed -i '' '/^TemplateDirBookmark=/d' "$cfg"
                if grep -q '^TemplateDirBookmark=' "$cfg"; then exit 99; fi
            """, "Could not reproduce a settings file from before folder bookmarks")
            ax = general_settings(ui, app, "Folders")
            identified(ax.get_by_id(path, name="qa-moved"), "AXGroup")
            ui.stop(app, menu=False)
            guest_check(ui, verified + r"""
                mv "$moved" "$first"
            """, "Sheep did not supply the missing bookmark at startup")
            ax = general_settings(ui, app, "Folders")
            identified(ax.get_by_id(path, name="qa-source"), "AXGroup")
            ui.stop(app, menu=False)
            guest_check(ui, intact + r"""
                grep -Fxq "TemplateDir=$first" "$cfg" && test ! -e "$moved" || exit 100
                cmp -s "$token/minecraft/config/qa.txt" "$first/config/qa.txt"
                grep '^uuid=' WoolSource/instance.cfg | cmp -s - "$guard/identity"
            """, "The recovered bookmark did not resolve the next move")
        finally:
            if ui.process and ui.process.poll() is None:
                ui.stop(app, menu=False)
            guest_check(ui, base + r"""
                test -d "$guard" && test -f "$guard/$tag" && test ! -L "$guard/$tag" || exit 96
                if test -d "$token"; then
                    test ! -L "$token/instance.cfg" && grep -Fxq "name=$token" "$token/instance.cfg" || exit 97
                    rm -rf -- "$token"
                fi
                rm -rf -- "$guard"
            """, "Could not remove the tagged external template or its instance")
    print("The moved template supplied a separate game file. Typed values and the refreshed bookmark survived restart.",
          flush=True)


def _next_choice(ui, ax, key, label, before, after):
    current = action(ax, key, label + " · " + before)
    current.click()
    ui.key("down")
    ui.key("esc")
    current.wait_until_actionable()
    current.click()
    ui.key("down")
    ui.key("enter")
    action(ax, key, label + " · " + after).wait_until_actionable()


def rename_mode(ui, app):
    key, label = "InstRenamingMode", "When renaming an instance"
    choices = (("AskEverytime", "Ask what to do"), ("PhysicalDir", "Always rename folder"),
               ("MetadataOnly", "Never rename folder"))
    with single_pane(ui, app), global_fixture(ui, app, {key: choices[-1][0]}, mirrored=True) as base:
        for index, (value, title) in enumerate(choices):
            ax = general_settings(ui, app, label)
            _next_choice(ui, ax, key, label, choices[index - 1][1], title)
            _saved(ui, base, **{key: value})
            ui.stop(app, menu=False)
            ui.launch(app)
            ax.get_by_id("instance/WoolSource").click(45)
            ax.get_by_id("sidebar-rename").click()
            field = ax.get_by_id("rename-instance-name", name="Name")
            field.run("value", value="WoolSource", timeout=25)
            toggle = ax.get_by_id("rename-instance-folder", name="Rename instance folder")
            identified(toggle, "AXCheckBox")
            checked(toggle, value == "PhysicalDir")
            if value == "AskEverytime":
                toggle.wait_until_actionable().click()
                checked(toggle, True)
                toggle.click()
                checked(toggle, False)
            else:
                toggle.expect_disabled()
            ui.stop(app, menu=False)
            _saved(ui, base, **{key: value})
            guest_check(ui, base + 'grep -Fxq name=WoolSource WoolSource/instance.cfg',
                        "Inspecting the rename mode changed the instance name")


def mod_channels(ui, app):
    key, label = "ModUpdateReleaseTypes", "Mod update channels"
    choices = ((r'[\"release\"]', "Release"), (r'"[\"release\", \"beta\"]"', "Release and beta"),
               ("[]", "Release, beta, and alpha"))
    with single_pane(ui, app), global_fixture(ui, app, {key: "[]"}) as base:
        ax = general_settings(ui, app, label)
        for index, (encoded, title) in enumerate(choices):
            _next_choice(ui, ax, key, label, choices[index - 1][1], title)
            _saved(ui, base, **{key: encoded})
            ui.stop(app, menu=False)
            ax = general_settings(ui, app, label)
            action(ax, key, label + " · " + title).wait_until_actionable()
            _saved(ui, base, **{key: encoded})


def double_click_edit(ui, app):
    key, label = "EditInstanceOnDoubleClick", "Open the instance editor on double-click"
    with single_pane(ui, app), global_fixture(ui, app, {key: "false"}, mirrored=True) as base:
        for enabled in (True, False):
            ax = general_settings(ui, app, label)
            _toggle(ax, key, label, not enabled).click()
            _toggle(ax, key, label, enabled)
            value = "true" if enabled else "false"
            _saved(ui, base, **{key: value})
            ui.stop(app, menu=False)
            guest_check(ui, base + f'expected={value}\n' + r"""
                local_cfg="${settings%/*}/library/launcher.cfg"
                for path in "$cfg" "$local_cfg"; do
                    test -f "$path" && test ! -L "$path" || exit 1
                    test "$(grep -c '^EditInstanceOnDoubleClick=' "$path")" = 1 || exit 1
                    grep -Fxq "EditInstanceOnDoubleClick=$expected" "$path" || exit 1
                done
            """, "The double-click setting was not saved in both preference files")
            print("Double-click setting saved and mirrored", value, flush=True)


def _dimension(ui, ax, base, key, label, initial, target):
    field = _field(ax, key, label, initial)
    for invalid in ("0", "65537"):
        field.fill(invalid)
        status = ax.within("preferences-status-dialog").get_by_id("preferences-status", name=DIMENSION_ERROR)
        identified(status, "AXGroup")
        _saved(ui, base, **{key: initial})
        field.fill(initial)
        status.expect_absent()
    for value, direction in (("1", "Decrease"), ("65536", "Increase")):
        field.fill(value)
        _saved(ui, base, **{key: value})
        stepper = ax.get_by_id(f"{key}/{direction}", name=f"{direction} {label}")
        identified(stepper, "AXButton").expect_disabled()
    field.fill(target)
    _saved(ui, base, **{key: target})


def game_window(ui, app):
    fields = (
        ("MinecraftWinWidth", "instance-window-width", "Window width (pixels)", "854", "710"),
        ("MinecraftWinHeight", "instance-window-height", "Window height (pixels)", "480", "390"),
    )
    defaults = {key: initial for key, _, _, initial, _ in fields}
    defaults.update(LaunchMaximized="false", QuitAfterGameStop="false")
    maximized = "Start Minecraft maximized"
    quit_label = "Quit the launcher when the game closes"
    with _library(ui, app, **defaults) as base:
        _launch(ui, app, HOME_TILE)
        ax = _open(ui, app, "Minecraft", "Game Window")
        ax.get_by_id("preferences-maximized-warning").expect_absent()
        _toggle(ax, "LaunchMaximized", maximized, False)
        _toggle(ax, "QuitAfterGameStop", quit_label, False)
        for key, _, label, initial, target in fields:
            _dimension(ui, ax, base, key, label, initial, target)
        _toggle(ax, "LaunchMaximized", maximized, False).click()
        ax.get_by_id("preferences-maximized-warning").expect_absent()
        _saved(ui, base, LaunchMaximized="true", MinecraftWinWidth="710", MinecraftWinHeight="390")
        _toggle(ax, "QuitAfterGameStop", quit_label, False).click()
        _saved(ui, base, QuitAfterGameStop="true", LaunchMaximized="true")

        ax = _restart(ui, app, "Minecraft", "Game Window")
        _toggle(ax, "LaunchMaximized", maximized, True)
        _toggle(ax, "QuitAfterGameStop", quit_label, True)
        ax.get_by_id("preferences-maximized-warning").expect_absent()
        for key, _, label, _, target in fields:
            _field(ax, key, label, target)
        ax = _instance_editor(ui, app, None)
        gate = action(ax, "instance-window-override", "Override launcher game window settings", "AXCheckBox")
        checked(gate, False)
        for _, identifier, label, _, target in fields:
            _field(ax, identifier, label, target, disabled=True)
        for key, label in (("instance-window-maximized", maximized), ("QuitAfterGameStop", quit_label)):
            control = identified(ax.get_by_id(key, name=label), "AXCheckBox")
            control.expect_disabled()
            control.expect_checked()

        ax = _restart(ui, app, "Minecraft", "Game Window")
        _toggle(ax, "LaunchMaximized", maximized, True).click()
        ax.get_by_id("preferences-maximized-warning").expect_absent()
        _saved(ui, base, LaunchMaximized="false", QuitAfterGameStop="true",
               MinecraftWinWidth="710", MinecraftWinHeight="390")
    print("Verified window limits, conditional compatibility notice, saved dimensions and inherited quit policy.",
          flush=True)


def _overview(ui, app, value):
    ax = _launch(ui, app, HOME_TILE)
    ax.get_by_id("instance/" + HOME_TILE).click()
    ax.get_by_id("instance-sidebar", name="Selected instance: " + HOME_TILE).wait_until_visible()
    ax.get_by_id("sidebar-overview").click()
    ax.get_by_id("editor-nav-Overview").click()
    identified(ax.get_by_id("overview-playtime", name="Time played " + value), "AXGroup")


def playtime(ui, app):
    with _library(ui, app) as base, clean_playtime_settings(ui, app, base):
        instance = "WoolSource/roots/qa-primary/QAHome/instance.cfg"
        guest_check(ui, base + f"sed -i '' 's/^totalTimePlayed=123$/totalTimePlayed=90181/' {instance}",
                    "Could not seed a duration longer than one day")
        for _ in range(2):
            ax = _launch(ui, app, HOME_TILE)
            title_time(ui, ax, "1d 1h 3min")
            open_page(ui, app, "Minecraft")
            check_settings_absence(ax, instance=False)
            ui.stop(app, menu=False)
            check_saved_playtime(ui, base, instance, 90181)
        _overview(ui, app, "1d 1h 3min")
    print("Verified automatic playtime display and absence of launcher Game Time controls across restart.", flush=True)


def _command_reference(ax, logging, fields):
    group_id = "launcher-command-variables"
    group = ax.get_by_id(group_id, name="Command variables").wait_until_visible()
    if group.inspect() != ["AXGroup", "id"]:
        raise AssertionError("Expected an identified, read-only command reference.")
    rows = []
    for suffix, label in VARIABLES.items():
        row = ax.within(group_id).get_by_id("launcher-command-var-" + suffix, name=label)
        if row.wait_until_visible().inspect() != ["AXStaticText", "id"]:
            raise AssertionError("Expected static text for the command variable.")
        rows.append(row.frame())
    controls = [logging.frame(), *(field.frame() for field in fields), group.frame()]
    for frames in (controls, rows):
        if any(a[1] + a[3] > b[1] for a, b in zip(frames, frames[1:])):
            raise AssertionError("Custom Commands controls or variable descriptions are out of order.")
    return rows


def _copy_command_reference(ui, rows):
    from ..settings_scroll import changed, frame
    from ..workspace import pointer_scale
    from ..workspace.pane_regression import drag, pixels

    def copy_selection(expected):
        # Replace the guest clipboard before every attempt. Only a byte-for-byte
        # comparison against the known static selection can pass.
        ui.shell("printf 'qa-command-copy' | /usr/bin/pbcopy")
        ui.command_key("c")
        # Wait for the pasteboard update and preserve the UTF-8 em dashes.
        guest_check(ui, f"""
            set -eu -o pipefail
            expected=$(mktemp)
            trap 'unlink "$expected"' EXIT
            printf %s {shlex.quote(expected)} > "$expected"
            for attempt in {{1..30}}; do
                if LC_ALL=en_US.UTF-8 /usr/bin/pbpaste | cmp -s - "$expected"; then exit 0; fi
                sleep .1
            done
            if [[ "$(LC_ALL=en_US.UTF-8 /usr/bin/pbpaste)" = qa-command-copy ]]; then exit 81; fi
            exit 82
        """, "The guest clipboard did not match the selected command reference text")

    scale = pointer_scale(ui)
    x, y, _, height = rows[0]
    x2, y2, width2, height2 = rows[1]
    lines = list(VARIABLES.values())
    try:
        before = frame(ui)
        drag(ui, (x + 1, y + height // 2), (x2 + width2 - 1, y2 + height2 // 2), scale=scale)
        copy_selection("\n".join(lines[:2]))
        area = (*pixels((x, y), scale), *pixels((x + 100, y + height), scale))
        if not changed(before, frame(ui), area):
            raise AssertionError("Dragging across the command variables did not highlight the selection.")
        ui.screen.mouseMove((x + 15) * scale, (y + height // 2) * scale)
        time.sleep(.2)
        ui.screen.mousePress(1)
        time.sleep(.08)
        ui.screen.mousePress(1)
        time.sleep(.25)
        copy_selection("$INST_NAME")
        ui.key("x")
        ui.command_key("a")
        copy_selection("\n".join(lines))
    finally:
        ui.shell("printf '' | /usr/bin/pbcopy")


def _search_command_reference(ui, ax, log_label):
    from ..settings_scroll import wheel
    from ..workspace import pointer_scale
    from ..workspace.custom_title import frame as front_window

    search = ax.get_by_id("launcher-settings-search", name="Search launcher settings")
    navigation = ax.get_by_id("preferences-navigation/Minecraft", name="Minecraft")
    header = ax.get_by_id("launcher-settings-page", name="Minecraft")
    last = ax.within("launcher-command-variables").get_by_id(
        "launcher-command-var-java-args", name=VARIABLES["java-args"])
    _, top, _, height = front_window(ui)
    bottom = top + height

    def visible(control):
        _, y, _, h = control.frame()
        return content_top <= y and y + h <= bottom

    _, y, _, height = header.frame()
    content_top = y + height
    for query in ("$INST_JAVA_ARGS", "Java executable used for launch"):
        search.fill(query)
        navigation.wait_until_actionable().click()
        time.sleep(.3)
        logging = _toggle(ax, "LogPrePostOutput", log_label, True)
        if not visible(logging) or not visible(last):
            raise AssertionError("Searching for a command variable did not reveal Custom Commands.")
        search.fill("")
        navigation.click()
        time.sleep(.3)

    # The AX tree also contains off-screen rows. Account for the guest's
    # natural scrolling preference by measuring movement in screen points.
    scale = pointer_scale(ui)
    x, start, width, _ = last.frame()
    point = ((x + width // 4) * scale, (content_top + bottom) // 2 * scale)
    if visible(last):
        return
    for direction in (5, 4):
        ticks = 4
        for _ in range(12):
            previous = last.frame()[1]
            wheel(ui, point, direction, ticks)
            if visible(last):
                return
            _, y, _, height = last.frame()
            moved = previous - y
            if moved <= 0:
                break
            # Calibrate to this guest's wheel speed. The Minecraft page can
            # extend several screens beyond the initial viewport.
            distance = y + height - bottom
            ticks = min(32, max(4, (distance * ticks + moved - 1) // moved))
    _, y, _, height = last.frame()
    raise AssertionError(
        f"Unfiltered last variable went from y={start} to {y}..{y + height}, "
        f"outside the settings content {content_top}..{bottom}."
    )


def custom_commands(ui, app):
    section = "Custom Commands"
    log_label = "Log command output in the console"
    defaults = {key: "" for key, _, _, _ in COMMANDS}
    defaults["LogPrePostOutput"] = "true"
    with _library(ui, app, **defaults) as base:
        _launch(ui, app, HOME_TILE)
        ax = _open(ui, app, "Minecraft", section)
        expected = defaults.copy()
        logging = _toggle(ax, "LogPrePostOutput", log_label, True)
        fields = [_field(ax, key, label, "") for key, _, label, _ in COMMANDS]
        rows = _command_reference(ax, logging, fields)
        _copy_command_reference(ui, rows)
        _command_reference(ax, logging, fields)
        for field in fields:
            field.run("value", value="")
        _saved(ui, base, **expected)
        logging.click()
        _toggle(ax, "LogPrePostOutput", log_label, False)
        expected["LogPrePostOutput"] = "false"
        _saved(ui, base, **expected)
        for key, _, label, value in COMMANDS:
            _field(ax, key, label, "").fill(value)
            expected[key] = value
            _saved(ui, base, **expected)
        ax = _restart(ui, app, "Minecraft", section)
        logging = _toggle(ax, "LogPrePostOutput", log_label, False)
        fields = [_field(ax, key, label, value) for key, _, label, value in COMMANDS]
        _command_reference(ax, logging, fields)
        ax = _instance_editor(ui, app, section)
        gate = action(ax, "OverrideCommands", "Override launcher settings", "AXCheckBox")
        checked(gate, False)
        for _, identifier, label, value in COMMANDS:
            _field(ax, identifier, label, value, disabled=True)
        guest_check(ui, base + r"""
            file="$roots/qa-primary/QAHome/instance.cfg"
            ! grep -Eq '^(OverrideCommands|PreLoadCommand|PreLaunchCommand|WrapperCommand|PostExitCommand)=' "$file" || exit 1
            test ! -e "$roots/qa-primary/QAHome/.minecraft/logs/latest.log"
        """, "Global commands were written to the instance or triggered a launch")
        ax = _restart(ui, app, "Minecraft", section)
        _toggle(ax, "LogPrePostOutput", log_label, False).click()
        _toggle(ax, "LogPrePostOutput", log_label, True)
        expected["LogPrePostOutput"] = "true"
        _saved(ui, base, **expected)
        for key, _, label, value in COMMANDS:
            _field(ax, key, label, value).fill("")
            expected[key] = ""
            _saved(ui, base, **expected)
        ax = _restart(ui, app, "Minecraft", section)
        logging = _toggle(ax, "LogPrePostOutput", log_label, True)
        fields = [_field(ax, key, label, "") for key, _, label, _ in COMMANDS]
        _command_reference(ax, logging, fields)
        _search_command_reference(ui, ax, log_label)
    print("Verified command logging, all four inherited fields and copying the six read-only variables.",
          flush=True)


def _tools_saved(ui, base, entries):
    encoded = json.dumps(entries, sort_keys=True, separators=(",", ":")).replace('"', r'\"')
    if len(entries) > 1:
        encoded = '"' + encoded + '"'
    _saved(ui, base, WorldTools=encoded)


def _check_browsed_tool(ui, base):
    # Build the expected absolute path and AX query entirely in the guest.
    # Only the result of the comparison leaves the guest.
    guest_check(ui, base + r"""
        tool="$PWD/$roots/qa-primary/qa-editor"
        test -f "$tool" && test -x "$tool" && test ! -L "$tool" || exit 80
        command="$tool \${WORLD_PATH}"
        status=$(mktemp) || exit 81
        trap 'rm -f "$status"' EXIT
        query=$(/usr/bin/perl -MJSON::PP -e '
            print encode_json({app=>"sheep",operation=>"value",timeout=>5,
                role=>"AXTextField",id=>"world-tool-command/0",name=>"Command",value=>$ARGV[0]})
        ' "$command") || exit 82
        /usr/bin/open -n -g -W --stdout "$status" "$HOME/SheepQA/runtime/SheepAX.app" --args "$query" >/dev/null 2>&1 ||
            test -s "$status" || exit 83
        case "$(cat "$status")" in
            ok) ;;
            different) exit 85 ;;
            missing) exit 86 ;;
            limit) exit 87 ;;
            *) exit 88 ;;
        esac
    """, "The selected executable and world path placeholder did not match the command field")
    guest_check(ui, base + r"""
        command="$PWD/$roots/qa-primary/qa-editor \${WORLD_PATH}"
        expected="WorldTools={\\\"qa-editor\\\":\\\"$command\\\"}"
        for retry in {1..40}; do
            if grep -Fxq "$expected" "$cfg"; then exit 0; fi
            sleep .2
        done
        if grep -Fixq "$expected" "$cfg"; then exit 89; fi
        exit 84
    """, "The selected executable and world path placeholder did not persist on disk")


def workspace_folder(ui, app):
    with _library(ui, app):
        ax = _launch(ui, app, HOME_TILE)
        ui.key("alt-,")
        ax.get_by_id("launcher-settings-search").fill("Open Workspace Folder")
        ax.get_by_id("preferences-navigation/General", name="General").click()
        browse_path(ax, "open-workspace", "Open Workspace Folder", "preferences-workspace-folder", None).click()
        deadline = time.monotonic() + 15
        while ui.shell("""osascript -l JavaScript -e '
            ObjC.import("AppKit");
            ObjC.unwrap($.NSWorkspace.sharedWorkspace.frontmostApplication.bundleIdentifier)
                === "com.apple.finder" ? "finder" : "other"' """) != "finder":
            if time.monotonic() >= deadline:
                raise AssertionError("Open Workspace Folder did not activate Finder")
            time.sleep(.25)
        ui.command_key("2")
        folder = r"""
            set -eu
            root="$HOME/Library/Application Support/SheepLauncher/workspace"
            test -d "$root" && test ! -L "$root" && test -d "$root/library" || exit 1
            cd "$root"
        """
        guest_check(ui, folder + "mkdir WoolWorkspace", "Could not create the workspace marker")
        try:
            ui.wait("WoolWorkspace", timeout=18)
        finally:
            guest_check(ui, folder + "rmdir WoolWorkspace", "Could not remove the workspace marker")
        ui.wait_gone("WoolWorkspace")
        ui.command_key("w")
    print("Verified the main window settings shortcut and the workspace Finder destination.", flush=True)


def text_editor(ui, app):
    page, section = "Tools", "Editors"
    with _library(ui, app, JsonEditor="") as base:
        guest_check(ui, base + r"""
            touch "$roots/qa-primary/qa-plain"
            test ! -x "$roots/qa-primary/qa-plain"
        """, "Could not prepare a non-executable file for the editor picker")
        _launch(ui, app, HOME_TILE)
        ax = _open(ui, app, page, section)
        field = _field(ax, "JsonEditor", "Text Editor", "")
        placeholder(ui, field, "Path to text editor")
        browse = action(ax, "json-editor-browse", "Browse for Text Editor")
        field.run("fill", value="true")
        field.run("value", value="/usr/bin/true")
        _saved(ui, base, JsonEditor="/usr/bin/true")
        _pick(ui, ax, browse)
        field.run("value", value="/usr/bin/true")
        _saved(ui, base, JsonEditor="/usr/bin/true")
        _pick(ui, ax, browse, f"{GUEST_ROOT}/{PRIMARY}/qa-plain")
        dismiss_error(ax, "The selected file must be executable.")
        field.run("value", value="/usr/bin/true")
        _saved(ui, base, JsonEditor="/usr/bin/true")
        # The next native picker can reopen this directory. Keep its AX tree small.
        _pick(ui, ax, browse, "/bin/echo")
        field.run("value", value="/bin/echo")
        _saved(ui, base, JsonEditor="/bin/echo")
        ax = _restart(ui, app, page, section)
        _field(ax, "JsonEditor", "Text Editor", "/bin/echo").fill("")
        _saved(ui, base, JsonEditor="")
        ax = _restart(ui, app, page, section)
        _field(ax, "JsonEditor", "Text Editor", "")
    print("Verified editor lookup, picker cancellation, executable checks and restart persistence.", flush=True)


def world_tools(ui, app):
    page, section = "Tools", "World Tools"
    command = "/usr/bin/true ${WORLD_PATH}"
    with _library(ui, app, WorldTools="{}") as base:
        guest_check(ui, base + r"""
            printf '%s\n' '#!/bin/sh' 'exit 0' > "$roots/qa-primary/qa-editor"
            chmod 700 "$roots/qa-primary/qa-editor"
            touch "$roots/qa-primary/qa-plain"
        """, "Could not prepare the synthetic world tool files")
        _launch(ui, app, HOME_TILE)
        ax = _open(ui, app, page, section)
        action(ax, "world-tool-edit-empty", "Edit").wait_until_actionable()
        action(ax, "add-world-tool", "Add Tool").click()
        ax.get_by_id("world-tool-edit-empty").expect_absent()
        name = _field(ax, "world-tool-name/0", "Name", "")
        field = _field(ax, "world-tool-command/0", "Command", "")
        placeholder(ui, name, "Tool name")
        placeholder(ui, field, "Command with")
        browse = action(ax, "world-tool-browse/0", "Browse")
        _pick(ui, ax, browse)
        field.run("value", value="")
        _tools_saved(ui, base, {})
        _pick(ui, ax, browse, f"{GUEST_ROOT}/{PRIMARY}/qa-plain")
        dismiss_error(ax, "The selected file must be executable.")
        field.run("value", value="")
        _tools_saved(ui, base, {})
        _pick(ui, ax, browse, f"{GUEST_ROOT}/{PRIMARY}/qa-editor")
        _field(ax, "world-tool-name/0", "Name", "qa-editor")
        _check_browsed_tool(ui, base)
        ax = _restart(ui, app, page, section)
        name = _field(ax, "world-tool-name/0", "Name", "qa-editor")
        _check_browsed_tool(ui, base)
        name.fill("QAEditor")
        field = identified(ax.get_by_id("world-tool-command/0", name="Command"), "AXTextField")
        field.fill(command)
        _tools_saved(ui, base, {"QAEditor": command})

        ax = _restart(ui, app, page, section)
        _field(ax, "world-tool-name/0", "Name", "QAEditor")
        _field(ax, "world-tool-command/0", "Command", command)
        action(ax, "add-world-tool", "Add Tool").click()
        other = _field(ax, "world-tool-name/1", "Name", "")
        other.fill("QAEditor")
        invalid = ax.get_by_id("world-tool-error", name="Enter a name and command for each world tool.")
        identified(invalid, "AXGroup")
        _tools_saved(ui, base, {"QAEditor": command})
        _field(ax, "world-tool-command/1", "Command", "").fill(command)
        identified(ax.get_by_id("world-tool-error", name="Each world tool needs a unique name."), "AXGroup")
        _tools_saved(ui, base, {"QAEditor": command})
        other.fill("QASecond")
        ax.get_by_id("world-tool-error").expect_absent()
        _tools_saved(ui, base, {"QAEditor": command, "QASecond": command})
        action(ax, "world-tool-remove/1", "Remove").click()
        ax.get_by_id("world-tool-name/1").expect_absent()
        _tools_saved(ui, base, {"QAEditor": command})
        action(ax, "world-tool-remove/0", "Remove").click()
        _tools_saved(ui, base, {})
        ax = _restart(ui, app, page, section)
        ax.get_by_id("world-tool-command/0").expect_absent()
        action(ax, "world-tool-edit-empty", "Edit").wait_until_actionable()
    print("Verified native file selection, command placeholders, validation, renaming and removal after restart.",
          flush=True)


def cases(grouped_checks):
    return (
        *(case for name, key, label in AUXILIARY_FOLDERS
          for case in grouped_checks(partial(auxiliary_folder, key=key, label=label), (
              ("launcher_settings." + name, "Save and reload the chosen folder for " + label),
              ("launcher_settings." + name + "_browse", "Cancel the picker and then select a folder for " + label),
          ))),
        *grouped_checks(relocated_template, (
            ("launcher_settings.relocated_template", "Follow a moved external template and preserve typed settings"),
        )),
        *grouped_checks(rename_mode, (
            ("launcher_settings.rename_ask", "Save the prompt mode and toggle folder renaming in the instance editor"),
            ("launcher_settings.rename_physical", "Save folder renaming and verify the locked-on editor option after restart"),
            ("launcher_settings.rename_metadata", "Save metadata renaming and verify the locked-off editor option after restart"),
        )),
        *grouped_checks(mod_channels, (
            ("launcher_settings.mod_channel_release", "Save and reopen release-only update preferences"),
            ("launcher_settings.mod_channel_beta", "Save and reopen release and beta update preferences"),
            ("launcher_settings.mod_channel_all", "Restore all update channels and check the reopened menu"),
        )),
        *grouped_checks(folders, (
            ("launcher_settings.instance_folder", "Switch the library to a disposable primary root"),
            ("launcher_settings.instance_folder_browse", "Cancel, refuse an instance directory and browse for a root"),
            ("launcher_settings.additional_instance_folder_add", "Add an independent root and reject duplicate paths"),
            ("launcher_settings.additional_instance_folder_remove", "Remove an extra root without moving instances"),
        )),
        *grouped_checks(workspace_folder, (
            ("workspace.main_window", "Open General settings from the primary instance window by shortcut"),
            ("workspace.launcher_data_folder", "Verify the workspace root accessible from General settings"),
            ("workspace.open_workspace_folder", "Check a transient marker in the workspace opened in Finder"),
        )),
        *grouped_checks(text_editor, (
            ("launcher_settings.tools_open", "Inspect the external tools editor preferences"),
            ("launcher_settings.text_editor", "Resolve a program on PATH and clear it after restart"),
            ("launcher_settings.text_editor_browse", "Cancel, reject a plain file, then save and reopen an editor"),
        )),
        *grouped_checks(world_tools, (
            ("launcher_settings.world_tool_add", "Add a world tool using the editor and verify its saved entry"),
            ("launcher_settings.world_tool_name", "Rename a world tool and reject duplicate names"),
            ("launcher_settings.world_tool_command", "Edit and reload the command with its world path placeholder"),
            ("launcher_settings.world_tool_browse", "Cancel, reject a plain file and select a synthetic executable"),
            ("launcher_settings.world_tool_remove", "Remove one world tool and then restore the empty table"),
        )),
        *grouped_checks(game_window, (
            ("launcher_settings.minecraft_maximized", "Persist maximization and verify instance inheritance"),
            ("launcher_settings.minecraft_maximized_warning", "Verify the fullscreen switch has no subtitle"),
            ("launcher_settings.minecraft_window_width", "Validate and reload the inherited default window width"),
            ("launcher_settings.minecraft_window_height", "Validate and reload the inherited default window height"),
            ("launcher_settings.minecraft_quit_launcher", "Verify the persisted and inherited quit preference"),
        )),
        *grouped_checks(playtime, (
            ("launcher_settings.minecraft_show_playtime", "Check automatic Overview display without a launcher switch"),
            ("launcher_settings.minecraft_record_playtime", "Check that launcher settings omit recording controls across restart"),
            ("launcher_settings.minecraft_show_total_playtime", "Check automatic library totals without a visibility switch"),
            ("launcher_settings.minecraft_playtime_hours", "Check that launcher settings omit the hours-only format"),
        )),
        *grouped_checks(custom_commands, (
            ("launcher_settings.minecraft_pre_load", "Save, inherit and clear the default pre-load command"),
            ("launcher_settings.minecraft_pre_launch", "Save, inherit and clear the default pre-launch command"),
            ("launcher_settings.minecraft_wrapper", "Save, inherit and clear the default wrapper command"),
            ("launcher_settings.minecraft_command_variables", "Find and copy command variables and descriptions"),
            ("launcher_settings.minecraft_post_exit", "Save, inherit and clear the default post-exit command"),
        )),
    )
