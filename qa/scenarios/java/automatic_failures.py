# SPDX-License-Identifier: GPL-3.0-only
"""Exercise cold Java download errors and continued use of an installed runtime."""
from contextlib import contextmanager
import hashlib
import json
import shlex

from . import automatic
from .instance_detect import guest_check
from .instance_memory_notice import open_java
from ..instance_management import shortcut_game
from ..launcher_settings.console_settings import search_console
from ..launching import expect_console_diagnostic
from ..launching.download_failures import local_downloads, terminal_network_error
from ..modpacks.archives import action


@contextmanager
def catalog(ui, app, base):
    base += r"""
        test ! -L meta
        mkdir -p meta
        list=meta/net.minecraft.java
        backup=meta/.java-before-$tag
        saved="$backup/catalog"
        identity="$backup/identity"
        staged=meta/.java-fixture-$tag
        patch="$instance/patches/net.minecraft.json"
        test ! -L "$list" && test ! -L "$backup" && test ! -L "$staged" || exit 90
        test ! -L "$saved" && test ! -L "$identity" || exit 90
    """
    guest_check(ui, base + r"""
        if pgrep -x SheepLauncher >/dev/null; then exit 85; fi
        test ! -e "$backup" && test ! -e "$staged" || exit 90
        mkdir "$backup" "$staged"
        touch "$staged/$tag"
        if test -d "$list"; then
            stat -f '%d:%i' "$list" > "$identity"
        else
            test ! -e "$list"
        fi
        case "$(uname -m)" in
            arm64) platform=mac-os-arm64 ;;
            x86_64) platform=mac-os-x64 ;;
            *) exit 86 ;;
        esac
        cat > "$staged/index.json" <<'INDEX'
{"formatVersion":1,"uid":"net.minecraft.java","versions":[{"version":"java17","releaseTime":"2025-01-01"},{"version":"java21","releaseTime":"2025-01-01"}]}
INDEX
        cat > "$staged/java17.json" <<VERSION
{"formatVersion":1,"uid":"net.minecraft.java","version":"java17","runtimes":[{"name":"java-runtime-gamma","runtimeOS":"$platform","version":{"major":17,"build":9},"releaseTime":"2025-01-01T12:00:00Z","downloadType":"archive","checksum":{"hash":"invalid"}}]}
VERSION
        cat > "$staged/java21.json" <<VERSION
{"formatVersion":1,"uid":"net.minecraft.java","version":"java21","runtimes":[
{"name":"JDK2","runtimeOS":"$platform","version":{"major":21,"build":9},"releaseTime":"2026-01-01T01:00:00Z","downloadType":"archive"},
{"name":"jdk10","runtimeOS":"$platform","version":{"major":21,"build":9},"releaseTime":"2026-01-01T01:00:00Z","downloadType":"archive"},
{"name":"jdk9","runtimeOS":"$platform","version":{"major":21,"build":9},"releaseTime":"2026-01-01T02:00:00+01:00","downloadType":"archive"},
{"name":"older","runtimeOS":"$platform","version":{"major":21,"build":9},"releaseTime":"2026-01-01T02:30:00+02:00","downloadType":"archive"}
]}
VERSION
        cp "$patch" "$instance/original-patch"
        if test -d "$list"; then mv "$list" "$saved"; fi
        if ! mv "$staged" "$list"; then
            if test -d "$saved"; then mv "$saved" "$list"; fi
            exit 87
        fi
    """)
    try:
        yield base
    finally:
        try:
            if ui.process and ui.process.poll() is None:
                ui.stop(app, menu=False, timeout=35)
        finally:
            guest_check(ui, base + r"""
                for attempt in {1..40}; do
                    if ! pgrep -x SheepLauncher >/dev/null; then break; fi
                    sleep .2
                done
                if pgrep -x SheepLauncher >/dev/null; then exit 85; fi
                test -d "$backup"
                test -d "$list" && test -f "$list/$tag" && test ! -L "$list/$tag" || exit 90
                test ! -e "$staged"
                if test -e "$identity"; then
                    test -f "$identity" && test -d "$saved" || exit 92
                    stat -f '%d:%i' "$saved" | cmp -s - "$identity"
                else
                    test ! -e "$saved"
                fi
                mv "$list" "$staged"
                if test -d "$saved"; then
                    if ! mv "$saved" "$list"; then
                        mv "$staged" "$list"
                        exit 93
                    fi
                    stat -f '%d:%i' "$list" | cmp -s - "$identity"
                    rm -- "$identity"
                fi
                rmdir "$backup"
                test -f "$staged/$tag" && test ! -L "$staged" || exit 90
                rm -- "$staged/$tag" "$staged/index.json" "$staged/java17.json" "$staged/java21.json"
                rmdir "$staged"
            """)


