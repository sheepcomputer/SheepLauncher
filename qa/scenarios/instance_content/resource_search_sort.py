# SPDX-License-Identifier: GPL-3.0-only
"""Compare public Modrinth results, sort order and artwork across pages."""
import hashlib
import json
import time
from ax import AXError
from .online_resource_common import GAME, content_fixture, open_section, public_json
from .world_refresh import guest_check

SORTS = {"relevance":"Relevance", "downloads":"Downloads", "follows":"Follows",
         "newest":"Newest", "updated":"Last Updated"}


def exercise(ui, app, *, artwork=False):
    with content_fixture(ui, app, "resource_search_sort") as base:
        facets = json.dumps([[f"versions:{GAME}"], ["project_type:resourcepack"]], separators=(",", ":"))
        def projects(sort, offset=0):
            rows = public_json(ui, "search", offset=offset, limit=25, query="pack", index=sort, facets=facets)["hits"]
            # Prism ModrinthPackIndex classifies mixed datapack projects as data packs.
            def resource_pack(row):
                return (row["project_type"] == "resourcepack" and "datapack" not in row.get("loaders", [])
                        and "datapack" not in row.get("all_project_types", []))
            if sort == "relevance":
                print("Search QA second result eligible", resource_pack(rows[1]), flush=True)
            rows = [row for row in rows if resource_pack(row)]
            if len(rows) < 5:
                raise AssertionError("Too few public results to verify sorting")
            return rows

        ax = open_section(ui, app, "Resource Packs")
        field = ax.get_by_id("download-search-query")
        group = ax.get_by_id("download-sort", name="Sort by")
        field.wait_until_visible(45)
        if not {"AXButton", "id"}.issubset(group.inspect()):
            raise AssertionError("Missing accessible sort dropdown")

        def project(entry):
            return ax.get_by_id("download-project/" + entry["project_id"])

        def choose(key):
            group.click()
            button = ax.get_by_id("download-sort/" + key)
            button.wait_until_actionable()
            if not {"AXRadioButton", "id", "AXPress"}.issubset(button.inspect()):
                raise AssertionError("Missing accessible sort option")
            button.click()
            button.expect_absent()

        def check_page(key, offset=0):
            rows = projects(key, offset)
            for index, hit in enumerate(rows[:3]):
                try:
                    project(hit).wait_until_visible(35 if index == 0 else 4)
                except AXError:
                    matches = []
                    for candidate in rows[:10]:
                        try:
                            project(candidate).run("visible", 0)
                            matches.append(True)
                        except AXError:
                            matches.append(False)
                    print("Search QA catalog matches", key, index, matches, flush=True)
                    raise
            print("Search QA results matched", key, offset, flush=True)
            field.run("value", value="pack")
            return rows

        field.fill("pack")
        choose("downloads")
        downloads = check_page("downloads")
        if artwork:
            item = next((hit for hit in downloads[:3]
                         if (hit.get("icon_url") or "").startswith("https://cdn.modrinth.com/")), None)
            if item is None:
                raise AssertionError("The first public results had no supported artwork")
            icon = ax.get_by_id("download-project-artwork/" + item["project_id"], name="Project icon")
            icon.run("visible", timeout=35, role="AXImage")
            cache_key = hashlib.sha256(item["icon_url"].encode()).hexdigest()
            verify_artwork = f'''
                icon="$HOME/SheepQA/sheep/cache/pack-logos/{cache_key}"
                test -s "$icon" && test ! -L "$icon" || exit 1
                /usr/bin/sips -g pixelWidth "$icon" >/dev/null 2>&1
            '''
            guest_check(ui, base + verify_artwork, "The displayed project icon did not have a readable cache entry")
        positions = []
        for rank, entry in enumerate(downloads[:6]):
            try:
                y = ui.wait(entry["title"], timeout=1.5)[1]
            except TimeoutError:
                continue
            positions.append((rank, y))
            if len(positions) == 2:
                break
        if len(positions) != 2 or positions[0][1] >= positions[1][1]:
            raise AssertionError("The first visible downloaded projects did not follow the public sort order")
        print("Search QA visible order", flush=True)
        # Native scrolling has opposite polarity on guests using natural scrolling.
        # Verify movement with the virtualized rows and stop at the page boundary.
        position = ui.wait(downloads[positions[1][0]]["title"], timeout=10)
        ui.screen.mouseMove(*position)
        time.sleep(.3)
        second = projects("downloads", 25)

        def visible(entry):
            try:
                project(entry).run("visible", 0)
                return True
            except AXError as error:
                if error.reason != "missing":
                    raise
                return False

        for wheel in (4, 5):
            for step in range(80):
                ui.screen.mousePress(wheel)
                time.sleep(.15)
                if visible(second[2]):
                    break
                if step == 16 and visible(downloads[0]) and not visible(downloads[-1]):
                    print("No observed movement. Trying opposite wheel direction.", flush=True)
                    break
            if visible(second[2]):
                break
        page_error = None
        try:
            check_page("downloads", 25)
        except AXError as error:
            page_error = error
            print("Page two incomplete, checking the other sort options independently", flush=True)
        if artwork:
            if page_error:
                raise page_error
            icon.expect_absent()
            for _ in range(100):
                ui.screen.mousePress(9 - wheel)
                time.sleep(.15)
                if visible(downloads[0]):
                    break
            project(downloads[0]).wait_until_visible()
            icon.run("visible", timeout=3, role="AXImage")
            guest_check(ui, base + verify_artwork + '''
                test "$(cat resourcepacks/check)" = original
                cmp -s ../mmc-pack.json ../original-profile.json
            ''', "Scrolling lost the cached image or altered the instance")
            print("Decoded project artwork persisted after paging away and returning.", flush=True)
            ui.stop(app, menu=False)
            return
        choose("newest")
        newest = check_page("newest")
        unique = [hit for hit in downloads if hit["project_id"] not in {v["project_id"] for v in newest}]
        if not unique:
            raise AssertionError("The chosen orders do not distinguish result sets")
        project(unique[0]).expect_absent()
        for key in ("follows", "updated", "relevance"):
            choose(key)
            rows = check_page(key)
        field.fill("x" * 257)
        ax.get_by_id("download-status", name="Invalid Modrinth search query or page.").wait_until_visible()
        project(rows[0]).expect_absent()
        field.fill("pack")
        # Repeating the last valid query must recover without changing sort.
        check_page("relevance")
        ax.get_by_id("download-status").expect_absent()
        choose("downloads")
        check_page("downloads")
        ax.get_by_id("download-status").expect_absent()
        print("Search QA recovered", flush=True)
        ax.get_by_id("editor-nav-Resource Packs").click()
        ax.get_by_id("instance-content-browse-downloads").click()
        field.run("value", value="")
        guest_check(ui, base + 'test "$(cat resourcepacks/check)" = original && cmp -s ../mmc-pack.json ../original-profile.json',
                    "Sorting altered local resources or the instance profile")
        if page_error:
            raise page_error
