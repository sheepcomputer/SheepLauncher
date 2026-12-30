# SPDX-License-Identifier: GPL-3.0-only
"""Browse public modpack catalogs in the signed-in guest without creating instances."""

from contextlib import contextmanager
from io import BytesIO
import shlex
import time
import uuid

from ax import AXError

from .archives import action, check, checked, single_pane
from .live_archives import CANDIDATES as ARCHIVE_CANDIDATES, LABEL, guest
from ..workspace import open_creation

CANDIDATES = {
    **ARCHIVE_CANDIDATES,
    "ftb": [*ARCHIVE_CANDIDATES["ftb"], ("FTB Chocolate", "FTB Chocolate"),
            ("YogCraft Modpack", "YogCraft Modpack")],
}

SORTS = {
    "modrinth": (("relevance", "Relevance"), ("downloads", "Downloads"),
                 ("follows", "Follows"), ("newest", "Newest"), ("updated", "Updated")),
    "atlauncher": (("popularity", "Popularity"), ("name", "Name"), ("game-version", "Game version")),
    "ftb": (("catalog", "Catalog"), ("plays", "Plays"), ("installs", "Installs"), ("name", "Name")),
}


@contextmanager
def _browser(ui, app, provider, *, expected_filter=None):
    token = "sheep-catalog-" + uuid.uuid4().hex
    base = f"token={token}\n" + r'''
        set -euo pipefail
        umask 077
        cd "$HOME/SheepQA/sheep"
        test -f ../.guest-only && test ! -L ../.guest-only && test ! -L instances || exit 61
        guard="/tmp/$token"
        inventory() {
            find instances -mindepth 1 -maxdepth 1 -print | LC_ALL=C sort | /usr/bin/shasum -a 256
        }
    '''
    with single_pane(ui, app):
        check(ui, base + r'''
            mkdir "$guard"
            touch "$guard/$token"
            inventory > "$guard/before"
            (grep '^DisclosureFilter=' sheeplauncher.cfg || :) | /usr/bin/shasum -a 256 > "$guard/filter"
        ''', "Could not guard the guest library")
        try:
            if expected_filter is not None:
                check(ui, base + f"""
                    printf '%s\\n' {shlex.quote(expected_filter)} | /usr/bin/shasum -a 256 > "$guard/filter"
                """, "Could not prepare the expected disclosure preference")
            ui.launch(app)
            ax = ui.ax(app)
            ax.get_by_id("instance/Seed", name="WoolTest").wait_until_visible(45)
            panel = open_creation(ax)
            create = panel.get_by_id("confirm-dialog", name="Create Instance")
            create.wait_until_actionable(60)
            source = "creation-source/" + provider
            label = LABEL[provider]
            action(panel, source, label).click()
            panel.get_by_id(source, name=label + ", selected").wait_until_visible()
            create.expect_disabled()
            row = action(panel, "creation-modpack", f"Browse {label} modpacks")
            row.click()
            field = panel.get_by_id("pack-query", name="Search modpacks").wait_until_visible()
            if not {"AXTextField", "id"}.issubset(field.inspect()):
                raise AssertionError("Catalog search must be an identified text field")
            panel.get_by_id("creation-save-modpack", name="Choose Modpack").expect_disabled()
            panel.get_by_id("creation-instance-name").expect_absent()
            panel.get_by_id("close-dialog").expect_absent()
            yield panel, field
            ui.key("alt-w")
            ax.get_by_id("creation-dialog").expect_absent(30)
            ax.get_by_id("instance/Seed", name="WoolTest").wait_until_visible()
            ax.get_by_id("pane/0/creating-instance").expect_absent()
        finally:
            if ui.process and ui.process.poll() is None:
                ui.stop(app, menu=False)
            check(ui, base + r'''
                test ! -L "$guard" && test -f "$guard/$token" || exit 62
                trap 'rm -f "$guard/before" "$guard/filter" "$guard/$token"; rmdir "$guard"' EXIT
                result=0
                inventory | cmp -s - "$guard/before" || result=1
                (grep '^DisclosureFilter=' sheeplauncher.cfg || :) | /usr/bin/shasum -a 256 |
                    cmp -s - "$guard/filter" || result=$((result+2))
                exit "$result"
            ''', "Catalog guard failed (1 inventory, 2 saved disclosure filters, 3 both)")


