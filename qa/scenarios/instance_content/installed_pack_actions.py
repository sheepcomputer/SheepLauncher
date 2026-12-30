# SPDX-License-Identifier: GPL-3.0-only
from .online_resource_common import GAME, LEGACY, content_fixture, open_section, confirm_prompt
from .world_refresh import world_file, guest_check
from ..instance_management.create_template import unchecked
from .reset_metadata_resource_types import SCOPES, open_scope


def resource_folder(ui, app, *, config=False):
    from ..mod_loaders.version_folders import verify_destination

    with content_fixture(ui, app, "resource_directory") as base:
        section, key, folder = ("Mods", "config", "config") if config else ("Resource Packs", "resource-packs", "resourcepacks")
        if config:
            guest_check(ui, base + 'mv config parked-config', "Could not hide the tagged config folder")
            ax = open_section(ui, app, section, browse=False)
            ax.get_by_id("installed-resource-list").wait_until_visible(25)
            ax.get_by_id("instance-config-open-folder", name="Open Folder").expect_disabled()
            ui.stop(app, menu=False)
            guest_check(ui, base + 'test ! -e config && mv parked-config config',
                        "A missing config folder changed while its control was disabled")
        ax = open_section(ui, app, section, browse=False)
        button = ax.get_by_id(f"instance-{key}-open-folder", name="Open Folder")
        button.wait_until_actionable()
        if not {"AXButton", "id", "AXPress"}.issubset(button.inspect()):
            raise AssertionError("Opening the resource folder needs an identified button")
        button.click()
        verify_destination(ui, base + "cd ../..\n", ".minecraft/" + folder)
        guest_check(ui, base + f'test "$(cat {folder}/check)" = original && cmp -s ../original-profile.json ../mmc-pack.json',
                    "Opening the content folder modified the instance")
        ui.stop(app, menu=False)


