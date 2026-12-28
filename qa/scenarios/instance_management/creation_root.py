# SPDX-License-Identifier: GPL-3.0-only
"""Verify creation into a configured instance folder and the remembered choice."""

from contextlib import contextmanager
import uuid

from .creation_icon import open_form


@contextmanager
def configured_root(ui, app, prefix_type):
    prefix = prefix_type + uuid.uuid4().hex[:12]
    base = f"prefix={prefix}\n" + r'''
        set -eu
        umask 077
        cd "$HOME/SheepQA/sheep"
        test -f ../.guest-only && test ! -L ../.guest-only && test -f instances/Seed/instance.cfg || exit 71
        prefs=sheeplauncher.cfg
        guard=".$prefix"
        extra="$prefix-root"
        test -f "$prefs" && test ! -L "$prefs" && test ! -L instances || exit 72
        test ! -L "$guard" && test ! -L "$extra" || exit 73
    '''
    ui.shell(base + r'''
        mkdir "$guard"
        sed -n '/^AdditionalInstanceDirs=/p; /^LastUsedInstDirForNewInstance=/p' "$prefs" > "$guard/roots"
        mkdir "$extra"
        touch "$extra/$prefix"
    ''')
    try:
        ui.shell(base + r'''
            test "$(head -1 "$prefs")" = '[General]'
            sed -i '' '/^AdditionalInstanceDirs=/d; /^LastUsedInstDirForNewInstance=/d' "$prefs"
            printf 'AdditionalInstanceDirs=[\\"%s\\"]\n' "$extra" > "$guard/configured-roots"
            sed -i '' "1r $guard/configured-roots" "$prefs"
        ''')
        yield base, prefix
    finally:
        if ui.process and ui.process.poll() is None:
            ui.stop(app, menu=False)
        ui.shell(base + r'''
            test -f "$guard/roots" && test ! -L "$guard/roots" || exit 74
            sed -i '' '/^AdditionalInstanceDirs=/d; /^LastUsedInstDirForNewInstance=/d' "$prefs"
            sed -i '' "1r $guard/roots" "$prefs"
            sed -n '/^AdditionalInstanceDirs=/p; /^LastUsedInstDirForNewInstance=/p' "$prefs" | cmp -s "$guard/roots" - || exit 88
            for root in "$extra" "$guard/held"; do
                if [[ -e "$root" ]]; then
                    test ! -L "$root" && test -f "$root/$prefix" && test ! -L "$root/$prefix" || exit 75
                    chmod u+rwx "$root"
                    rm -rf -- "$root"
                fi
            done
            rm -rf -- "$guard"
        ''')


def refresh_secondary(ui, app):
    from ..accounts.instance_profile import select_instance
    from ..launching.stop import preserve_workspace
    from ..modpacks.archives import single_pane
    from ..launcher_settings.sorting import preferences
    from .restore_selection import persisted, selected

    with (single_pane(ui, app), preserve_workspace(ui, app, playable=False) as root,
          preferences(ui, app, root) as local, configured_root(ui, app, "woolwatch") as (base, prefix)):
        ui.shell(local + r"""
            sed -i '' '/^RestoreWorkspace=/d' "$localcfg"
            printf '\nRestoreWorkspace=true\n' >> "$localcfg"
            grep -qx 'RestoreWorkspace=true' "$localcfg"
        """)
        base += f"identity={uuid.uuid4().hex}\n"
        ui.shell(base + r"""
            mkdir "$extra/$prefix-probe"
            cp instances/Seed/mmc-pack.json "$extra/$prefix-probe/"
            printf 'InstanceType=OneSix\nname=000 Canopy\nuuid=%s\n' "$identity" > "$extra/$prefix-probe/instance.cfg"
            cp "$extra/$prefix-probe/instance.cfg" "$guard/before"
        """)
        ax = select_instance(ui, app)
        card = ax.get_by_id("instance/" + prefix + "-probe", name="000 Canopy")
        card.wait_until_visible(30)
        for item, destination in (('"$extra"', '"$guard/held"'),
                                  ('"$extra/$prefix-probe"', '"$guard/probe"')):
            ui.shell(base + f"""
                test -d {item} && test ! -L {item} && test ! -e {destination} || exit 81
                mv {item} {destination}
            """)
            card.expect_absent(15)
            selected(ax, "WoolSource", "WoolSource")
            ax.get_by_id("launcher-error-dialog").expect_absent()
            ui.shell(base + f"""
                test ! -e {item} && test ! -L {item} || exit 82
                mv {destination} {item}
            """)
            card.wait_until_visible(20)
            selected(ax, "WoolSource", "WoolSource")
            ax.get_by_id("launcher-error-dialog").expect_absent()
        persisted(ui, local, "WoolSource")
        ui.stop(app, menu=False)
        ui.launch(app)
        card.wait_until_visible(45)
        selected(ax, "WoolSource", "WoolSource")
        persisted(ui, local, "WoolSource")
        ui.stop(app, menu=False)
        ui.shell(base + r"""
            cmp -s "$guard/before" "$extra/$prefix-probe/instance.cfg"
            grep -Fxf "$guard/configured-roots" "$prefs" > /dev/null
        """)
        print("Restored an entire secondary root and its individual card in place, then verified restart.", flush=True)


