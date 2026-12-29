# SPDX-License-Identifier: GPL-3.0-only
"""Exercise status refresh against a tagged, loopback-only Minecraft mock."""

import base64
import gzip
import shlex
import struct
import zlib
from contextlib import contextmanager

from .world_refresh import guest_check, nested_metadata
from ..engine import check_loading
from ..instance_management.copy import fixture


MOCK_HELPERS = r'''
use strict;
use warnings;
use IO::Select;
use IO::Socket::INET;
use JSON::PP;

sub observed {
    my ($marker) = @_;
    open my $file, ">", $marker or die;
    close $file;
}

sub varint {
    my ($value) = @_;
    my $bytes = "";
    while ($value > 127) {
        $bytes .= chr(($value & 127) | 128);
        $value >>= 7;
    }
    return $bytes . chr($value);
}

'''

MOCK = MOCK_HELPERS + r'''
my $listener = IO::Socket::INET->new(LocalAddr => "127.0.0.1", LocalPort => 0,
                                    Proto => "tcp", Listen => 4) or die;
open my $port, ">", "status-port.tmp" or die;
print {$port} $listener->sockport;
close $port;
rename "status-port.tmp", "status-port" or die;
$SIG{PIPE} = "IGNORE";
while (my $socket = $listener->accept()) {
    $socket->autoflush(1);
    observed("socket-accepted");
    my $reader = IO::Select->new($socket);
    my $size;
    next unless $reader->can_read(2);
    next unless sysread($socket, $size, 1) && ord($size) > 0 && ord($size) < 128;
    my $request = "";
    while (length($request) < ord($size)) {
        last unless $reader->can_read(2);
        last unless sysread($socket, $request, ord($size) - length($request), length($request));
    }
    next unless length($request) == ord($size);
    observed("handshake-complete");
    my $port_bytes = pack("n", $listener->sockport);
    if (substr($request, -1) eq chr(2)) {
        observed("login-intent");
        observed("login-port") if substr($request, -3, 2) eq pack("n", $listener->sockport);
        observed("login-localhost") if index($request, chr(9) . "localhost") >= 0;
    }
    if ($request =~ /\A\x00[\x80-\xff]{0,4}[\x00-\x7f]\x09(?:127\.0\.0\.1|localhost)\Q$port_bytes\E\x02\z/) {
        open my $joined, ">", "login-observed" or die;
        print {$joined} "loopback\n";
        close $joined;
        close $socket;
        next;
    }
    next unless substr($request, -1) eq chr(1);
    open my $state, "<", "status-players" or die;
    my $players = <$state>;
    close $state;
    open my $observed, ">", "status-observed" or die;
    print {$observed} $players;
    close $observed;
    open my $icon_file, "<", "status-icon" or die;
    my $icon = <$icon_file>;
    close $icon_file;
    if ($players eq "delay") { sleep 7; close $socket; next; }
    sleep 2;
    my $json = encode_json({players => {online => 0 + $players, max => 8},
                            favicon => "data:image/png;base64," . $icon});
    $json = "{" if $players eq "bad";
    my $packet = "\0" . varint(length($json)) . $json;
    print {$socket} varint(length($packet)) . $packet;
    close $socket;
}
'''


def icon_data():
    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))
    pixels = (b"\0" + bytes((20, 140, 95)) * 64) * 64
    png = (b"\x89PNG\r\n\x1a\n"
           + chunk(b"IHDR", struct.pack(">2I5B", 64, 64, 8, 2, 0, 0, 0))
           + chunk(b"IDAT", zlib.compress(pixels)) + chunk(b"IEND", b""))
    return base64.b64encode(png).decode("ascii")


def servers_dat(entries, *, saved_icon_address=None):
    def string(value):
        payload = value.encode("ascii")
        return struct.pack(">H", len(payload)) + payload
    nbt = b"\x0a\x00\x00\x09" + string("servers") + b"\x0a" + struct.pack(">I", len(entries))
    for name, address in entries:
        nbt += b"\x08" + string("name") + string(name) + b"\x08" + string("ip") + string(address)
        if address == saved_icon_address:
            encoded = icon_data()
            wrapped = "\r\n".join(encoded[i:i + 76] for i in range(0, len(encoded), 76))
            nbt += b"\x08" + string("icon") + string(wrapped)
        nbt += b"\x00"
    nbt += b"\x00"
    data = shlex.quote(base64.b64encode(nbt).decode("ascii"))
    return f"printf '%s' {data} | /usr/bin/base64 -D > servers.dat.next\nmv servers.dat.next servers.dat\n"


