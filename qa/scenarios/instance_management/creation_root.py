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


@contextmanager
def isolated_roots(ui, app, *, empty_groups=False):
    from ..fixture_files import cleanup_guard, preserve_workspace
    from ..modpacks.archives import single_pane

    with single_pane(ui, app), preserve_workspace(ui, app, config=True, empty_groups=empty_groups):
        label = "woolroots" + uuid.uuid4().hex[:12]
        base = f"label={label}\n" + r"""
            set -euo pipefail
            umask 077
            cd "$HOME/SheepQA/sheep"
            [[ -f ../.guest-only && ! -L ../.guest-only && ! -L ../sheep && ! -L "$HOME/SheepQA" ]] || exit 80
            cfg=sheeplauncher.cfg
            [[ -f "$cfg" && ! -L "$cfg" && -f instances/Seed/mmc-pack.json && ! -L instances ]] || exit 81
            first="$label/primary"
            other="$label/other"
            home="$first/Home"
            keys='^(InstanceDir|AdditionalInstanceDirs|InstanceDirBookmark)='
        """
        with cleanup_guard(ui):
            ui.shell(base + r"""
                mkdir -m 700 "$label"
                stat -f '%d:%i' "$label" > "$label/reserved"
            """)
        base += r"""
            [[ -d "$label" && ! -L "$label" && -f "$label/reserved" && ! -L "$label/reserved" ]] || exit 82
            stat -f '%d:%i' "$label" | cmp -s - "$label/reserved"
        """
        try:
            ui.shell(base + r"""
                seed() {
                    mkdir -p "$1/.minecraft"
                    cp instances/Seed/mmc-pack.json "$1/mmc-pack.json"
                    printf '%s\n' '[General]' ConfigVersion=1.3 "InstanceType=$2" "name=$3" > "$1/instance.cfg"
                }
                seed "$home" OneSix Home
                seed "$first/Twin" Unsupported Unsupported
                seed "$other/Twin" OneSix Secondary
                seed "$first/Shared" OneSix First
                seed "$other/Shared" OneSix Second
                printf 'linkedInstances=[\\"Home\\"]\n' >> "$other/Shared/instance.cfg"
                printf %s "$label" > "$home/.minecraft/untouched"
                test "$first" -ef "$label/PRIMARY" && test "$other" -ef "$label/OTHER" || exit 83
                cp "$first/Twin/instance.cfg" "$label/unsupported"
                cp "$other/Twin/instance.cfg" "$label/secondary"
                cp "$other/Shared/instance.cfg" "$label/dependent"
                stat -f '%d:%i' "$home" > "$label/home-identity"
                sed -E -i '' '/^(InstanceDir|AdditionalInstanceDirs|InstanceDirBookmark|LastUsedInstDirForNewInstance|DownloadGameFilesDuringInstanceCreation|TemplateDir)=/d' "$cfg"
                printf 'InstanceDir=%s/PRIMARY\n' "$label" > "$label/roots"
                printf 'AdditionalInstanceDirs=[\\"%s/primary\\",\\"%s/OTHER\\"]\n' "$label" "$label" >> "$label/roots"
                printf 'InstanceDirBookmark=@ByteArray(synthetic-root)\n' >> "$label/roots"
                cp "$label/roots" "$label/settings"
                printf 'LastUsedInstDirForNewInstance=%s/%s/OTHER\n' "$PWD" "$label" >> "$label/settings"
                printf 'DownloadGameFilesDuringInstanceCreation=false\n' >> "$label/settings"
                sed -i '' "1r $label/settings" "$cfg"
                sync
            """)
            yield base, label
        finally:
            with cleanup_guard(ui):
                if ui.process and ui.process.poll() is None:
                    ui.stop(app, menu=False, timeout=35)
                ui.shell(base + r"""
                    if /usr/sbin/lsof -t .sheep-frontend.lock >/dev/null 2>&1; then exit 84; fi
                    rm -rf -- "$label"
                    test ! -e "$label" && test ! -L "$label" || exit 85
                """)