def _result(panel, index=0, *, title=None, timeout=90):
    row = panel.get_by_id(f"pack-result/{index}", name=title).wait_until_actionable(timeout)
    if not {"AXButton", "id", "AXPress"}.issubset(row.inspect()):
        raise AssertionError("Expected an actionable catalog project")
    return row


def _ready(panel):
    panel.get_by_id("pack-loading").expect_absent(timeout=180)
    panel.get_by_id("pack-status").expect_absent()
    return _result(panel)


def open_catalog(ui, app, provider):
    with _browser(ui, app, provider) as (panel, field):
        _ready(panel)
        panel.get_by_id("pack-results", name="Modpack results").wait_until_visible()
        if provider in SORTS:
            action(panel, "pack-sort", "Sort modpacks by").wait_until_actionable()
        else:
            panel.get_by_id("pack-sort").expect_absent()
        if provider == "modrinth":
            panel.get_by_id("pack-filter-panel", name="Filter Options").wait_until_visible()
        else:
            panel.get_by_id("pack-filter-panel").expect_absent()
        action(panel, "creation-back", "Back").click()
        field.expect_absent()
        panel.get_by_id("confirm-dialog", name="Create Instance").expect_disabled()
        action(panel, "creation-forward", "Forward").click()
        field.wait_until_visible()
        _ready(panel)
        panel.get_by_id("creation-save-modpack", name="Choose Modpack").expect_disabled()
    print("Opened the provider catalog, restored its results with Forward and canceled.", flush=True)


def search(ui, app, provider):
    title = CANDIDATES[provider][0][1]
    with _browser(ui, app, provider) as (panel, field):
        _ready(panel)
        if provider != "technic":
            field.fill("woolmissing" + uuid.uuid4().hex)
            panel.get_by_id("pack-status", name="No matching modpacks.").wait_until_visible(180)
            panel.get_by_id("pack-result/0").expect_absent()
            panel.get_by_id("creation-save-modpack", name="Choose Modpack").expect_disabled()
        # Supersede a search before interacting with the result list. A stale
        # response must never replace the named match for the final query.
        field.fill(CANDIDATES[provider][1][1])
        field.fill(title)
        panel.get_by_role("AXButton", name=title).wait_until_actionable(180)
        panel.get_by_id("pack-loading").expect_absent(timeout=180)
        field.run("value", value=title)
        panel.get_by_role("AXButton", name=title).wait_until_actionable()
        field.fill("")
        _ready(panel)
        field.run("value", value="")
    print("Verified a named search result, query replacement and restoration of the catalog.", flush=True)


def _modrinth_order(ui, sort):
    # Compare with the public index inside the guest, passing only a status
    # back to the runner. Public titles are JSON selector data, never shell code.
    script = r"""
        set -euo pipefail
        umask 077
        cd "$HOME/SheepQA"
        test -f .guest-only && test ! -L .guest-only || exit 63
        status=$(mktemp)
        trap 'rm -f "$status"' EXIT
        /usr/bin/perl -MJSON::PP -e '
            my ($sort,$status) = @ARGV;
            my @facets = (["project_type:modpack"]);
            open my $cfg, "<", "sheep/sheeplauncher.cfg" or die;
            while (<$cfg>) {
                next unless /^DisclosureFilter=(.*)$/;
                my $raw = $1;
                $raw =~ s/^"(.+)"$/$1/;
                $raw =~ s/\\"/"/g;
                for my $item (@{decode_json($raw)}) {
                    die unless $item =~ /^[a-z_]+$/;
                    push @facets, ["disclosure_types!=$item"];
                }
            }
            close $cfg;
            open my $api, "-|", "/usr/bin/curl", "-fsS", "--max-time", "25",
                "--max-filesize", "8000000", "-A", "SheepLauncher QA", "-G",
                "--data-urlencode", "query=optimized", "--data-urlencode", "index=$sort",
                "--data-urlencode", "limit=25", "--data-urlencode", "facets=".encode_json(\@facets),
                "https://api.modrinth.com/v2/search" or die;
            my $rows = decode_json(do { local $/; <$api> })->{hits};
            close $api or die;
            die unless @$rows >= 2;
            for my $i (0,1) {
                my $title = $rows->[$i]{title};
                die unless defined($title) && length($title) && length($title) < 1024;
                $title =~ s/&//g;
                $title =~ s/^\s+|\s+$//g;
                my $request = encode_json({app=>"sheep", scope=>"creation-dialog", operation=>"visible",
                    id=>"pack-result/$i", role=>"AXButton", name=>$title, timeout=>5});
                system("/usr/bin/open", "-n", "-g", "-W", "--stdout", $status,
                    "runtime/SheepAX.app", "--args", $request) == 0 or die;
                open my $result, "<", $status or die;
                my $answer = <$result>;
                close $result;
                die unless $answer eq "ok\n";
                truncate $status, 0 or die;
            }
        ' """ + sort + ' "$status" >/dev/null 2>&1'
    guest(ui, "", script, "First two project rows did not match the public sort order", timeout=60)


