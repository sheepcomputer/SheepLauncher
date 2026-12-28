# SPDX-License-Identifier: GPL-3.0-only
"""Restore the last explicit Sheep library selection by stable instance ID."""
import subprocess
import uuid

from ..workspace import tab_count


def selected(ax, key, name, *, click=False):
    tile = ax.get_by_id("instance/" + key, name=name)
    tile.wait_until_actionable(45)
    if click:
        tile.click()
    print("Selection checking", name, "after click" if click else "without click", flush=True)
    # AccessKit macOS gates AXSelected on item-like roles. An AXButton has
    # no selected state there, so require the matching selected sidebar.
    traits = tile.inspect()
    if "AXButton" in traits:
        print("Selection via AX sidebar because AXButton lacks AXSelected", flush=True)
    else:
        tile.expect_selected()
    ax.get_by_id("instance-sidebar", name="Selected instance: " + name).wait_until_visible()


def persisted(ui, base, key):
    try:
        ui.shell(base + r'''
            test -f "$settings" && test ! -L "$settings" || exit 65
        ''' + (f'''test "$(plutil -extract selected_instance raw "$settings")" = {key}''' if key else
               r'''grep -Eq '"selected_instance"[[:space:]]*:[[:space:]]*null([,[:space:]]|$)' "$settings"'''))
    except subprocess.CalledProcessError:
        raise AssertionError("Saved library selection did not match the expected ID or null state.") from None


