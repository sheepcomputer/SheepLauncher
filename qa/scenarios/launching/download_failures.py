# SPDX-License-Identifier: GPL-3.0-only
"""Check launch download diagnostics against a tagged guest loopback server."""
from contextlib import contextmanager
import hashlib
import json
import shlex
import time

from . import expect_quiet_abort
from .stop import preserve_workspace
from ..instance_content.world_refresh import guest_check
from ..instance_management import shortcut_game as game


SERVER = r'''
use strict;
use warnings;
use IO::Socket::INET;

my $listener = IO::Socket::INET->new(LocalAddr => "127.0.0.1", LocalPort => 0,
                                    Proto => "tcp", Listen => 8) or die;
open my $port, ">", "download-port.next" or die;
print {$port} $listener->sockport;
close $port;
rename "download-port.next", "download-port" or die;
$SIG{PIPE} = "IGNORE";
while (my $socket = $listener->accept()) {
    my $request = <$socket> // "";
    while (my $header = <$socket>) {
        last if $header eq "\r\n";
    }
    my ($file) = $request =~ m{^GET /([a-z]+\.jar|assets\.json)(?:\?| )};
    $file //= "unknown";
    open my $counts, ">>", "download-counts" or die;
    print {$counts} "$file\n";
    close $counts;
    if (-f "download-wait") {
        for (1 .. 400) {
            last if -f "download-release";
            select undef, undef, undef, 0.1;
        }
    }
    if (-f "download-hold") {
        sleep 30;
        close $socket;
        next;
    }
    my ($code, $body) = ("404 Not Found", "");
    if ($file eq "assets.json") {
        $code = "200 OK";
        $body = -f "accept-index"
            ? '{"map_to_resources":true,"objects":{}}' . "\n"
            : '{"virtual":true,"objects":{"../escape":{"hash":"1111111111111111111111111111111111111111"}}}';
    } elsif ($file eq "manifest.jar" && -f "java-manifest") {
        open my $manifest, "<", "java-manifest" or die;
        $code = "200 OK";
        $body = do { local $/; <$manifest> };
        close $manifest;
    } elsif ($file eq "accepted.jar") {
        ($code, $body) = ("200 OK", "fixture");
    } elsif ($file eq "blocked.jar") {
        $code = "403 Forbidden";
    }
    my $size = length($body);
    print {$socket} "HTTP/1.1 $code\r\nContent-Length: $size\r\nConnection: close\r\n\r\n$body";
    close $socket;
}
'''


def synthetic_version(group, base_url):
    def library(name, query=""):
        artifact = {
            "url": f"{base_url}/{name}.jar{query}",
            "path": f"{group.replace('.', '/')}/{name}/1/{name}-1.jar",
            "sha1": hashlib.sha1(b"fixture").hexdigest(),
            "size": len(b"fixture"),
        }
        return {"name": f"{group}:{name}:1", "downloads": {"artifact": artifact}}

    return json.dumps({
        "formatVersion": 1,
        "uid": "net.minecraft",
        "version": "1.20.1",
        "name": "Synthetic Download Fixture",
        "mainClass": "qa.unused.Main",
        "mainJar": library("accepted"),
        "libraries": [library("missing"), library("blocked", "?synthetic-private=fixture")],
    })


