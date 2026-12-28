# SPDX-License-Identifier: GPL-3.0-only
"""Read a tagged resource pack's archive metadata without changing the file."""

from ax import AXError

from ..instance_management.copy import fixture, game_directory
from .reset_metadata_resource_packs import open_resource_packs, row
from .resource_columns import pack_format_cell
from .world_refresh import guest_check


def exercise(ui, app):
    with fixture(ui, app, "resource_details", unique=True) as root:
        base = game_directory(root)
        guest_check(ui, base + "printf '\\nGlobalDataPacksEnabled=true\\n' >> ../instance.cfg",
                    "Could not enable global data packs for the tagged instance")
        guest_check(ui, base + r'''
            printf '\nUI/mods_Page/ColumnsOverride=true\n' >> ../instance.cfg
            mkdir details-fixture datapacks
            printf '%s' '{"schemaVersion":1,"id":"wooltest","name":"Wool Details","version":"2.4.1","description":"Synthetic mod","authors":["Willow","Juniper"],"license":"MIT"}' > details-fixture/fabric.mod.json
            (cd details-fixture && /usr/bin/zip -q Atlas.jar fabric.mod.json)
            cp details-fixture/Atlas.jar mods/Atlas.jar.disabled
            (
                cd details-fixture
                mkdir -p META-INF/nil
                printf '%s\n' '[[mods]]' 'modId="qa_forge"' 'displayName="Wool Forge"' \
                    'version="${file.jarVersion}"' 'authors="Maple"' > META-INF/neoforge.mods.toml
                printf 'Manifest-Version: 1.0\r\niMpLeMeNtAtIoN-vErSiOn: 3.5.7\r\n\r\n' > META-INF/MANIFEST.MF
                /usr/bin/zip -q Birch.jar META-INF/neoforge.mods.toml META-INF/MANIFEST.MF
                printf '%s' '{"modListVersion":2,"modList":[{"modid":"qa_legacy","name":"Wool Legacy","version":"4.2","authorList":["Oak"]}]}' > mcmod.info
                /usr/bin/zip -q Cedar.jar mcmod.info
                printf '%s' '{}' > META-INF/nil/mappings.json
                printf '%s\n' '@nilmod {' 'name: "Wool Nil";' 'version: 5.0;' 'authors: "Pine";' '}' > sample.nilmod.css
                /usr/bin/zip -q Elm.jar sample.nilmod.css META-INF/nil/mappings.json
                cp Birch.jar Cedar.jar Elm.jar ../mods/
            )
            printf '\nUI/datapacks_Page/ColumnsOverride=true\n' >> ../instance.cfg
            mkdir datapacks/{Maple,Moss}
            printf '%s' '{"pack":{"min_format":[15,0],"max_format":[16,0]}}' > details-fixture/range
            cp details-fixture/range datapacks/Moss/pack.mcmeta
            printf '%s' '{"pack":{"pack_format":16,"description":{"text":"Bold ","bold":true,"extra":[{"text":"Willow","italic":true,"extra":[{"text":" tree","underlined":true}]}]}}}' > datapacks/Maple/pack.mcmeta
            printf '%s' '{"pack":{"pack_format":15,"description":"Synthetic Willow description"}}' > details-fixture/pack.mcmeta
            (cd details-fixture && /usr/bin/zip -q Willow.zip pack.mcmeta)
            cp details-fixture/Willow.zip resourcepacks/
            printf 'unparsed' > resourcepacks/Yarrow.zip
            mkdir resourcepacks/ZLink
            ln -s ../../details-fixture/pack.mcmeta resourcepacks/ZLink/pack.mcmeta
            mkdir resourcepacks/.index
            cp details-fixture/Willow.zip resourcepacks/Zephyr.zip.disabled
            cat > resourcepacks/.index/Zephyr.pw.toml <<'EOF'
name = "Zephyr Tracked"
filename = "Zephyr.zip"
x-prismlauncher-version-number = "8.0"

[download]
mode = "url"
url = "https://example.invalid/Zephyr.zip"
hash-format = "sha512"
hash = "synthetic"

[update.modrinth]
mod-id = "test-zea"
version = "test-version"
EOF
            /usr/bin/perl -pi -e 's/8\.0/"v" x 300/e' resourcepacks/.index/Zephyr.pw.toml
            cp resourcepacks/.index/Zephyr.pw.toml details-fixture/sidecar
            (cd details-fixture && /usr/bin/perl -e 'print qq|{"pack":{"pack_format":18,"description":"|, "x" x 900000, qq|"}}|' > pack.mcmeta.big &&
                mkdir big && cp pack.mcmeta.big big/pack.mcmeta && cd big && /usr/bin/zip -q large.zip pack.mcmeta)
            for n in $(seq 10 29); do cp details-fixture/big/large.zip "resourcepacks/Zulu$n.zip"; done
        ''', "Could not create the tagged resource packs")
        ax = open_resource_packs(ui, app)
        print("Details QA opened", flush=True)
        details = ax.get_by_id("installed-resource-details", name="Resource details")
        willow = row(ax, 0, "Willow.zip")
        yarrow = row(ax, 1, "Yarrow.zip")
        details.expect_absent()
        for label, option in (("Willow.zip", willow), ("Yarrow.zip", yarrow)):
            print("Details QA selecting " + label, flush=True)
            option.click()
            option.expect_selected()
            details.expect_absent()

        def selected(label, prefix, index=0):
            option = ax.get_by_id(f"{prefix}-row/{index}", name=label)
            option.click()
            option.expect_selected()
            details.wait_until_visible()

        def value(key, label):
            ax.get_by_id("installed-resource-details-" + key, name=label).wait_until_visible()

        ax.get_by_id("editor-nav-Mods").click()
        mod = ax.get_by_id("mod-row/0", name="Wool Details")
        mod.click()
        mod.expect_selected()
        details.expect_absent()
        columns = ax.get_by_id("installed-resource-columns")
        columns.click()
        version = ax.get_by_id("installed-resource-column-version").wait_until_actionable()
        try:
            version.expect_checked(0)
        except AXError as error:
            if error.reason != "unchecked":
                raise
            version.click()
            version.expect_checked()
        columns.click()
        ax.get_by_id("installed-resource-sort-version").wait_until_visible()
        # Mods now present metadata in the row and the selected-item export.
        ui.wait("2.4.1", exact=True)
        print("Read the displayed mod version visually because the cell has no separate AX ID.", flush=True)
        def compare_export(expected):
            ax.get_by_id("mod-metadata-export-open").click()
            ax.get_by_id("mod-metadata-export-count", name="1 mod").wait_until_visible()
            for key in ("version", "authors", "filename"):
                field = ax.get_by_id("mod-metadata-export-field-" + key)
                field.click()
                field.expect_checked()
                ax.get_by_id("mod-metadata-export-copy").wait_until_actionable()
            ax.get_by_id("mod-metadata-export-format").click()
            ax.get_by_id("mod-metadata-export-format-text").click()
            ax.get_by_id("mod-metadata-export-copy").wait_until_actionable()
            preview = ax.get_by_id("mod-metadata-export-output")
            before = preview.frame()
            ax.get_by_id("mod-metadata-export-copy").click()
            ax.within("mods-status-notification").get_by_id(
                "mod-metadata-export-status", name="Mod metadata copied."
            ).wait_until_visible()
            if preview.frame() != before:
                raise AssertionError("Copy feedback moved or resized the export preview.")
            guest_check(ui, base + f"""test "$(/usr/bin/pbpaste)" = '{expected}'""",
                        "Selected mod metadata did not match its manifest")
            ax.get_by_id("history-back").click()

        compare_export("Wool Details [2.4.1] by Willow, Juniper (Atlas.jar.disabled)")
        for index, (name, presentation) in enumerate((
            ("Wool Forge", "[3.5.7] by Maple (Birch.jar)"),
            ("Wool Legacy", "[4.2] by Oak (Cedar.jar)"),
            ("Wool Nil", "[5.0] by Pine (Elm.jar)"),
        ), start=1):
            option = ax.get_by_id(f"mod-row/{index}", name=name)
            option.click()
            option.expect_selected()
            compare_export(name + " " + presentation)
        print("Details QA disabled mod", flush=True)
        ax.get_by_id("editor-nav-Texture Packs").expect_absent()
        ax.get_by_id("editor-nav-Data Packs").click()
        selected("Maple", "data-pack", 0)
        value("description", "Bold Willow tree")
        value("pack-format", "Pack format 16")
        columns = ax.get_by_id("installed-resource-columns", name="Columns")
        columns.click()
        pack_format = ax.get_by_id("installed-resource-column-pack-format")
        pack_format.click()
        pack_format.expect_checked()
        columns.click()
        pack_format_cell(ax, "data-pack", 0, "16 (23w31a - 23w31a)")
        pack_format_cell(ax, "data-pack", 1, "[15 - 16] (1.20 - 23w31a)")
        value("pack-format", "Pack format 16")
        print("Details QA styled data pack", flush=True)
        ax.get_by_id("editor-nav-Resource Packs").click()
        willow.wait_until_visible()
        guest_check(ui, base + r'''
            cmp -s datapacks/Moss/pack.mcmeta details-fixture/range
            cmp -s mods/Atlas.jar.disabled details-fixture/Atlas.jar
            for jar in Birch Cedar Elm; do cmp -s "mods/$jar.jar" "details-fixture/$jar.jar"; done
            cmp -s details-fixture/sidecar resourcepacks/.index/Zephyr.pw.toml
            test -L resourcepacks/ZLink/pack.mcmeta
            for n in $(seq 10 29); do cmp -s details-fixture/big/large.zip "resourcepacks/Zulu$n.zip"; done
            cmp -s resourcepacks/Willow.zip details-fixture/Willow.zip
            test "$(cat resourcepacks/Yarrow.zip)" = unparsed
            test "$(cat resourcepacks/check)" = original
        ''', "Reading the details changed installed resource files")