def duplicate_ids(ui, app):
    from ..workspace import enable_sidebar_actions
    from .creation_flow import identified

    def select(key, name):
        ax.get_by_id("instance/" + key, name=name).click(45)
        ax.get_by_id("instance-sidebar", name="Selected instance: " + name).wait_until_visible()

    def protected(message):
        select("Home", "Home")
        identified(ax.get_by_id("sidebar-delete"), "AXButton", press=True).click()
        dialog = ax.get_by_id("delete-instance-dialog", name="Remove Instance: Home").wait_until_visible()
        scope = ax.within("delete-instance-dialog")
        identified(scope.get_by_id("delete-instance-confirm"), "AXButton", press=True).click()
        scope.get_by_id("delete-instance-error", name=message).wait_until_visible()
        identified(scope.get_by_id("delete-instance-cancel"), "AXButton", press=True).click()
        dialog.expect_absent()

    with isolated_roots(ui, app) as (base, label):
        unchanged = base + r"""
            stat -f '%d:%i' "$home" | cmp -s - "$label/home-identity"
            test "$(cat "$home/.minecraft/untouched")" = "$label"
            cmp -s "$label/secondary" "$other/Twin/instance.cfg"
            cmp -s "$label/dependent" "$other/Shared/instance.cfg"
            grep -Fxq 'OverrideMemory=true' "$first/Shared/instance.cfg"
            grep -Fxq 'MaxMemAlloc=1536' "$first/Shared/instance.cfg"
            grep -Eq '^uuid=[a-f0-9]{32}$' "$first/Shared/instance.cfg"
        """
        ui.launch(app)
        ax = ui.ax(app)
        select("Shared", "First")
        ax.get_by_id("instance/Twin").expect_absent()
        ax.get_by_id("instance/Shared", name="Second").expect_absent()
        enable_sidebar_actions(ax, "memory", "launch", "delete")
        ax.get_by_id("sidebar-launch").wait_until_actionable()
        ax.get_by_id("sidebar-memory", name="Java Memory").click()
        dialog = ax.get_by_id("quick-memory-dialog", name="Java Memory: First").wait_until_visible()
        scope = ax.within("quick-memory-dialog")
        scope.get_by_id("quick-memory-override").click()
        scope.get_by_id("quick-memory-minimum").fill("384")
        scope.get_by_id("quick-memory-maximum").fill("1536")
        scope.get_by_id("quick-memory-submit").click()
        dialog.expect_absent(30)
        protected("Other instances are linked to this instance. Remove those links first.")
        ui.stop(app, menu=False)
        ui.shell(unchanged + r"""
            cmp -s "$label/unsupported" "$first/Twin/instance.cfg"
            sed -En "/$keys/p" "$cfg" | cmp -s - "$label/roots"
            grep -Fxq "LastUsedInstDirForNewInstance=$PWD/$label/OTHER" "$cfg"
            printf 'name=\377\n' > "$first/Twin/instance.cfg"
            cp "$first/Twin/instance.cfg" "$label/unreadable"
            mv "$other/Shared" "$label/held"
        """)

        ui.launch(app)
        select("Shared", "First")
        ax.get_by_id("instance/Twin").expect_absent()
        protected("Could not verify linked instances.")
        ui.stop(app, menu=False)
        ui.shell(base + r"""
            mv "$label/held" "$other/Shared"
            cmp -s "$label/unreadable" "$first/Twin/instance.cfg"
            cmp -s "$label/secondary" "$other/Twin/instance.cfg"
            mv "$first/Twin" "$label/rejected"
        """)
        ui.shell(unchanged)

        ui.launch(app)
        select("Twin", "Secondary")
        ax.get_by_id("sidebar-launch").wait_until_actionable()
        name = label + "new"
        submit = open_form(ui, ax, name)
        root_menu(ax)
        ax.get_by_id("creation-root/1").expect_checked()
        root_menu(ax)
        submit.click()
        ax.get_by_id("instance/" + name).wait_until_visible(60)
        ui.stop(app, menu=False)
        created = base + r"""
            grep -Eq '^uuid=[a-f0-9]{32}$' "$other/Twin/instance.cfg"
            grep -Fxq 'name=Secondary' "$other/Twin/instance.cfg"
            cmp -s "$label/unreadable" "$label/rejected/instance.cfg"
            cmp -s "$label/dependent" "$other/Shared/instance.cfg"
            grep -Fxq 'MaxMemAlloc=1536' "$first/Shared/instance.cfg"
            test -f "$other/${label}new/mmc-pack.json"
            test ! -e "$first/${label}new"
            grep -Fxq "LastUsedInstDirForNewInstance=$PWD/$other" "$cfg"
            grep -Fxq "InstanceDir=$label/PRIMARY" "$cfg"
            grep -Fxq 'InstanceDirBookmark=@ByteArray(synthetic-root)' "$cfg"
            stat -f '%d:%i' "$home" | cmp -s - "$label/home-identity"
            test "$(cat "$home/.minecraft/untouched")" = "$label"
        """
        ui.shell(created)
        ui.launch(app)
        select("Shared", "First")
        select("Twin", "Secondary")
        ax.get_by_id("instance/" + name).wait_until_visible()
        ui.stop(app, menu=False)
        ui.shell(created)
        print("Confirmed root precedence, linked deletion guards, remembered folder and stable edits through restart.", flush=True)


