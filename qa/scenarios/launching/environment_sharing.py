# SPDX-License-Identifier: GPL-3.0-only
"""Round-trip a saved environment through the two macOS file panels."""
import shlex
import time
import uuid

from .environments import SAVED, card_id, environment_fixture, library_groups, manager, new_pair, open_environments, overview, page, popup, quiet
from ..modpacks.archives import native
from .environment_menus import card_action


def exercise(ui, app):
    with environment_fixture(ui, app) as base, library_groups(ui, app, base):
        # The copy fixture also removes sibling instances bearing its private tag.
        peer = "WoolPeer" + uuid.uuid4().hex[:10]
        base += f"peer={peer}\n"
        ui.shell(base + r"""
            mkdir "$peer"
            touch "$peer/$tag"
            cp WoolSource/mmc-pack.json "$peer/"
            printf 'InstanceType=OneSix\nname=%s\n' "$peer" > "$peer/instance.cfg"
        """)
        ax = open_environments(ui, app)
        new_pair(ax)
        ax.get_by_id("environment-0-edit").click()
        from .environment_preview import switch_profile
        overview(ax)
        page(ax, "Accounts")
        switch_profile(ui, ax, base + SAVED, peer)
        ui.key("esc")
        ax.get_by_id("environment-0-export").wait_until_visible()
        ui.shell(base + SAVED + 'test -n "$(get players.0.account_id)"')
        folder = "/private/tmp/sheepshare" + uuid.uuid4().hex
        ui.shell("mkdir -m 700 " + shlex.quote(folder))
        filename = "woolexport" + uuid.uuid4().hex + ".json"
        path = folder + "/" + filename
        bad = folder + "/invalid.json"
        check = base + "\nportable=" + shlex.quote(path) + "\n"
        try:
            ui.shell("printf '{}' > " + shlex.quote(bad))
            load = ax.get_by_id("environment-import")
            original = load.frame()
            load.click()
            native(ui, bad, chooser=ax.get_by_role("AXButton", name="Open"))
            popup(ax, "Invalid environment file.", dismiss=True)
            if load.frame() != original:
                raise AssertionError("Invalid import shifted the manager controls")
            ui.shell(check + SAVED + 'test -n "$(get players.0.account_id)"')
            save = ax.get_by_role("AXButton", name="Save")
            ui.shell(check + SAVED + 'test ! -e "${envs%/*}/Wool QA.json"')
            ax.get_by_id("environment-0-export").click()
            save.wait_until_actionable()
            ui.key("esc")
            ax.get_by_id("environment-0-export").wait_until_actionable()
            ui.shell(check + SAVED + 'test ! -e "${envs%/*}/Wool QA.json"')
            ax.get_by_id("environment-0-export").click()
            save.click()
            ax.get_by_id("environment-0-export").wait_until_actionable(20)
            quiet(ax)
            ax.get_by_name("Environment exported").expect_absent(0)
            ui.shell(check + SAVED + r"""
                saved="${envs%/*}/Wool QA.json"
                for i in {1..50}; do test ! -f "$saved" || break; sleep .1; done
                test -f "$saved" && test ! -L "$saved" || exit 82
                test "$(plutil -extract environment.id raw -o - "$saved")" = "$(get id)" || exit 86
                mv "$saved" "$portable"
                ! grep -q account_id "$portable" || exit 83
                doc=$portable
                test "$(get players.0.instance_uuid)" = "$uuid"
                test "$(get layout)" = primary-with-sidebar
            """)
            ui.key("alt-w")
            ax.get_by_id(card_id(ax)).wait_until_actionable()
            card_action(ax, "export")
            save.click()
            save.expect_absent()
            quiet(ax)
            ax.get_by_name("Environment exported").expect_absent(0)
            ui.shell(check + SAVED + r"""
                saved="${envs%/*}/Wool QA.json"
                for i in {1..50}; do test ! -f "$saved" || break; sleep .1; done
                test -f "$saved" && test ! -L "$saved" || exit 90
                cmp -s "$saved" "$portable" || exit 91
                rm -f "$saved"
                test -n "$(get players.0.account_id)"
            """)
            manager(ax)
            for cancel in (True, False):
                ax.get_by_id("environment-import").click()
                native(ui, path, chooser=ax.get_by_role("AXButton", name="Open"))
                page(ax, "General", default=True)
                ax.get_by_id("environment-accept-import").wait_until_actionable()
                time.sleep(.6)
                quiet(ax)
                ax.get_by_name("Review instances and accounts. Editing saves a new copy automatically.").expect_absent(0)
                ui.shell(check + SAVED)
                if cancel:
                    ui.key("esc")
                    ax.get_by_id("environment-0-edit").wait_until_visible()
                    ui.shell(check + SAVED)
                else:
                    ax.get_by_id("environment-name").fill("Wool QA Imported")
                    time.sleep(.7)
                    ui.shell(check + 'set -- "$envs"/*.json; test "$#" = 2')
                    ui.key("esc")
                    ax.get_by_id("environment-1-edit").wait_until_visible()
            ui.stop(app, menu=False)
            ui.shell(check + r"""
                set -- "$envs"/*.json
                test "$#" = 2 || exit 84
                get() { plutil -extract "environment.$1" raw -o - "$doc"; }
                doc=$portable
                original=$(get id)
                first=$(get players.0.id)
                second=$(get players.1.id)
                doc="$envs/$original.json"
                test "$(get name)" = "Wool QA"
                test -n "$(get players.0.account_id)"
                for file in "$@"; do
                    test "$file" = "$doc" || imported=$file
                done
                doc=$imported
                test "$(get name)" = "Wool QA Imported"
                test "$(get layout)" = primary-with-sidebar
                test "$(get players.0.name)" = First
                test "$(get players.1.name)" = Second
                ! grep -q account_id "$doc" || exit 85
                test "$(printf '%s\n' "$original" "$first" "$second" "$(get id)" "$(get players.0.id)" "$(get players.1.id)" | sort -u | wc -l)" -eq 6
            """)
            ax = open_environments(ui, app)
            ax.get_by_id("environment-1-edit").wait_until_visible()
            ax.get_by_id("environment-import").click()
            native(ui, path, chooser=ax.get_by_role("AXButton", name="Open"))
            page(ax, "General", default=True)
            accept = ax.get_by_id("environment-accept-import").wait_until_actionable()
            time.sleep(.6)
            ui.shell(check + 'set -- "$envs"/*.json; test "$#" = 2')
            accept.click()
            accept.expect_absent()
            quiet(ax)
            ui.shell(check + r'''
                set -- "$envs"/*.json
                test "$#" = 3 || exit 87
                get() { plutil -extract "environment.$1" raw -o - "$doc"; }
                doc=$portable
                original=$(get id)
                seen=0
                for doc in "$@"; do
                    test "$(get id)" != "$original" || continue
                    ! grep -q account_id "$doc" || exit 88
                    if test "$(get name)" = "Wool QA"; then
                        cmp -s "$doc" "$portable" && exit 89
                        test "$(get layout)" = primary-with-sidebar
                        test "$(get players.0.name)" = First && test "$(get players.1.name)" = Second
                        seen=1
                    fi
                done
                test "$seen" = 1
            ''')
        finally:
            ui.shell("rm -f -- " + shlex.quote(path) + " " + shlex.quote(bad) + " && rmdir " + shlex.quote(folder))
