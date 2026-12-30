# SPDX-License-Identifier: GPL-3.0-only
"""Persist resource columns and verify a scoped global change with disposable instances."""

from ..accounts.instance_profile import select_instance
from ..engine import instance_flag
from ..instance_management.copy import destination, fixture
from ..instance_management.create_template import unchecked
from .reset_metadata_resource_packs import open_resource_packs, row
from .world_refresh import guest_check


def exercise(ui, app):
    with fixture(ui, app, "resource_columns", unique=True) as root:
        peer = destination(root)
        base = root + f"peer={peer}\n" + r'''
            test -f "WoolSource/$tag" && test ! -L "WoolSource/$tag" && test ! -L WoolSource || exit 1
            prefs=../sheeplauncher.cfg
            test -f "$prefs" && test ! -L "$prefs" || exit 1
            original="WoolSource/columns-original"
            key='^resourcepacks_Page\\ColumnsVisibility='
        '''
        guest_check(ui, base + r'''
            mkdir "$peer"
            touch "$peer/$tag"
            cp WoolSource/mmc-pack.json "$peer/"
            sed 's/name=WoolSource/name=WoolPeer/' WoolSource/instance.cfg > "$peer/instance.cfg"
            printf '\nUI/resourcepacks_Page/ColumnsOverride=true\n' >> "$peer/instance.cfg"
            mkdir -p "$peer/.minecraft/resourcepacks"
            mkdir WoolSource/.minecraft/resourcepacks/{Willow,Yarrow}
            printf '%s' '{"pack":{"min_format":[15,0],"max_format":16}}' > WoolSource/range-original
            cp WoolSource/range-original WoolSource/.minecraft/resourcepacks/Yarrow/pack.mcmeta
            mkdir "$peer/.minecraft/resourcepacks/Meadow"
            dd if=/dev/zero of="$peer/.minecraft/resourcepacks/Zinnia.zip" bs=1500 count=1 2>/dev/null
            cp "$peer/.minecraft/resourcepacks/Zinnia.zip" WoolSource/size-original
            cp WoolSource/size-original WoolSource/.minecraft/resourcepacks/Zinnia.zip
            for target in WoolSource/.minecraft/resourcepacks/Willow "$peer/.minecraft/resourcepacks/Meadow"; do
                printf '%s' '{"pack":{"pack_format":15,"description":"Synthetic columns"}}' > "$target/pack.mcmeta"
            done
            grep -E "$key" "$prefs" > "$original" || test $? = 1
            test "$(wc -l < "$original")" -le 1
        ''', "Could not prepare synthetic column peers")
        try:
            guest_check(ui, base + r'''sed -E -i '' "/$key/d" "$prefs"''', "Could not prepare scoped global preference")
            check_columns(ui, app, base, peer)
        finally:
            if ui.process and ui.process.poll() is None:
                ui.stop(app, menu=False)
            guest_check(ui, base + r'''
                test -f "$original" && test ! -L "$original" || exit 1
                sed -E -i '' "/$key/d" "$prefs"
                if test -s "$original"; then
                    grep -Fqx '[UI]' "$prefs" || printf '\n[UI]\n' >> "$prefs"
                    sed -i '' "/^\\[UI\\]$/r $original" "$prefs"
                fi
                { grep -E "$key" "$prefs" || test $? = 1; } | cmp -s - "$original" || exit 88
            ''', "The exact original global columns setting was not restored")
            print("Columns QA restored global setting", flush=True)


def pack_format_cell(ax, section, index, value):
    cell = ax.get_by_id(f"{section}-pack-format/{index}", name="Pack format " + value).wait_until_visible()
    traits = cell.inspect()
    if not {"id", "AXStaticText"}.issubset(traits) or "AXPress" in traits:
        raise AssertionError("The pack format must be exposed as read-only text")
    return cell


def text_cell(ax, section, index, label, value):
    key = label.lower().replace(" ", "-")
    cell = ax.get_by_id(f"{section}-{key}/{index}", name=f"{label} {value}").wait_until_visible()
    traits = cell.inspect()
    if not {"id", "AXStaticText"}.issubset(traits) or "AXPress" in traits:
        raise AssertionError(f"The {label} column must be exposed as read-only text")
    return cell