def shortcut_roots(ui, app):
    from ..launcher_settings.engine_preferences import _pick
    from ..modpacks.archives import action, dismiss_launcher_error
    from ..workspace import enable_sidebar_actions
    from ..workspace.single_instance import send
    from .creation_flow import identified

    conflict = "More than one instance has this shortcut ID."

    def select():
        ax.get_by_id("instance/Shared", name="First").click(45)
        ax.get_by_id("instance-sidebar", name="Selected instance: First").wait_until_visible()

    def submit(name):
        identified(ax.get_by_id("sidebar-create-shortcut"), "AXButton", press=True).click()
        ax.get_by_id("shortcut-dialog").wait_until_visible()
        scope = ax.within("shortcut-dialog")
        other = action(scope, "shortcut-other", "Other Folder…", "AXRadioButton")
        _pick(ui, ax, other, f"~/SheepQA/sheep/{label}/apps")
        other.expect_checked()
        identified(scope.get_by_id("shortcut-directory"), "AXStaticText")
        scope.get_by_id("shortcut-name").fill(name)
        identified(scope.get_by_id("shortcut-submit"), "AXButton", press=True).click()
        return scope

    with isolated_roots(ui, app) as (base, label):
        base += r"""
            original="$first/Shared/instance.cfg"
            twin="$other/Shared/instance.cfg"
            bundle="$label/apps/Original.app"
            script="$bundle/Contents/MacOS/Run.command"
        """
        ui.shell(base + r"""
            mkdir "$label/apps"
            printf 'uuid=aa1133557799bbddeeff0022446688cc\n' >> "$original"
            printf 'uuid=bb1133557799bbddeeff0022446688cc\n' >> "$twin"
        """)
        ui.launch(app)
        ax = ui.ax(app)
        select()
        enable_sidebar_actions(ax, "create-shortcut", "delete")
        scope = submit("Original")
        scope.get_by_id("shortcut-created").wait_until_visible(25)
        scope.get_by_id("shortcut-close").click()
        ui.stop(app, menu=False)
        ui.shell(base + r"""
            test -f "$script" && test -x "$script" && test ! -L "$script" || exit 84
            grep -Fq '"--launch" "aa1133557799bbddeeff0022446688cc"' "$script"
            grep '^shortcuts=' "$original" | grep -Fq 'Original.app'
            if grep -q '^shortcuts=' "$twin"; then exit 85; fi
            cp "$original" "$label/registered"
            cp "$original" "$twin"
            shasum -a 256 "$script" > "$label/script"
            stat -f '%d:%i' "$bundle" "$first/Shared" "$other/Shared" > "$label/identity"
        """)
        ui.launch(app)
        select()
        # An unavailable synthetic profile prevents a game start even if ambiguity is missed.
        send(ui, base, '--data "$SHEEP_DATA_DIR" --launch AA1133557799BBDDEEFF0022446688CC '
                       '--profile 00000000000000000000000000000000')
        dismiss_launcher_error(ax, conflict)
        select()
        scope = submit("Duplicate")
        identified(scope.get_by_id("shortcut-error", name=conflict), "AXGroup")
        scope.get_by_id("shortcut-created").expect_absent()
        scope.get_by_id("shortcut-close").click()
        ax.get_by_id("shortcut-dialog").expect_absent()
        select()
        identified(ax.get_by_id("sidebar-delete"), "AXButton", press=True).click()
        dialog = ax.get_by_id("delete-instance-dialog", name="Remove Instance: First").wait_until_visible()
        scope = ax.within("delete-instance-dialog")
        identified(scope.get_by_id("delete-instance-confirm"), "AXButton", press=True).click()
        identified(scope.get_by_id("delete-instance-error", name=conflict), "AXGroup")
        identified(scope.get_by_id("delete-instance-cancel"), "AXButton", press=True).click()
        dialog.expect_absent()
        ui.stop(app, menu=False)
        unchanged = base + r"""
            cmp -s "$label/registered" "$original"
            cmp -s "$original" "$twin"
            shasum -a 256 -c "$label/script" >/dev/null
            stat -f '%d:%i' "$bundle" "$first/Shared" "$other/Shared" | cmp -s - "$label/identity"
            test ! -e "$label/apps/Duplicate.app" && test ! -L "$label/apps/Duplicate.app" || exit 86
        """
        ui.shell(unchanged)
        ui.launch(app)
        select()
        ui.stop(app, menu=False)
        ui.shell(unchanged)
        print("Shared shortcut launch, creation and removal were rejected and both copies survived restart.", flush=True)
