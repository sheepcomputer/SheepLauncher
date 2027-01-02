# SPDX-License-Identifier: GPL-3.0-only
"""Exercise the actual copy dialogs on a disposable, tagged instance."""
import re
import subprocess
import time
import uuid
from contextlib import contextmanager, nullcontext

from ..fixture_files import cleanup_guard
from .creation_icon import creation_fixture

SOURCE = "WoolSource"


def destination(root):
    return "woollink" + re.search(r"tag=copy-check-([0-9a-f]{32})", root)[1][-6:]


def game_directory(root):
    return root + r"""
        [[ -d WoolSource && ! -L WoolSource && -f "WoolSource/$tag" && ! -L "WoolSource/$tag" ]] || exit 71
        [[ -d WoolSource/.minecraft && ! -L WoolSource/.minecraft ]] || exit 72
        cd WoolSource/.minecraft
    """


@contextmanager
def fixture(ui, app, mode, *, unique=False):
    if app != "sheep":
        raise ValueError(f"Unknown launcher {app!r}")
    # A unique marker identifies the fixture and its copies, including copies
    # whose directory ID differs from the display name.
    tag = "copy-check-" + uuid.uuid4().hex
    root = f'''set -eu
        cd "$HOME/SheepQA/sheep/instances"
        [[ -f ../../.guest-only && ! -L ../../.guest-only && ! -L "$HOME/SheepQA" &&
           ! -L "$HOME/SheepQA/sheep" && ! -L "$HOME/SheepQA/sheep/instances" ]] || exit 40
        tag={tag}
        mode={mode}
        team=woolteam{tag[-6:]}
    '''
    setup = root + r'''
        # A previous fixture can hold the only backup of the guest's settings.
        for saved in ../.shortcut-copy-check-* ../.copy-group-copy-check-* ../.workspace-copy-check-*; do
            [[ ! -e "$saved" && ! -L "$saved" ]] || exit 46
        done
        [[ ! -e wooltwin && ! -L wooltwin ]] || exit 41
        [[ ! -e WoolSource && ! -L WoolSource ]] || exit 42
        if [[ "$mode" == group ]] && plutil -extract groups.$team json -o - ../instgroups.json >/dev/null 2>&1; then
            exit 1
        fi
        mkdir WoolSource
        cd WoolSource
        touch "$tag"
        printf 'InstanceType=OneSix\nname=WoolSource\niconKey=grass\ntotalTimePlayed=123\n' > instance.cfg
        if [[ "$mode" == shortcut_game ]]; then
            # A clean, playable instance, without any of the copy test's fake saves.
            java="$HOME/SheepQA/runtime/java17/bin/java"
            test -x "$java" || exit 43
            printf '%s\n' '{"formatVersion":1,"components":[{"uid":"net.minecraft","version":"1.20.1","important":true}]}' > mmc-pack.json
            printf 'OverrideJavaLocation=true\nJavaPath=%s\nAutomaticJava=false\n' "$java" >> instance.cfg
            printf 'OverrideMemory=true\nMinMemAlloc=512\nMaxMemAlloc=2048\n' >> instance.cfg
            glfw="$HOME/SheepQA/runtime/qa-software-glfw.dylib"
            if [[ -f "$glfw" && ! -L "$glfw" ]]; then
                printf 'OverrideNativeWorkarounds=true\nUseNativeGLFW=true\nCustomGLFWPath=%s\n' "$glfw" >> instance.cfg
            fi
            mkdir .minecraft
            printf 'onboardAccessibility:false\nlang:en_us\nfullscreen:false\nrenderDistance:4\nsimulationDistance:5\n' > .minecraft/options.txt
            exit 0
        fi
        cp ../Seed/mmc-pack.json .
        mkdir -p .minecraft/{mods,config,saves/Example,screenshots,shaderpacks,resourcepacks}
        for path in mods/check config/check saves/Example/check screenshots/check shaderpacks/check resourcepacks/check options.txt servers.dat; do
            printf 'original' > ".minecraft/$path"
        done
        if [[ "$mode" == options ]]; then
            mkdir -p .minecraft/{coremods,texturepacks,server-resource-packs}
            for path in coremods/check texturepacks/check servers.dat_old server-resource-packs/check; do
                printf 'original' > ".minecraft/$path"
            done
        fi
    '''
    if unique or mode in ("hard", "symbolic", "shortcut", "shortcut_game", "appearance"):
        setup = setup.replace("wooltwin", destination(root))
    try:
        ui.shell(setup)
    except subprocess.CalledProcessError as error:
        conflicts = {41: "copy destination", 42: "source instance", 46: "settings backup"}
        if error.returncode in conflicts:
            ui.qa_fixture_blocked = True
            kind = conflicts[error.returncode]
            raise RuntimeError(f"A previous {kind} needs recovery. Its files were left in place.") from None
        raise RuntimeError(f"Copy fixture preparation failed (guest status {error.returncode})") from None
    try:
        yield root
    except (AssertionError, RuntimeError, TimeoutError):
        if mode == "shortcut_game":
            from .shortcut_game import check_failed_launch
            check_failed_launch(ui, root)
        raise
    finally:
        if ui.process and ui.process.poll() is None:
            ui.key("esc")
            ui.stop(app, menu=False)
        if getattr(ui, "qa_fixture_blocked", False):
            raise RuntimeError("Retained the fixture for guest settings recovery.")
        # A symbolic copy links the tag to the source. Only remove that copy
        # when its exact name, private configuration and link target all match.
        if mode in ("symbolic", "options"):
            with cleanup_guard(ui):
                ui.shell(root + r'''
                    name="woollink${tag: -6}"
                    if [[ -e "$name" || -L "$name" ]]; then
                        [[ -d "$name" && ! -L "$name" && -f "$name/instance.cfg" &&
                           ! -L "$name/instance.cfg" && -f "$name/$tag" ]] || exit 47
                        grep -Fxq "name=$name" "$name/instance.cfg"
                        if [[ -L "$name/$tag" ]]; then
                            [[ -d WoolSource && ! -L WoolSource && -f "WoolSource/$tag" &&
                               ! -L "WoolSource/$tag" && "$name/$tag" -ef "WoolSource/$tag" &&
                               "$(readlink "$name/$tag")" == "$PWD/WoolSource/$tag" ]] || exit 47
                        fi
                        rm -rf -- "$name"
                        [[ ! -e "$name" && ! -L "$name" ]] || exit 48
                    fi
                ''')
        # Remove linked destinations first, and never follow directory links.
        ui.shell(root + r'''
            for path in ./*; do
                [[ "$path" != ./WoolSource && -d "$path" && ! -L "$path" &&
                   -f "$path/$tag" && ! -L "$path/$tag" ]] || continue
                rm -rf -- "$path"
            done
            if [[ -e WoolSource || -L WoolSource ]]; then
                [[ -d WoolSource && ! -L WoolSource && -f "WoolSource/$tag" && ! -L "WoolSource/$tag" ]] || exit 44
                if [[ "$mode" == shortcut_game ]] && /usr/sbin/lsof -t +D WoolSource >/dev/null 2>&1; then exit 45; fi
                rm -rf -- WoolSource
            fi
            if [[ "$mode" == group ]]; then sync; fi
        ''')


