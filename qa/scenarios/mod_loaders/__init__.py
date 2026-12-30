# SPDX-License-Identifier: GPL-3.0-only
import re
import time


def picker(ui, app):
    from ..instance_management.creation_flow import FABRIC, FORGE, close_form, fixture, identified, launch, open_form, open_loader

    with fixture(ui, app):
        ax = launch(ui, app)
        dialog = open_form(ax)
        dialog.get_by_id("confirm-dialog").wait_until_actionable(60)
        open_loader(dialog)
        choices = []
        for uid, name in ((FABRIC, "Fabric"), (FORGE, "Forge"), ("org.quiltmc.quilt-loader", "Quilt")):
            choice = dialog.get_by_id("creation-loader/" + uid, name=name)
            identified(choice, "AXRadioButton", press=True)
            choices.append((choice, name))
            print("Creation loader verified through Accessibility:", name, flush=True)
        picker_display(ui, choices)
        close_form(ax, dialog)


def picker_display(ui, choices):
    from ..workspace import pointer_scale

    scale = pointer_scale(ui)
    deadline = time.monotonic() + 25
    missing = dict(choices)
    while missing:
        ui.words()
        for choice, name in list(missing.items()):
            x, y, width, height = choice.frame()
            box = (x * scale, y * scale, (x + width) * scale, (y + height) * scale)
            pattern = r"(?<!legacy )\b" + re.escape(name) + r"\b"
            words = [label for label, col, row in ui.labels if box[0] <= col < box[2] and box[1] <= row < box[3]]
            words.extend(label for label, _, _ in ui.enlarged_words(box))
            if any(re.search(pattern, label, re.IGNORECASE) for label in words):
                del missing[choice]
        if missing and time.monotonic() >= deadline:
            raise TimeoutError("No visible label inside the loader choices for " + ", ".join(missing.values()))


def filter_components(ui, app):
    from ..instance_management.copy import fixture
    from ..accounts.instance_profile import select_instance

    with fixture(ui, app, "components", unique=True) as base:
        ui.shell(base + r'''
            cd WoolSource
            test -f "$tag"
            cat > mmc-pack.json <<'JSON'
{"formatVersion":1,"components":[
{"uid":"net.minecraft","version":"1.20.1","important":true,"cachedName":"Minecraft"},
{"uid":"qa.first","version":"2.51","cachedName":"Silver Birch"},
{"uid":"qa.second","version":"3.62","cachedName":"Red Maple","disabled":true}]}
JSON
            cp mmc-pack.json original.json
        ''')

        def open_page():
            ax = select_instance(ui, app)
            ax.get_by_id("sidebar-overview").click()
            nav = ax.get_by_id("editor-nav-Version", name="Version")
            nav.wait_until_actionable()
            if "AXButton" not in nav.inspect():
                raise AssertionError("Version navigation role")
            nav.click()
            field = ax.get_by_id("instance-version-component-search", name="Search installed components")
            field.wait_until_visible(25)
            ax.get_by_id("editor-nav-Version", name="Version, selected").wait_until_visible()
            field.run("value", value="")
            if "AXTextField" not in field.inspect():
                raise AssertionError("Component search role")
            return ax, field

        def rows(*visible):
            if visible:
                box = ax.get_by_id("instance-version-components", name="Installed Components")
                box.wait_until_visible()
                if "AXList" not in box.inspect():
                    raise AssertionError("Installed components role")
                ax.get_by_id("instance-version-components-empty").expect_absent()
            for index, (uid, label) in enumerate((
                    ("net.minecraft", "Minecraft, net.minecraft, 1.20.1, Enabled"),
                    ("qa.first", "Silver Birch, qa.first, 2.51, Enabled"),
                    ("qa.second", "Red Maple, qa.second, 3.62, Disabled"))):
                key = "instance-version-component/" + uid
                if index in visible:
                    row = ax.get_by_id(key, name=label)
                    row.wait_until_actionable()
                    # AccessKit maps ListBoxOption to AXStaticText on macOS.
                    if "AXStaticText" not in row.inspect():
                        raise AssertionError("Component option role")
                else:
                    ax.get_by_id(key).expect_absent()

        ax, field = open_page()
        rows(0, 1, 2)
        field.fill("qA.")
        rows(1, 2)
        # The helper redacts identifiers in tree reports. Compare synthetic
        # row positions in memory to check ordering independently.
        if ui.wait("Silver Birch")[1] >= ui.wait("Red Maple")[1]:
            raise AssertionError("Filtering changed component order")
        later = ax.get_by_id("instance-version-component/qa.second")
        later.click()
        later.expect_selected()
        field.fill("vEr Bi")
        rows(1)
        field.fill(".62")
        rows(2)
        later.expect_selected()
        field.fill("dIsAb")
        rows(2)
        field.fill(".*")
        empty = ax.get_by_id("instance-version-components-empty", name="No installed components match your search.")
        empty.wait_until_visible()
        if "AXGroup" not in empty.inspect():
            raise AssertionError("Component status role")
        rows()
        field.fill("")
        rows(0, 1, 2)
        later.expect_selected()
        field.fill("Birch")
        rows(1)
        ui.stop(app, menu=False)
        ui.shell(base + 'cd WoolSource && cmp -s mmc-pack.json original.json')
        ax, field = open_page()
        rows(0, 1, 2)
        ui.stop(app, menu=False)
        ui.shell(base + 'cd WoolSource && cmp -s mmc-pack.json original.json')