def sort(ui, app, provider):
    with _browser(ui, app, provider) as (panel, field):
        _ready(panel)
        query = {"modrinth": "optimized", "atlauncher": "pack", "ftb": "FTB"}[provider]
        field.fill(query)
        _ready(panel)
        _result(panel, 1)
        menu = action(panel, "pack-sort", "Sort modpacks by")
        ax = ui.ax(app)
        popup = ax.get_by_id("pack-sort-options", name="Sort modpacks by")
        choices = ax.within("pack-sort-options")
        options = SORTS[provider]
        previous = options[0]
        for key, label in (*options[1:], options[0]):
            menu.click()
            popup.wait_until_visible()
            action(choices, "pack-sort/" + previous[0], previous[1], "AXRadioButton").expect_checked()
            choice = action(choices, "pack-sort/" + key, label, "AXRadioButton")
            checked(choice, False)
            choice.click()
            choice.expect_absent()
            _ready(panel)
            _result(panel, 1)
            field.run("value", value=query)
            if provider == "modrinth":
                _modrinth_order(ui, key)
            if provider == "atlauncher" and key == "game-version":
                field.fill("Wool Sort Fixture")
                _ready(panel)
                for index, suffix in enumerate(("Patch", "Release", "Preview")):
                    _result(panel, index, title=f"Wool Sort Fixture {suffix}", timeout=15)
                print("Verified 1.20.1, 1.20 and 1.20-pre1 using each pack's first game version.", flush=True)
                field.fill(query)
                panel.get_by_id("pack-result/0", name="Wool Sort Fixture Patch").expect_absent(90)
                _ready(panel)
                field.run("value", value=query)
            menu.click()
            popup.wait_until_visible()
            choice.expect_checked()
            menu.click()
            popup.expect_absent()
            choice.expect_absent()
            previous = (key, label)
        panel.get_by_id("creation-save-modpack", name="Choose Modpack").expect_disabled()
    print("Verified every sort choice, refreshed results, retained search and restored the default.", flush=True)
    if provider == "modrinth":
        print("The first two results matched the public index for every sort.", flush=True)


def _project(panel, field, provider, *, require):
    # A public pack can lose an older release or its description. Try the
    # other known fixtures before reporting a missing detail or version.
    for query, title in CANDIDATES[provider]:
        field.fill(query)
        try:
            row = _result(panel, title=title, timeout=180)
        except AXError as error:
            if error.reason != "missing":
                raise
            continue
        field.run("value", value=query)
        row.click()
        heading = panel.get_by_id("pack-project-name", name=title).wait_until_visible()
        if "id" not in heading.inspect():
            raise AssertionError("Project heading lacks an accessibility ID")
        field.expect_absent()
        panel.get_by_id("pack-version/0").wait_until_actionable(90)
        action(panel, "creation-save-modpack", "Choose Modpack").wait_until_actionable(90)
        if _visible(panel.get_by_id(require)):
            return query, title
        action(panel, "creation-back", "Back").click()
        field.wait_until_visible()
    raise AssertionError("The public fixtures did not supply the required catalog control")