def build_choice(ui, app, base):
    guest_check(ui, base + r"""
        sed -i '' 's/"compatibleJavaMajors":\[17\]/"compatibleJavaMajors":[]/' "$patch"
        grep -Fq '"compatibleJavaMajors":[]' "$patch"
        printf '%s\n' OverrideJavaLocation=true JavaPath= AutomaticJava=true >> "$local_cfg"
    """)
    ax = open_java(ui, app)
    action(ax, "instance-java-open-download", "Download Java…").wait_until_actionable().click()
    panel = ax.within("java-download-catalog")
    panel.get_by_id("java-catalog-refresh").wait_until_actionable(60)
    panel.get_by_id("java-catalog-recommended", name="Recommended").expect_checked()
    action(panel, "java-catalog-major/21", "Java 21").click()
    for position, name in enumerate(("jdk10", "jdk9", "JDK2", "older")):
        action(panel, f"java-catalog-release/{position}", f"21.0.0.9 · {name} · 2026-01-01")
    panel.get_by_id("java-catalog-release/4").expect_absent()
    panel.get_by_id("java-catalog-download").expect_disabled()
    action(panel, "java-catalog-major/17", "Java 17").click()
    release = action(panel, "java-catalog-release/0", "17.0.0.9 · java-runtime-gamma · 2025-01-01")
    panel.get_by_id("java-catalog-download").expect_disabled()
    release.click()
    action(panel, "java-catalog-download", "Download").wait_until_actionable()
    panel.get_by_id("java-catalog-error").expect_absent()
    ax.get_by_id("history-back", name="Back").click()
    ax.get_by_id("java-download-catalog").expect_absent()
    ui.stop(app, menu=False)
    guest_check(ui, base + r"""
        cp "$instance/original-patch" "$patch"
        test ! -e "$target" && test ! -L "$target" || exit 91
        sed -Ei '' "/$selection/d" "$local_cfg"
        printf '%s\n' 'PreLoadCommand=/usr/bin/touch qa-preload' >> "$local_cfg"
        sed -i '' 's|^JavaPath=$|JavaPath=instances/WoolSource/qa-first|' "$cfg"
        grep -Fxq JavaPath=instances/WoolSource/qa-first "$cfg"
    """)
    print("Empty compatibility list showed both majors and the build without a package type.", flush=True)


def launch(ui, app, base, message, *, installed):
    guest_check(ui, base + r"""
        rm -f "$game/qa-preload" "$game/qa-prelaunch-start" "$game/qa-checked" "$game/qa-different" "$game/qa-unusable"
        test ! -e "$game/qa-wrapper-reached" && test ! -e "$game/logs/latest.log" || exit 91
        printf '%s\n' "$PWD/$exe" > "$game/qa-expected"
    """)
    ax = automatic.open_for_launch(ui, app)
    print("Checking automatic Java response", message, flush=True)
    automatic.launch_to_marker(ui, ax, base, "qa-checked" if installed else "qa-preload", timeout=180)
    expect_console_diagnostic(ax, automatic.FAILURE if installed else message)
    if installed:
        search_console(ax, message, True)
    ui.stop(app, menu=False)
    guest_check(ui, base + r"""
        test ! -e "$game/qa-wrapper-reached" && test ! -e "$game/logs/latest.log" || exit 91
        test -z "$(find "$java" -name '.sheep-java-*')"
        grep -Fxq JavaPath=instances/WoolSource/qa-first "$cfg"
        if grep -Eq "$selection" "$local_cfg"; then exit 88; fi
    """ + (r"""
        stat -f '%d:%i' "$target" "$exe" | cmp -s - "$guard/identity"
        test -f "$target/.sheep-installed" && test "$(readlink "$exe")" = "$trusted" || exit 90
        grep '^AutomaticJavaHashes=' "$cfg" | cmp -s - "$guard/hash"
    """ if installed else r"""
        test ! -e "$target" && test ! -L "$target" && test ! -e "$game/qa-checked" || exit 90
        if grep -q '^AutomaticJavaHashes=' "$cfg"; then exit 89; fi
    """))


