# SPDX-License-Identifier: GPL-3.0-only
from .online_resource_common import content_fixture, open_section, confirm_prompt
from .world_refresh import world_file, guest_check
from ..instance_management.create_template import unchecked
from .reset_metadata_resource_types import open_scope


def pack(ui, app, kind, act):
    prefix, target = {
        "resource": ("resource-pack", "resourcepacks"),
        "shader": ("shader-pack", "shaderpacks"),
        "world": ("data-pack", "saves/CanopyWorld/datapacks"),
    }[kind]
    with content_fixture(ui, app, "focused_pack") as base:
        if kind == "world":
            guest_check(
                ui,
                base
                + world_file("CanopyWorld", "Canopy World")
                + world_file("Reserve", "Reserve"),
                "Cannot seed worlds",
            )
        tail = ".disabled" if act == "enable" else ""
        base += f"d={target}\nsuffix={tail}\n"
        guest_check(
            ui,
            base
            + """
            mkdir -p "$d" source
            echo '{"pack":{"pack_format":15,"description":"Synthetic"}}' > source/pack.mcmeta
            (cd source && zip -q Archive.zip pack.mcmeta)
            cp source/Archive.zip "$d/Aster.zip$suffix"
            printf sentinel > "$d/reserve-check"
        """,
            "Cannot seed synthetic pack",
        )

        def view():
            if kind == "resource":
                return open_section(ui, app, "Resource Packs", browse=False)
            return open_scope(
                ui, app, {"world": "world_data_packs", "shader": "shader_packs"}[kind]
            )

        ax = view()
        row = ax.get_by_id(prefix + "-row/0")
        row.wait_until_visible()
        status = ax.get_by_id(prefix + "-status/0")
        if act == "list":
            row.click()
            row.expect_selected()
            status.expect_checked()
            guest_check(
                ui,
                base + 'cmp -s source/Archive.zip "$d/Aster.zip"',
                "Listing changed archive",
            )
        elif act == "remove":
            for choice in ("Cancel", "Move to Trash"):
                ax.get_by_id(prefix + "-trash/0").click()
                confirm_prompt(ui, ax, choice)
                if choice == "Cancel":
                    row.wait_until_visible()
                    guest_check(
                        ui,
                        base + 'cmp -s source/Archive.zip "$d/Aster.zip"',
                        "Cancel changed archive",
                    )
            row.expect_absent(20)
            guest_check(
                ui,
                base + 'test ! -e "$d/Aster.zip"; test -f "$d/reserve-check"',
                "Wrong removal",
            )
        else:
            status.wait_until_actionable()
            if act == "enable":
                unchecked(status)
            else:
                status.expect_checked()
            status.click()
            ui.stop(app, menu=False)
            ax = view()
            status = ax.get_by_id(prefix + "-status/0").wait_until_actionable()
            if act == "disable":
                unchecked(status)
            else:
                status.expect_checked()
            after = "" if act == "enable" else ".disabled"
            guest_check(
                ui,
                base
                + f'test ! -e "$d/Aster.zip{tail}"; cmp -s source/Archive.zip "$d/Aster.zip{after}"; test -f "$d/reserve-check"',
                "Toggle did not persist intact",
            )
        ui.stop(app, menu=False)
