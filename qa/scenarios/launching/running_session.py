# SPDX-License-Identifier: GPL-3.0-only
"""Check launch eligibility, library activity and one client per instance."""

from ax import AXError

from . import expect_quiet_abort
from .stop import preserve_workspace
from ..accounts.instance_profile import select_instance
from ..instance_management.restore_selection import selected
from ..instance_settings.window_layout_guards import launch, quit_game
from ..launcher_settings.service_settings import isolated_settings, seed
from ..modpacks import archives
from ..modpacks.import_launch import request_client_quit
from ..workspace import single_instance


def button(ax, identifier, name):
    action = ax.get_by_id(identifier, name=name).wait_until_actionable(30)
    if not {"AXButton", "id", "AXPress"}.issubset(action.inspect()):
        raise AssertionError("Missing actionable sidebar button for " + name)
    return action


def check_lock_refresh(ui, ax, base):
    from ..instance_management.copy import destination
    from ..instance_management.library import add_external, remove_external

    name = destination(base)
    root = base + f"target={name}\n"
    card = ax.get_by_id("instance/" + name, name=name)
    card.expect_absent()
    archives.check(ui, root + r"""
        test -f "WoolSource/$tag" && test ! -L "WoolSource/$tag" && test ! -L WoolSource && test ! -L WoolSource/instance.cfg || exit 1
        mkdir WoolSource/lock-check
        cp WoolSource/instance.cfg WoolSource/lock-check/before
        nohup /usr/bin/perl -MFcntl=:flock,O_RDONLY -e '
            use strict;
            alarm 60;
            sysopen(my $folder, "WoolSource", O_RDONLY) or die;
            flock($folder, LOCK_EX | LOCK_NB) or die;
            chdir "WoolSource/lock-check" or die;
            mkdir "held" or die;
            until (-d "release") { select undef, undef, undef, .05 }
            close $folder or die;
            mkdir "released" or die;
        ' </dev/null >/dev/null 2>&1 &
        for attempt in {1..100}; do
            if test -d WoolSource/lock-check/held; then exit 0; fi
            sleep .05
        done
        exit 73
    """, "Could not hold the disposable instance directory")
    try:
        print("Checking external library addition under lock", flush=True)
        add_external(ui, root)
        card.wait_until_visible(15)
        print("Checking selection and disabled Launch under lock", flush=True)
        selected(ax, "WoolSource", "WoolSource")
        launch = ax.get_by_id("sidebar-launch", name="Launch")
        launch.wait_until_visible().expect_disabled()
        if not {"AXButton", "id"}.issubset(launch.inspect()):
            raise AssertionError("A locked instance lost the identified Launch button")
        ax.get_by_id("sidebar-stop").expect_absent()
    finally:
        archives.check(ui, root + r"""
            mkdir WoolSource/lock-check/release
            for attempt in {1..100}; do
                if test -d WoolSource/lock-check/released; then exit 0; fi
                sleep .05
            done
            exit 74
        """, "Could not release the disposable instance directory")
    print("Checking Launch after lock release and library removal", flush=True)
    remove_external(ui, root)
    card.expect_absent(15)
    selected(ax, "WoolSource", "WoolSource")
    button(ax, "sidebar-launch", "Launch")
    expect_quiet_abort(ax)
    archives.check(ui, root + r"""
        cmp -s WoolSource/instance.cfg WoolSource/lock-check/before
        test ! -e WoolSource/.minecraft/logs/latest.log
    """, "The external lock or rescan changed the selection's launch settings")
    print("The active library disabled Launch for a locked instance and restored it on release.", flush=True)


