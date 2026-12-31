# SPDX-License-Identifier: GPL-3.0-only
"""Inspect real library transfers on a signed-in instance using gated loopback responses."""

from . import expect_console_diagnostic, expect_quiet_abort
from ..accounts.instance_profile import select_instance
from ..instance_management import shortcut_game as game
from ..instance_settings.window_layout_guards import fixture_paths, quit_game, wait_game
from ..instance_settings.window_size import guest_check
from ..launcher_settings.service_settings import isolated_settings, seed
from .stop import preserve_workspace


MOCK = r"""
use strict;
use warnings;
use IO::Select;
use IO::Socket::INET;

my $server = IO::Socket::INET->new(LocalAddr => "127.0.0.1", LocalPort => 0,
                                   Proto => "tcp", Listen => 8) or die;
open my $port, ">", "port" or die;
print {$port} $server->sockport;
close $port;
open my $jar, "<:raw", "artifact.jar" or die;
my $bytes = do { local $/; <$jar> };
close $jar;

sub mark {
    my ($name) = @_;
    open my $marker, ">", $name or die;
    close $marker or die;
}

# A timed-out reader may have already retried. Discard only its socket.
$SIG{PIPE} = "IGNORE";
alarm 600;
my $listener = IO::Select->new($server);
my @held;
while (1) {
    if ($listener->can_read(0.1)) {
        my $client = $server->accept() or next;
        # An idle preconnected socket must not stall the held responses.
        unless (IO::Select->new($client)->can_read(1)) {
            close $client;
            next;
        }
        $client->autoflush(1);
        my $request = <$client> // "";
        while (my $header = <$client>) {
            last if $header eq "\r\n";
        }
        if ($request =~ m{^GET /wool-alpha\.jar\?qa=discard-this-long-synthetic-query-before-the-request-label-is-shortened HTTP/}) {
            print {$client} "HTTP/1.1 200 OK\r\nContent-Length: ", length($bytes),
                            "\r\nConnection: close\r\n\r\n", substr($bytes, 0, 16384) or next;
            # Cross the network progress reporting interval before holding the body.
            select undef, undef, undef, 0.35;
            print {$client} substr($bytes, 16384, 16384) or next;
            push @held, [$client, "alpha", 32768];
            mark("alpha-started");
        } elsif ($request =~ m{^GET /wool-beta\.jar HTTP/}) {
            push @held, [$client, "beta", 0];
            mark("beta-started");
        } else {
            print {$client} "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
            close $client;
        }
    }
    my @waiting;
    for my $transfer (@held) {
        my ($client, $name, $sent) = @$transfer;
        if (-f "finish-$name") {
            if ($name eq "beta") {
                if (-f "fail-beta") {
                    print {$client} "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n" or next;
                    close $client or next;
                    mark("beta-failed");
                    next;
                }
                # Close-delimited body has no Content-Length.
                print {$client} "HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n" or next;
            }
            print {$client} substr($bytes, $sent) or next;
            close $client or next;
            mark("$name-finished");
            next;
        }
        if ($name eq "alpha" && $sent == 32768 && -f "advance-alpha") {
            print {$client} substr($bytes, $sent, 32768) or next;
            $transfer->[2] += 32768;
            mark("alpha-advanced");
        }
        push @waiting, $transfer;
    }
    @held = @waiting;
}
"""


def prepare(ui, base):
    size = guest_check(ui, base + f'''
        cd WoolSource
        mkdir mock patches
        cd mock
        dd if=/dev/zero of=marker bs=1024 count=128 2>/dev/null
        /usr/bin/zip -q -0 artifact.jar marker
        cat > "$tag.pl" <<'MOCK'
{MOCK}
MOCK
        nohup /usr/bin/perl "$PWD/$tag.pl" </dev/null >/dev/null 2>&1 &
        echo "$!" > pid
        for attempt in {{1..30}}; do
            if test -s port; then break; fi
            sleep 0.1
        done
        port=$(cat port)
        [[ "$port" =~ ^[0-9]+$ ]] && test "$port" -gt 1024 && test "$port" -lt 65536 || exit 70
        size=$(stat -f '%z' artifact.jar)
        sha=$(shasum artifact.jar | cut -d' ' -f1)
        cat > ../mmc-pack.json <<JSON
{{"formatVersion":1,"components":[{{"uid":"net.minecraft","version":"1.20.1","important":true}},
{{"uid":"qa.sheep.progress","version":"1.0","cachedName":"Launch Progress Fixture"}}]}}
JSON
        cat > ../patches/qa.sheep.progress.json <<JSON
{{"formatVersion":1,"uid":"qa.sheep.progress","name":"Launch Progress Fixture","version":"1.0","+libraries":[
{{"name":"qa.sheep.progress.$tag:alpha:1.0","downloads":{{"artifact":{{
"url":"http://127.0.0.1:$port/wool-alpha.jar?qa=discard-this-long-synthetic-query-before-the-request-label-is-shortened","size":$size,"sha1":"$sha"}}}}}},
{{"name":"qa.sheep.progress.$tag:beta:1.0","downloads":{{"artifact":{{
"url":"http://127.0.0.1:$port/wool-beta.jar","size":$size,"sha1":"$sha"}}}}}}]}}
JSON
        echo "$size"
    ''', "Could not prepare the tagged library download fixture.")
    if not size.isascii() or not size.isdigit():
        raise AssertionError("The synthetic library size was unavailable.")
    return int(size)