@contextmanager
def local_downloads(ui, root, *, asset_only=False):
    fixture = root + r'''
        test -f "WoolSource/$tag"
        cache="../libraries/qa/downloads/$tag"
        cd WoolSource
    '''
    cleanup = root + r'''
        set -o pipefail
        test -f "WoolSource/$tag"
        if test -f WoolSource/download-pid; then
            pid=$(cat WoolSource/download-pid)
            [[ "$pid" =~ ^[1-9][0-9]*$ ]] || exit 70
            if kill -0 "$pid" 2>/dev/null; then
                ps -p "$pid" -o command= | grep -Fq "/usr/bin/perl $PWD/WoolSource/download-fixture.pl"
                kill "$pid"
            fi
        fi
    '''
    if not asset_only:
        cleanup += r'''
            cache="../libraries/qa/downloads/$tag"
            test ! -L "$cache"
            rm -rf -- "$cache"
            printf '' | /usr/bin/pbcopy
        '''
    try:
        guest_check(ui, fixture + f'''
            cat > download-fixture.pl <<'MOCK'
{SERVER}
MOCK
            nohup /usr/bin/perl "$PWD/download-fixture.pl" </dev/null >/dev/null 2>&1 &
            echo "$!" > download-pid
            for attempt in {{1..30}}; do
                if test -s download-port; then exit 0; fi
                sleep 0.1
            done
            exit 81
        ''', "Could not start the tagged download server")
        port = ui.shell(fixture + "cat download-port")
        if not port.isascii() or not port.isdigit() or not 1024 <= int(port) <= 65535:
            raise AssertionError("The loopback download server has no valid port")
        tag = ui.shell(fixture + 'printf %s "$tag"')
        base_url = f"http://127.0.0.1:{port}"
        yield fixture, tag, base_url
    finally:
        guest_check(ui, cleanup, "Could not clean up the tagged launch download fixture")


def terminal_network_error(ui, ax, url):
    dialog_id = "launch-download-failure-dialog"
    ax.get_by_id(dialog_id, name="Network Error").wait_until_visible(120)
    dialog = ax.within(dialog_id)
    dialog.get_by_id("launch-download-row-0").expect_selected()
    dialog.get_by_id("launch-download-row-1").expect_absent()
    dialog.get_by_id("launch-download-url-0", name=url).wait_until_visible()
    dialog.get_by_id("launch-download-reason-0", name="404").wait_until_visible()
    dialog.get_by_id("launch-download-retry").expect_absent()
    dialog.get_by_id("launch-download-copy-report", name="Copy Report").click()
    guest_check(ui, f'''
        set -eu
        report=$(/usr/bin/pbpaste)
        printf '%s\n' "$report" | grep -Fqx {shlex.quote(url)}
        printf '%s\n' "$report" | grep -Fqx 'HTTP 404 Not Found'
        if printf '%s\n' "$report" | grep -Fq synthetic-private; then exit 72; fi
        printf '' | /usr/bin/pbcopy
    ''', "The terminal download report omitted the URL or response, or exposed the query")
    dialog.get_by_id("launch-download-failure-close", name="Done").click()
    ax.get_by_id(dialog_id).expect_absent()
    ax.get_by_id("sidebar-launch", name="Launch").wait_until_actionable()
    ax.get_by_id("console-copy").expect_absent()
    expect_quiet_abort(ax)


