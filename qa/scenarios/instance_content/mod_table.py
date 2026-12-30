# SPDX-License-Identifier: GPL-3.0-only
"""Exercise installed Mods and Download Mods using tagged synthetic instances."""

from .online_resource_common import content_fixture, exact_file, expect_absent, open_section, search
from .resource_dependencies import dependency_project, verify_any_candidate
from .resource_columns import text_cell
from .resource_optional_dependencies import unchecked
from .world_refresh import guest_check, set_filter


def replacement(ui, app):
    from .reset_metadata_resource_types import mod_menu

    with content_fixture(ui, app, "mod_replacement", fabric=True) as base:
        guest_check(ui, base + r"""
            mkdir -p fixture mods/.index
            printf '%s' '{"schemaVersion":1,"id":"qa_aster","name":"Aster","version":"1.0"}' > fixture/fabric.mod.json
            (cd fixture && zip -q original.jar fabric.mod.json)
            cp fixture/original.jar mods/Aster.jar
            cat > fixture/original.pw.toml <<EOF
name = "Aster"
filename = "Aster.jar"
[download]
mode = "url"
[update.modrinth]
mod-id = "qa-aster"
version = "synthetic"
EOF
            cp fixture/original.pw.toml mods/.index/Aster.pw.toml
            stat -f '%d:%i' mods/Aster.jar > fixture/archive-owner
            stat -f '%d:%i' mods/.index/Aster.pw.toml > fixture/index-owner
        """, "Could not create the synthetic mod and metadata")

        def open_mod():
            ax = open_section(ui, app, "Mods", browse=False)
            ax.get_by_id("mod-row/0", name="Aster").wait_until_visible(25)
            return ax

        def swap(path, owner):
            guest_check(ui, base + f"""
                test -f {path} && test ! -L {path} || exit 72
                cp {path} fixture/next
                test ! fixture/next -ef {path}
                mv -f fixture/next {path}
                stat -f '%d:%i' {path} > fixture/{owner}-owner
            """, f"Could not replace the selected {owner} with a byte-identical copy")

        def verify(phase):
            ui.stop(app, menu=False)
            open_mod()
            ui.stop(app, menu=False)
            guest_check(ui, base + r"""
                cmp -s fixture/original.jar mods/Aster.jar
                cmp -s fixture/original.pw.toml mods/.index/Aster.pw.toml
                stat -f '%d:%i' mods/Aster.jar | cmp -s - fixture/archive-owner
                stat -f '%d:%i' mods/.index/Aster.pw.toml | cmp -s - fixture/index-owner
                test ! -e mods/Aster.jar.disabled
                test "$(cat mods/check)" = original
            """, f"Archive, metadata or neighboring file changed after {phase}")
            print(f"Verified archive and sidecar identities and bytes after {phase} and restart.", flush=True)

        for path, owner in (("mods/Aster.jar", "archive"), ("mods/.index/Aster.pw.toml", "index")):
            ax = open_mod()
            ax.get_by_id("mod-trash/0").click()
            confirm = ax.get_by_id("mod-edit-confirm").wait_until_actionable()
            swap(path, owner)
            confirm.click()
            ax.get_by_id("mod-error", name="The selected content changed. Select it again.").wait_until_visible(20)
            confirm.expect_absent()
            verify(f"rejecting removal after a byte-identical {owner} replacement")

        ax = open_mod()
        row = ax.get_by_id("mod-row/0", name="Aster")
        row.click()
        row.expect_selected()
        mod_menu(ui, ax, "mod")
        reset = ax.get_by_id("mod-reset-metadata", name="Reset Update Metadata").wait_until_actionable()
        swap("mods/Aster.jar", "archive")
        reset.click()
        ax.get_by_id(
            "mod-error", name="The selected content or update metadata changed. Select the items again."
        ).wait_until_visible(20)
        verify("rejecting a single metadata reset after the archive was replaced")