def pack(ui, app, kind, act):
    if kind == "resource":
        prefix, target, extension = "resource-pack", "resourcepacks", "zip"
    else:
        scope = {"world": "world_data_packs", "shader": "shader_packs"}.get(kind, kind)
        _, prefix, target, extension = SCOPES[scope]
    is_mod = kind in ("mods", "core_mods", "nil_mods")
    game = LEGACY if kind == "texture_packs" else GAME
    with content_fixture(ui, app, "focused_pack", game=game) as base:
        if kind == "data_packs":
            guest_check(ui, base + r"""
                printf '\nGlobalDataPacksEnabled=true\n' >> ../instance.cfg
                mkdir -p saves/Example/datapacks
                printf reserve > saves/Example/datapacks/untouched
            """, "Cannot prepare global and world data pack folders")
        if kind == "world":
            guest_check(
                ui,
                base
                + world_file("CanopyWorld", "Canopy World")
                + world_file("Reserve", "Reserve"),
                "Cannot seed worlds",
            )
        tail = ".disabled" if act == "enable" else ""
        base += f'd={target}\nsuffix={tail}\nfile="Aster-$tag.{extension}"\n'
        guest_check(
            ui,
            base
            + """
            mkdir -p "$d" source
            echo '{"pack":{"pack_format":15,"description":"Synthetic"}}' > source/pack.mcmeta
            (cd source && zip -q Archive.zip pack.mcmeta)
            cp source/Archive.zip "$d/$file$suffix"
            printf sentinel > "$d/reserve-check"
        """,
            "Cannot seed synthetic pack",
        )

        def view():
            if kind == "resource":
                return open_section(ui, app, "Resource Packs", browse=False)
            return open_scope(ui, app, scope)

        ax = view()
        row = ax.get_by_id(prefix + "-row/0")
        row.wait_until_visible()
        status = ax.get_by_id(prefix + "-status/0")
        if act == "list":
            row.click()
            row.expect_selected()
            status.expect_checked()
            if is_mod:
                ax.get_by_id(prefix + "-row/1").expect_absent()
                ui.stop(app, menu=False)
                ax = view()
                ax.get_by_id(prefix + "-row/0").wait_until_visible(30)
                ax.get_by_id(prefix + "-status/0").expect_checked()
                guest_check(ui, base + 'test "$(cat "$d/reserve-check")" = sentinel',
                            "Listing changed an unrelated file")
            guest_check(
                ui,
                base + 'cmp -s source/Archive.zip "$d/$file"',
                "Listing changed archive",
            )
        elif act == "remove":
            if kind == "world":
                ax.get_by_id(prefix + "-trash/0").click()
                guest_check(
                    ui,
                    base + """
                    mv saves/CanopyWorld parked
                    cp -R parked saves/CanopyWorld
                    [[ ! saves/CanopyWorld -ef parked ]] || exit 70
                    """,
                    "Could not replace the selected world during removal",
                )
                confirm_prompt(ui, ax, "Move to Trash")
                ax.get_by_id(
                    "data-pack-error", name="The selected world changed. Refresh Worlds and try again."
                ).wait_until_visible()
                guest_check(
                    ui,
                    base + """
                    diff -qr parked saves/CanopyWorld >/dev/null
                    cmp -s source/Archive.zip "$d/$file"
                    """,
                    "The stale data pack removal modified the original or replacement world",
                )
                ui.stop(app, menu=False)
                ax = view()
                row = ax.get_by_id(prefix + "-row/0").wait_until_visible()
                print("A stale data pack removal left both worlds intact after a folder swap.", flush=True)
            for choice in ("Cancel", "Move to Trash"):
                remove = ax.get_by_id(prefix + "-trash/0").wait_until_actionable()
                if not {"AXButton", "AXPress", "id"}.issubset(remove.inspect()):
                    raise AssertionError("Removal lacks an identified button")
                remove.click()
                if is_mod:
                    button = ("mod-edit-cancel", "Cancel") if choice == "Cancel" else ("mod-edit-confirm", "Remove")
                    ax.get_by_id(button[0], name=button[1]).click()
                    ax.get_by_id("mod-edit-confirm").expect_absent()
                else:
                    confirm_prompt(ui, ax, choice)
                if choice == "Cancel":
                    row.wait_until_visible()
                    guest_check(
                        ui,
                        base + 'cmp -s source/Archive.zip "$d/$file"',
                        "Cancel changed archive",
                    )
            row.expect_absent(20)
            ui.stop(app, menu=False)
            optional_tab = kind in ("core_mods", "nil_mods")
            ax = open_scope(ui, app, "mods") if optional_tab else view()
            ax.get_by_id("installed-resource-list").wait_until_visible()
            ax.get_by_id("resource-count", name="0 installed and enabled").wait_until_visible()
            if optional_tab:
                ax.get_by_id(prefix + "-tab").expect_absent()
            ax.get_by_id(prefix + "-row/0").expect_absent()
            guest_check(
                ui,
                base + r"""
                    test ! -e "$d/$file" && test ! -e "$d/$file.disabled" || exit 1
                    test -f "$HOME/.Trash/$file" && test ! -L "$HOME/.Trash/$file" || exit 1
                    cmp -s source/Archive.zip "$HOME/.Trash/$file"
                    test "$(cat "$d/reserve-check")" = sentinel
                """,
                "Removal did not leave the original bytes in Trash and the sibling intact",
            )
        else:
            status.wait_until_actionable()
            if not {"AXCheckBox", "AXPress", "id"}.issubset(status.inspect()):
                raise AssertionError("Enabled state lacks an identified checkbox")
            if act == "enable":
                unchecked(status)
            else:
                status.expect_checked()
            status.click()
            after = "" if act == "enable" else ".disabled"
            guest_check(ui, base + f"""
                for attempt in {{1..100}}; do
                    test ! -e "$d/$file{tail}" && test -f "$d/$file{after}" && break
                    sleep .1
                done
                cmp -s source/Archive.zip "$d/$file{after}"
            """, "The status change did not reach disk")
            ui.stop(app, menu=False)
            ax = view()
            status = ax.get_by_id(prefix + "-status/0").wait_until_actionable()
            if act == "disable":
                unchecked(status)
            else:
                status.expect_checked()
            guest_check(
                ui,
                base
                + f'test ! -e "$d/$file{tail}"; cmp -s source/Archive.zip "$d/$file{after}"; test -f "$d/reserve-check"',
                "Toggle did not persist intact",
            )
        if kind == "data_packs":
            guest_check(ui, base + 'test "$(cat saves/Example/datapacks/untouched)" = reserve',
                        "The global action changed a per-world data pack")
        ui.stop(app, menu=False)