def http_failure(ui, app, base, *, file, installed=False):
    shortcut_game.wait_before_launch(ui)
    # Each case starts a new server in this same tagged instance. Do not
    # consume the previous server's port or append to its request count.
    guest_check(ui, base + r'''
        test -f "$instance/$tag" && test ! -L "$instance" || exit 88
        cd "$instance"
        for output in download-port download-counts java-manifest; do
            test ! -L "$output" || exit 88
            if test -f "$output"; then rm -- "$output"; fi
        done
    ''')
    with local_downloads(ui, base + "cd instances\n") as (fixture, _, url):
        manifest = json.dumps({"files": {"bin/java": {
            "type": "file", "executable": True,
            "downloads": {"raw": {"url": url + "/runtime.jar?synthetic-private=file#hidden", "sha1": "a" * 40}},
        }}})
        before = "$instance/qa-before-java17"
        guest_check(ui, base + f'''
            test -f "$list/$tag" && test ! -L "$list/java17.json" && test ! -e "{before}" || exit 88
            cp "$list/java17.json" "{before}"
        ''')
        try:
            if file:
                guest_check(ui, fixture + f"printf %s {shlex.quote(manifest)} > java-manifest")
            guest_check(ui, base + f'''
                plutil -replace runtimes.0.downloadType -string manifest "$list/java17.json"
                plutil -replace runtimes.0.checksum.hash -string {hashlib.sha256(manifest.encode()).hexdigest()} "$list/java17.json"
                plutil -insert runtimes.0.url -string '{url}/manifest.jar?synthetic-private=manifest#hidden' "$list/java17.json"
                plutil -convert json "$list/java17.json"
            ''')
            if installed:
                launch(ui, app, base, "Unable to update Java. Using the installed runtime. HTTP 404 Not Found",
                       installed=True)
            else:
                guest_check(ui, base + r'''
                    rm -f "$game/qa-preload" "$game/qa-prelaunch-start" "$game/qa-checked"
                    test ! -e "$target" && test ! -L "$target" || exit 90
                ''')
                ax = automatic.open_for_launch(ui, app)
                automatic.launch_to_marker(ui, ax, base, "qa-preload", timeout=180)
                terminal_network_error(ui, ax, url + ("/runtime.jar" if file else "/manifest.jar"))
                ui.stop(app, menu=False)
                guest_check(ui, base + r'''
                    test ! -e "$game/qa-prelaunch-start" && test ! -e "$game/qa-checked"
                    test ! -e "$game/qa-wrapper-reached" && test ! -e "$game/logs/latest.log"
                    test ! -e "$target" && test ! -L "$target"
                    test -z "$(find "$java" -name '.sheep-java-*')"
                    grep -Fxq JavaPath=instances/WoolSource/qa-first "$cfg"
                    if grep -q '^AutomaticJavaHashes=' "$cfg" || grep -Eq "$selection" "$local_cfg"; then exit 89; fi
                ''')
            expected = "manifest.jar\nruntime.jar" if file else "manifest.jar"
            guest_check(ui, fixture + f"test \"$(cat download-counts)\" = {shlex.quote(expected)}")
            print("Verified Java HTTP failure at", "runtime file" if file else "manifest",
                  "with installed fallback" if installed else "during first installation", flush=True)
        finally:
            if ui.process and ui.process.poll() is None:
                ui.stop(app, menu=False)
            guest_check(ui, base + f'''
                test -f "$list/$tag" && test ! -L "$list/java17.json" && test -f "{before}" || exit 88
                mv "{before}" "$list/java17.json"
            ''')