def uncached_component(ui, app, root, fixture, tag, base_url):
    game.wait_before_launch(ui)
    uid = f"qa.downloads.{tag}"
    base = fixture + f"uid={uid}\n" + r'''
        cfg=../../sheeplauncher.cfg
        meta="../../meta/$uid"
        test ! -L ../../meta && test ! -L "$meta" && test ! -L "$cfg" || exit 81
        test -f "$tag" && test -f "$cfg" && test "$(head -1 "$cfg")" = '[General]' || exit 82
    '''
    guest_check(ui, base + r'''
        test ! -e "$meta" && test ! -e metadata-before || exit 83
        mkdir -p "$meta"
        touch "$meta/$tag"
        (grep '^MetaURLOverride=' "$cfg" || true) > metadata-before
    ''', "Could not isolate the uncached component and metadata server preference")
    try:
        guest_check(ui, base + f'''
            rm -- download-hold
            : > download-counts
            printf '%s\n' 'MetaURLOverride={base_url}/' > metadata-override
            sed -Ei '' '/^MetaURLOverride=/d' "$cfg"
            sed -i '' '1r metadata-override' "$cfg"
            printf '%s\n' '{{"formatVersion":1,"uid":"{uid}","versions":[{{"version":"1","releaseTime":"2025-01-01"}}]}}' > "$meta/index.json"
            plutil -insert components.1 -json '{{"uid":"{uid}","version":"1"}}' mmc-pack.json
            plutil -convert json mmc-pack.json
            cp mmc-pack.json profile-before
        ''', "Could not configure the uncached component fixture")
        ui.launch(app)
        ax = ui.ax(app)
        ax.get_by_id("instance/WoolSource").click(45)
        launch = ax.get_by_id("sidebar-launch", name="Launch").wait_until_actionable()
        game.mark_launch(ui, root)
        launch.click()
        terminal_network_error(ui, ax, f"{base_url}/{uid}/1.json")
        ui.stop(app, menu=False)
        guest_check(ui, base + r'''
            test "$(wc -l < download-counts)" -eq 1
            test ! -e "$meta/1.json" && test ! -e .minecraft/logs/latest.log
            cmp -s mmc-pack.json profile-before
            cmp -s patches/net.minecraft.json patch-before
        ''', "The failed metadata request changed a saved profile, populated its cache or started Minecraft")
        print("Verified the terminal uncached component error with both console settings off.", flush=True)
    finally:
        if ui.process and ui.process.poll() is None:
            ui.stop(app, menu=False)
        guest_check(ui, base + r'''
            test -f metadata-before && test ! -L metadata-before && test -f "$meta/$tag" || exit 84
            sed -Ei '' '/^MetaURLOverride=/d' "$cfg"
            sed -i '' '1r metadata-before' "$cfg"
            (grep '^MetaURLOverride=' "$cfg" || true) | cmp -s - metadata-before
            rm -- "$meta/$tag" "$meta/index.json"
            rmdir "$meta"
        ''', "Could not verify restoration of the original metadata server preference and cache")