@contextmanager
def copy_fixture(ui, app, mode):
    with fixture(ui, app, mode, unique=True) as root:
        if mode != "group":
            yield root
            return
        with preserve_settings(ui, app, root, groups=True):
            yield root


@contextmanager
def preserve_settings(ui, app, root, *, groups=False):
    """Keep backups outside instances, including those moved or deleted by a test."""
    from ..modpacks.archives import WAIT_FOR_EXIT

    settings = root + r"""
        settings="$HOME/Library/Application Support/SheepLauncher/workspace/launcher-settings.json"
        saved="../.workspace-$tag"
        test ! -L "$settings" && test ! -L "$saved" || exit 70
    """
    setup = settings + r"""
        set -o pipefail
        paths=("$settings")
        backups=("$saved/settings")
        source_guard() {
            [[ -d WoolSource && ! -L WoolSource && -f "WoolSource/$tag" && ! -L "WoolSource/$tag" ]] || exit 71
        }
        fingerprint() {
            stat -f '%d:%i' "$1"
            /usr/bin/shasum -a 256 < "$1"
        }
        destination_state() {
            [[ ! -L "$1" ]] || return 72
            if [[ -e "$1" ]]; then
                [[ -f "$1" && "$(stat -f %l "$1")" == 1 ]] || return 72
                stat -f '%d:%i:%m:%c:%z' "$1"
            else
                echo absent
            fi
        }
    """
    if groups:
        setup += r"""
            source_guard
            paths+=(../instgroups.json)
            backups+=("$saved/groups")
        """
    try:
        ui.shell(setup + r"""
            source_guard
            mkdir -m 700 "$saved"
            for i in "${!paths[@]}"; do
                path="${paths[i]}"
                backup="${backups[i]}"
                destination_state "$path" >/dev/null
                if [[ -f "$path" ]]; then
                    cp -p "$path" "$backup"
                    cmp -s "$path" "$backup"
                    fingerprint "$backup" > "$backup.revision"
                else
                    touch "$backup.absent"
                fi
            done
            touch "$saved/$tag"
        """)
    except (subprocess.SubprocessError, OSError):
        ui.qa_fixture_blocked = True
        raise RuntimeError("Could not verify the guest settings backup.") from None
    check = '[[ -d "$saved" && ! -L "$saved" && -f "$saved/$tag" && ! -L "$saved/$tag" ]] || exit 73\n'
    try:
        yield settings + check
    finally:
        ui.qa_fixture_blocked = True
        try:
            if ui.process and ui.process.poll() is None:
                if groups:
                    ui.key("esc")
                ui.stop(app, menu=False, timeout=35)
        finally:
            ui.shell(setup + check + "(cd ..\n" + WAIT_FOR_EXIT + ")\n" + r"""
                for i in "${!paths[@]}"; do
                    current[i]=$(destination_state "${paths[i]}")
                    backup="${backups[i]}"
                    [[ ! -L "$backup" && ! -L "$backup.absent" && ! -L "$backup.revision" ]] || exit 74
                    if [[ -f "$backup.absent" ]]; then
                        [[ ! -e "$backup" && ! -e "$backup.revision" ]] || exit 75
                    else
                        [[ -f "$backup" && -f "$backup.revision" ]] || exit 76
                        fingerprint "$backup" | cmp -s - "$backup.revision"
                    fi
                done
                if [[ ${#paths[@]} == 2 && -f "$saved/groups.absent" && -f ../instgroups.json ]]; then
                    test "$(plutil -extract groups.$team.instances.0 raw ../instgroups.json)" = "woollink${tag: -6}"
                fi
                for i in "${!paths[@]}"; do
                    path="${paths[i]}"
                    backup="${backups[i]}"
                    if [[ -f "$backup.absent" ]]; then
                        test "$(destination_state "$path")" = "${current[i]}"
                        if [[ -f "$path" ]]; then unlink "$path"; fi
                        test ! -e "$path"
                    else
                        staged=$(mktemp "$path.restore-XXXXXXXX")
                        cp -p "$backup" "$staged"
                        cmp -s "$backup" "$staged"
                        test "$(destination_state "$path")" = "${current[i]}"
                        mv -fh "$staged" "$path"
                        cmp -s "$backup" "$path"
                    fi
                done
                for backup in "${backups[@]}"; do
                    if [[ -f "$backup.absent" ]]; then
                        unlink "$backup.absent"
                    else
                        unlink "$backup"
                        unlink "$backup.revision"
                    fi
                done
                unlink "$saved/$tag"
                rmdir "$saved"
            """)
            ui.qa_fixture_blocked = False


