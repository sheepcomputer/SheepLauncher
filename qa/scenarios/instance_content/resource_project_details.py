# SPDX-License-Identifier: GPL-3.0-only
"""Open Download Mods row menus and verify the browser receives each official project URL."""

import re
import shlex
import time
from .online_resource_common import content_fixture, expect_absent, latest, open_section, public_json, search
from .world_refresh import guest_check


def browser(ui, project, *, modpack=False, release=None):
    if not re.fullmatch("[A-Za-z0-9_-]{1,64}", project):
        raise AssertionError("Invalid public project ID")
    for attempt in range(15):
        if ui.shell("""osascript -l JavaScript -e '
            ObjC.import("AppKit");
            const workspace = $.NSWorkspace.sharedWorkspace;
            const handler = workspace.URLForApplicationToOpenURL($.NSURL.URLWithString("https://modrinth.com"));
            const bundle = ObjC.unwrap($.NSBundle.bundleWithURL(handler).bundleIdentifier);
            const active = ObjC.unwrap(workspace.frontmostApplication.bundleIdentifier);
            active && active === bundle ? "browser" : "other"' """) == "browser":
            break
        time.sleep(.5)
    else:
        raise AssertionError("The default browser was not activated")
    metadata = public_json(ui, "project/" + project)
    slug = metadata["slug"]
    if not re.fullmatch(r"[A-Za-z0-9_-]{1,64}", slug):
        raise AssertionError("Invalid public project slug")
    description = re.sub("[^a-z0-9]", "", metadata["description"].casefold())
    kind = "modpack" if modpack else "mod"
    suffixes = [""]
    if release is not None:
        if not re.fullmatch(r"[A-Za-z0-9_-]{1,64}", release):
            raise AssertionError("Invalid public release ID")
        version = public_json(ui, "version/" + release)
        if version["project_id"] != project or version["id"] != release:
            raise AssertionError("The expected release no longer belongs to the project")
        suffixes = ["/version/" + release]
        if re.fullmatch(r"[A-Za-z0-9.+_-]{1,96}", version["version_number"]):
            suffixes.append("/version/" + version["version_number"])
    expected = "|".join(shlex.quote(f"https://modrinth.com/{kind}/{name}{suffix}")
                        for name in (project, slug) for suffix in suffixes)
    for attempt in range(8):
        key = ("meta", "super")[attempt % 2]
        if attempt % 2 == 0:
            ui.shell("""osascript -l JavaScript -e '
                ObjC.import("CoreGraphics");
                for (const key of [37, 0, 8]) {
                    for (const down of [true,false]) {
                        let event=$.CGEventCreateKeyboardEvent(null,key,down);
                        $.CGEventSetFlags(event,1048576); $.CGEventPost(0,event);
                    }
                    delay(0.25);
                }' >/dev/null""")
        else:
            ui.key(key + "-l")
            ui.key(key + "-a")
            ui.key(key + "-c")
        time.sleep(.25)
        if ui.shell(f"""
            link=$(/usr/bin/pbpaste)
            case "${{link%/}}" in
                {expected}) echo yes ;;
                *) echo no ;;
            esac
        """) == "yes":
            print("Project QA exact browser URL", flush=True)
            break
        if modpack or release:
            time.sleep(.5)
            continue
        frame = ui.words() + ui.enlarged_words()
        normalized = [re.sub("[^a-z0-9]", "", word.casefold()) for word, _, _ in frame]
        exact = any(("modrinthcommod" + suffix) in word for word in normalized
                    for suffix in (slug.lower(), project.lower()))
        official = any("modrinth.com" in word.casefold() and y < 170 for word, _, y in frame)
        project_title = any(slug.lower() in word and ("modrinth" in word or "minecraftmod" in word) for word in normalized)
        print("Project QA synthetic title and route", any(slug.lower() in word for word in normalized), any("modrinthcommod" in word for word in normalized), flush=True)
        print("Project QA expected URL title and host", exact, project_title, official, flush=True)
        heading = any(re.sub("[^a-z0-9]", "", word.casefold()) == slug.lower() and y > 120
                      for word, _, y in frame)
        caption = len(description) > 30 and description in "".join(normalized)
        if exact or (official and (project_title or (heading and caption))):
            print("Project QA verified official browser landing in memory", flush=True)
            break
        time.sleep(.5)
    else:
        raise AssertionError("Could not confirm the official project URL")
    ui.key("esc")
    ui.key(key + "-w")
    ui.shell("""osascript -l JavaScript -e '
        ObjC.import("AppKit");
        const apps = $.NSWorkspace.sharedWorkspace.runningApplications;
        for (let i = 0; i < apps.count; i++) {
            const app = apps.objectAtIndex(i);
            if (ObjC.unwrap(app.executableURL.path).endsWith("/SheepQA/runtime/SheepLauncher.app/Contents/MacOS/SheepLauncher")) {
                app.activateWithOptions(2);
            }
        }' >/dev/null""")


def exercise(ui, app):
    with content_fixture(ui, app, "resource_project_details", fabric=True) as base:
        version = latest(ui, "modmenu", loader="fabric")
        other = latest(ui, "sodium", loader="fabric")
        ax = open_section(ui, app, "Mods")
        before = ""
        for query, target in (("Sodium", other), ("Mod Menu", version)):
            search(ui, ax, query, before)
            before = query
            row = ax.get_by_id("download-project/" + target["project"])
            ax.get_by_id("download-version/" + target["project"]).wait_until_actionable(45)
            row.wait_until_visible(45).focus()
            ui.key("shift-f10")
            menu = ax.get_by_id("download-project-menu")
            menu.wait_until_visible()
            action = ax.get_by_id("download-project-open-modrinth", name="Open in Modrinth…")
            if not {"AXMenuItem", "AXPress", "id"}.issubset(action.inspect()):
                raise AssertionError("Missing accessible Modrinth menu item")
            action.click()
            browser(ui, target["project"])
            menu.expect_absent()
        expect_absent(ui, base, "mods", version)
        expect_absent(ui, base, "mods", other)
        guest_check(ui, base + "cmp -s ../original-profile.json ../mmc-pack.json && test \"$(cat mods/check)\" = original",
                    "Project browsing altered installed files")