def verify_cache(ui, base, *, alpha, beta):
    commands = []
    for name, saved in (("alpha", alpha), ("beta", beta)):
        file = f'$cache/{name}/1.0/{name}-1.0.jar'
        commands.append(f'test ! -L "{file}"')
        if saved:
            commands.append(f'cmp -s WoolSource/mock/artifact.jar "{file}"')
        else:
            commands.append(f'test ! -e "{file}"')
    guest_check(ui, base + "\n" + "\n".join(commands),
                "The tagged launch cache did not match the expected download outcomes.")


def exercise(ui, app, mode):
    # Leave time for the serial AX probes while both sockets are deliberately idle.
    with (preserve_workspace(ui, app) as root,
          isolated_settings(ui, app, ("RequestTimeout", "NumberOfConcurrentDownloads")) as settings):
        seed(ui, settings, "RequestTimeout=90\nNumberOfConcurrentDownloads=2\n")
        base = fixture_paths(root) + r'''
            cache="../libraries/qa/sheep/progress/$tag"
            test ! -L "$cache"
        '''
        try:
            size = prepare(ui, base)
            guest_check(ui, base + r'''
                printf 'OverrideConsole=true\nShowConsole=false\nShowConsoleOnError=false\n' >> "$cfg"
                printf 'OverrideMiscellaneous=true\nCloseAfterLaunch=false\nQuitAfterGameStop=false\n' >> "$cfg"
            ''', "Could not set the tagged launch presentation.")
            if mode == "failure":
                guest_check(ui, base + "touch WoolSource/mock/fail-beta", "Could not select the fixture download failure.")
            ax = select_instance(ui, app)
            group = ax.get_by_role("AXGroup", name="Launch progress")
            active = ax.get_by_role("AXGroup", name="Active launch tasks")
            role = "AXProgressIndicator"
            aggregate = ax.get_by_role(role, name="Downloading required library files...")
            alpha = ax.get_by_role(role, name="Requesting wool-alpha.jar")
            beta = ax.get_by_role(role, name="Requesting wool-beta.jar")
            game.mark_launch(ui, base)
            ax.get_by_id("sidebar-launch").click()
            # The loopback service holds both transfers until the test releases them.
            print("Waiting for the first named download", flush=True)
            game.wait_for(ui, base + "log=WoolSource/mock/alpha-started\n", "true",
                          "The launch never reached the gated download", 600, starting=True)
            alpha.wait_until_visible(30)
            print("First download appeared, checking the 32 KiB byte count", flush=True)
            ax.get_by_role(role, name=f"32768 / {size}").wait_until_visible()
            if alpha.inspect() != ["other", "id"]:
                raise AssertionError("Expected an identified, read-only progress indicator.")
            print("Byte count verified, checking the second download", flush=True)
            beta.wait_until_visible()
            game.wait_for(ui, base + "log=WoolSource/mock/beta-started\n", "true",
                          "The server did not receive the second download", 20)
            print("Sheep exposed aggregate, byte-counted and indeterminate task progress.", flush=True)

            if mode == "close_pane":
                # Both transfers remain gated so the pending launch cannot
                # turn into a running game while the confirmation is open.
                ui.command_key("w")
                cancel = ax.get_by_role("AXButton", name="Cancel").wait_until_actionable()
                ax.get_by_role("AXButton", name="Close Pane").wait_until_actionable()
                cancel.click()
                alpha.wait_until_visible()
                beta.wait_until_visible()
                ui.command_key("w")
                ax.get_by_role("AXButton", name="Cancel").wait_until_actionable()
                ax.get_by_role("AXButton", name="Close Pane").click()
                ax.get_by_id("instance/WoolSource").wait_until_actionable(45).click()
                ax.get_by_id("sidebar-launch", name="Launch").wait_until_actionable(45)
                expect_quiet_abort(ax)
            elif mode == "cancel":
                cancel = ax.get_by_id("cancel-launch", name="Cancel Launch")
                if not {"AXButton", "id", "AXPress"}.issubset(cancel.inspect()):
                    raise AssertionError("Expected an identified Cancel Launch action.")
                cancel.click()
                ax.get_by_id("sidebar-launch", name="Launch").wait_until_actionable(45)
                expect_quiet_abort(ax)
            else:
                guest_check(ui, base + "touch WoolSource/mock/advance-alpha", "Could not advance the fixture download.")
                game.wait_for(ui, base + "log=WoolSource/mock/alpha-advanced\n", "true",
                              "The server did not advance the first download", 20)
                print("Checking the 64 KiB byte count", flush=True)
                ax.get_by_role(role, name=f"65536 / {size}").wait_until_visible(20)
                guest_check(ui, base + "touch WoolSource/mock/finish-alpha", "Could not finish the first fixture download.")
                game.wait_for(ui, base + "log=WoolSource/mock/alpha-finished\n", "true",
                              "The server did not complete the first download", 20)
                print("Checking removal of the completed transfer", flush=True)
                alpha.expect_absent(30)
                print("Checking the remaining transfer", flush=True)
                beta.wait_until_visible()
                print("Checking the progress group", flush=True)
                group.wait_until_visible()
                print("Checking the active task group", flush=True)
                active.wait_until_visible()
                # At least alpha is complete. The numeric AX value must be nonzero.
                print("Checking aggregate completion after the first download", flush=True)
                aggregate.run("checked")
                ax.get_by_role(role, name="In progress").wait_until_visible()
                guest_check(ui, base + "touch WoolSource/mock/finish-beta", "Could not finish the second fixture download.")
                outcome = "finished" if mode == "success" else "failed"
                game.wait_for(ui, base + f"log=WoolSource/mock/beta-{outcome}\n", "true",
                              "The server did not send the second response", 20)
                if mode == "success":
                    print("Checking both completed library files", flush=True)
                    ax.get_by_id("launch-download-failure-dialog").expect_absent(0)
                    game.wait_for(ui, base + 'log="$cache/beta/1.0/beta-1.0.jar"\n', "true",
                                  "The second library file was not published", 30, starting=True)
                    verify_cache(ui, base, alpha=True, beta=True)
                    print("Both library files matched before the game startup check", flush=True)
                    wait_game(ui, base)
                    try:
                        group.expect_absent()
                    finally:
                        quit_game(ui, base)
                else:
                    dialog = ax.get_by_id("launch-download-failure-dialog", name="Network Error")
                    dialog.wait_until_visible(60)
                    port = ui.shell(base + "cat WoolSource/mock/port")
                    ax.get_by_id("launch-download-url-0", name=f"http://127.0.0.1:{port}/wool-beta.jar").wait_until_visible()
                    ax.get_by_id("launch-download-reason-0").wait_until_visible()
                    ax.get_by_id("launch-download-failure-close", name="Abort").click()
                    dialog.expect_absent()
            group.expect_absent()
            ax.get_by_id("cancel-launch").expect_absent()
            if mode != "success":
                guest_check(ui, base + 'test ! -e "$log"',
                            "A failed or cancelled preparation started the game.")
            if mode in ("cancel", "close_pane"):
                expect_console_diagnostic(ax, "Aborted")
            elif mode != "success":
                expect_console_diagnostic(ax, "Minecraft could not download all required files.")
            ui.stop(app, menu=False)
            verify_cache(ui, base, alpha=mode not in ("cancel", "close_pane"), beta=mode == "success")
        finally:
            if ui.process and ui.process.poll() is None:
                ui.stop(app, menu=False)
            guest_check(ui, base + r'''
                if test -f WoolSource/mock/pid; then
                    pid=$(cat WoolSource/mock/pid)
                    [[ "$pid" =~ ^[1-9][0-9]*$ ]] || exit 70
                    if /bin/ps -p "$pid" -o command= | grep -Fq "/$tag.pl"; then
                        kill "$pid"
                    fi
                fi
                if test -d "$cache"; then rm -rf -- "$cache"; fi
            ''', "Could not clean the tagged loopback service and library artifacts.")


def completion(ui, app):
    # The progress and subtask rows refer to the same observed transfer.
    if not hasattr(ui, "launch_progress_result"):
        try:
            exercise(ui, app, "success")
        except (RuntimeError, AssertionError, TimeoutError) as error:
            ui.launch_progress_result = error
            raise
        ui.launch_progress_result = True
    elif ui.launch_progress_result is not True:
        raise ui.launch_progress_result