def root_menu(ax):
    ax.get_by_id("creation-root").click()


def choose_extra(ax):
    extra = ax.get_by_id("creation-root/1")
    extra.wait_until_actionable()
    if not {"AXRadioButton", "id", "AXPress"}.issubset(extra.inspect()):
        raise AssertionError("Expected an identified instance folder radio button.")
    extra.click()
    root_menu(ax)
    extra.expect_checked()
    root_menu(ax)


def exercise(ui, app):
    with configured_root(ui, app, "woolroot") as (base, prefix):
        ui.launch(app)
        ax = ui.ax(app)
        primary = ax.get_by_id("creation-root/0")
        extra = ax.get_by_id("creation-root/1")

        open_form(ui, ax, prefix + "-cancel")
        root_menu(ax)
        primary.expect_checked()
        print("Folder QA primary checked.", flush=True)
        choose_extra(ax)
        ax.get_by_id("close-dialog").click()
        extra.expect_absent()
        ui.shell(base + 'test ! -e "$extra/$prefix-cancel" && test ! -e "instances/$prefix-cancel"')

        print("Folder QA canceled selection.", flush=True)
        submit = open_form(ui, ax, prefix + "-stale")
        root_menu(ax)
        primary.expect_checked()
        print("Folder QA primary checked.", flush=True)
        choose_extra(ax)
        ui.shell(base + 'mv "$extra" "$guard/held"')
        submit.click()
        ax.get_by_id("creation-error", name="The selected instance folder is no longer available.").wait_until_visible()
        ax.get_by_id("close-dialog").click()
        ax.get_by_id("creation-dialog").expect_absent()
        ax.get_by_id("creation-error").expect_absent()
        ax.get_by_id("launcher-error-dialog").expect_absent()
        ui.shell(base + 'test ! -e "$extra" && test ! -L "$extra" && mv "$guard/held" "$extra"')
        ax.get_by_id("instance/Seed").wait_until_visible()
        ax.get_by_id("command-palette").expect_absent()
        ax.get_by_id("open-command-palette").wait_until_actionable()

        print("Folder QA stale rejection verified.", flush=True)
        name = prefix + "-saved"
        submit = open_form(ui, ax, name, palette=True)
        root_menu(ax)
        primary.expect_checked()
        print("Folder QA primary checked.", flush=True)
        choose_extra(ax)
        submit.click()
        ax.get_by_id("instance/" + name).wait_until_visible(60)
        ui.stop(app, menu=False)
        ui.shell(base + r'''
            grep -Fxq "name=$prefix-saved" "$extra/$prefix-saved/instance.cfg"
            test -f "$extra/$prefix-saved/mmc-pack.json"
            test ! -e "instances/$prefix-saved"
            test ! -e "instances/$prefix-cancel" && test ! -e "$extra/$prefix-cancel" || exit 76
            test ! -e "instances/$prefix-stale" && test ! -e "$extra/$prefix-stale" || exit 77
        ''')

        print("Folder QA extra root persisted files.", flush=True)
        ui.launch(app)
        ax.get_by_id("instance/" + name).wait_until_visible(45)
        open_form(ui, ax, prefix + "-cancel")
        root_menu(ax)
        extra.expect_checked()
        root_menu(ax)
        ax.get_by_id("close-dialog").click()
        ui.stop(app, menu=False)

        ui.shell(base + """
            mkdir -p "$extra/.tmp"
            test -d "$extra/.tmp" && test ! -L "$extra/.tmp" || exit 91
            mv "$extra/.tmp" "$guard/real-staging"
            mkdir "$guard/linked-staging"
            ln -s "$PWD/$guard/linked-staging" "$extra/.tmp"
        """)
        ui.launch(app)
        open_form(ui, ax, prefix + "-cancel")
        root_menu(ax)
        primary.expect_checked()
        print("Folder QA primary checked.", flush=True)
        extra.expect_absent()
        root_menu(ax)
        ax.get_by_id("close-dialog").click()
        ui.stop(app, menu=False)
        ui.shell(base + """
            test -L "$extra/.tmp" && test -z "$(ls -A "$guard/linked-staging")" || exit 92
            unlink "$extra/.tmp"
            mv "$guard/real-staging" "$extra/.tmp"
        """)
        print("Folder QA linked staging excluded.", flush=True)

        ui.shell(base + '''sed -i '' '/^AdditionalInstanceDirs=/d' "$prefs"''')
        ui.launch(app)
        open_form(ui, ax, prefix + "-cancel")
        root_menu(ax)
        primary.expect_checked()
        print("Folder QA primary checked.", flush=True)
        extra.expect_absent()
        root_menu(ax)
        ax.get_by_id("close-dialog").click()
        ui.stop(app, menu=False)
        print("Selected root, restart default, stale destination, and cancellation verified.", flush=True)