def exercise(ui, app):
    with preserve_workspace(ui, app) as root:
        with local_downloads(ui, root) as (fixture, tag, base_url):
            patch = shlex.quote(synthetic_version(f"qa.downloads.{tag}", base_url))
            guest_check(ui, fixture + f'''
                mkdir patches
                printf '%s\n' {patch} > patches/net.minecraft.json
                cp patches/net.minecraft.json patch-before
                printf 'OverrideConsole=true\nShowConsole=false\nShowConsoleOnError=false\n' >> instance.cfg
            ''', "Could not create the synthetic launcher metadata")

            ui.launch(app)
            ax = ui.ax(app)
            ax.get_by_id("instance/WoolSource").click(45)
            launch = ax.get_by_id("sidebar-launch", name="Launch")
            game.mark_launch(ui, root)
            launch.click()
            dialog_id = "launch-download-failure-dialog"
            ax.get_by_id(dialog_id, name="Network Error").wait_until_visible(120)
            dialog = ax.within(dialog_id)
            dialog.get_by_id("launch-download-row-0").expect_selected()
            for index, name in enumerate(("blocked", "missing")):
                url = f"{base_url}/{name}.jar"
                dialog.get_by_id(f"launch-download-url-{index}", name=url).wait_until_visible()
                dialog.get_by_id(f"launch-download-reason-{index}", name=("403", "404")[index]).wait_until_visible()
                dialog.get_by_id(f"launch-download-row-{index}").click()
                dialog.get_by_id(f"launch-download-row-{index}").expect_selected()
                copy = dialog.get_by_id("launch-download-copy-url", name="Copy URL")
                if not {"AXButton", "AXPress", "id"}.issubset(copy.inspect()):
                    raise AssertionError("The URL copy button has no accessible press action")
                copy.click()
                guest_check(ui, f'test "$(/usr/bin/pbpaste)" = {shlex.quote(url)}',
                            "Per-file clipboard content differed from the reported URL")

            ui.key("alt-a")
            ui.key("alt-c")
            urls = f"{base_url}/blocked.jar\n{base_url}/missing.jar"
            guest_check(ui, f'test "$(/usr/bin/pbpaste)" = {shlex.quote(urls)}',
                        "Expected one sanitized URL per selected row in table order")

            dialog.get_by_id("launch-download-copy-report", name="Copy Report").click()
            guest_check(ui, fixture + r'''
                set -o pipefail
                for attempt in {1..30}; do
                    report=$(/usr/bin/pbpaste)
                    if grep -Fqx WoolSource <<< "$report"; then break; fi
                    sleep 0.1
                done
                grep -Fqx WoolSource <<< "$report" || exit 61
                grep -Fqx blocked.jar <<< "$report" || exit 62
                grep -Fqx missing.jar <<< "$report" || exit 63
                server="http://127.0.0.1:$(cat download-port)"
                grep -Fqx "$server/blocked.jar" <<< "$report" || exit 64
                grep -Fqx "$server/missing.jar" <<< "$report" || exit 65
                grep -Fq 'Forbidden' <<< "$report" || exit 66
                grep -Fq 'Not Found' <<< "$report" || exit 67
                if grep -Eq 'accepted\.jar|synthetic-private' <<< "$report"; then exit 72; fi
                test "$(grep -Fxc missing.jar download-counts)" = 1 || exit 73
                grep -Fqx blocked.jar download-counts || exit 74
                test "$(cat "../$cache/accepted/1/accepted-1.jar")" = fixture || exit 75
                test ! -e "../$cache/blocked/1/blocked-1.jar" || exit 76
                test ! -e "../$cache/missing/1/missing-1.jar" || exit 77
                cmp -s patches/net.minecraft.json patch-before || exit 78
                test ! -e .minecraft/logs/latest.log || exit 79
            ''', "The copied reasons, library cache or saved instance did not match the failure")
            guest_check(ui, fixture + ": > download-counts", "Could not reset the retry counter")
            dialog.get_by_id("launch-download-retry", name="Retry").click()
            ax.get_by_id(dialog_id, name="Network Error").wait_until_visible(120)
            dialog.get_by_id("launch-download-row-0").expect_selected()
            guest_check(ui, fixture + r'''
                test "$(grep -Fxc missing.jar download-counts)" = 1
                grep -Fqx blocked.jar download-counts
                ! grep -Fqx accepted.jar download-counts
            ''', "Retry did not preserve successful downloads and request failed libraries again")
            dialog.get_by_id("launch-download-failure-close", name="Abort").click()
            ax.get_by_id(dialog_id).expect_absent()
            launch.wait_until_actionable()
            ui.stop(app, menu=False)

            game.wait_before_launch(ui)
            guest_check(ui, fixture + "touch download-hold; : > download-counts",
                        "Could not prepare the delayed cancellation case")
            ui.launch(app)
            ax = ui.ax(app)
            ax.get_by_id("instance/WoolSource").click(45)
            launch = ax.get_by_id("sidebar-launch", name="Launch")
            launch.wait_until_actionable()
            ax.get_by_id(dialog_id).expect_absent()
            game.mark_launch(ui, root)
            launch.click()
            deadline = time.monotonic() + 90
            while ui.shell(fixture + "if test -s download-counts; then echo ready; fi") != "ready":
                if time.monotonic() >= deadline:
                    raise TimeoutError("The restarted launch did not reach the delayed server")
                time.sleep(0.25)
            cancel = ax.get_by_id("cancel-launch", name="Cancel Launch").wait_until_visible()
            if "AXPress" in cancel.inspect():
                cancel.click()
            else:
                print("Cancel Launch exposes its AX label but uses a visual click for activation.", flush=True)
                ui.click("Cancel Launch")
            launch.wait_until_actionable(20)
            expect_quiet_abort(ax)
            ax.get_by_id(dialog_id).expect_absent()
            guest_check(ui, fixture + "cmp -s patches/net.minecraft.json patch-before; test ! -e .minecraft/logs/latest.log",
                        "Cancellation changed the saved instance or started Minecraft")
            ui.stop(app, menu=False)
            uncached_component(ui, app, root, fixture, tag, base_url)
