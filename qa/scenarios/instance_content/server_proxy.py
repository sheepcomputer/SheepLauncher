# SPDX-License-Identifier: GPL-3.0-only
"""Verify that saved server checks respect both proxy modes and refusals."""

from ..instance_management.copy import fixture, game_directory
from ..launcher_settings.service_settings import PROXY_INPUTS, isolated_settings, seed
from .server_refresh import MOCK_HELPERS, guest_check, loopback_server, servers_dat


PROXY = MOCK_HELPERS + r'''
use IO::Socket::IP;
use Socket qw(AI_NUMERICHOST);
use MIME::Base64 qw(encode_base64);

sub take {
    my ($socket, $size) = @_;
    my $data = "";
    while (length($data) < $size) {
        sysread($socket, $data, $size - length($data), length($data)) or die;
    }
    return $data;
}

my $guard = IO::Socket::INET->new(LocalAddr => "127.0.0.1", LocalPort => 0,
                                  Proto => "tcp", Listen => 4) or die;
my $port = $guard->sockport;
# Prove the synthetic destination terminates at this listener on this guest.
my $test = IO::Socket::INET->new(PeerAddr => "0.0.0.0", PeerPort => $port,
                                 Proto => "tcp", Timeout => 2) or die;
IO::Select->new($guard)->can_read(2) or die;
my $probe = $guard->accept or die;
close $probe;
close $test;
my $proxy = IO::Socket::IP->new(LocalHost => "::1", LocalPort => 0,
                                GetAddrInfoFlags => AI_NUMERICHOST,
                                Proto => "tcp", Listen => 4) or die;
open my $target, ">", "guard-port" or die;
print {$target} $port;
close $target;
open my $ready, ">", "status-port.tmp" or die;
print {$ready} $proxy->sockport;
close $ready;
rename "status-port.tmp", "status-port" or die;

sub tunnel {
    my ($socket) = @_;
    my $first = take($socket, 1);
    my $kind;
    if ($first eq "C") {
        $kind = "HTTP";
        my $headers = $first;
        while (length($headers) < 4096 && $headers !~ /\r\n\r\n\z/) {
            $headers .= take($socket, 1);
        }
        die unless $headers =~ /\ACONNECT 0\.0\.0\.0:$port HTTP\/1\.1\r\n/;
        my $expected = encode_base64("wool:canopy", "");
        die unless $headers =~ /\r\nProxy-Authorization: Basic \Q$expected\E\r\n/i;
    } elsif ($first eq "\x05") {
        $kind = "SOCKS5";
        my $methods = take($socket, ord(take($socket, 1)));
        die unless index($methods, "\x02") >= 0;
        print {$socket} "\x05\x02";
        die unless take($socket, 13) eq "\x01\x04wool\x06canopy";
        print {$socket} "\x01\x00";
        die unless take($socket, 10) eq pack("C4Nn", 5, 1, 0, 1, 0, $port);
    } else { die; }
    if (-e "refuse") {
        print {$socket} ($kind eq "HTTP" ? "HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\n\r\n"
                                         : pack("C4Nn", 5, 2, 0, 1, 0, 0));
        observed("refused-$kind");
        return;
    }
    print {$socket} ($kind eq "HTTP" ? "HTTP/1.1 200 Connection Established\r\n\r\n"
                                     : pack("C4Nn", 5, 0, 0, 1, 0, $port));
    my $hello = "\0\xfb\x05\x070.0.0.0" . pack("n", $port) . "\x01";
    my $request = varint(length($hello)) . $hello . "\x01\0";
    die unless take($socket, length($request)) eq $request;
    observed("requested-$kind");
    my $json = encode_json({players => {online => ($kind eq "HTTP" ? 3 : 6), max => 8}});
    my $packet = "\0" . varint(length($json)) . $json;
    print {$socket} varint(length($packet)) . $packet;
}

$SIG{PIPE} = "IGNORE";
my $listeners = IO::Select->new($proxy, $guard);
while (1) {
    for my $listener ($listeners->can_read) {
        my $socket = $listener->accept or next;
        if ($listener == $guard) {
            observed("direct");
        } else {
            $socket->autoflush(1);
            local $SIG{ALRM} = sub { die; };
            eval { alarm 3; tunnel($socket); };
            alarm 0;
        }
        close $socket;
    }
}
'''


def exercise(ui, app):
    with fixture(ui, app, "server_proxy", unique=True) as root:
        base = game_directory(root)
        with (
            loopback_server(ui, base, script=PROXY) as port,
            isolated_settings(ui, app, ("ProxyType", *PROXY_INPUTS)) as settings,
        ):
            guard = ui.shell(base + "cat guard-port")
            if not guard.isascii() or not guard.isdigit() or not 1024 <= int(guard) <= 65535:
                raise AssertionError("No local listener for direct retry detection.")
            guest_check(ui, base + servers_dat([("Grove", f"0.0.0.0:{guard}")])
                        + "cp servers.dat baseline", "Could not save the synthetic server")
            for kind, players in (("HTTP", 3), ("SOCKS5", 6)):
                seed(ui, settings, f"ProxyType={kind}\nProxyAddr=::1\nProxyPort={port}\n"
                     "ProxyUser=wool\nProxyPass=canopy\n")
                ui.launch(app)
                ax = ui.ax(app)
                ax.get_by_id("instance/WoolSource").click(45)
                ax.get_by_id("instance-sidebar", name="Selected instance: WoolSource").wait_until_visible()
                ax.get_by_id("sidebar-overview").click()
                ax.get_by_id("editor-nav-Servers", name="Servers").click()
                refresh = ax.get_by_id("instance-servers-refresh", name="Refresh")
                count = ax.get_by_id("instance-server-player-count/0", name=f"{players}/8")
                count.wait_until_visible(15)
                guest_check(ui, base + f"test -f requested-{kind}\ntouch refuse",
                            "Missing the authenticated status handshake")
                refresh.click()
                guest_check(ui, base + f"""
                    for attempt in {{1..50}}; do
                        if test -f refused-{kind}; then exit 0; fi
                        sleep .2
                    done
                    exit 81
                """, "The proxy did not receive a second connection")
                ax.get_by_id("instance-server-player-count/0", name="...").wait_until_visible()
                guest_check(ui, base + "unlink refuse", "Could not finish the refusal check")
                refresh.click()
                count.wait_until_visible(15)
                ui.stop(app, menu=False)
                guest_check(ui, base + """
                    test ! -e direct
                    cmp -s baseline servers.dat
                """, "The launcher retried directly or changed the saved server list")
                print(kind, "status, refusal and retry verified through IPv6 loopback.", flush=True)