def exercise(ui, app):
    if app != "sheep":
        raise ValueError("Only Sheep is supported")
    ident = uuid.uuid4().hex
    base = "tag=selection-" + ident + r'''
        set -eu
        umask 077
        cd "$HOME/SheepQA/sheep/instances"
        test -f ../../.guest-only
        settings="$HOME/Library/Application Support/SheepLauncher/workspace/launcher-settings.json"
        backup="$settings.$tag"
        localcfg="${settings%/*}/library/launcher.cfg"
        savedcfg="$localcfg.$tag"
        session="../workspace-session-v1.json"
        session_backup="$session.$tag"
        savedtabs="$session.$tag.enabled"
        fixture=ZuluSelection${tag#selection-}
        first=AAASelection${tag#selection-}
    '''
    fixture = "ZuluSelection" + ident
    first = "AAASelection" + ident
    remove = r'''
        if [[ -e "$fixture" ]]; then
            test -d "$fixture" && test ! -L "$fixture" && test -f "$fixture/$tag" || exit 67
            rm -rf -- "$fixture"
            test ! -e "$fixture"
        fi
    '''
    previous = ui.shell(base + r'''
        if [[ -e "$fixture" || -L "$fixture" || -e "$first" || -L "$first" ]]; then echo occupied; exit; fi
        if [[ -e "$backup" || -L "$backup" || -L "$settings" ]]; then echo unsafe; exit; fi
        if [[ ! -f "$localcfg" || -L "$localcfg" || -e "$savedcfg" || -L "$savedcfg" ]]; then echo unsafe; exit; fi
        if [[ -e "$savedtabs" || -L "$savedtabs" ]]; then echo unsafe; exit; fi
        if [[ -e "$session_backup" || -L "$session_backup" || -L "$session" ]]; then echo unsafe; exit; fi
        if ! grep -qx 'name=WoolTest' Seed/instance.cfg; then echo seed; exit; fi
        if [[ -e "$settings" ]]; then
            test -f "$settings"
            cp -p "$settings" "$backup"
            printf 'saved '
        else
            printf 'absent '
        fi
        if test -f "$session"; then echo saved; else echo absent; fi
    ''')
    states = previous.split()
    if len(states) != 2 or any(state not in ("saved", "absent") for state in states):
        reason = previous if previous in ("occupied", "unsafe", "seed") else "unknown"
        raise RuntimeError(f"Could not safely snapshot the workspace settings ({reason})")
    previous, previous_session = states
    try:
        ui.shell(base + r'''
            cp -p "$localcfg" "$savedcfg"
            sed -i '' '/^RestoreWorkspace=/d' "$localcfg"
            printf '\nRestoreWorkspace=true\n' >> "$localcfg"
            if test -f "$session"; then mv -- "$session" "$session_backup"; fi
            mkdir "$fixture"
            touch "$fixture/$tag"
            mkdir "$fixture/.minecraft"
            cp Seed/mmc-pack.json "$fixture/"
            printf 'InstanceType=OneSix\nname=ZuluOriginal\niconKey=grass\n' > "$fixture/instance.cfg"
            printf '{}\n' > "$settings"
        ''')
        ui.launch(app)
        ax = ui.ax(app)
        selected(ax, "Seed", "WoolTest", click=True)
        persisted(ui, base, "Seed")
        ui.click("Tab", exact=True)
        ui.click("New Tab")
        tab_count(ui, 2)
        selected(ax, fixture, "ZuluOriginal", click=True)
        persisted(ui, base, fixture)
        ui.click("Tab", exact=True)
        ui.click("Close Tab")
        tab_count(ui, 1)
        selected(ax, "Seed", "WoolTest")
        persisted(ui, base, fixture)
        print("Selection independent across panes and last explicit choice saved", flush=True)
        ui.stop(app, menu=False)
        ui.launch(app)
        ax = ui.ax(app)
        selected(ax, "Seed", "WoolTest")
        tab_count(ui, 1)
        ui.click("Tab", exact=True)
        ui.click("New Tab")
        selected(ax, fixture, "ZuluOriginal", click=True)
        ui.stop(app, menu=False)
        ui.shell(base + r'''
            test -f "$fixture/$tag" && test ! -L "$fixture/instance.cfg" || exit 67
            sed -i '' 's/^name=ZuluOriginal$/name=ZuluRenamed/' "$fixture/instance.cfg"
        ''')
        ui.launch(app)
        selected(ui.ax(app), fixture, "ZuluRenamed")
        persisted(ui, base, fixture)
        print("Selection restored by stable ID after display name change", flush=True)
        ui.stop(app, menu=False)
        ui.shell(base + r'''
            test -f "$session" && test ! -L "$session" || exit 1
            cp -p "$session" "$savedtabs"
            sed -i '' 's/^RestoreWorkspace=true$/RestoreWorkspace=false/' "$localcfg"
            grep -qx 'RestoreWorkspace=false' "$localcfg"
        ''')
        ui.launch(app)
        ui.ax(app).get_by_id("instance/Seed").wait_until_actionable(45)
        tab_count(ui, 1)
        ui.ax(app).get_by_id("instance-sidebar", name="Selected instance: ZuluRenamed").expect_absent()
        ui.stop(app, menu=False)
        ui.shell(base + r'''
            cmp -s "$session" "$savedtabs"
            sed -i '' 's/^RestoreWorkspace=false$/RestoreWorkspace=true/' "$localcfg"
            grep -qx 'RestoreWorkspace=true' "$localcfg"
        ''')
        print("Disabling restoration opened a fresh tab and left the saved workspace intact.", flush=True)
        ui.shell(base + remove + r'''
            mkdir "$first"
            touch "$first/$tag"
            mkdir "$first/.minecraft"
            cp Seed/mmc-pack.json "$first/"
            printf 'InstanceType=OneSix\nname=AAAFirst\niconKey=grass\n' > "$first/instance.cfg"
        ''')
        ui.launch(app)
        ui.ax(app).get_by_id("instance/Seed").wait_until_actionable(45)
        persisted(ui, base, None)
        print("Selection missing ID cleared on disk", flush=True)
        selected(ui.ax(app), first, "AAAFirst")
        ui.ax(app).get_by_id("instance/" + fixture).expect_absent()
        ui.stop(app, menu=False)
        persisted(ui, base, None)
        print("Selection fell back to the first sorted tile and missing saved ID was cleared", flush=True)
    finally:
        if ui.process and ui.process.poll() is None:
            ui.stop(app, menu=False)
        ui.shell(base + r'''
            test ! -L "$savedcfg" && test ! -L "$localcfg" && test ! -L "$savedtabs" || exit 67
            if test -f "$savedcfg"; then
                cp -p "$savedcfg" "$localcfg"
                cmp -s "$savedcfg" "$localcfg"
                rm -- "$savedcfg"
            fi
            rm -f -- "$savedtabs"
            test ! -L "$settings" || exit 67
        ''' + (r'''
            test -f "$backup" && test ! -L "$backup" || exit 67
            cp -p "$backup" "$settings"
            cmp -s "$settings" "$backup"
            rm -- "$backup"
        ''' if previous == "saved" else r'''
            rm -f -- "$settings"
            test ! -e "$settings"
        ''') + r'''
            test ! -L "$session" || exit 67
            if test -f "$session_backup"; then
                mv -f -- "$session_backup" "$session"
            fi
        ''' + ('rm -f -- "$session"\n' if previous_session == "absent" else '') + remove + 'fixture=$first\n' + remove)
        print("Selection fixture removed and original workspace settings restored", flush=True)
