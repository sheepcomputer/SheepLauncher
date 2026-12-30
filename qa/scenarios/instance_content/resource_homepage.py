# SPDX-License-Identifier: GPL-3.0-only
"""Verify installed Mods only offer validated Modrinth project links."""
import json
import shlex

from .online_resource_common import content_fixture, open_section
from .resource_project_details import browser
from .world_refresh import guest_check, set_filter


def exercise(ui, app):
    with content_fixture(ui, app, "resource_homepage", fabric=True) as base:
        fixtures = [
            ("Aster", "file:///synthetic-path"),
            ("Birch", "https://user@modrinth.com/mod/sodium"),
            ("Clover", "https://example.invalid/mod/sodium"),
            ("Juniper", "https://modrinth.com/mod/AANobbMI"),
            ("Willow", "https://modrinth.com/mod/mOgUt4GM"),
        ]
        guest_check(ui, base + "mkdir homepage-fixture", "Could not create homepage fixtures")
        for name, url in fixtures:
            manifest = json.dumps({"schemaVersion": 1, "name": name, "id": name.lower(),
                                   "version": "1.0", "contact": {"homepage": url}})
            guest_check(ui, base + f"""
                cd homepage-fixture
                printf '%s' {shlex.quote(manifest)} > fabric.mod.json
                zip -q {name}.jar fabric.mod.json
                cp {name}.jar ../mods/
            """, "Could not create mod manifest")
        ax = open_section(ui, app, "Mods", browse=False)
        field = ax.get_by_id("instance-content-filter", name="Filter items")
        previous = ""
        for index, (name, url) in enumerate(fixtures):
            # A short window may virtualize the final row below the viewport.
            set_filter(ui, field, previous, name)
            previous = name
            row = ax.get_by_id(f"mod-row/{index}", name=name)
            row.wait_until_visible(30).focus()
            print(f"Checking homepage fixture {index + 1}", flush=True)
            ui.key("shift-f10")
            menu = ax.get_by_id("mod-row-menu")
            menu.wait_until_visible()
            action = ax.get_by_id("mod-open-modrinth", name="Open on Modrinth…")
            if index < 3:
                action.expect_disabled()
                ui.key("esc")
            else:
                if not {"AXMenuItem", "AXPress", "id"}.issubset(action.inspect()):
                    raise AssertionError("Missing accessible Modrinth action")
                action.click()
                browser(ui, url.rsplit("/", 1)[-1])
            menu.expect_absent()
            guest_check(ui, base + f"cmp -s homepage-fixture/{name}.jar mods/{name}.jar",
                        "Browser handoff altered installed archive")
        guest_check(ui, base + 'test "$(cat mods/check)" = original && cmp -s ../original-profile.json ../mmc-pack.json',
                    "Homepage checks altered the profile")
