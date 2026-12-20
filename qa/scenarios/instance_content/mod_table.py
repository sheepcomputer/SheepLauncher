# SPDX-License-Identifier: GPL-3.0-only
"""Exercise installed Mods and Download Mods using tagged synthetic instances."""

from .online_resource_common import content_fixture, exact_file, expect_absent, open_section, search
from .resource_dependencies import dependency_project, verify_any_candidate
from .resource_optional_dependencies import unchecked
from .world_refresh import guest_check, set_filter


def installed(ui, app):
    with content_fixture(ui, app, "list_mods", fabric=True) as base:
        guest_check(ui, base + """
            printf willow > mods/Willow.jar
            printf yarrow > mods/Yarrow.jar
        """, "Could not prepare tagged mod rows")
        ax = open_section(ui, app, "Mods", browse=False)
        first = ax.get_by_id("mod-select/0")
        second = ax.get_by_id("mod-select/1")
        all_rows = ax.get_by_id("mod-select-all")
        for control in (first, second, all_rows):
            control.wait_until_actionable(30)
            if not {"AXCheckBox", "AXPress", "id"}.issubset(control.inspect()):
                raise AssertionError("Missing accessible Mods checkbox")
        lock = ax.get_by_id("mod-update-lock/0")
        print("Mods QA lock toggle", flush=True)
        lock.wait_until_actionable(20).click()
        lock.expect_checked()
        lock.wait_until_actionable()
        guest_check(ui, base + "grep -Eq '^SheepModUpdateLocks=.*Willow.jar.*true' ../instance.cfg",
                    "Update lock was not saved for Willow")
        ui.stop(app, menu=False)
        ax = open_section(ui, app, "Mods", browse=False)
        lock.expect_checked()
        print("Mods QA lock toggle", flush=True)
        lock.wait_until_actionable(20).click()
        lock.wait_until_actionable()
        unchecked(lock)
        guest_check(ui, base + "grep -Eq '^SheepModUpdateLocks=.*Willow.jar.*false' ../instance.cfg",
                    "Unlock was not saved for Willow")
        print("Mods QA checkboxes", flush=True)
        first.click()
        first.expect_checked()
        unchecked(second)
        all_rows.click()
        first.expect_checked()
        second.expect_checked()
        all_rows.expect_checked()
        all_rows.click()
        unchecked(first)
        unchecked(second)
        field = ax.get_by_id("instance-content-filter")
        set_filter(ui, field, "", "AbsentMod")
        ax.get_by_id("installed-mods-status", name="No matching mods.").wait_until_visible()
        set_filter(ui, field, "AbsentMod", "Willow")
        first.wait_until_visible()
        second.expect_absent()
        all_rows.click()
        first.expect_checked()
        set_filter(ui, field, "Willow", "")
        second.wait_until_visible()
        unchecked(second)
        print("Mods QA sort", flush=True)
        ax.get_by_id("installed-resource-sort-name").click()
        print("Mods QA columns", flush=True)
        ax.get_by_id("installed-resource-columns").focus()
        ax.get_by_id("installed-resource-columns").click()
        ax.get_by_id("installed-resource-column-picker").wait_until_visible()
        ui.key("esc")
        ax.get_by_id("installed-resource-column-picker").expect_absent()
        guest_check(ui, base + 'test "$(cat mods/Willow.jar)" = willow && test "$(cat mods/Yarrow.jar)" = yarrow',
                    "Selection changed installed mod files")


def choose(ui, ax, query, version, before="", *, auto_select=False):
    search(ui, ax, query, before)
    project = version["project"]
    picker = ax.get_by_id("download-version/" + project)
    print("Mods QA picker", flush=True)
    picker.click(45)
    option = ax.get_by_id(f"download-version/{project}/{version['id']}")
    print("Mods QA choose version", flush=True)
    option.click(45)
    picker.click()
    option.expect_selected()
    ax.get_by_id("download-version-close").click()
    selection = ax.get_by_id("download-project-select/" + project)
    print("Mods QA select project", flush=True)
    if not auto_select:
        selection.click()
    selection.expect_checked()


