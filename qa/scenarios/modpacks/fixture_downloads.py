# SPDX-License-Identifier: GPL-3.0-only
"""Serve only the in-memory synthetic pack assets inside the signed-in guest."""
from contextlib import contextmanager
import subprocess


@contextmanager
def downloads(ui, base, *, catalog=False, transitions=False):
    if catalog:
        files = "packsnew.json Configs.json bundle.zip member.zip selected.jar"
    elif transitions:
        files = "retained.cfg promoted.jar demoted.jar"
    else:
        files = "kept.cfg replaced.cfg restored.cfg"
    fixture = base + r'''
        test -f ../../.guest-only && test ! -L ../../.guest-only || exit 80
        [[ "$key" =~ ^wool[0-9a-f]{12}$ && "$dir" == "/tmp/$key" ]] || exit 81
        test -d "$dir" && test ! -L "$dir" || exit 82
        cd "$dir"
    ''' + ('test -f "$key"\n' if catalog else 'test -f "$tag"\n')
    server = subprocess.Popen([*ui.remote, fixture + r'''
        umask 077
        exec /usr/bin/perl -MIO::Socket::INET -MIO::Select -MFcntl=:DEFAULT -e '
            use strict;
            alarm 300;
            my %data;
            for my $name (@ARGV) {
                sysopen(my $file, $name, O_RDONLY | O_NOFOLLOW) or die;
                my @st = stat($file);
                die unless -f _ && $st[3] == 1 && $st[7] > 0 && $st[7] < 1048576;
                local $/;
                $data{"/$name"} = <$file>;
                close $file;
            }
            my $s = IO::Socket::INET->new(LocalAddr=>"127.0.0.1", LocalPort=>0, Listen=>8) or die;
            my $ready = IO::Select->new($s);
            sysopen(my $f, "listener.tmp", O_CREAT | O_EXCL | O_WRONLY, 0600) or die;
            print $f $s->sockport;
            close $f or die;
            rename "listener.tmp", "listener.port" or die;
            sysopen(my $hits, "requests", O_CREAT | O_EXCL | O_WRONLY, 0600) or die;
            $hits->autoflush(1);
            $SIG{PIPE} = "IGNORE";
            while (!-e "listener.stop") {
                next unless $ready->can_read(.25);
                my $c = $s->accept or next;
                my $request = <$c> // "";
                my ($path) = ($request =~ m{^GET (/[^ ]+) HTTP/1[.][01]\r?\n$});
                while (<$c>) { last if /^\r?\n$/; }
                my $ok = defined $path && exists $data{$path};
                my $body = $ok ? $data{$path} : "";
                my $status = $ok ? "200 OK" : "404 Not Found";
                print $hits ($ok ? $path : "unknown"), "\n";
                print $c "HTTP/1.1 $status\r\nContent-Length: ", length($body), "\r\nConnection: close\r\n\r\n", $body;
                close $c;
            }
        ' ''' + files], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    try:
        port = ui.shell(fixture + r'''
            for attempt in {1..60}; do
                if [[ -s listener.port && ! -L listener.port ]]; then cat listener.port; exit 0; fi
                sleep .1
            done
            exit 83
        ''')
        if not port.isascii() or not port.isdecimal() or not 1024 <= int(port) <= 65535:
            raise AssertionError("The guest fixture did not open a valid local port")
        yield port
    finally:
        try:
            ui.shell(fixture + 'set -C; : > listener.stop')
            if server.wait(timeout=8) != 0:
                raise AssertionError("The synthetic pack listener exited unexpectedly")
        finally:
            if server.poll() is None:
                server.terminate()
                server.wait(timeout=8)