@contextmanager
def loopback_server(ui, base, *, script=MOCK):
    try:
        guest_check(ui, base + f'''
            cat > status-fixture.pl <<'MOCK'
{script}
MOCK
            printf 2 > status-players
            printf '%s' {shlex.quote(icon_data())} > status-icon
            nohup /usr/bin/perl "$PWD/status-fixture.pl" </dev/null >/dev/null 2>&1 &
            echo "$!" > status-pid
            for attempt in {{1..30}}; do
                if test -s status-port; then exit 0; fi
                sleep 0.1
            done
            exit 81
        ''', "Could not start the synthetic loopback status server")
        port = ui.shell(base + "cat status-port")
        if not port.isascii() or not port.isdigit() or not 1024 <= int(port) <= 65535:
            raise AssertionError("The synthetic listener did not allocate an ephemeral port.")
        yield port
    finally:
        guest_check(ui, base + r'''
            if ! test -f status-pid; then exit 0; fi
            pid=$(cat status-pid)
            [[ "$pid" =~ ^[1-9][0-9]*$ ]] || exit 70
            if ! kill -0 "$pid" 2>/dev/null; then exit 0; fi
            ps -p "$pid" -o command= | grep -Fq "/usr/bin/perl $PWD/status-fixture.pl"
            kill "$pid"
            for attempt in {1..30}; do
                if ! kill -0 "$pid" 2>/dev/null; then exit 0; fi
                sleep 0.1
            done
            exit 82
        ''', "The tagged loopback status server did not stop")



def expect_icon(ax, index):
    icon = ax.get_by_id(f"instance-server-icon/{index}", name="Server icon")
    icon.wait_until_visible()
    icon.run("visible", role="AXImage")


def ordered_servers(order):
    def string(value):
        raw = value.encode("ascii")
        return struct.pack(">H", len(raw)) + raw

    root = b"\x0a\0\0\x03" + string("DataVersion") + struct.pack(">I", 3700)
    root += b"\x09" + string("extra") + b"\x01" + struct.pack(">I", 249994) + bytes(249994)
    root += b"\x09" + string("servers") + b"\x0a" + struct.pack(">I", len(order))
    for name in order:
        port = {"Aster": 1, "Birch": 2, "Cedar": 3}[name]
        root += b"\x01" + string("acceptTextures") + bytes([port % 2])
        root += b"\x01" + string("hidden") + bytes([port == 3])
        if name == "Birch":
            root += b"\x08" + string("icon") + string(icon_data())
        root += b"\x08" + string("ip") + string(f"127.0.0.1:{port}")
        if name == "Aster":
            root += nested_metadata()
        root += b"\x08" + string("name") + string(name) + b"\0"
    return base64.b64encode(gzip.compress(root + b"\0", mtime=0)).decode("ascii")