def check_columns(ui, app, base, peer):
    ax = open_resource_packs(ui, app)
    columns = ax.get_by_id("installed-resource-columns", name="Columns")
    picker = ax.get_by_id("installed-resource-column-picker", name="Installed resource columns")
    override = ax.get_by_id("installed-resource-columns-override")
    version_header = ax.get_by_id("installed-resource-sort-version")
    version = ax.get_by_id("installed-resource-column-version", name="Version")

    hidden = ("version", "pack-format", "last-modified", "provider")
    for key in hidden:
        ax.get_by_id("installed-resource-sort-" + key).expect_absent()
    for key in ("name", "size"):
        ax.get_by_id("installed-resource-sort-" + key).wait_until_visible()
    columns.click()
    picker.wait_until_visible()
    override.expect_absent()
    for key in hidden:
        option = ax.get_by_id("installed-resource-column-" + key)
        if not {"AXCheckBox", "AXPress", "id"}.issubset(option.inspect()):
            raise AssertionError("Missing accessible column checkbox")
        unchecked(option)
    ax.get_by_id("installed-resource-column-size").expect_checked()
    pack_format = ax.get_by_id("installed-resource-column-pack-format")
    pack_format.click()
    pack_format.expect_checked()
    columns.click()
    single = pack_format_cell(ax, "resource-pack", 0, "15 (1.20 - 1.20.1)")
    span = pack_format_cell(ax, "resource-pack", 1, "[15 - 16] (1.20 - 23w31a)")
    header = ax.get_by_id("installed-resource-sort-pack-format")
    header.click()
    ax.get_by_id("installed-resource-sort-pack-format", name="Pack Format, ascending").wait_until_actionable()
    if span.frame()[1] >= single.frame()[1]:
        raise AssertionError("The range without a single format must sort before format 15")
    columns.click()
    pack_format.click()
    unchecked(pack_format)
    header.expect_absent()
    single.expect_absent()
    span.expect_absent()
    version.click()
    version.expect_checked()
    columns.click()
    version_header.click()
    ax.get_by_id("installed-resource-sort-version", name="Version, ascending").wait_until_actionable()
    columns.click()
    version.click()
    version_header.expect_absent()
    ax.get_by_id("installed-resource-sort-name", name="Name, ascending").wait_until_actionable()
    unchecked(version)
    version.click()
    version.expect_checked()
    provider = ax.get_by_id("installed-resource-column-provider")
    provider.click()
    provider.expect_checked()
    columns.click()
    text_cell(ax, "resource-pack", 0, "Provider", "Unknown")
    columns.click()
    provider.click()
    unchecked(provider)
    ui.stop(app, menu=False)

    ax = select_instance(ui, app)
    instance_flag(ui, base, "size-fr", 1)
    ax.get_by_id("sidebar-overview").click()
    ax.get_by_id("editor-nav-Resource Packs").click()
    version_header.wait_until_visible()
    row(ax, 0, "Willow").wait_until_visible()
    text_cell(ax, "resource-pack", 2, "Size", "1,5 ko")
    print("Verified 1,5 ko using the process-local French size formatter.", flush=True)
    ui.stop(app, menu=False)

    ui.launch(app)
    ax = ui.ax(app)
    ax.get_by_id(f"instance/{peer}").click(45)
    ax.get_by_id("instance-sidebar", name="Selected instance: WoolPeer").wait_until_visible()
    ax.get_by_id("sidebar-overview").click()
    ax.get_by_id("editor-nav-Resource Packs").click()
    row(ax, 0, "Meadow").wait_until_visible()
    text_cell(ax, "resource-pack", 1, "Size", "1.5 kB")
    version_header.expect_absent()
    columns.click()
    override.expect_absent()
    unchecked(version)
    guest_check(ui, base + r'''
        grep -Eq "$key" "$prefs"
        test "$(cat WoolSource/.minecraft/resourcepacks/check)" = original
        cmp -s WoolSource/range-original WoolSource/.minecraft/resourcepacks/Yarrow/pack.mcmeta
        cmp -s WoolSource/.minecraft/resourcepacks/Willow/pack.mcmeta "$peer/.minecraft/resourcepacks/Meadow/pack.mcmeta"
        cmp -s WoolSource/size-original "$peer/.minecraft/resourcepacks/Zinnia.zip"
        cmp -s WoolSource/size-original WoolSource/.minecraft/resourcepacks/Zinnia.zip
    ''', "Expected persisted shared columns and unchanged pack files")