def rejected_manifest(ui, app, base, warning, *, broken):
    shortcut_game.wait_before_launch(ui)
    # Both manifests are verified. Only the second includes a checksum
    # for the complete, executable but deliberately unusable runtime.
    stage = base + f"broken={int(broken)}\n" + r"""
        test -d "$instance" && test -f "$instance/qa-owner" || exit 89
        mock="$instance/java-manifest-$broken"
        test ! -L "$mock"
    """
    guest_check(ui, stage + 'mkdir "$mock"')
    try:
        guest_check(ui, stage + r"""
            test -f "$list/$tag" && test ! -L "$list/java17.json" || exit 88
            (
                cd "$mock"
                cat > fixture.pl <<'PERL'
use strict;
use warnings;
use Digest::SHA qw(sha1_hex sha256_hex);
use IO::Socket::INET;
my $listener = IO::Socket::INET->new(LocalAddr => '127.0.0.1', LocalPort => 0,
                                      Listen => 1, Proto => 'tcp') or die;
my $port = $listener->sockport;
my $broken = $ARGV[0];
my $binary = "#!/bin/sh\nexit 79\n";
my $checksum = $broken ? ',"sha1":"' . sha1_hex($binary) . '"' : '';
my $body = '{"files":{"bin/java":{"type":"file","executable":true,"downloads":{"raw":{"url":"http://127.0.0.1:'
         . $port . '/runtime"' . $checksum . '}}}}}';
open my $info, '>', 'pending' or die;
print {$info} "$port ", sha256_hex($body), "\n";
close $info;
rename 'pending', 'ready' or die;
alarm 120;
my @endpoints = (['manifest', $body]);
push @endpoints, ['runtime', $binary] if $broken;
for my $entry (@endpoints) {
    my ($name, $content) = @$entry;
    my $client = $listener->accept() or die;
    my $req = <$client> // '';
    die unless $req =~ m{^GET /$name HTTP/};
    while (my $line = <$client>) { last if $line eq "\r\n"; }
    print {$client} "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: ", length($content), "\r\n\r\n", $content;
    close $client;
}
close $listener;
open my $sent, '>', 'sent' or die;
close $sent;
PERL
                nohup /usr/bin/perl "$PWD/fixture.pl" "$broken" </dev/null >/dev/null 2>&1 &
                echo "$!" > pid
            )
            for attempt in {1..30}; do
                if test -s "$mock/ready"; then break; fi
                sleep .1
            done
            read -r port hash < "$mock/ready"
            [[ "$port" =~ ^[0-9]+$ && "$hash" =~ ^[0-9a-f]{64}$ ]] || exit 91
            test "$port" -gt 1024 && test "$port" -lt 65536 || exit 92
            plutil -replace runtimes.0.downloadType -string manifest "$list/java17.json"
            plutil -replace runtimes.0.checksum.hash -string "$hash" "$list/java17.json"
            if ((broken)); then change=-replace; else change=-insert; fi
            plutil "$change" runtimes.0.url -string "http://127.0.0.1:$port/manifest" "$list/java17.json"
            plutil -convert json "$list/java17.json"
        """)
        error = ("The downloaded Java runtime failed its startup check." if broken
                 else "Missing or invalid Java manifest file checksum.")
        launch(ui, app, base, warning + error, installed=True)
        guest_check(ui, stage + 'test -f "$mock/sent"')
        print("Rejected the update and preserved the working runtime.", error, flush=True)
    finally:
        guest_check(ui, stage + r"""
            if ! test -f "$mock/pid"; then exit 0; fi
            pid=$(cat "$mock/pid")
            [[ "$pid" =~ ^[0-9]+$ ]] || exit 85
            if kill -0 "$pid" 2>/dev/null; then
                ps -p "$pid" -o command= | grep -Fq "/usr/bin/perl $PWD/$mock/fixture.pl"
                kill "$pid"
                for attempt in {1..30}; do
                    if ! kill -0 "$pid" 2>/dev/null; then exit 0; fi
                    sleep .1
                done
                exit 85
            fi
        """)


def exercise(ui, app):
    with automatic._fixture(ui, app, download=True) as root, catalog(ui, app, root) as base:
        build_choice(ui, app, base)
        http_failure(ui, app, base, file=False)
        http_failure(ui, app, base, file=True)
        launch(ui, app, base, "Could not download Java. Missing Java download checksum.", installed=False)
        guest_check(ui, base + r"""
            sed -i '' 's/"downloadType":"archive"/"downloadType":"unsupported"/' "$list/java17.json"
            grep -Fq '"downloadType":"unsupported"' "$list/java17.json"
        """)
        launch(ui, app, base, "Could not download Java. Could not determine Java download type!", installed=False)
        guest_check(ui, base + r"""
            mkdir -p "$target/bin"
            ln -s "$trusted" "$exe"
            touch "$target/.sheep-installed"
            stat -f '%d:%i' "$target" "$exe" > "$guard/identity"
            printf 'AutomaticJavaHashes={\\"java-runtime-gamma\\":\\"%s\\"}\n' '""" + automatic.STALE + r"""' > "$guard/hash"
            sed -i '' "1r $guard/hash" "$cfg"
        """)
        warning = "Unable to update Java. Using the installed runtime. "
        launch(ui, app, base, warning + "Could not determine Java download type!", installed=True)
        guest_check(ui, base + r"""
            sed -i '' 's/"downloadType":"unsupported"/"downloadType":"archive"/' "$list/java17.json"
        """)
        launch(ui, app, base, warning + "Missing Java download checksum.", installed=True)
        http_failure(ui, app, base, file=True, installed=True)
        guest_check(ui, base + 'test -f "$java/$tag" && test ! -L "$java" && chmod u-w "$java"')
        try:
            launch(ui, app, base, warning + "Could not create a temporary Java download directory.", installed=True)
        finally:
            guest_check(ui, base + 'test -f "$java/$tag" && test ! -L "$java" && chmod u+w "$java"')
        rejected_manifest(ui, app, base, warning, broken=False)
        rejected_manifest(ui, app, base, warning, broken=True)
        guest_check(ui, base + r"""
            test -f "$list/$tag" && test ! -L "$list/java17.json" || exit 86
            rm -- "$list/java17.json"
            ln -s java21.json "$list/java17.json"
        """)
        launch(ui, app, base, "Unable to check for Java updates. Could not load the Java 17 runtime list.", installed=True)
        guest_check(ui, base + r"""
            test "$(readlink "$list/java17.json")" = java21.json
            printf "{}" > "$list/index.json"
        """)
        launch(ui, app, base, "Unable to check for Java updates.", installed=True)
        print("A failed install stopped before pre-launch. Update failures kept the managed runtime and hash.", flush=True)