def open_copy(ui, app, name, *, palette=False, keyboard=False):
    ui.launch(app)
    ax = ui.ax(app)
    ax.get_by_id("instance/WoolSource", name=SOURCE).click(45)
    ax.get_by_id("instance-sidebar", name="Selected instance: WoolSource").wait_until_visible()
    if palette:
        ax.get_by_id("open-command-palette").click()
        ax.get_by_id("command-palette").wait_until_visible()
        ax.get_by_id("palette-command-search", name="Search commands").fill("copy")
        ax.get_by_id("palette-copy-instance").click()
        picker = ax.get_by_id("palette-copy-instance-search", name="Search instances")
        picker.fill("woolsource")
        ax.get_by_id("palette-instance/WoolSource").click()
    else:
        ax.get_by_id("sidebar-copy").click()
    ax.get_by_id("copy-instance-dialog", name="Copy Instance: " + SOURCE).wait_until_visible()
    if palette:
        if not {"AXWindow", "id"}.issubset(ax.get_by_id("copy-instance-dialog").inspect()):
            raise AssertionError("Expected the palette copy dialog to be accessible.")
    field = ax.within("copy-instance-dialog").get_by_id("copy-instance-name", name="Instance name")
    field.run("value", value=SOURCE + " - Copy")
    if not {"AXTextField", "id"}.issubset(field.inspect()):
        raise AssertionError("Expected an accessible copy name field.")
    field.focus()
    if keyboard:
        ui.command_key("a")
        ui.type(name)
        field.run("value", value=name)
    else:
        field.fill(name)
    return ax