def download(ui, app):
    for kind in ("required", "optional"):
        with content_fixture(ui, app, "download_mods", fabric=True) as base:
            query, version, candidates = dependency_project(ui, kind)
            ax = open_section(ui, app, "Mods")
            choose(ui, ax, query, version)
            review = ax.get_by_id("download-review-install")
            submit = ax.get_by_id("download-queue-install")
            print("Mods QA review", flush=True)
            review.click()
            tree = ax.get_by_id("download-review-tree")
            tree.wait_until_visible(60)
            check = ax.get_by_id("download-review-select/" + version["project"])
            check.expect_checked()
            check.click()
            submit.expect_disabled()
            check.click()
            submit.wait_until_actionable()
            branch = ax.get_by_id("download-review-tree/" + kind)
            branch.click()
            branch.click()
            ax.get_by_id("download-review-close").click()
            tree.expect_absent()
            expect_absent(ui, base, "mods", version)
            print("Mods QA review", flush=True)
            review.click()
            tree.wait_until_visible(60)
            if kind == "optional":
                optional = ax.get_by_id("download-optional/" + candidates[0]["project"])
                unchecked(optional)
                optional.click()
                optional.expect_checked()
            print("Mods QA install", flush=True)
            submit.click()
            ax.get_by_id("instance-content-browse-downloads").wait_until_visible(120)
            ax.get_by_id("download-status").wait_until_visible()
            ax.get_by_id("mod-select/0").wait_until_visible(30)
            exact_file(ui, base, "mods", version)
            verify_any_candidate(ui, base, candidates)
            guest_check(ui, base + "cmp -s ../mmc-pack.json ../original-profile.json",
                        "Download changed the Minecraft profile")


def edit(ui, app, *, operation):
    """Use a two-mod Fabric graph so changing the root needs confirmation."""
    with content_fixture(ui, app, "mod_dependency_" + operation, fabric=True) as base:
        guest_check(ui, base + r"""
            mkdir graph
            printf '%s' '{"schemaVersion":1,"id":"qa_base","name":"Aster","version":"1.0"}' > graph/fabric.mod.json
            (cd graph && zip -q Aster.jar fabric.mod.json)
            printf '%s' '{"schemaVersion":1,"id":"qa_child","name":"Birch","version":"1.0","depends":{"qa_base":"*"}}' > graph/fabric.mod.json
            (cd graph && zip -q Birch.jar fabric.mod.json)
        """, "Could not create Fabric dependency fixtures")
        suffix = ".disabled" if operation == "enable" else ""
        guest_check(ui, base + f"""
            cp graph/Aster.jar mods/Aster.jar{suffix}
            cp graph/Birch.jar mods/Birch.jar{suffix}
        """, "Could not seed the dependency graph")
        ax = open_section(ui, app, "Mods", browse=False)
        ax.get_by_id("mod-row/0", name="Aster").wait_until_visible(25)
        ax.get_by_id("mod-row/1", name="Birch").wait_until_visible()
        action = {"enable": "mod-status/1", "disable": "mod-status/0", "remove": "mod-trash/0"}[operation]
        confirm = ax.get_by_id("mod-edit-confirm")
        cancel = ax.get_by_id("mod-edit-cancel")
        related = ax.get_by_id("mod-edit-related-item/0")
        for apply in (False, True):
            ax.get_by_id(action).click()
            if operation == "remove":
                confirm.click()
            related.wait_until_visible()
            ax.get_by_id("mod-edit-only-selected", name="Only Selected").wait_until_actionable()
            if not apply:
                cancel.click()
                related.expect_absent()
                guest_check(ui, base + f"""
                    cmp -s graph/Aster.jar mods/Aster.jar{suffix}
                    cmp -s graph/Birch.jar mods/Birch.jar{suffix}
                """, "Cancellation altered installed archives")
            else:
                confirm.click()
                related.expect_absent()
        ui.stop(app, menu=False)
        ax = open_section(ui, app, "Mods", browse=False)
        if operation == "remove":
            ax.get_by_id("mod-row/0", name="Birch").wait_until_visible()
            ax.get_by_id("mod-row/1").expect_absent()
            guest_check(ui, base + """
                test ! -e mods/Aster.jar && test ! -e mods/Aster.jar.disabled
                cmp -s graph/Birch.jar mods/Birch.jar.disabled
            """, "Removal or dependent disable did not persist")
        else:
            after = "" if operation == "enable" else ".disabled"
            for index, name in enumerate(("Aster", "Birch")):
                toggle = ax.get_by_id(f"mod-status/{index}").wait_until_visible()
                if after:
                    unchecked(toggle)
                else:
                    toggle.expect_checked()
                guest_check(ui, base + f"""
                    cmp -s graph/{name}.jar mods/{name}.jar{after}
                    test ! -e mods/{name}.jar{suffix}
                """, "Related mod change did not persist")


