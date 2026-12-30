# SPDX-License-Identifier: GPL-3.0-only
"""Export synthetic mod metadata without changing the installed archives."""

import zipfile

from ax import AXError

from ..accounts.instance_profile import select_instance
from ..engine import held_engine
from ..instance_management.copy import fixture, game_directory
from ..zip_fixtures import encoded_zip
from .resource_columns import text_cell
from .world_refresh import guest_check, set_filter


def check_fallbacks(ui, app):
    with fixture(ui, app, "mod_export_fallbacks", unique=True) as root:
        base = game_directory(root)
        guest_check(ui, base + r'''
            printf '\nUI/mods_Page/ColumnsOverride=true\nUI/mods_Page/ColumnsVisibility={"Version":true}\n' >> ../instance.cfg
            mkdir -p export-fixture/META-INF mods/.index
            cd export-fixture
            printf opaque > Base.jar
            printf opaque > Other.jar.disabled
            printf '%s' '[{"modid":"legacy","url":"example.invalid/project"}]' > mcmod.info
            zip -q Legacy.jar mcmod.info
            printf '%s\n' 'displayURL = "example.invalid/forge"' '[[mods]]' 'modId = "forge"' 'version = "2"' > META-INF/mods.toml
            zip -q Forge.jar META-INF/mods.toml
            printf '%s\n' '[{"modid":"unsafe","name":"Example Mod","url":"user@example.invalid"}]' > mcmod.info
            zip -q Unsafe.jar mcmod.info
            /usr/bin/perl -e 'print qq|{"id":"long","name":"|, "n" x 300, qq|","version":"|, "v" x 320, qq|"}|' > fabric.mod.json
            zip -q Long.jar fabric.mod.json
            printf '%s\n' 'name = "Tracked"' 'filename = "Base.jar"' '[download]' 'mode = "url"' \
                '[update.modrinth]' 'mod-id = "base"' 'version = "v123"' > base.pw.toml
            cp base.pw.toml ../mods/.index/
            cp *.jar Other.jar.disabled ../mods/
            # A missing or placeholder Forge display name uses the filename
            # stem in exports and the enabled archive name in the table.
            printf '%s\n' 'Tracked,Tracked,v123,https://modrinth.com/mod/base' 'Other,Other,,' \
                'Legacy,legacy,,http://example.invalid/project' 'Forge,forge,2,http://example.invalid/forge' \
                'Unsafe,unsafe,,' > expected
            /usr/bin/perl -e 'print "n" x 300, ",long,", "v" x 320, ",\n"' >> expected
            LC_ALL=C sort -o expected expected
        ''', "Could not seed tracked, disabled and legacy mods")
        ax = select_instance(ui, app)
        ax.get_by_id("sidebar-overview").click()
        ax.get_by_id("editor-nav-Mods", name="Mods").click()

        def control(key, name=None):
            return ax.get_by_id(f"mod-metadata-export-{key}", name=name)

        # The table renders only visible rows. Filtering by the archive
        # makes each row visible without relying on the saved sort order.
        field = ax.get_by_id("instance-content-filter").wait_until_visible()
        previous = ""
        for index, archive in ((1, "Forge.jar"), (2, "Legacy.jar"), (5, "Unsafe.jar"), (3, "Long.jar")):
            print("Checking export source row", archive, flush=True)
            set_filter(ui, field, previous, archive)
            previous = archive
            ax.get_by_id(f"mod-row/{index}").wait_until_visible()
            if archive != "Long.jar":
                ax.get_by_id(f"mod-row/{index}", name=archive).wait_until_visible()
        ax.get_by_id("mod-row/3", name="n" * 255 + "…").wait_until_visible()
        text_cell(ax, "mod", 3, "Version", "v" * 255 + "…")
        set_filter(ui, field, previous, "")
        control("open", "Export").click(30)
        control("count", "6 mods").wait_until_visible()
        control("format", "Format").click()
        control("format-custom", "Custom Template").click()
        control("copy", "Copy").wait_until_actionable()
        control("template", "Export template").fill("{name},{mod_id},{version},{url}")
        control("copy", "Copy").expect_disabled()
        control("preview", "Refresh Preview").click()
        control("copy", "Copy").click()
        control("status", "Mod metadata copied.").wait_until_visible()
        guest_check(ui, base + r'''
            /usr/bin/pbpaste | LC_ALL=C sort | cmp -s - export-fixture/expected || exit 61
            cmp -s mods/.index/base.pw.toml export-fixture/base.pw.toml || exit 62
            for jar in Base.jar Other.jar.disabled Legacy.jar Forge.jar Unsafe.jar Long.jar; do
                cmp -s "mods/$jar" "export-fixture/$jar" || exit 63
            done
        ''', "Export lost full metadata or fallback names, exposed an unsafe link or changed installed mods")
        ui.stop(app, menu=False)