def availability(ui, app):
    from .environments import library_groups

    with (archives.single_pane(ui, app), preserve_workspace(ui, app, playable=False) as base,
          library_groups(ui, app, base)):
        with isolated_settings(ui, app, ("InstanceDir", "AdditionalInstanceDirs")) as settings:
            archives.check(ui, base + r'''
                test -f "WoolSource/$tag" && test ! -L "WoolSource/$tag" && test ! -L WoolSource/instance.cfg || exit 1
                mkdir WoolSource/empty
                mv WoolSource/instance.cfg WoolSource/unlisted
            ''', "Could not isolate an empty library")
            seed(ui, settings, "InstanceDir=instances/WoolSource/empty\n")
            print("Checking Launch with an empty library", flush=True)
            ui.launch(app)
            ax = ui.ax(app)
            ax.get_by_id("pane/0/library", name="Installed instances").wait_until_visible(45)
            ax.get_by_id("instance-sidebar", name="Instance Sidebar").wait_until_visible()
            print("Checking the visible empty sidebar message", flush=True)
            ui.wait("No instance selected", sidebar=True)
            print("Checking for absent launch and stop controls", flush=True)
            for identifier in ("instance/Seed", "instance/WoolSource", "sidebar-launch", "sidebar-stop"):
                ax.get_by_id(identifier).expect_absent()
            expect_quiet_abort(ax)
            ui.stop(app, menu=False)
        archives.check(ui, base + r'''
            test -f "WoolSource/$tag" && test ! -L "WoolSource/$tag" && test ! -e WoolSource/instance.cfg || exit 1
            mv WoolSource/unlisted WoolSource/instance.cfg
        ''', "Could not restore the synthetic instance")
        print("Checking Launch for the eligible selection", flush=True)
        ax = select_instance(ui, app)
        button(ax, "sidebar-launch", "Launch")
        ax.get_by_id("sidebar-stop").expect_absent()
        check_lock_refresh(ui, ax, base)
        ui.stop(app, menu=False)
        archives.check(ui, base + 'test ! -e WoolSource/.minecraft/logs/latest.log',
                       "Selecting the instance started Minecraft")


def running_tile(ui, ax):
    try:
        ax.get_by_id("instance/WoolSource", name="Running").wait_until_visible(4)
    except AXError as exc:
        if exc.reason != "missing":
            raise
        print("AXHelp unavailable on the tile, checking the visible Running label", flush=True)
        ui.wait("Running", exact=True)


def same_game(ui, base):
    single_instance.same_process(ui, base)
    archives.check(ui, base + r'''
        test "$(grep -c 'Setting user: ' "$log")" -eq 1
        /usr/sbin/lsof -a -c java -t "$log" | sort -u | cmp -s - "$owner"
        /usr/sbin/lsof -a -c java -d cwd -t WoolSource/.minecraft | sort -u | cmp -s - "$owner"
        test -z "$(find WoolSource/.minecraft/logs -name '*.log.gz' -print -quit)"
    ''', "A second process or a different game log appeared for the same instance")


def exercise(ui, app):
    with archives.single_pane(ui, app), single_instance.launch_fixture(ui, app) as (base, ax):
        base += 'owner="WoolSource/owner-$tag"\n'
        button(ax, "sidebar-launch", "Launch")
        launch(ui, ax, base)
        try:
            archives.check(ui, base + r'''
                set -C
                /usr/sbin/lsof -a -c java -t "$log" | sort -u > "$owner"
                test "$(wc -l < "$owner")" -eq 1
            ''', "Expected a single owner of the synthetic game log")
            ax.get_by_id("new-tab", name="New Tab").click()
            selected(ax, "Seed", "WoolTest", click=True)
            button(ax, "sidebar-launch", "Launch")
            ax.get_by_id("sidebar-stop").expect_absent()
            running_tile(ui, ax)
            same_game(ui, base)
            selected(ax, "WoolSource", "WoolSource", click=True)
            button(ax, "sidebar-stop", "Stop Game")
            button(ax, "sidebar-launch", "Show Game").click()
            ui.wait("Quit Game")
            same_game(ui, base)
            print("The active profile and the original game survived library navigation", flush=True)
            ax.get_by_id("new-tab", name="New Tab").click()
            selected(ax, "WoolSource", "WoolSource", click=True)
            button(ax, "sidebar-launch", "Show Game")
            single_instance.send(ui, base, "--launch WoolSource")
            ui.wait("Singleplayer")
            ui.wait("Quit Game")
            same_game(ui, base)
            expect_quiet_abort(ax)
        except Exception:
            request_client_quit(ui, base)
            raise
        quit_game(ui, base)
        selected(ax, "WoolSource", "WoolSource", click=True)
        button(ax, "sidebar-launch", "Launch")
        ax.get_by_id("sidebar-stop").expect_absent()
        ax.get_by_id("instance/WoolSource", name="Running").expect_absent()
        expect_quiet_abort(ax)
        single_instance.same_process(ui, base)
        ui.stop(app, menu=False)
        archives.check(ui, base + r'''
            grep -q 'Stopping!' "$log"
            test "$(grep -c 'Setting user: ' "$log")" -eq 1
            ! kill -0 "$(cat "$owner")" 2>/dev/null || exit 1
            ! /usr/sbin/lsof -t "$log" >/dev/null 2>&1 || exit 1
            ! grep -Eq '^(InstanceAccountId|JoinWorldOnLaunch|JoinServerOnLaunchAddress)=.' "$cfg"
        ''', "The client did not exit cleanly or changed launch preferences")