def reorder(ui, app):
    from ..accounts.order import option_move
    from .resource_drag_drop import drag

    with content_fixture(ui, app, "mod_reorder", fabric=True) as base:
        guest_check(ui, base + "printf willow > mods/Willow.jar\nprintf yarrow > mods/Yarrow.jar",
                    "Could not prepare mod order fixture")
        guest_check(ui, base + r"""
            printf '\n[UI]\nmods_Page\\ColumnsOverride=true\n' >> ../instance.cfg
            grep -E 'mods_Page.*ColumnsVisibility=' ../../../sheeplauncher.cfg > ../original-columns || test $? = 1
        """, "Could not isolate mod column settings")
        ax = open_section(ui, app, "Mods", browse=False)
        header = "installed-resource-sort-name"
        print("Mods QA name header", flush=True)
        ax.get_by_id(header, name="Name, ascending").click(25)
        ax.get_by_id(header, name="Name, descending").wait_until_actionable()
        print("Mods QA descending", flush=True)
        yarrow = ui.wait("Yarrow", exact=False)
        willow = ui.wait("Willow", exact=False)
        if yarrow[1] >= willow[1]:
            raise AssertionError("Descending mod sort did not move Yarrow above Willow")
        print("Mods QA native drag because AX has no row drag operation", flush=True)
        drag(ui, willow, yarrow)
        guest_check(ui, base + "grep -Eq 'ManualOrder=.*Willow.jar.*Yarrow.jar' ../instance.cfg",
                    "The mod drag order was not persisted")
        columns = ax.get_by_id("installed-resource-columns")
        columns.click()
        local = ax.get_by_id("installed-resource-columns-override")
        local.expect_absent()
        print("Mods QA checking version column", flush=True)
        version = ax.get_by_id("installed-resource-column-version")
        version.expect_checked()
        version.click()
        ax.get_by_id("installed-resource-sort-version").expect_absent()
        columns.click()
        ui.stop(app, menu=False)
        ax = open_section(ui, app, "Mods", browse=False)
        ax.get_by_id("mod-row/0").wait_until_visible(25)
        # Move the first row down after restart. The command is a no-op at
        # the lower boundary, so a persisted reverse order proves its position.
        ax.get_by_id("installed-resource-sort-name", name="Name").wait_until_visible()
        ax.get_by_id("mod-row/0", name="Willow.jar").focus()
        option_move(ui, "down")
        guest_check(ui, base + r"""
            for attempt in {1..30}; do
                if grep -Eq 'ManualOrder=.*Yarrow.jar.*Willow.jar' ../instance.cfg; then exit 0; fi
                sleep .2
            done
            exit 1
        """, "Manual order lost on restart or keyboard reorder failed")
        ax.get_by_id("installed-resource-sort-version").expect_absent()
        ax.get_by_id("installed-resource-columns").click()
        local.expect_absent()
        unchecked(version)
        guest_check(ui, base + r"""
            grep -Eq 'mods_Page.*ColumnsVisibility=.*Version.*false' ../instance.cfg
            { grep -E 'mods_Page.*ColumnsVisibility=' ../../../sheeplauncher.cfg || test $? = 1; } | cmp -s - ../original-columns
        """, "Column setting was not isolated to the fixture")
        guest_check(ui, base + 'test "$(cat mods/Willow.jar)" = willow && test "$(cat mods/Yarrow.jar)" = yarrow',
                    "Mod ordering changed the mod archives")