def details(ui, app, provider):
    with _browser(ui, app, provider) as (panel, field):
        query, title = _project(panel, field, provider, require="pack-project-name")
        panel.get_by_id("pack-description-scroll").expect_absent()
        panel.get_by_id("pack-description").expect_absent()
        panel.get_by_id("close-dialog").expect_absent()
        if provider in ("modrinth", "technic"):
            name = "Open " + LABEL[provider]
            panel.get_by_role("AXLink", name=name).wait_until_actionable()
            link = panel.get_by_id("pack-link/project", name=name).wait_until_actionable()
            if not {"id", "AXPress"}.issubset(link.inspect()):
                raise AssertionError("The provider link has no accessible action")
        panel.get_by_id("back-to-projects").expect_absent()
        action(panel, "creation-back", "Back").click()
        field.wait_until_visible().run("value", value=query)
        _result(panel, title=title)
        panel.get_by_id("pack-project-name").expect_absent()
        panel.get_by_id("pack-link/project").expect_absent()
        panel.get_by_id("pack-version/0").expect_absent()
        panel.get_by_id("creation-save-modpack", name="Choose Modpack").expect_disabled()
    print("Verified project details and returned to the same search without opening any link.", flush=True)


def versions(ui, app, provider):
    with _browser(ui, app, provider) as (panel, field):
        _project(panel, field, provider, require="pack-version/1")
        first = panel.get_by_id("pack-version/0").wait_until_actionable()
        second = panel.get_by_id("pack-version/1").wait_until_actionable(45)
        for row in (first, second):
            if not {"AXRadioButton", "id", "AXPress"}.issubset(row.inspect()):
                raise AssertionError("Expected a selectable version radio button")
        first.click()
        first.expect_checked()
        checked(second, False)
        second.click()
        second.expect_checked()
        checked(first, False)
        more = panel.get_by_id("pack-show-more-versions")
        panel.get_by_id("pack-version/5").expect_absent()
        if provider == "modrinth" or _visible(more):
            panel.get_by_id("pack-version/4").wait_until_actionable()
            action(panel, "pack-show-more-versions", "+ Show more versions").click()
            more.expect_absent()
            panel.get_by_id("pack-version/5").wait_until_actionable()
            second.expect_checked()
        action(panel, "creation-save-modpack", "Choose Modpack").click()
        second.expect_absent()
        panel.get_by_id("confirm-dialog", name="Create Instance").wait_until_actionable(60)
        action(panel, "creation-back", "Back").click()
        second.wait_until_actionable(60).expect_checked()
        checked(first, False)
    print("Switched versions, returned to the saved draft and canceled before installation.", flush=True)


def _visible(item):
    try:
        item.wait_until_visible(0)
        return True
    except AXError as error:
        if error.reason != "missing":
            raise
        return False


