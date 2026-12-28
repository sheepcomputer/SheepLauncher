# SPDX-License-Identifier: GPL-3.0-only
"""Exercise status refresh against a tagged, loopback-only Minecraft mock."""

import base64
import shlex
import struct
import zlib
from contextlib import contextmanager

from .world_refresh import guest_check
from ..instance_management.copy import fixture


MOCK = r'''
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


def servers_dat(entries):
    def string(value):
        payload = value.encode("ascii")
        return struct.pack(">H", len(payload)) + payload
    nbt = b"\x0a\x00\x00\x09" + string("servers") + b"\x0a" + struct.pack(">I", len(entries))
    for name, address in entries:
        nbt += b"\x08" + string("name") + string(name) + b"\x08" + string("ip") + string(address) + b"\x00"
    nbt += b"\x00"
    data = shlex.quote(base64.b64encode(nbt).decode("ascii"))
    return f"printf '%s' {data} | /usr/bin/base64 -D > servers.dat.next\nmv servers.dat.next servers.dat\n"


@contextmanager
def loopback_server(ui, base):
    try:
        guest_check(ui, base + f'''
            cat > status-fixture.pl <<'MOCK'
{MOCK}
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
            guest_check(ui, base + servers_dat([("Fixture Grove", reachable), ("Fixture Silent", unreachable)])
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
            ax.get_by_id("instance-server-icon/0", name="Server icon").wait_until_visible()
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
                    ax.get_by_id("instance-server-latency/0").expect_absent()
                    guest_check(ui, base + "cmp -s servers.dat baseline", "An unsuccessful status check changed the file")
                    print("Server handled", state, flush=True)
                ui.stop(app, menu=False)
                return
            field = ax.get_by_id("instance-content-filter", name="Filter items")
            field.fill("Fixture")
            guest_check(ui, base + "printf 5 > status-players\n"
                        + servers_dat([("Fixture Silent", unreachable), ("Fixture Birch", reachable)])
                        + "cp servers.dat baseline", "Could not update the synthetic status and saved list")
            ax.get_by_name("Fixture Grove").wait_until_visible()
            ax.get_by_name("Fixture Birch").expect_absent()
            refresh.click()
            ax.get_by_name("Fixture Birch").wait_until_visible()
            ax.get_by_name("Fixture Grove").expect_absent()
            ax.get_by_id("instance-server-player-count/1", name="5/8").wait_until_visible(15)
            ax.get_by_id("instance-server-player-count/0", name="...").wait_until_visible()
            ax.get_by_id("instance-server-icon/1", name="Server icon").wait_until_visible()
            ax.get_by_id("instance-server-latency/1").expect_absent()
            refresh.wait_until_actionable()
            guest_check(ui, base + "cmp -s servers.dat baseline", "Refreshing wrote to the tagged server list")
            field.run("value", value="Fixture")
            print("Verified live player counts, live icons, placeholders for unreachable servers, "
                  "and AX refresh after an external list change without rewriting servers.dat.", flush=True)
            ui.stop(app, menu=False)