def installed(ui, app):
    import io
    import json
    import zipfile

    from PIL import Image

    from ..instance_management.grid import frame_in_points
    from ..workspace import pointer_scale
    from ..zip_fixtures import encoded_zip

    def solid(size, color):
        buffer = io.BytesIO()
        Image.new("RGB", (size, size), color).save(buffer, format="PNG")
        return buffer.getvalue()

    def archive(descriptor, data, color):
        return encoded_zip([
            (descriptor, json.dumps(data), zipfile.ZIP_DEFLATED),
            ("small.png", solid(16, (255, 0, 0)), zipfile.ZIP_DEFLATED),
            ("large.png", solid(128, color), zipfile.ZIP_DEFLATED),
        ])

    willow = archive("fabric.mod.json", {
        "schemaVersion": 1, "id": "qa_willow", "name": "Willow.jar", "version": "1.10",
        "environment": "client", "icon": {"16": "small.png", "128": "large.png"},
    }, (0, 255, 0))
    yarrow = archive("quilt.mod.json", {
        "schema_version": 1, "quilt_loader": {
            "id": "qa_yarrow", "version": "1.9",
            "metadata": {"name": "Yarrow.jar", "icon": {"16x16": "small.png", "128x128": "large.png"}},
        },
    }, (0, 0, 255))
    with content_fixture(ui, app, "list_mods", fabric=True) as base:
        guest_check(ui, base + f"willow={willow}\nyarrow={yarrow}\n" + """
            printf '\nUI/mods_Page/ColumnsOverride=true\nUI/mods_Page/ColumnsVisibility={"Version":true}\n' >> ../instance.cfg
            mkdir versions
            printf %s "$willow" | /usr/bin/base64 -D > versions/Willow.jar
            printf %s "$yarrow" | /usr/bin/base64 -D > versions/Yarrow.jar
            cp versions/*.jar mods/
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
        for index, color in enumerate(((0, 255, 0), (0, 0, 255))):
            icon = ax.get_by_id(f"mod-artwork/{index}", name="Mod artwork")
            icon.run("visible", role="AXImage")
            x, y, width, height = icon.frame()
            scale = pointer_scale(ui)
            frame = frame_in_points(ui, scale)
            pixel = frame.getpixel((x + width // 2, y + height // 2))
            if any(abs(a - b) > 12 for a, b in zip(pixel, color)):
                raise AssertionError("The installed mod did not show its largest icon")
        print("Verified the Fabric and Quilt artwork colors in memory using AX image frames.", flush=True)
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
        set_filter(ui, field, "AbsentMod", "Will.*")
        ax.get_by_id("installed-mods-status", name="No matching mods.").wait_until_visible()
        set_filter(ui, field, "Will.*", "wIlLoW")
        first.wait_until_visible()
        second.expect_absent()
        all_rows.click()
        first.expect_checked()
        set_filter(ui, field, "wIlLoW", "")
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
        header = "installed-resource-sort-version"
        ax.get_by_id(header, name="Version").click()
        ax.get_by_id(header, name="Version, ascending").wait_until_actionable()
        ui.stop(app, menu=False)
        ax = open_section(ui, app, "Mods", browse=False)
        ax.get_by_id(header, name="Version, ascending").wait_until_actionable()
        yarrow = ax.get_by_id("mod-row/1", name="Yarrow.jar").wait_until_visible().frame()
        willow = ax.get_by_id("mod-row/0", name="Willow.jar").wait_until_visible().frame()
        if yarrow[1] + yarrow[3] > willow[1] + 1:
            raise AssertionError("Version 1.9 must sort before 1.10 after restart.")
        guest_check(ui, base + """
            cmp -s versions/Willow.jar mods/Willow.jar
            cmp -s versions/Yarrow.jar mods/Yarrow.jar
            grep -Fq 'SortColumn=Version ^' ../instance.cfg
        """, "Sorting changed a mod or lost the version preference")
        columns = ax.get_by_id("installed-resource-columns")
        for keys in (("Provider", "Side"), ("Loaders", "Release Type")):
            columns.click()
            for label in keys:
                key = label.lower().replace(" ", "-")
                option = ax.get_by_id("installed-resource-column-" + key)
                option.click()
                option.expect_checked()
            columns.click()
            values = {"Provider": "Unknown", "Side": "both", "Loaders": "—", "Release Type": "Unknown"}
            for label in keys:
                text_cell(ax, "mod", 0, label, values[label])
            columns.click()
            for label in keys:
                key = label.lower().replace(" ", "-")
                option = ax.get_by_id("installed-resource-column-" + key)
                option.click()
                unchecked(option)
            columns.click()


def choose(ui, ax, query, version, before="", *, auto_select=False):
    from ax import AXError
    from ..modpacks.live_archives import present

    search(ui, ax, query, before)
    project = version["project"]
    picker = ax.get_by_id("download-version/" + project)
    print("Mods QA picker", flush=True)
    picker.click(45)
    popup = ax.get_by_id("download-version-popup", name="Choose Version")
    popup.run("visible", role="AXWindow")
    options = ax.get_by_id("download-version-options", name="Compatible versions")
    options.wait_until_visible()
    choices = ax.within("download-version-options")
    option = choices.get_by_id(f"download-version/{project}/{version['id']}")
    print("Mods QA choose version", flush=True)
    try:
        option.wait_until_actionable(45)
    except AXError as error:
        if error.reason != "missing":
            raise
        if not present(popup):
            detail = "the picker closed while the search changed"
        elif present(ax.get_by_id("download-versions-loading")):
            detail = "the catalog is still loading"
        elif present(ax.get_by_id("download-versions-retry")):
            detail = "the catalog failed and offered Retry"
        elif any(",AXRadioButton," in row for row in choices.tree()):
            detail = "the catalog contains other versions only"
        else:
            detail = "there are no compatible options"
        raise AssertionError("Missing the selected public version because " + detail) from None
    if not {"AXRadioButton", "id", "AXPress"}.issubset(option.inspect()):
        raise AssertionError("The version must be an identified, actionable radio button")
    option.click()
    popup.expect_absent()
    picker.click()
    popup.wait_until_visible()
    option.expect_selected()
    ax.get_by_id("download-version-close").click()
    popup.expect_absent()
    selection = ax.get_by_id("download-project-select/" + project)
    print("Mods QA select project", flush=True)
    if not auto_select:
        selection.click()
    selection.expect_checked()


def download(ui, app):
    from ..launcher_settings.mod_behavior import preferences

    for kind in ("required", "optional"):
        print(f"Mods QA checking {kind} dependencies", flush=True)
        with preferences(ui, app, ModMetadataDisabled=False, ModDependenciesDisabled=False), \
                content_fixture(ui, app, "download_mods", fabric=True) as base:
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
            child = "download-plan-required/" if kind == "required" else "download-optional/"
            entry = ax.get_by_id(child + candidates[0]["project"])
            entry.wait_until_visible()
            branch.click()
            entry.expect_absent()
            branch.click()
            entry.wait_until_visible()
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
    """Confirm required dependencies and leave incompatible or discouraged mods alone."""
    from contextlib import nullcontext
    from ..launcher_settings.mod_behavior import preferences

    for neoforge in (False, True):
        check_edit(ui, app, operation, neoforge)
    check_edit(ui, app, operation, True, mixed=True)

    settings = preferences(ui, app, ModMetadataDisabled=False) if operation == "enable" else nullcontext()
    with settings:
        for only_selected in (False, True):
            check_duplicate_id(ui, app, operation, only_selected)


def check_duplicate_id(ui, app, operation, only_selected):
    # Alder sorts ahead of Aster. Its inactive copy must not hide an
    # enabled dependency. Disable both copies to exercise Only Selected.
    with content_fixture(ui, app, "mod_dependency_" + operation, fabric=True) as base:
        enable = operation == "enable"
        active = not (enable and only_selected)
        guest_check(ui, base + r"""
            mkdir graph
            cd graph
            printf '%s' '{"schemaVersion":1,"id":"qa_base","name":"Alder","version":"0.9"}' > fabric.mod.json
            zip -q Alder.jar fabric.mod.json
            cp Alder.jar ../mods/Alder.jar.disabled
            printf '%s' '{"schemaVersion":1,"id":"qa_base","name":"Aster","version":"1.0"}' > fabric.mod.json
            zip -q Aster.jar fabric.mod.json
            printf '%s' '{"schemaVersion":1,"id":"qa_child","name":"Birch","version":"1.0","depends":{"qa_base":"*"}}' > fabric.mod.json
            zip -q Birch.jar fabric.mod.json
        """ + f"""
            cp Aster.jar ../mods/Aster.jar{'' if active else '.disabled'}
            cp Birch.jar ../mods/Birch.jar{'.disabled' if enable else ''}
        """, "Could not prepare duplicate mod IDs")

        if enable:
            target = "Alder" if active else "Aster"
            guest_check(ui, base + f"""
                mkdir mods/.index
                cat > mods/.index/base.pw.toml <<'INDEX'
filename = "{target}.jar.disabled"
[download]
mode = "url"
[update.modrinth]
mod-id = "qa-base"
version = "red"
INDEX
                cat > mods/.index/child.pw.toml <<'INDEX'
filename = "Birch.jar.disabled"
x-prismlauncher-dependencies = [{{addonId="qa-base",type="required"}}]
[download]
mode = "url"
[update.modrinth]
mod-id = "qa-child"
version = "green"
INDEX
                cp -R mods/.index graph/index
            """, "Could not add the matching project requirement")

        def verify_files(aster, birch):
            checks = ["diff -qr graph/index mods/.index >/dev/null"] if enable else []
            for name, state in (("Alder", False), ("Aster", aster), ("Birch", birch)):
                source = f"graph/{name}.jar"
                for enabled, suffix in ((True, ""), (False, ".disabled")):
                    path = f"mods/{name}.jar{suffix}"
                    checks.append(f"test ! -L {path}")
                    checks.append(f"cmp -s {source} {path}" if state is enabled else f"test ! -e {path}")
            guest_check(ui, base + "\n".join(checks), "Duplicate-ID edit affected unexpected archives")

        def verify_rows(ax, aster, birch):
            rows = [("Alder", False)]
            if aster is not None:
                rows.append(("Aster", aster))
            rows.append(("Birch", birch))
            for index, (name, checked) in enumerate(rows):
                ax.get_by_id(f"mod-row/{index}", name=name).wait_until_visible(25)
                toggle = ax.get_by_id(f"mod-status/{index}").wait_until_visible()
                if checked:
                    toggle.expect_checked()
                else:
                    unchecked(toggle)
            ax.get_by_id(f"mod-row/{len(rows)}").expect_absent()
            verify_files(aster, birch)

        ax = open_section(ui, app, "Mods", browse=False)
        verify_rows(ax, active, not enable)
        action = {"enable": "mod-status/2", "disable": "mod-status/1", "remove": "mod-trash/1"}[operation]
        if enable and active:
            ax.get_by_id(action).click()
            ax.get_by_id(action).expect_checked(20)
            ax.get_by_id("mod-edit-related-mods").expect_absent()
        else:
            for cancel in (True, False):
                ax.get_by_id(action).click()
                if operation == "remove":
                    ax.get_by_id("mod-edit-confirm", name="Remove").click()
                expected = "Aster (Aster.jar.disabled)" if enable else "Birch (Birch.jar)"
                related = ax.get_by_id("mod-edit-related-item/0", name=expected)
                related.wait_until_visible()
                ax.get_by_id("mod-edit-related-item/1").expect_absent()
                if cancel:
                    ax.get_by_id("mod-edit-cancel", name="Cancel").click()
                    related.expect_absent()
                    verify_files(active, not enable)
                else:
                    if only_selected:
                        ax.get_by_id("mod-edit-only-selected", name="Only Selected").click()
                    else:
                        ax.get_by_id("mod-edit-confirm", name="Disable Dependent Mods").click()
                    related.expect_absent()
        after = None if operation == "remove" else (active and enable)
        ax.get_by_id("mod-status/0").wait_until_actionable(25)
        verify_rows(ax, after, enable or only_selected)
        ui.stop(app, menu=False)
        ax = open_section(ui, app, "Mods", browse=False)
        verify_rows(ax, after, enable or only_selected)
        print("Verified duplicate mod IDs after restart", operation, "only selected", only_selected, flush=True)


def check_edit(ui, app, operation, neoforge, *, mixed=False):
    with content_fixture(ui, app, "mod_dependency_" + operation, fabric=not neoforge) as base:
        if neoforge:
            guest_check(ui, base + r"""
                printf '%s' '{"formatVersion":1,"components":[{"uid":"net.minecraft","version":"1.21.1","important":true},{"uid":"net.neoforged","version":"21.1.1"}]}' > ../mmc-pack.json
                mkdir -p graph/META-INF
                cd graph
                descriptor=META-INF/neoforge.mods.toml
                printf '%s\n' '[[mods]]' 'modId="qa_base"' 'displayName="Aster"' 'version="1.0"' > "$descriptor"
                zip -q Aster.jar "$descriptor"
                printf '%s\n' '[[mods]]' 'modId="qa_child"' 'displayName="Birch"' 'version="1.0"' \
                    '[[dependencies.qa_child]]' 'modId="qa_base"' 'type="required"' \
                    '[[dependencies.qa_child]]' 'modId="qa_peer"' 'type="incompatible"' > "$descriptor"
                zip -q Birch.jar "$descriptor"
                printf '%s\n' '[[mods]]' 'modId="qa_peer"' 'displayName="Cedar"' 'version="1.0"' \
                    '[[dependencies.qa_peer]]' 'modId="qa_base"' 'type="discouraged"' > "$descriptor"
                zip -q Cedar.jar "$descriptor"
            """, "Could not create NeoForge dependency fixtures")
        else:
            guest_check(ui, base + r"""
                mkdir graph
                printf '%s' '{"schemaVersion":1,"id":"qa_base","name":"Aster","version":"1.0"}' > graph/fabric.mod.json
                (cd graph && zip -q Aster.jar fabric.mod.json)
                printf '%s' '{"schemaVersion":1,"id":"qa_child","name":"Birch","version":"1.0","depends":{"qa_base":"*"}}' > graph/fabric.mod.json
                (cd graph && zip -q Birch.jar fabric.mod.json)
            """, "Could not create Fabric dependency fixtures")
        if mixed:
            guest_check(ui, base + r"""
                cd graph
                printf '%s' '{"schemaVersion":1,"id":"qa_child","name":"Shadow","version":"1.0"}' > fabric.mod.json
                zip -q Birch.jar fabric.mod.json
            """, "Could not append a conflicting second descriptor to the dependency fixture")
        suffix = ".disabled" if operation == "enable" else ""
        if neoforge:
            guest_check(ui, base + f"cp graph/Cedar.jar mods/Cedar.jar{suffix}",
                        "Could not seed the unrelated mod")
        guest_check(ui, base + f"""
            cp graph/Aster.jar mods/Aster.jar{suffix}
            cp graph/Birch.jar mods/Birch.jar{suffix}
        """, "Could not seed the dependency graph")
        ax = open_section(ui, app, "Mods", browse=False)
        ax.get_by_id("mod-row/0", name="Aster").wait_until_visible(25)
        ax.get_by_id("mod-row/1", name="Birch").wait_until_visible()
        if neoforge:
            ax.get_by_id("mod-row/2", name="Cedar").wait_until_visible()
        action = {"enable": "mod-status/1", "disable": "mod-status/0", "remove": "mod-trash/0"}[operation]
        confirm = ax.get_by_id("mod-edit-confirm")
        cancel = ax.get_by_id("mod-edit-cancel")
        related = ax.get_by_id("mod-edit-related-item/0")
        for apply in (False, True):
            ax.get_by_id(action).click()
            if operation == "remove":
                confirm.click()
            related.wait_until_visible()
            ax.get_by_id("mod-edit-related-item/1").expect_absent()
            ax.get_by_id("mod-edit-only-selected", name="Only Selected").wait_until_actionable()
            if not apply:
                cancel.click()
                related.expect_absent()
                guest_check(ui, base + f"""
                    cmp -s graph/Aster.jar mods/Aster.jar{suffix}
                    cmp -s graph/Birch.jar mods/Birch.jar{suffix}
                """, "Cancellation altered installed archives")
                if neoforge:
                    guest_check(ui, base + f"cmp -s graph/Cedar.jar mods/Cedar.jar{suffix}",
                                "Cancellation altered an unrelated mod")
            else:
                confirm.click()
                related.expect_absent()
        ui.stop(app, menu=False)
        ax = open_section(ui, app, "Mods", browse=False)
        if neoforge:
            peer = 1 if operation == "remove" else 2
            ax.get_by_id(f"mod-row/{peer}", name="Cedar").wait_until_visible()
            status = ax.get_by_id(f"mod-status/{peer}")
            if suffix:
                unchecked(status)
            else:
                status.expect_checked()
            other = "" if suffix else ".disabled"
            guest_check(ui, base + f"""
                cmp -s graph/Cedar.jar mods/Cedar.jar{suffix}
                test ! -e mods/Cedar.jar{other}
            """, "A non-required dependency changed on disk")
        if operation == "remove":
            ax.get_by_id("mod-row/0", name="Birch").wait_until_visible()
            ax.get_by_id("mod-row/2" if neoforge else "mod-row/1").expect_absent()
            guest_check(ui, base + """
                test ! -e mods/Aster.jar && test ! -e mods/Aster.jar.disabled || exit 1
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
        selected = next((item for item in candidates[:80] if not any(
            dep["dependency_type"] in {"required", "optional"} for dep in item["dependencies"]
        )), None)
        if selected is None:
            raise AssertionError("Expected a dependency-free Sodium release.")
        excluded = latest(ui, "modmenu", loader="fabric")
        ax = open_section(ui, app, "Mods")
        # Reuse a project visible in both searches. Clicking the old result
        # during the delayed search used to dismiss the picker underneath us.
        search(ui, ax, "sodium")
        trigger = ax.get_by_id("download-version/" + selected["project"])
        trigger.wait_until_actionable(45)
        choose(ui, ax, "Sodium", selected, before="sodium")
        search(ui, ax, "Mod Menu", "Sodium")
        checkbox = ax.get_by_id("download-project-select/" + excluded["project"])
        checkbox.click(40)
        checkbox.expect_checked()
        ax.get_by_id("download-review-install").click()
        ax.get_by_id("download-review-tree").wait_until_visible(60)
        ax.get_by_id("download-review-select/" + selected["project"]).expect_checked()
        other = ax.get_by_id("download-review-select/" + excluded["project"])
        other.expect_checked()
        other.click()
        unchecked(other)
        guest_check(ui, base + """
            dd if=/dev/zero of=mods/Existing.jar.disabled bs=1 count=1 seek=1073741824 2>/dev/null
            test "$(stat -f %z mods/Existing.jar.disabled)" -eq 1073741825
            test "$(stat -f %b mods/Existing.jar.disabled)" -lt 2048
            stat -f '%i:%z:%m' mods/Existing.jar.disabled > ../existing-mod
        """, "Could not prepare the sparse disabled mod above the dependency scan limit")
        ax.get_by_id("download-queue-install", name="Install 1 Mod").click()
        ax.get_by_id("instance-content-browse-downloads").wait_until_visible(120)
        ax.get_by_id("download-status").wait_until_visible()
        ax.get_by_id("mod-select/0").wait_until_visible()
        ui.stop(app, menu=False)
        exact_file(ui, base, "mods", selected)
        expect_absent(ui, base, "mods", excluded)
        guest_check(ui, base + """
            test "$(find mods -maxdepth 1 -type f -name '*.jar' | wc -l)" -eq 1
            stat -f '%i:%z:%m' mods/Existing.jar.disabled | cmp -s - ../existing-mod
            test "$(cat mods/check)" = original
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