def exercise(ui, app):
    check_fallbacks(ui, app)
    with fixture(ui, app, "mod_metadata_export", unique=True) as root:
        base = game_directory(root)
        descriptor = ('{"schemaVersion":1,"id":"woolyarrow","name":"=Wool & <Yarrow>",'
                      '"version":"2.0","contact":{"homepage":"file:///synthetic"}}')
        yarrow = encoded_zip([("fabric.mod.json", descriptor, zipfile.ZIP_BZIP2)])
        guest_check(ui, base + f'yarrow={yarrow}\n' + r'''
            mkdir -p export-fixture coremods nilmods
            printf '%s' '{"schemaVersion":1,"id":"wooljuniper","name":"Wool, Juniper","version":"1.0","authors":["Wool Tester"],"contact":{"homepage":"https://example.invalid/wool?a=1&b=2"}}' > export-fixture/fabric.mod.json
            (cd export-fixture && /usr/bin/zip -q Juniper.jar fabric.mod.json)
            cp export-fixture/Juniper.jar mods/
            cp export-fixture/Juniper.jar coremods/Juniper.jar
            cp export-fixture/Juniper.jar nilmods/Juniper.nilmod
            printf %s "$yarrow" | /usr/bin/base64 -D > export-fixture/Yarrow.jar
            cp export-fixture/Yarrow.jar mods/
        ''', "Could not seed the tagged mod archives")
        ax = select_instance(ui, app)
        ax.get_by_id("sidebar-overview").click()
        ax.get_by_id("editor-nav-Mods", name="Mods").click()

        def control(key, name=None):
            return ax.get_by_id(f"mod-metadata-export-{key}", name=name)

        def native_save():
            button = ax.get_by_role("AXButton", name="Save").wait_until_actionable()
            try:
                ax.get_by_role("AXTextField", name="mod-list.txt").wait_until_visible(2)
            except AXError as error:
                if error.reason != "missing":
                    raise
                ax.get_by_role("AXTextField", name="mod-list").wait_until_visible()
            return button

        def press_once(button, label):
            try:
                button.click()
            except AXError as error:
                if error.reason != "action-failed":
                    raise
                # AppKit can report an AX error when the button opens a modal
                # replacement alert. Never dispatch a second save. The caller
                # requires the next panel state and checks the exact output.
                print(f"Native {label} returned AX action-failed, checking the result.", flush=True)

        def save(*, replace=False):
            control("save", "Save…").wait_until_actionable().click()
            submit = native_save()
            press_once(submit, "Save")
            if replace:
                confirm = ax.get_by_role("AXButton", name="Replace").wait_until_actionable()
                preserved()
                press_once(confirm, "Replace")
                confirm.expect_absent()
            submit.expect_absent()

        def staged_save(*, replace=False):
            save(replace=replace)
            control("status", "Saving mod metadata…").wait_until_visible()
            control("save").expect_disabled()
            control("copy").expect_disabled()
            guest_check(ui, base + r'''
                for attempt in {1..100}; do
                    for pending in mods/.sheep-document-*; do
                        if test -f "$pending" && test ! -L "$pending" &&
                            cmp -s "$pending" export-fixture/expected; then
                            exit 0
                        fi
                    done
                    sleep .05
                done
                exit 65
            ''', "The export did not reach the staged file")

        def preserved():
            guest_check(ui, base + r'''
                test -f mods/mod-list.txt && test ! -L mods/mod-list.txt || exit 1
                cmp -s mods/mod-list.txt export-fixture/replacement
                stat -f '%d:%i' mods/mod-list.txt | cmp -s - export-fixture/identity
                for pending in mods/.sheep-document-*; do
                    test ! -e "$pending" && test ! -L "$pending" || exit 1
                done
                cmp -s export-fixture/Juniper.jar mods/Juniper.jar
                cmp -s export-fixture/Yarrow.jar mods/Yarrow.jar
                test "$(cat mods/check)" = original
            ''', "Saving changed the replacement, left a temporary file or changed an installed mod")

        def copy_as(format_key, shell_check):
            print("Export QA copy " + format_key, flush=True)
            control("format", "Format").click()
            control(f"format-{format_key}").click()
            control("copy", "Copy").wait_until_actionable()
            control("copy", "Copy").click()
            control("status", "Mod metadata copied.").wait_until_visible()
            guest_check(ui, base + shell_check, f"{format_key} clipboard output did not match")

        launch = control("open", "Export").wait_until_actionable()
        if not {"AXButton", "AXPress", "id"}.issubset(launch.inspect()):
            raise AssertionError("Expected an accessible export button")
        launch.click()
        ax.get_by_id("mod-metadata-export", name="Export mod metadata").wait_until_visible()
        control("copy", "Copy").wait_until_actionable()
        for field in ("version", "authors", "url", "filename"):
            if not {"AXCheckBox", "AXPress", "id"}.issubset(control("field-" + field).inspect()):
                raise AssertionError("Missing export checkbox")
        control("count", "2 mods").wait_until_visible()
        control("status").expect_absent()
        control("format", "Format").click()
        control("format-html", "HTML").expect_checked()
        ui.key("esc")
        control("format-options").expect_absent()
        control("preview").expect_absent()
        for key in ("copy", "save"):
            if not {"AXButton", "AXPress", "id"}.issubset(control(key).inspect()):
                raise AssertionError("Missing export action")
        print("Export QA default", flush=True)
        control("copy", "Copy").click()
        control("status", "Mod metadata copied.").wait_until_visible()
        guest_check(ui, base + r'''
            /usr/bin/pbpaste | /usr/bin/grep -Fq '<li>Wool, Juniper</li>'
            /usr/bin/pbpaste | /usr/bin/grep -Fq '<li>=Wool &amp; &lt;Yarrow&gt;</li>'
        ''', "Default HTML export did not include all installed mods")
        print("Export QA links", flush=True)
        control("field-url").click()
        control("field-url").expect_checked()
        control("copy", "Copy").wait_until_actionable()
        control("copy", "Copy").click()
        control("status", "Mod metadata copied.").wait_until_visible()
        guest_check(ui, base + r"""
            /usr/bin/pbpaste | grep -Fq 'https://example.invalid/wool?a=1&amp;b=2'
            if /usr/bin/pbpaste | grep -Fq 'file:'; then exit 61; fi
        """, "HTML export did not escape or restrict links")
        copy_as("csv", r"""
            /usr/bin/pbpaste | grep -Fq "'=Wool & <Yarrow>,"
            if /usr/bin/pbpaste | grep -Fq 'file:'; then exit 62; fi
        """)
        ax.get_by_id("history-back").click()
        guest_check(ui, base + 'test ! -e mods/mod-list.html\n', "Closing the preview wrote a file")

        ax.get_by_id("mod-row/0", name="Wool, Juniper").click()
        launch.click()
        control("copy", "Copy").wait_until_actionable()
        control("count", "1 mod").wait_until_visible()
        control("field-version", "Version").click()
        control("field-version", "Version").expect_checked()
        copy_as("markdown", r'''test "$(/usr/bin/pbpaste)" = '- Wool, Juniper [1\.0]' ''' + "\n")
        copy_as("text", r'''test "$(/usr/bin/pbpaste)" = 'Wool, Juniper [1.0]' ''' + "\n")
        copy_as("csv", r'''test "$(/usr/bin/pbpaste)" = '"Wool, Juniper",1.0' ''' + "\n")
        copy_as("json", r'''
            /usr/bin/pbpaste > export-fixture/clipboard.json
            test "$(/usr/bin/plutil -extract 0.name raw -o - export-fixture/clipboard.json)" = 'Wool, Juniper'
            test "$(/usr/bin/plutil -extract 0.version raw -o - export-fixture/clipboard.json)" = '1.0'
            ! /usr/bin/plutil -extract 1.name raw -o - export-fixture/clipboard.json >/dev/null 2>&1
        ''')

        for key in ("authors", "filename"):
            control("field-" + key).click()
            control("field-" + key).expect_checked()
            control("copy", "Copy").wait_until_actionable()
        copy_as("text", r"""test "$(/usr/bin/pbpaste)" = 'Wool, Juniper [1.0] by Wool Tester (Juniper.jar)' """ + "\n")
        print("Export QA custom", flush=True)
        control("format", "Format").click()
        control("format-custom", "Custom Template").click()
        control("copy", "Copy").wait_until_actionable()
        template = control("template", "Export template")
        control("preview", "Refresh Preview").wait_until_actionable()
        template.fill("x" * 4097)
        control("copy").expect_disabled()
        control("save").expect_disabled()
        control("preview").click()
        control("status", "The export template is too long.").wait_until_visible()
        control("copy").expect_disabled()
        control("save").expect_disabled()
        print("Export QA oversized refused", flush=True)
        template.fill("{mod_id},{version},{filename}")
        control("save", "Save…").expect_disabled()
        control("copy", "Copy").expect_disabled()
        control("preview", "Refresh Preview").click()
        control("copy", "Copy").wait_until_actionable()
        control("save", "Save…").click()
        print("Export QA native cancel", flush=True)
        cancel_panel = native_save()
        ui.key("esc")
        cancel_panel.expect_absent()
        control("save", "Save…").wait_until_actionable()
        guest_check(ui, base + 'test ! -e mods/mod-list.txt\n', "Canceling Save wrote a file")
        guest_check(ui, base + r'''
            printf '%s' 'wooljuniper,1.0,Juniper.jar' > export-fixture/expected
            printf '%s' 'new document' > export-fixture/replacement
        ''', "Could not prepare export comparison files")
        save()
        control("status", "Mod metadata saved.").wait_until_visible()
        guest_check(ui, base + r'''
            test -f mods/mod-list.txt && test ! -L mods/mod-list.txt || exit 1
            cmp -s mods/mod-list.txt export-fixture/expected
            mv mods/mod-list.txt export-fixture/first-save
        ''', "The initial mod list did not match the selected template")
        for replace in (False, True):
            with held_engine(ui, operation="stage-mod-metadata-export"):
                staged_save(replace=replace)
                guest_check(ui, base + r'''
                    cp export-fixture/replacement export-fixture/next
                    mv -f export-fixture/next mods/mod-list.txt
                    stat -f '%d:%i' mods/mod-list.txt > export-fixture/identity
                ''', "Could not install the competing export destination")
            control("status", "Could not save the mod metadata. The export destination changed. "
                    "Choose it again.").wait_until_visible()
            control("save", "Save…").wait_until_actionable()
            control("copy", "Copy").wait_until_actionable()
            preserved()

        save(replace=True)
        control("status", "Mod metadata saved.").wait_until_visible()
        guest_check(ui, base + r'''
            cmp -s mods/mod-list.txt export-fixture/expected
            cmp -s export-fixture/Juniper.jar mods/Juniper.jar
            cmp -s export-fixture/Yarrow.jar mods/Yarrow.jar
            test "$(cat mods/check)" = original
            cp mods/mod-list.txt export-fixture/replacement
            stat -f '%d:%i' mods/mod-list.txt > export-fixture/identity
        ''', "The saved custom template or the tagged installed archives did not match")

        with held_engine(ui, operation="stage-mod-metadata-export"):
            staged_save(replace=True)
            ui.stop(app, menu=False, timeout=30)
        preserved()
        ax = select_instance(ui, app)
        preserved()
        ax.get_by_id("sidebar-overview").click()
        ax.get_by_id("editor-nav-Mods", name="Mods").click()
        launch = control("open", "Export").wait_until_actionable()
        launch.click()
        control("copy", "Copy").wait_until_actionable()
        ax.get_by_id("history-back").click()
        for prefix in ("core-mod", "nil-mod"):
            print("Export QA " + prefix, flush=True)
            ax.get_by_id(prefix + "-tab").click()
            ax.get_by_id(prefix + "-row/0").wait_until_visible()
            launch.click()
            control("copy", "Copy").wait_until_actionable()
            control("output").wait_until_visible()
            ax.get_by_id("history-back").click()