def reorder(ui, app):
    from ..modpacks.archives import single_pane
    from ..workspace import pointer_scale
    from .online_resource_common import content_fixture, open_section
    from .resource_drag_drop import drag

    before = ("Aster", "Birch", "Cedar")
    after = ("Birch", "Cedar", "Aster")
    with single_pane(ui, app), content_fixture(ui, app, "server_order") as base:
        guest_check(ui, base + f"""
            printf %s {ordered_servers(before)} | /usr/bin/base64 -D | /usr/bin/gzip -dc > initial
            printf %s {ordered_servers(after)} | /usr/bin/base64 -D | /usr/bin/gzip -dc > reordered
            cp initial servers.dat
        """, "Could not seed three servers with distinct metadata")

        def rows(ax, order):
            found = []
            for i, name in enumerate(order):
                row = ax.get_by_id(f"servers-row/{i}", name=name).wait_until_visible(20)
                # AccessKit exposes selectable ListBoxOption rows as AXStaticText on macOS.
                if not {"AXStaticText", "id", "AXPress"}.issubset(row.inspect()):
                    raise AssertionError("Expected an identified, pressable saved server option")
                found.append(row.frame())
            expect_icon(ax, order.index("Birch"))
            return found

        for source, target, original, expected, file in (
            (0, 2, before, after, "reordered"),
            (2, 0, after, before, "initial"),
        ):
            ax = open_section(ui, app, "Servers", browse=False)
            frames = rows(ax, original)
            scale = pointer_scale(ui)

            def point(frame):
                x, y, width, height = frame
                if min(x, y) < 0 or width < 300 or height < 20:
                    raise AssertionError("Expected a visible server name cell")
                return ((x + 72) * scale, (y + height // 2) * scale)

            print("Dragging saved server", source, "to", target, "at display scale", scale, flush=True)
            drag(ui, point(frames[source]), point(frames[target]))
            rows(ax, expected)
            ui.stop(app, menu=False)
            guest_check(ui, base + f"cmp -s {file} servers.dat",
                        "The drag changed a server, its metadata or the root fields")
        ax = open_section(ui, app, "Servers", browse=False)
        rows(ax, before)
        ui.stop(app, menu=False)
        guest_check(ui, base + "cmp -s initial servers.dat", "Reopening changed the restored server list")
        print("Both three-row drags used guest pointer input at AX row frames. Reopening preserved all bytes.", flush=True)


def exercise(ui, app, status_only=False):
    with fixture(ui, app, "server_refresh", unique=True) as root:
        base = root + r'''
            test -d WoolSource && test ! -L WoolSource && test -f "WoolSource/$tag" && test ! -L "WoolSource/$tag" || exit 1
            cd WoolSource/.minecraft
            set -o pipefail
        '''
        with loopback_server(ui, base) as port:
            reachable = f"127.0.0.1:{port}"
            unreachable = "127.0.0.1:1"
            initial = [("Fixture Grove", reachable), ("Fixture Silent", unreachable)]
            guest_check(ui, base + servers_dat(initial, saved_icon_address=unreachable)
                        + "cp servers.dat baseline", "Could not seed the tagged saved server list")
            print("Server fixture ready.", flush=True)
            ui.launch(app)
            ax = ui.ax(app)
            ax.get_by_id("instance/WoolSource").click(45)
            ax.get_by_id("instance-sidebar", name="Selected instance: WoolSource").wait_until_visible()
            ax.get_by_id("sidebar-overview").click()
            ax.get_by_id("editor-nav-Servers", name="Servers").click()
            ax.get_by_id("editor-nav-Servers", name="Servers, selected").wait_until_visible()
            refresh = ax.get_by_id("instance-servers-refresh", name="Refresh")
            ax.get_by_id("instance-servers-status", name="Checking server status…").expect_absent(timeout=0)
            refresh.wait_until_actionable()
            print("Refresh stays available during the initial check.", flush=True)
            ax.get_by_id("instance-server-player-count/0", name="2/8").wait_until_visible(15)
            ax.get_by_id("instance-server-player-count/1", name="...").wait_until_visible()
            expect_icon(ax, 0)
            expect_icon(ax, 1)
            ax.get_by_id("instance-server-latency/0").expect_absent()
            refresh.wait_until_actionable()
            guest_check(ui, base + "cmp -s servers.dat baseline", "Checking server status changed the saved list")

            if not {"AXButton", "AXPress", "id"}.issubset(refresh.inspect()):
                raise AssertionError("The server refresh action is inaccessible.")
            print("Server initial status verified.", flush=True)
            if status_only:
                for state in ("bad", "delay"):
                    guest_check(ui, base + f"printf {state} > status-players", "Could not change the synthetic listener")
                    refresh.click()
                    guest_check(ui, base + f"""
                        for attempt in {{1..50}}; do
                            if test "$(cat status-observed)" = {state}; then exit 0; fi
                            sleep 0.2
                        done
                        exit 81
                    """, "The synthetic listener did not receive the status check")
                    ax.get_by_id("instance-server-player-count/0", name="...").wait_until_visible()
                    ax.get_by_id("instance-server-icon/0").expect_absent()
                    expect_icon(ax, 1)
                    ax.get_by_id("instance-server-latency/0").expect_absent()
                    guest_check(ui, base + "cmp -s servers.dat baseline", "An unsuccessful status check changed the file")
                    print("Server handled", state, flush=True)
                ui.stop(app, menu=False)
                return
            field = ax.get_by_id("instance-content-filter", name="Filter items")
            field.fill("Fixture")
            updated = [("Fixture Silent", unreachable), ("Fixture Birch", reachable)]
            guest_check(ui, base + "printf 5 > status-players\n"
                        + servers_dat(updated, saved_icon_address=unreachable)
                        + "cp servers.dat baseline", "Could not update the synthetic status and saved list")
            ax.get_by_name("Fixture Grove").wait_until_visible()
            ax.get_by_name("Fixture Birch").expect_absent()
            loading = ax.get_by_id("instance-servers-loading", name="Loading servers…")
            check_loading(ui, refresh, loading)
            ax.get_by_name("Fixture Birch").wait_until_visible()
            ax.get_by_name("Fixture Grove").expect_absent()
            ax.get_by_id("instance-server-player-count/1", name="5/8").wait_until_visible(15)
            ax.get_by_id("instance-server-player-count/0", name="...").wait_until_visible()
            expect_icon(ax, 1)
            expect_icon(ax, 0)
            ax.get_by_id("instance-server-latency/1").expect_absent()
            refresh.wait_until_actionable()
            guest_check(ui, base + "cmp -s servers.dat baseline", "Refreshing wrote to the tagged server list")
            field.run("value", value="Fixture")
            print("Verified live counts and icons, wrapped saved icons and unreachable player counts, "
                  "and AX refresh after an external list change without rewriting servers.dat.", flush=True)
            ui.stop(app, menu=False)