def exercise(ui, app, mode):
    artwork = creation_fixture(ui) if mode == "group" else nullcontext((None, None, None))
    with copy_fixture(ui, app, mode) as root, artwork as (_, _, icon):
        if icon is not None:
            ui.shell(root + f"""test -f "WoolSource/$tag" && sed -i '' 's/^iconKey=grass$/iconKey={icon}/' WoolSource/instance.cfg""")
        name = destination(root)
        ax = open_copy(ui, app, name, palette=mode == "group", keyboard=mode == "files")
        if mode == "selective":
            for key in ("copySaves", "copyMods", "keepPlaytime"):
                toggle = ax.get_by_id("copy-content/" + key)
                toggle.expect_checked()
                toggle.click()
        elif mode in ("hard", "symbolic"):
            choice = ax.get_by_id(f"copy-{mode}-links", name=f"Use {mode} links")
            choice.click()
            choice.expect_checked()
            ax.get_by_id("copy-protect-saves").expect_checked()
            ax.get_by_id("copy-recursive").expect_checked()
            ax.get_by_id("copy-content/keepPlaytime").expect_checked()
        elif mode == "clone":
            ax.get_by_id("copy-clone").click()
            ax.get_by_id("copy-clone").expect_checked()
        elif mode == "group":
            change_icon = ax.get_by_id("copy-icon", name="Change Icon")
            if not {"AXButton", "id", "AXPress"}.issubset(change_icon.wait_until_actionable().inspect()):
                raise AssertionError("Copy icon button is missing its accessible action")
            change_icon.click()
            ax.get_by_id("instance-icon-dialog").wait_until_visible()
            ax.get_by_id("instance-icon-add").wait_until_actionable()
            ax.get_by_id("instance-icon-built-in/stone").expect_absent()
            ax.get_by_id("instance-icon-built-in/grass", name="Sheep · Default").click()
            ax.get_by_id("instance-icon-done").click()
            ax.get_by_id("copy-instance-dialog").wait_until_visible()
            change_icon.click()
            ax.get_by_id("instance-icon-built-in/grass", name="Sheep · Default, selected").wait_until_visible()
            ax.get_by_id("instance-icon-done").wait_until_actionable().click()
            ax.get_by_id("copy-group").click()
            ax.get_by_id("copy-new-group").click()
            team = ui.shell(root + 'printf %s "$team"')
            if not (team.startswith("woolteam") and len(team) == 14 and team.isalnum()):
                raise AssertionError("Invalid synthetic group fixture")
            ax.get_by_id("copy-instance-submit").expect_disabled()
            ax.get_by_id("copy-group-name", name="Group name").fill(team)
        ax.get_by_id("copy-instance-name", name="Instance name").run("value", value=name)
        if mode in ("files", "group"):
            ax.get_by_id("copy-instance-submit", name="Copy Instance").click()
        else:
            ui.key("enter")
        deadline = time.monotonic() + 18
        while ui.shell(root + f'test -f {name}/instance.cfg && echo yes || echo no') != "yes":
            if time.monotonic() > deadline:
                raise TimeoutError("No committed instance with the requested copy name")
            time.sleep(.4)
        ui.ax(app).get_by_id("instance/" + name).wait_until_visible()
        ui.stop(app, menu=False)
        if mode == "group":
            if ui.shell(root + 'plutil -extract groups.$team.instances.0 raw ../instgroups.json 2>/dev/null || true') != name:
                raise AssertionError("Copy was not added to the chosen group")
            ui.shell(root + f"""
                grep -Fxq iconKey=grass {name}/instance.cfg
                grep -Fxq iconKey={icon} WoolSource/instance.cfg
            """)
        verify(ui, root, mode, name)


