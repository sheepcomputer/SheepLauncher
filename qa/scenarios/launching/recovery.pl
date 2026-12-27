#!/usr/bin/perl
# SPDX-License-Identifier: GPL-3.0-only
# Run only in Tart. Forward newline-delimited RPC in memory, substituting
# an empty account listing or a failed launch for the tagged instance. Never log messages.
use strict;
use IO::Select;
use IO::Socket::UNIX;
use JSON::PP;

umask 0077;
my ($socket, $front, $data, $root) = @ARGV;
my $runtime = "$ENV{HOME}/SheepQA/runtime";
my $tag = $ENV{QA_TAG};
my $action = $ENV{QA_RECOVERY};
die unless $socket eq '--socket' && $data eq '--data' && $root eq "$ENV{HOME}/SheepQA/sheep"
    && $action =~ /^(empty|signIn|reauthenticate|refresh|profile)$/ && $tag =~ /^copy-check-[a-f0-9]{32}$/
    && -f "$root/instances/WoolSource/$tag" && -f "$runtime/../.guest-only";
my $back = "$front.backend";
my $pid = fork();
die unless defined $pid;
if (!$pid) {
    # The system interpreter may strip the library path on entry.
    $ENV{DYLD_FRAMEWORK_PATH} = $ENV{DYLD_LIBRARY_PATH} = "$runtime/lib";
    exec "$runtime/SheepLauncher.app/Contents/MacOS/sheep-backend", $socket, $back, $data, $root;
    die;
}
my $backend;
for (1..320) {
    $backend = IO::Socket::UNIX->new(Peer => $back);
    last if $backend;
    select undef, undef, undef, .025;
}
die unless $backend;
my $listener = IO::Socket::UNIX->new(Local => $front, Listen => 1) or die;
my $client = $listener->accept() or die;
close $listener;
my $readers = IO::Select->new($client, $backend);
my %pending;
my ($expected, $login, $cancel, $pending_login);
my $attempt = 0;

sub simulated_accounts {
    my ($request, $state) = @_;
    print $client encode_json({jsonrpc => '2.0', id => $request->{id}, result => {
        configured => JSON::PP::true, accounts => [], activeId => '', login => $state
    }}), "\n";
}

# No account request in the manual-refresh fixture reaches a real profile.
# Return errors just as the backend does, then serve the resulting list snapshot.
my $secondary = { id => 'qa-secondary', name => 'WoolSecondary', ownsMinecraft => JSON::PP::true,
                  status => 'Signed In' };
my $snapshot = { configured => JSON::PP::true, activeId => 'qa-default', accounts => [
    { id => 'qa-default', name => 'WoolDefault', ownsMinecraft => JSON::PP::true, status => 'Signed In' },
    $secondary
] };
my @outcomes = ('pending', 'Offline', 'Timed Out', 'Refresh Failed', 'Signed In', 'Expired');
my ($held, %seen);
sub account_reply {
    my ($request, $error) = @_;
    my $reply = {jsonrpc => '2.0', id => $request->{id}};
    if ($error) {
        $reply->{error} = {code => -32000, message => $error};
    } else {
        $reply->{result} = $snapshot;
    }
    print $client encode_json($reply), "\n";
}

# Keep every account request local to the synthetic profile setup session.
my $available;
sub profile_setup {
    my ($request) = @_;
    my ($method, $params) = @$request{qw(method params)};
    if ($method eq 'accounts.list') {
        if ($snapshot->{activeId} eq 'qa-new') {
            account_reply($request);
        } else {
            simulated_accounts($request, $pending_login);
        }
        return;
    }
    if ($method eq 'accounts.login') {
        die if $pending_login || defined $params->{accountId} || $params->{flow} ne 'device';
        $login = $params->{loginId};
        die unless length $login && !$seen{$login}++;
        $pending_login = {id => $login, state => 'profile', status => 'Choose Minecraft name'};
        simulated_accounts($request, $pending_login);
        return;
    }
    die unless $pending_login && $params->{loginId} eq $login;
    if ($method eq 'accounts.cancel') {
        undef $pending_login;
        undef $available;
        simulated_accounts($request, undef);
        mkdir "$root/instances/WoolSource/profile-cancelled-$tag" or die;
    } elsif ($method eq 'accounts.profile.check') {
        my %checks = (WoolTaken => 'DUPLICATE', WoolDenied => 'NOT_ALLOWED', WoolNew => 'AVAILABLE');
        my $status = $checks{$params->{name}} or die;
        $available = $status eq 'AVAILABLE' ? $params->{name} : undef;
        print $client encode_json({jsonrpc => '2.0', id => $request->{id}, result => {status => $status}}), "\n";
    } elsif ($method eq 'accounts.profile.create') {
        die unless $available && $params->{name} eq $available && -d "$root/instances/WoolSource/profile-cancelled-$tag";
        undef $pending_login;
        $snapshot->{accounts} = [{id => 'qa-new', name => $available, ownsMinecraft => JSON::PP::true, status => 'Signed In'}];
        $snapshot->{activeId} = 'qa-new';
        $snapshot->{login} = {id => $login, state => 'success', status => 'Signed in'};
        mkdir "$root/instances/WoolSource/profile-created-$tag" or die;
        account_reply($request);
    } else {
        die;
    }
}

