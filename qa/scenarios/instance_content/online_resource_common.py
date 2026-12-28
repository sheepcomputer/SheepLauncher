# SPDX-License-Identifier: GPL-3.0-only
"""Public Modrinth fixtures and AX operations for signed-in resource checks."""
import json
import re
import shlex
import subprocess
from contextlib import contextmanager
from urllib.parse import quote, urlencode

from ax import AXError

from ..accounts.instance_profile import select_instance
from ..instance_management.copy import fixture, game_directory
from .world_refresh import guest_check, open_world_menu, set_filter, world_file

GAME = "1.20.1"
LEGACY = "1.5.2"
SOURCE = "WoolSource"
FABRIC = "net.fabricmc.fabric-loader"


def public_json(ui, path, **query):
    url = "https://api.modrinth.com/v2/" + path
    if query:
        url += "?" + urlencode(query, quote_via=quote)
    try:
        response = ui.shell(
            "/usr/bin/curl -sS --max-time 25 --max-filesize 8000000 -A 'SheepLauncher QA' "
            "--write-out '\\n%{http_code}' " + shlex.quote(url), timeout=30,
        )
        body, _, status = response.rpartition("\n")
        if status == "429":
            ui.qa_rate_limited = True
            raise RuntimeError("The public Modrinth fixture service reported a rate limit.")
        if status != "200":
            raise ValueError("Unexpected response status")
        return json.loads(body)
    except (subprocess.SubprocessError, ValueError):
        raise AssertionError("The public Modrinth fixture catalog could not be read.") from None


def catalog(ui, project, game=GAME, loader=None):
    params = {"game_versions": json.dumps([game]), "include_changelog": "false"}
    if loader:
        params["loaders"] = json.dumps([loader])
    rows = public_json(ui, "project/" + quote(project, safe="") + "/version", **params)
    usable = []
    for version in rows:
        if version.get("version_type") != "release":
            continue
        files = version.get("files", [])
        file = next((item for item in files if item.get("primary")), files[-1] if files else None)
        if not file or not file.get("filename", "").lower().endswith((".zip", ".jar", ".litemod")):
            continue
        name = file["filename"]
        digest = file.get("hashes", {}).get("sha512", "")
        url = file.get("url", "")
        if not re.fullmatch(r"[a-f0-9]{128}", digest) or "/" in name or "\\" in name:
            continue
        if not url.startswith("https://cdn.modrinth.com/"):
            continue
        usable.append({
            "project": version["project_id"],
            "id": version["id"],
            "file": name,
            "title": version["name"],
            "sha512": digest,
            "url": url,
            "dependencies": version.get("dependencies", []),
        })
    return usable


def latest(ui, project, game=GAME, loader=None):
    versions = catalog(ui, project, game, loader)
    if not versions:
        raise AssertionError("The public fixture has no compatible downloadable release.")
    return versions[0]


def set_game_profile(game, *, fabric=False):
    components = [{"uid": "net.minecraft", "version": game, "important": True}]
    if fabric:
        components.append({"uid": FABRIC, "version": "0.16.10", "cachedName": "Fabric Loader"})
    profile = json.dumps({"formatVersion": 1, "components": components})
    return f"printf '%s\\n' {shlex.quote(profile)} > ../mmc-pack.json\n"


@contextmanager
def content_fixture(ui, app, mode, *, game=GAME, fabric=False, world=False):
    with fixture(ui, app, mode, unique=True) as root:
        base = game_directory(root) + 'set -o pipefail\n'
        seed = base + set_game_profile(game, fabric=fabric)
        seed += "mkdir -p texturepacks datapacks\ncp ../mmc-pack.json ../original-profile.json\n"
        if world:
            seed += world_file("Canopy", "QA Canopy") + world_file("Reserve", "QA Reserve")
            seed += "printf 'synthetic-global' > datapacks/probe\ncp -R saves ../original-saves\n"
        guest_check(ui, seed, "Could not prepare the tagged online resource fixture")
        try:
            yield base
        except (AssertionError, RuntimeError, TimeoutError):
            # Look before the outer fixture closes the panel. Generic lookup
            # failures are inconclusive, so only stop on an explicit limit.
            if not getattr(ui, "qa_rate_limited", False) and ui.process and ui.process.poll() is None:
                from ..modpacks.live_archives import check_pack_limit
                try:
                    check_pack_limit(ui, ui.ax(app), "resource download", "download-status", "resource-update-status")
                except (AXError, TimeoutError, subprocess.SubprocessError):
                    pass
            raise


def open_section(ui, app, section, *, world=False, browse=True):
    ax = select_instance(ui, app)
    ax.get_by_id("sidebar-overview").click()
    nav = "Worlds" if world else section
    ax.get_by_id(f"editor-nav-{nav}").click()
    if world:
        open_world_menu(ui, ax, "QA Canopy")
        ax.get_by_id("world-data-packs").click()
    if browse:
        ax.get_by_id("instance-content-browse-downloads").click(30)
    return ax


def search(ui, ax, query, before=""):
    field = ax.get_by_id("download-search-query")
    field.wait_until_visible(35)
    set_filter(ui, field, before, query)


def select_project(ui, ax, query, version, before=""):
    search(ui, ax, query, before)
    ax.get_by_id(f"modrinth-versions/{version['project']}").click(35)
    ax.get_by_id(f"modrinth-install/{version['id']}").wait_until_actionable(35)


def install(ax, version):
    ax.get_by_id(f"modrinth-install/{version['id']}").click()


def exact_file(ui, base, folder, version, *, filename=None):
    file = shlex.quote(f"{folder}/{filename or version['file']}")
    digest = shlex.quote(version["sha512"])
    guest_check(ui, base + f'test -f {file}\ntest ! -L {file}\n'
                + f'test "$(/usr/bin/shasum -a 512 -- {file} | cut -d " " -f1)" = {digest}',
                "The installed file differs from the public fixture checksum")


def expect_absent(ui, base, folder, version):
    file = shlex.quote(f"{folder}/{version['file']}")
    guest_check(ui, base + f"test ! -e {file} && test ! -L {file}",
                "A canceled or unchecked download changed the tagged fixture")


def confirm_prompt(ui, ax, label):
    try:
        ax.get_by_role("AXButton", name=label).click(4)
    except AXError as error:
        if error.reason not in {"missing", "unsupported"}:
            raise
        ui.click(label, exact=True)
        print("Used the native confirmation visually because AXPress was unavailable.", flush=True)