def guard_copy(ui, app):
    with copy_fixture(ui, app, "guard") as root:
        name = destination(root)
        original, changed = str(uuid.uuid4()), str(uuid.uuid4())
        root += f"""
            dest={name}
            cfg=WoolSource/instance.cfg
            test -f "WoolSource/$tag" && test ! -L "WoolSource/$tag" && test ! -L "$cfg" || exit 1
        """
        untouched = root + """
            test ! -e "$dest" && test ! -L "$dest" || exit 1
            grep -qx totalTimePlayed=123 "$cfg"
            test "$(cat WoolSource/.minecraft/saves/Example/check)" = original
            test "$(cat WoolSource/.minecraft/mods/check)" = original
        """
        ui.shell(untouched + f'echo "uuid={original}" >> "$cfg"')
        ax = open_copy(ui, app, name)
        modal = ax.get_by_id("copy-instance-dialog")
        dialog = ax.within("copy-instance-dialog")
        submit = dialog.get_by_id("copy-instance-submit", name="Copy Instance")
        cancel = dialog.get_by_id("copy-instance-cancel", name="Cancel")
        for action in (submit, cancel):
            if not {"AXButton", "id", "AXPress"}.issubset(action.wait_until_actionable().inspect()):
                raise AssertionError("Copy dialog button is missing its AX action")
        field = dialog.get_by_id("copy-instance-name", name="Instance name")
        field.fill("")
        submit.expect_disabled()
        field.fill(".")
        submit.click()
        dialog.get_by_id("copy-instance-error", name="Choose a valid instance name and group.").wait_until_visible()
        field.fill(name)
        dialog.get_by_id("copy-instance-error").expect_absent()
        dialog.get_by_id("copy-select-all").click()
        dialog.get_by_id("copy-icon").click()
        ax.get_by_id("instance-icon-add").wait_until_actionable()
        ax.get_by_id("instance-icon-done").click()
        dialog.get_by_id("copy-content/copyMods").click()
        cancel.click()
        modal.expect_absent()
        ui.shell(untouched + f'grep -Fxq "uuid={original}" "$cfg"')
        ax.get_by_id("sidebar-copy").click()
        modal.wait_until_visible()
        dialog.get_by_id("copy-select-all").expect_checked()
        field.run("value", value=SOURCE + " - Copy")
        field.fill(name)
        ui.shell(untouched + f"""
            sed -i '' 's/^uuid={original}$/uuid={changed}/' "$cfg"
            grep -Fxq "uuid={changed}" "$cfg"
        """)
        submit.click()
        dialog.get_by_id("copy-instance-error", name="The requested instance has changed. Reopen the editor.").wait_until_visible()
        cancel.click()
        modal.expect_absent()
        ui.stop(app, menu=False)
        for restarted in (False, True):
            if restarted:
                ui.launch(app)
                ax.get_by_id("instance/WoolSource", name=SOURCE).wait_until_visible(45)
                ax.get_by_id("instance/" + name).expect_absent()
                ui.stop(app, menu=False)
            ui.shell(untouched + f'grep -Fxq "uuid={changed}" "$cfg"')