sub manual_refresh {
    my ($request) = @_;
    my ($method, $params) = @$request{qw(method params)};
    if ($method eq 'accounts.list') {
        account_reply($request);
        return;
    }
    if ($method eq 'accounts.cancel') {
        die unless $attempt == 2 && $snapshot->{login}{state} eq 'pending'
            && $params->{loginId} eq $snapshot->{login}{id};
        delete $snapshot->{login};
        account_reply($request);
        return;
    }
    die unless $params->{accountId} eq $secondary->{id};
    if ($method eq 'accounts.refresh') {
        die if $held || !@outcomes || !length($params->{refreshId}) || $seen{$params->{refreshId}}++;
        my $outcome = shift @outcomes;
        if ($outcome eq 'pending') {
            $held = $request;
            return;
        }
        $secondary->{status} = $outcome;
        account_reply($request, $outcome eq 'Signed In' ? undef : 'Synthetic refresh failure');
    } elsif ($method eq 'accounts.cancelRefresh') {
        die unless $held && $params->{refreshId} eq $held->{params}{refreshId};
        account_reply($held, 'Account refresh cancelled.');
        undef $held;
        account_reply($request);
    } elsif ($method eq 'accounts.login') {
        my $id = $params->{loginId};
        die if @outcomes || !length($id) || $seen{$id}++ || $params->{flow} ne 'device';
        if (++$attempt == 1) {
            $snapshot->{login} = {id => $id, state => 'failed', status => 'Synthetic sign-in failure'};
        } elsif ($attempt == 2) {
            $snapshot->{login} = {id => $id, state => 'pending', status => 'Synthetic challenge',
                                  url => 'https://www.microsoft.com/link', userCode => 'QA-ONLY', expiresIn => 180};
        } else {
            die if $attempt != 3 || exists $snapshot->{login};
            $secondary->{status} = 'Signed In';
            $snapshot->{login} = {id => $id, state => 'success', status => 'Signed in'};
            mkdir "$root/instances/WoolSource/recovered-$tag" or die;
        }
        account_reply($request);
    } else {
        die;
    }
}

while (1) {
    for my $from ($readers->can_read()) {
        exit unless sysread($from, my $bytes, 65536);
        $pending{$from} .= $bytes;
        while ($pending{$from} =~ s/^([^\n]*\n)//) {
            my $line = $1;
            if ($from == $backend) {
                if (defined $cancel) {
                    my $reply = decode_json($line);
                    if (defined $reply->{id} && $reply->{id} eq $cancel) {
                        my $state = $reply->{result}{login};
                        die unless $state && $state->{id} eq $login && $state->{state} eq 'failed'
                            && $state->{status} eq 'Microsoft sign-in was cancelled.';
                        # A single empty fixture marker proves that the matching
                        # login was cancelled. No account or login ID is stored.
                        mkdir "$root/instances/WoolSource/cancelled-$tag" or die;
                        undef $cancel;
                    }
                }
                print $client $line;
                next;
            }
            my $request = decode_json($line);
            if ($action eq 'profile') {
                die if $request->{method} eq 'launch.start';
                if ($request->{method} =~ /^accounts\./) {
                    profile_setup($request);
                    next;
                }
            }
            if ($action eq 'refresh') {
                die if $request->{method} eq 'launch.start';
                if ($request->{method} =~ /^accounts\./) {
                    manual_refresh($request);
                    next;
                }
            }
            if ($request->{method} eq 'accounts.list' &&
                (($action eq 'empty' && !$attempt) || $pending_login)) {
                simulated_accounts($request, $pending_login);
                next;
            }
            if ($request->{method} eq 'accounts.login') {
                die if $pending_login || $request->{params}{loginId} eq $login;
                ++$attempt;
                my $target = $request->{params}{accountId};
                if ($action eq 'reauthenticate') {
                    die unless defined $expected && $target eq $expected;
                } else {
                    die if defined $target;
                }
                $login = $request->{params}{loginId};
                if ($action eq 'reauthenticate' && $attempt <= 3) {
                    # Switch through a synthetic browser flow without a URL.
                    # Only the final device challenge may reach Sheep.
                    die unless $request->{params}{flow} eq ($attempt == 3 ? 'browser' : 'device');
                    if ($attempt == 1) {
                        simulated_accounts($request, {id => $login, state => 'failed', status => 'Synthetic failure'});
                    } elsif ($attempt == 3) {
                        $pending_login = {id => $login, state => 'pending', status => 'Synthetic browser challenge'};
                        simulated_accounts($request, $pending_login);
                    } else {
                        $pending_login = {id => $login, state => 'pending', status => 'Synthetic challenge',
                            url => 'https://www.microsoft.com/link', userCode => 'QA-ONLY', expiresIn => 180};
                        simulated_accounts($request, $pending_login);
                    }
                    next;
                }
                die unless $request->{params}{flow} eq 'device';
            } elsif ($request->{method} eq 'accounts.cancel') {
                die unless defined $login && $login eq $request->{params}{loginId};
                if ($pending_login) {
                    undef $pending_login;
                    simulated_accounts($request, {id => $login, state => 'failed', status => 'Synthetic cancellation'});
                    next;
                }
                $cancel = $request->{id};
            }
            if ($request->{method} ne 'launch.start') {
                print $backend $line;
                next;
            }
            my $p = $request->{params};
            die if $action eq 'empty';
            die unless $p->{instanceId} eq 'WoolSource' && -f "$root/instances/WoolSource/$tag";
            my $recovery = {action => $action};
            if ($action eq 'reauthenticate') {
                die unless length $p->{accountId};
                $recovery->{accountId} = $expected = $p->{accountId};
            }
            my $id = $p->{launchId};
            print $client encode_json({jsonrpc => '2.0', id => $request->{id}, result => {launchId => $id}}), "\n";
            print $client encode_json({jsonrpc => '2.0', method => 'launch.event', params => {
                launchId => $id, type => 'exited', exitCode => 1,
                error => 'Synthetic launch account failure', accountRecovery => $recovery
            }}), "\n";
        }
    }
}