def subset(ui, app):
    from .online_resource_common import catalog, latest

    with content_fixture(ui, app, "mod_install_subset", fabric=True) as base:
        candidates = catalog(ui, "sodium", loader="fabric")
        selected = candidates[0]
        excluded = latest(ui, "modmenu", loader="fabric")
        ax = open_section(ui, app, "Mods")
        before = ""
        for query, root in (("Sodium", selected), ("Mod Menu", excluded)):
            search(ui, ax, query, before)
            before = query
            checkbox = ax.get_by_id("download-project-select/" + root["project"])
            checkbox.click(40)
            checkbox.expect_checked()
            print("Mods QA checked root", query, flush=True)
        ax.get_by_id("download-review-install").click()
        ax.get_by_id("download-review-tree").wait_until_visible(60)
        ax.get_by_id("download-review-select/" + selected["project"]).expect_checked()
        other = ax.get_by_id("download-review-select/" + excluded["project"])
        other.expect_checked()
        other.click()
        unchecked(other)
        ax.get_by_id("download-queue-install", name="Install 1 Mod").click()
        ax.get_by_id("instance-content-browse-downloads").wait_until_visible(120)
        ax.get_by_id("download-status").wait_until_visible()
        ax.get_by_id("mod-select/0").wait_until_visible()
        ui.stop(app, menu=False)
        verify_any_candidate(ui, base, candidates)
        expect_absent(ui, base, "mods", excluded)
        guest_check(ui, base + """
            test "$(find mods -maxdepth 1 -type f -name '*.jar' | wc -l)" -eq 1
            cmp -s ../original-profile.json ../mmc-pack.json
        """, "Unexpected additional archive or profile edit")


def padding(ui, app):
    with content_fixture(ui, app, "mod_padding", fabric=True) as base:
        guest_check(ui, base + "printf test > mods/Juniper.jar", "Could not prepare a mod row")
        ax = open_section(ui, app, "Mods", browse=False)

        def change(section, before, after):
            key = section + "-row-padding"
            ax.get_by_id(key, name="Row padding: " + before).click(30)
            ax.get_by_id(key + "/" + before.lower()).expect_checked()
            option = ax.get_by_id(key + "/" + after.lower(), name=after)
            if not {"AXRadioButton", "AXPress", "id"}.issubset(option.inspect()):
                raise AssertionError("Missing padding option")
            option.click()
            option.expect_absent()
            ax.get_by_id(key, name="Row padding: " + after).wait_until_actionable()
            print("Mods QA padding", section, after, flush=True)

        change("instance-resources", "Default", "Compact")
        ax.get_by_id("instance-content-browse-downloads").click()
        change("download-projects", "Compact", "Comfortable")
        ax.get_by_id("history-back").click()
        ax.get_by_id("instance-resources-row-padding", name="Row padding: Comfortable").wait_until_visible()
        ax.get_by_id("editor-nav-Version").click()
        change("instance-components", "Comfortable", "Default")
        ax.get_by_id("editor-nav-Mods").click()
        ax.get_by_id("instance-resources-row-padding", name="Row padding: Default").wait_until_visible()
        guest_check(ui, base + 'test "$(cat mods/Juniper.jar)" = test && cmp -s ../original-profile.json ../mmc-pack.json',
                    "Row padding modified the mod archive or Minecraft profile")