def verify(ui, root, mode, name="wooltwin"):
    # Check filesystem identity and persistence independently of UI status.
    try:
        issues = ui.shell(root + r'''
            check=51
            issues=
            trap 'exit "$check"' ERR
            test -f "wooltwin/$tag"
            grep -qx name=WoolSource WoolSource/instance.cfg
            grep -qx name=wooltwin wooltwin/instance.cfg
            check=52
            src_id=$(sed -n 's/^uuid=//p' WoolSource/instance.cfg)
            dst_id=$(sed -n 's/^uuid=//p' wooltwin/instance.cfg)
            [[ -n "$dst_id" && "$src_id" != "$dst_id" ]] || exit "$check"
            [[ ! wooltwin/instance.cfg -ef WoolSource/instance.cfg ]] || exit "$check"
            src=WoolSource/.minecraft
            dst=wooltwin/.minecraft
            check=53
            for path in screenshots/check shaderpacks/check resourcepacks/check options.txt servers.dat; do
                cmp "$src/$path" "$dst/$path"
            done
            check=54
            if [[ "$mode" == selective ]]; then
                [[ ! -e "$dst/saves/Example/check" && ! -e "$dst/config/check" && ! -e "$dst/mods/check" ]] || exit "$check"
                if grep -Eq '^totalTimePlayed=[1-9]' wooltwin/instance.cfg; then exit 1; fi
            else
                check=55
                grep -qx totalTimePlayed=123 wooltwin/instance.cfg || issues="$issues playtime"
                cmp -s "$src/mods/check" "$dst/mods/check" || issues="$issues mods"
                check=56
                if ! cmp -s "$src/saves/Example/check" "$dst/saves/Example/check"; then
                    issues="$issues missing-world"
                elif [[ "$src/saves/Example/check" -ef "$dst/saves/Example/check" ]]; then
                    issues="$issues shared-world"
                else
                    printf 'copy' > "$dst/saves/Example/check"
                fi
                check=57
                case "$mode" in
                    hard) [[ ! -L "$dst/mods/check" && "$dst/mods/check" -ef "$src/mods/check" ]] || exit "$check" ;;
                    symbolic) [[ -L "$dst/mods/check" && "$dst/mods/check" -ef "$src/mods/check" ]] || exit "$check" ;;
                    *) [[ ! "$dst/mods/check" -ef "$src/mods/check" ]] || exit "$check" ;;
                esac
            fi
            [[ "$(cat "$src/saves/Example/check")" == original ]] || exit "$check"
            [[ "$(cat "$src/mods/check")" == original ]] || exit "$check"
            grep -qx totalTimePlayed=123 WoolSource/instance.cfg
            printf '%s' "$issues"
        '''.replace('wooltwin', name))
        if issues:
            known = {"playtime", "mods", "missing-world", "shared-world"}
            failures = sorted(set(issues.split()) & known)
            raise AssertionError(f"{mode} copy mismatch in {', '.join(failures) or 'fixture'}")
    except subprocess.CalledProcessError as error:
        step = {51: "names and marker", 52: "UUID and private config", 53: "included files",
                54: "exclusions", 55: "playtime and mods", 56: "save independence",
                57: "link type or source integrity"}.get(error.returncode, "copy checks")
        raise AssertionError(f"{mode} failed at {step}") from None