def _point_at_viewport(ui, region):
    # The AX driver lacks scroll actions. Use only the identified viewport,
    # trying either wheel direction to account for macOS natural scrolling.
    from PIL import Image

    x, y, w, h = region.frame()
    width, height = map(int, ui.shell('"$HOME/SheepQA/runtime/window-bounds" screen').split())
    buffer = BytesIO()
    buffer.name = "frame.png"
    ui.screen.captureScreen(buffer)
    with Image.open(buffer) as frame:
        scale = frame.width // width
        if scale not in (1, 2) or frame.size != (width * scale, height * scale):
            raise AssertionError("Unexpected guest display scale")
    if min(x, y) < 0 or x + w > width or y + h > height:
        raise AssertionError("The catalog scroll region is outside the display")
    ui.screen.mouseMove((x + w // 2) * scale, (y + h // 2) * scale)
    time.sleep(.25)


def _scroll_to(ui, region, target):
    if _visible(target):
        return
    _point_at_viewport(ui, region)
    for direction in (4, 5):
        for _ in range(40):
            ui.screen.mousePress(direction)
            time.sleep(.15)
            if _visible(target):
                return
    raise AssertionError("Catalog filter missing after scrolling")


def _page_to(ui, panel, results, index, *, reverse_wheel=None):
    target = panel.get_by_id(f"pack-result/{index}")
    if _visible(target):
        return
    down = index > 0
    origin = panel.get_by_id(f"pack-result/{0 if down else 25}")
    boundary = panel.get_by_id("pack-result/24")

    def reached():
        if down and _visible(boundary):
            panel.get_by_id("pack-loading").expect_absent(timeout=180)
            panel.get_by_id("pack-status").expect_absent()
        return _visible(target)

    if reverse_wheel is None:
        try:
            results.focus(2)
        except AXError as error:
            if error.reason not in {"unsupported", "action-failed"}:
                raise
            print("Catalog viewport cannot take AX focus. Using the wheel.", flush=True)
        else:
            for step in range(24):
                ui.key("pgdn" if down else "pgup")
                if reached():
                    return
                if step == 2 and _visible(origin):
                    break
            print("Page keys did not reach the requested row. Using the wheel.", flush=True)

    # Reversing the observed direction avoids fetching another page while
    # trying to return to the start on guests with natural scrolling.
    _point_at_viewport(ui, results)
    wheels = (9 - reverse_wheel,) if reverse_wheel else ((4, 5) if down else (5, 4))
    for wheel in wheels:
        for step in range(64):
            for _ in range(8):
                ui.screen.mousePress(wheel)
                time.sleep(.05)
            if reached():
                return wheel
            if down and step == 5 and _visible(origin):
                break
        rows = [i for i in range(26) if _visible(panel.get_by_id(f"pack-result/{i}"))]
        print(f"Catalog rows in the first 26 still visible after wheel {wheel}: {rows}", flush=True)
    raise AssertionError(f"Catalog scrolling did not reveal row {index}")


def modrinth_filter(ui, app):
    with _browser(ui, app, "modrinth") as (panel, field):
        _ready(panel)
        field.fill("Fabulously Optimized")
        _ready(panel)
        filters = panel.get_by_id("pack-filter-panel", name="Filter Options").wait_until_visible(60)
        for key, label in (("pack-category/optimization", "Optimization"), ("pack-loader/fabric", "Fabric")):
            option = panel.get_by_id(key, name=label)
            _scroll_to(ui, filters, option)
            action(panel, key, label, "AXCheckBox")
            checked(option, False)
            option.click()
            option.expect_checked()
            _ready(panel)
        games = panel.get_by_id("pack-game-version", name="Minecraft versions")
        _scroll_to(ui, filters, games)
        games.click()
        ax = ui.ax(app)
        options = ax.get_by_id("pack-game-version-choices", name="Minecraft versions").wait_until_visible()
        choices = ax.within("pack-game-version-choices")
        version = choices.get_by_id("pack-game-version/1.21.1", name="1.21.1")
        _scroll_to(ui, options, version)
        action(choices, "pack-game-version/1.21.1", "1.21.1", "AXCheckBox")
        checked(version, False)
        version.click()
        version.expect_checked()
        games.click()
        options.expect_absent()
        _ready(panel)
        panel.get_by_role("AXButton", name="Fabulously Optimized").wait_until_actionable(60)
        action(panel, "pack-reset-filters", "Reset").click()
        _ready(panel)
        field.run("value", value="Fabulously Optimized")
        for key in ("pack-category/optimization", "pack-loader/fabric"):
            option = panel.get_by_id(key)
            _scroll_to(ui, filters, option)
            checked(option, False)
        _scroll_to(ui, filters, games)
        games.click()
        options.wait_until_visible()
        _scroll_to(ui, options, version)
        checked(version, False)
        games.click()
    print("Applied and reset the category, loader and game version while retaining the query.", flush=True)


def disclosure_filter(ui, app):
    from ..engine import held_engine
    from ..instance_content.online_resource_common import GAME, open_section, set_game_profile
    from ..launcher_settings.runtime_parity import global_fixture

    excluded = r'DisclosureFilter=[\"telemetry\"]'
    empty = "DisclosureFilter=[]"

    def saved(value):
        check(ui, base + f"""
            test "$(grep -c '^DisclosureFilter=' "$cfg")" = 1
            grep -Fxq {shlex.quote(value)} "$cfg"
        """, "The saved Modrinth disclosure exclusions did not match the controls")

    def choice(ax, region, key, selected):
        option = ax.get_by_id(key, name="Telemetry")
        _scroll_to(ui, region, option)
        action(ax, key, "Telemetry", "AXCheckBox")
        checked(option, selected)
        return option

    with global_fixture(ui, app, {"DisclosureFilter": "[]"}) as base:
        check(ui, base + 'cd WoolSource/.minecraft\n' + set_game_profile(GAME, fabric=True) +
              'cp ../mmc-pack.json ../original-profile.json\n', "Could not set the synthetic loader")
        with _browser(ui, app, "modrinth", expected_filter=excluded) as (panel, _):
            _ready(panel)
            filters = panel.get_by_id("pack-filter-panel", name="Filter Options").wait_until_visible(45)
            option = choice(panel, filters, "pack-exclusion/telemetry", False)
            with held_engine(ui):
                option.click()
                option.expect_disabled()
                saved(empty)
            option.wait_until_actionable(25).expect_checked()
            saved(excluded)
            _ready(panel)
            action(panel, "pack-reset-filters", "Reset").click()
            _ready(panel)
            choice(panel, filters, "pack-exclusion/telemetry", True)
            saved(excluded)
        saved(excluded)
        ax = open_section(ui, app, "Mods")
        ax.get_by_id("download-filters", name="Filters").click(35)
        filters = ax.get_by_id("download-filter-panel", name="Search filters").wait_until_visible()
        ax.get_by_id("download-filter/loader/fabric").expect_checked(45)
        option = choice(ax, filters, "download-filter/disclosure/telemetry", True)
        with held_engine(ui):
            option.click()
            option.expect_disabled()
            saved(excluded)
        option.wait_until_actionable(25)
        checked(option, False)
        saved(empty)
        ui.stop(app, menu=False)
        saved(empty)
        with _browser(ui, app, "modrinth") as (panel, _):
            _ready(panel)
            filters = panel.get_by_id("pack-filter-panel", name="Filter Options").wait_until_visible(45)
            choice(panel, filters, "pack-exclusion/telemetry", False)
        check(ui, base + r"""
            cmp -s WoolSource/mmc-pack.json WoolSource/original-profile.json
            test "$(cat WoolSource/.minecraft/mods/check)" = original
            test "$(find WoolSource/.minecraft/mods -mindepth 1 | wc -l)" -eq 1
        """, "Changing exclusions modified the instance or installed content")
        print("Modrinth exclusions persisted both ways between packs and mods after restart", flush=True)


def catalog_pages(ui, app):
    with _browser(ui, app, "modrinth") as (panel, field):
        _ready(panel)
        field.fill("pack")
        _ready(panel)
        view = action(panel, "pack-view", "Modpack view")
        ax = ui.ax(app)
        choices = ax.within("pack-view-options")
        view.click()
        action(choices, "pack-view/card", "Card", "AXRadioButton").expect_checked()
        action(choices, "pack-view/list", "List", "AXRadioButton").click()
        ax.get_by_id("pack-view-options").expect_absent()
        view.click()
        action(choices, "pack-view/list", "List", "AXRadioButton").expect_checked()
        view.click()
        results = panel.get_by_id("pack-results", name="Modpack results").wait_until_visible()
        _result(panel)
        wheel = _page_to(ui, panel, results, 25)
        _result(panel, 25)
        field.run("value", value="pack")
        _page_to(ui, panel, results, 0, reverse_wheel=wheel)
        _result(panel)
        panel.get_by_id("pack-status").expect_absent()
    print("Scrolled beyond the first 25 Modrinth results and returned to the first row.", flush=True)


def project_id_search(ui, app):
    with _browser(ui, app, "modrinth") as (panel, field):
        field.fill("#Jkb29YJU")
        title = "COBBLEVERSE - Pokemon Adventure [Cobblemon]"
        _result(panel, title=title)
        panel.get_by_id("pack-result/1").expect_absent()
        field.run("value", value="#Jkb29YJU")
        field.fill("#fabulously-optimized")
        _result(panel, title="Fabulously Optimized")
        panel.get_by_id("pack-result/1").expect_absent()
        field.fill("#")
        panel.get_by_id("pack-status", name="Choose a valid Modrinth project and version.").wait_until_visible()
        retry = action(panel, "pack-retry", "Retry").wait_until_actionable(60)
        retry.click()
        panel.get_by_id("pack-status", name="Choose a valid Modrinth project and version.").wait_until_visible()
        panel.get_by_id("pack-result/0").expect_absent()
        field.fill("#fabulously-optimized")
        _result(panel, title="Fabulously Optimized")
        panel.get_by_id("pack-retry").expect_absent()
    print("Verified direct project ID and slug lookup, invalid lookup and recovery.", flush=True)
