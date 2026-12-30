# SPDX-License-Identifier: GPL-3.0-only
"""Local archives in the enrolled Sheep guest, with synthetic data only."""
from contextlib import contextmanager
from pathlib import PurePosixPath
import subprocess
import time
import traceback
import uuid
import zipfile

from ax import AXError
from ..engine import held_engine
from ..fixture_files import CHECKED_FILES, WAIT_FOR_EXIT, cleanup_guard, preserve_workspace as preserve_import_settings
from ..instance_management.copy import fixture
from ..instance_management.creation_flow import identified
from ..workspace import open_creation
from ..zip_fixtures import encoded_zip


DOWNLOAD_ERROR = "Download failed. Use a direct HTTPS link without redirects (up to 2 GiB)."


def check(ui, script, failure):
    try:
        ui.shell(script)
    except subprocess.CalledProcessError as error:
        raise AssertionError(f"{failure} (guest status {error.returncode})") from None


@contextmanager
def single_pane(ui, app):
    # A restored split uses pane-specific tile IDs. Isolate the test session
    # across restarts and restore the original guest workspace on exit.
    base = f"guard=../WoolPane{uuid.uuid4().hex[:12]}\n" + r"""
        set -euo pipefail
        umask 077
        cd "$HOME/SheepQA/sheep"
        test -f ../.guest-only && test ! -L ../.guest-only && test ! -L ../sheep && test ! -L "$HOME/SheepQA" || exit 69
        session=workspace-session-v1.json
        paths=("$session")
        backups=("$guard/session")
    """ + WAIT_FOR_EXIT + CHECKED_FILES
    with cleanup_guard(ui):
        check(ui, base + r"""
            original=$(destination_state "$session")
            reserve_backup
            sync
            check_backup
            test "$original" = "$(destination_state "$session")"
            if [[ "$original" != absent ]]; then unlink "$session"; fi
        """, "Could not isolate the original workspace")
    try:
        yield
    except Exception as error:
        # A second cleanup failure must not obscure the original test location.
        sites = [(frame.f_code.co_name, number) for frame, number in traceback.walk_tb(error.__traceback__)]
        print("Isolated workspace check interrupted", type(error).__name__, sites[-4:], flush=True)
        raise
    finally:
        with cleanup_guard(ui):
            try:
                if ui.process and ui.process.poll() is None:
                    ui.stop(app, menu=False, timeout=32)
            finally:
                # Restore even after a nonzero exit, but never race a running launcher.
                check(ui, base + r"""
                    check_backup
                    restore_files
                    sync
                    rm -rf -- "$guard"
                    sync
                """, "Could not restore the original workspace")


@contextmanager
def sample(ui, app):
    with fixture(ui, app, "shortcut") as root:
        key = "wool" + uuid.uuid4().hex[:12]
        base = root + f"""
            key={key}
            dir=/tmp/$key
            file=$dir/$key.zip
            homezip="$HOME/WoolSource.zip"
            src=WoolSource/.minecraft
        """
        check(ui, base + r'''
            [[ ! -e "$key" && ! -L "$key" ]] || exit 70
            mkdir -m 700 "$dir"
            touch "$dir/$tag"
            printf 'uuid=0123456789abcdef0123456789abcdef\nOverrideJavaLocation=true\nJavaPath=synthetic-only\n' >> WoolSource/instance.cfg
            printf %s "$tag" > "$src/config/$key"
            mkdir "$src/logs" "$src/saves/Logs" "$src"/{asm,datapacks,fancymenu_data,resources,bin}
            for rel in asm/hammercore.xml datapacks/check fancymenu_data/check resources/check bin/modpack.jar bin/version.json; do
                printf %s "$tag" > "$src/$rel"
            done
            printf excluded > "$src/bin/unrelated.jar"
            printf excluded > "$src/bin/modpack.jar.bak"
            printf excluded > "$src/options.txt.bak"
            printf excluded > "$src/resources/.env"
            mkdir "$src/bin/other"
            printf excluded > "$src/bin/other/version.json"
            printf %s "$tag" > "$src/saves/Logs/check"
            printf private > "$src/logs/check"
            printf placeholder > "$dir/unsupported.txt"
            printf broken > "$dir/broken.zip"
            find . -mindepth 1 -maxdepth 1 -type d ! -name .tmp | sort > "$dir/before"
        ''', "Could not create the tagged archive sample")
        try:
            ui.launch(app)
            ax = ui.ax(app)
            ax.get_by_id("instance/WoolSource").click(50)
            ax.get_by_id("instance-sidebar", name="Selected instance: WoolSource").wait_until_visible()
            yield ax, base, key
        except AXError as error:
            source = next((frame for frame in reversed(traceback.extract_tb(error.__traceback__))
                           if "scenarios/modpacks/" in frame.filename), None)
            if source is not None:
                print(f"Archive AX failure at {PurePosixPath(source.filename).name}:{source.lineno}", flush=True)
            if ui.process and ui.process.poll() is None:
                for control in ("export-instance-dialog", "export-instance-error", "export-instance-status",
                                "launcher-error", "creation-error",
                                "creation-import-status", "creation-import-browse", "creation-dialog",
                                "pack-prompt", "pack-prompt-cancel", "pack-prompt-accept",
                                "pack-prompt-trust", "pack-prompt-create-separate",
                                "pack-prompt-update-0", "pane/0/library"):
                    try:
                        state = ax.get_by_id(control).inspect()
                    except AXError as error:
                        state = error.reason
                    print(f"Archive diagnostic {control}: {state}", flush=True)
                words = {word.strip().casefold() for word, _, _ in ui.words()}
                print("Native panel keywords:", sorted(words & {"save", "cancel", "replace", "go", "use .zip", "save as:", "where:"}), flush=True)
                print("Archive destination:", ui.shell(base + r'''
                    if [[ -s "$homezip" ]]; then echo home-default
                    elif [[ -s "$file" ]]; then echo present
                    elif [[ -s "$dir/WoolSource.zip" ]]; then echo default-name
                    elif [[ -s "$HOME/$key.zip" ]]; then echo default-folder
                    else echo missing; fi
                '''), flush=True)
            raise
        finally:
            if ui.process and ui.process.poll() is None:
                ui.key("esc")
                ui.stop(app, menu=False)
            check(ui, base + r'''
                [[ -d "$dir" && ! -L "$dir" && -f "$dir/$tag" && ! -L "$dir/$tag" ]] || exit 70
                if [[ -e "$key" || -L "$key" ]]; then
                    [[ -d "$key" && ! -L "$key" ]] || exit 70
                    [[ "$(cat "$key"/{.,}minecraft/config/"$key" 2>/dev/null || :)" == "$tag" ]] || exit 70
                    rm -rf -- "$key"
                fi
                rm -rf -- "$dir"
            ''', "Could not confirm ownership during archive cleanup")


def native(ui, path=None, *, confirm=True, chooser=None):
    # Use guest keyboard navigation only for the native file chooser.
    if chooser is None:
        time.sleep(1)
    else:
        chooser.wait_until_visible(20)
    if path is None:
        ui.key("esc")
        return
    ui.command_key("shift-g")
    time.sleep(.4)
    ui.command_key("a")
    ui.type(path)
    time.sleep(.8)
    ui.key("enter")
    time.sleep(.8)
    if confirm:
        if chooser is None:
            ui.key("enter")
        else:
            chooser.click(20)


def action(ax, key, label, role="AXButton"):
    element = ax.get_by_id(key, name=label).wait_until_visible()
    if not {role, "id", "AXPress"}.issubset(element.inspect()):
        raise AssertionError(f"Unexpected role or actions for {key}")
    return element


def unchanged(ui, base):
    check(ui, base + r'''
        find . -mindepth 1 -maxdepth 1 -type d ! -name .tmp | sort | cmp -s - "$dir/before"
        test "$(cat "$src/config/$key")" = "$tag"
    ''', "Unexpected instance or changed source after cancellation or failure")


def open_import(ax):
    form = open_creation(ax)
    identified(ax.get_by_id("creation-dialog"), "AXGroup")
    action(form, "creation-source/import", "Import").click()
    form.get_by_id("creation-source/import", name="Import, selected").wait_until_visible()
    source_field(form)
    form.get_by_id("creation-import-submit", name="Import Instance").expect_disabled()
    return form


def source_field(form):
    return identified(form.get_by_id("creation-import-source", name="Archive path or HTTPS link"), "AXTextField")


def set_source(form, source):
    field = source_field(form)
    field.run("fill", value=source)
    field.run("value", value="")


def name_field(form):
    return identified(form.get_by_id("creation-instance-name", name="Instance name"), "AXTextField")


def submit(form):
    return action(form, "creation-import-submit", "Import Instance")


def expect_submit_disabled(form):
    identified(form.get_by_id("creation-import-submit", name="Import Instance"), "AXButton").expect_disabled()


def cancel(ax, form):
    action(form, "creation-import-cancel", "Cancel").click()
    ax.get_by_id("creation-dialog").expect_absent(30)


def expect_error(form, message, *, input_error=False):
    key = "creation-import-error" if input_error else "creation-error"
    popup = form.within("creation-notification")
    identified(popup.get_by_id(key, name=message), "AXGroup", timeout=45)


def busy(ax, message):
    start = time.monotonic()
    ax.get_by_id("creation-dialog").expect_absent(30)
    pending = ax.get_by_id("pane/0/creating-instance").wait_until_visible(60).inspect()
    if not {"AXGroup", "id"}.issubset(pending) or "AXPress" in pending:
        raise AssertionError("Expected a non-interactive pending instance group with an ID")
    identified(ax.get_by_id("creation-import-status", name=message), "AXGroup", timeout=60)
    before = time.monotonic()
    print(f"Pending archive card and status checked in {before - start:.1f}s. Checking Cancel.", flush=True)
    ax.get_by_id("creation-import-cancel").expect_disabled(extended_scan=True)
    print(f"Pending archive Cancel is disabled. Scan took {time.monotonic() - before:.1f}s.", flush=True)


@contextmanager
def held_connection(ui, base, *, observe=False):
    server = subprocess.Popen([*ui.remote, base + r"""
        test -d "$dir" && test ! -L "$dir" || exit 70
        cd "$dir"
        for marker in port connected cancel-request release disconnected; do
            test ! -e "$marker" && test ! -L "$marker" || exit 70
        done
        exec /usr/bin/perl -MIO::Socket::INET -MIO::Select -MTime::HiRes=clock_gettime,CLOCK_MONOTONIC -e '
            $|=1; alarm 60;
            my $server=IO::Socket::INET->new(LocalAddr=>"127.0.0.1",LocalPort=>0,Listen=>1) or die;
            open my $port,">","port" or die; print $port $server->sockport,"\n"; close $port;
            my $client=$server->accept or die;
            my $start=clock_gettime(CLOCK_MONOTONIC);
            my $buffer; sysread($client,$buffer,4096) or die;
            open my $marker,">","connected" or die; close $marker;
            my $watch=IO::Select->new($client);
            my $released=0;
            while(1) {
                if ($watch->can_read(.05)) {
                    last unless sysread($client,$buffer,4096);
                } elsif (-f "release") {
                    $released=1;
                    last;
                }
            }
            my $elapsed=clock_gettime(CLOCK_MONOTONIC)-$start;
            my $result=$released ? "released" : -f "cancel-request" ? "closed" : "early";
            open my $end,">","disconnected" or die; close $end;
            print $elapsed < 13 ? "$result\n" : "timeout\n";
        '
    """], stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True)
    try:
        port = ui.shell(base + r"""
            for attempt in {1..40}; do
                if [[ -s "$dir/port" ]]; then cat "$dir/port"; exit 0; fi
                sleep .1
            done
            exit 83
        """)
        if not port.isdecimal() or not 0 < int(port) < 65536:
            raise RuntimeError("Synthetic archive listener did not return a port.")
        yield f"https://127.0.0.1:{port}/held.zip"
        if observe:
            mark_active_connection(ui, base, "release")
        try:
            output, _ = server.communicate(timeout=6)
        except subprocess.TimeoutExpired:
            raise AssertionError("The archive connection remained open.") from None
        if observe:
            if server.returncode or output.strip() != "released":
                raise AssertionError("The archive connection did not stay open until deliberate server release.")
            return
        if output.strip() == "early":
            raise AssertionError("The listener closed before the cancellation request.")
        if server.returncode or output.strip() != "closed":
            raise AssertionError("Could not confirm cancellation before the TLS timeout.")
    finally:
        if server.poll() is None:
            server.terminate()
            server.wait(timeout=5)
        server.stdout.close()


def mark_cancellation(ui, base):
    mark_active_connection(ui, base, "cancel-request")


def mark_active_connection(ui, base, marker=""):
    if marker not in ("", "cancel-request", "release"):
        raise ValueError("Unknown listener marker")
    check(ui, base + f"marker={marker}\n" + r"""
        test -d "$dir" && test ! -L "$dir" || exit 70
        for attempt in {1..30}; do
            if test -f "$dir/connected"; then
                test ! -e "$dir/disconnected" && test ! -L "$dir/disconnected" || exit 84
                test -n "$marker" || exit 0
                set -C
                : > "$dir/$marker"
                exit 0
            fi
            sleep .1
        done
        exit 83
    """, "Expected an active archive connection before the requested action")


def cancel_download(ui, ax, form, base, name, unchanged):
    tile = "pane/0/creating-instance"
    message = "Downloading archive…"
    scope = ax.within(tile)

    def start(url):
        set_source(form, url)
        name_field(form).run("value", value=name)
        submit(form).click()
        return time.monotonic()

    # Each AX request walks the full window for duplicates. On a large library
    # a later walk can outlive the TLS handshake. Use one live request per
    # observation, and a separate request for the actual Cancel action.
    for probe in ("card", "status", "dialog"):
        observation = base + f'\ndir="$dir/observation-{probe}"\n'
        check(ui, base + f"""
            test -d "$dir" && test ! -L "$dir" || exit 70
            mkdir "$dir/observation-{probe}"
        """, "Could not isolate the observation listener")
        with held_connection(ui, observation, observe=True) as url:
            started = start(url)
            mark_active_connection(ui, observation)
            try:
                if probe == "card":
                    pending = ax.get_by_id(tile, name=f"{name} · {message}")
                    info = pending.run("inspect", 4, role="AXGroup").removeprefix("info:").split(",")
                    if info[:2] != ["AXGroup", "id"]:
                        raise AssertionError("Pending download lost its AXGroup role or identifier")
                    if "AXPress" in info:
                        raise AssertionError("Pending download has an unexpected press action")
                elif probe == "status":
                    status = scope.get_by_id("creation-import-status", name=message)
                    status.run("visible", 5, role="AXGroup")
                else:
                    ax.get_by_id("creation-dialog").expect_absent(2)
            except (AXError, AssertionError, RuntimeError):
                print(f"Pending archive {probe} probe stopped after {time.monotonic() - started:.1f}s", flush=True)
                mark_active_connection(ui, observation)
                raise
            print(f"Verified active HTTPS download {probe} after {time.monotonic() - started:.1f}s", flush=True)

        expect_error(form, DOWNLOAD_ERROR)
        form.get_by_id("creation-import-submit").wait_until_actionable()
        name_field(form).run("value", value=name)
        unchanged()
    with held_connection(ui, base) as url:
        started = start(url)
        mark_cancellation(ui, base)
        try:
            scope.get_by_id("creation-import-cancel", name="Cancel").run("press", 3, role="AXButton")
        except AXError as error:
            print(f"AX cancellation stopped after {time.monotonic() - started:.1f}s ({error.reason})", flush=True)
            check(ui, base + 'test ! -e "$dir/disconnected"', "Listener had closed at the AX error")
            raise
        print(f"Pressed Cancel after {time.monotonic() - started:.1f}s on retry", flush=True)
    identified(form.get_by_id("creation-import-status", name="Import cancelled."), "AXGroup")
    form.get_by_id("creation-import-submit").wait_until_actionable()
    name_field(form).run("value", value=name)
    cancel(ax, form)


def open_palette_creation(ui, ax):
    ax.get_by_id("instance/Seed").wait_until_visible(60)
    ax.get_by_id("open-command-palette").click()
    ax.get_by_id("command-palette").wait_until_visible()
    ui.type("new instance")
    ax.get_by_id("create_instance").click()


def open_palette_import(ui, ax):
    open_palette_creation(ui, ax)
    action(ax, "creation-source/import", "Import").click()
    ax.get_by_id("creation-import-submit").expect_disabled()


def choose_import_file(ui, dialog, path, *, wait_for_picker=False):
    browse = action(dialog, "creation-import-browse", "Browse…")
    browse.click()
    chooser = dialog.within(None).get_by_role("AXButton", name="Open")
    if wait_for_picker:
        native(ui, path, chooser=chooser)
    else:
        chooser.wait_until_visible(20)
        native(ui, path)
    browse.wait_until_actionable()


def import_file(ui, ax, path, *, wait_for_picker=False):
    dialog = open_import(ax)
    choose_import_file(ui, dialog, path, wait_for_picker=wait_for_picker)
    name_field(dialog).run("value", value=PurePosixPath(path).stem)
    source_field(dialog).run("value", value="")
    submit(dialog).click()
    return dialog


def dismiss_launcher_error(ax, message, timeout=30):
    dialog_id = "launcher-error-dialog"
    dialog = ax.within(dialog_id)
    dialog.get_by_id("launcher-error", name=message).wait_until_visible(timeout)
    identified(dialog.get_by_id("launcher-error-close"), "AXButton", press=True).click()
    ax.get_by_id(dialog_id).expect_absent()


def persisted(ui, app, ax, base, key, mrpack=False, *, saves=False):
    ax.get_by_id("instance/" + key).wait_until_visible(45)
    ax.get_by_id("creation-dialog").expect_absent()
    ui.stop(app, menu=False)
    check(ui, base + r'''
        cd "$key"
        test -f instance.cfg && test ! -L instance.cfg && test -f mmc-pack.json && test ! -L mmc-pack.json || exit 1
        grep -qx "name=$key" instance.cfg
        grep -q 'net.minecraft' mmc-pack.json
        grep -q '1.21.1' mmc-pack.json
        game=minecraft
        if [[ -d .minecraft ]]; then game=.minecraft; fi
        test "$(cat "$game/config/$key")" = "$tag"
    ''' + (r'''
        test -f mrpack/modrinth.index.json
        grep -q '"versionId":"wool1"' mrpack/modrinth.index.json
    ''' if mrpack else r'''
        grep -Eq '^uuid=[a-fA-F0-9]{32}$' instance.cfg
        if grep -Eq '0123456789abcdef0123456789abcdef|synthetic-only|^totalTimePlayed=[1-9]' instance.cfg; then exit 42; fi
        test "$(cat "$game/mods/check")" = original
        test ! -f "$game/logs/check"
        for rel in asm/hammercore.xml datapacks/check fancymenu_data/check resources/check bin/modpack.jar bin/version.json; do
            test "$(cat "$game/$rel")" = "$tag"
        done
        for rel in bin/unrelated.jar bin/modpack.jar.bak bin/other/version.json options.txt.bak debug-profile.json.bak user-notes.json resources/.env; do
            test ! -e "$game/$rel"
        done
        if [[ -e "$game/saves/Example/check" ]]; then
            test "$(cat "$game/saves/Logs/check")" = "$tag"
            test "$(cat "$game/options.txt")" = original
            test -f "$game/debug-profile.json" && test ! -L "$game/debug-profile.json" || exit 48
            cmp -s "$game/debug-profile.json" "$dir/display-settings"
        else
            test ! -f "$game/saves/Logs/check"
            test ! -e "$game/options.txt"
            test ! -e "$game/debug-profile.json" && test ! -L "$game/debug-profile.json" || exit 49
        fi
    ''' + ('test "$(cat "$game/saves/Example/check")" = original' if saves else 'test ! -f "$game/saves/Example/check"')), "Imported archive metadata, identity or files differ")
    ui.launch(app)
    ax.get_by_id("instance/" + key).click(45)
    ax.get_by_id("instance-sidebar", name="Selected instance: " + key).wait_until_visible()
    print("Imported synthetic instance persisted through restart", flush=True)


def debug_settings(ui, base):
    check(ui, base + r"""
        test -d "$src" && test ! -L "$src" && test -f "WoolSource/$tag" || exit 70
        test -d "$dir" && test ! -L "$dir" && test -f "$dir/$tag" || exit 71
        set -C
        printf '%s\n' '{"custom":{"minecraft:fps":"always"},"DataVersion":4671}' > "$dir/display-settings"
        cat "$dir/display-settings" > "$src/debug-profile.json"
        printf excluded > "$src/debug-profile.json.bak"
        printf excluded > "$src/user-notes.json"
    """, "Could not reserve debug display settings in the synthetic instance")


def prepare_archive(ui, base, *, mrpack):
    if mrpack:
        check(ui, base + r'''
            cp "$src/config/$key" "$dir/$key"
            cd "$dir"
            mkdir -p overrides/config
            mv "$key" overrides/config/
            printf '{"formatVersion":1,"game":"minecraft","versionId":"wool1","name":"%s","files":[],"dependencies":{"minecraft":"1.21.1"}}' "$key" > modrinth.index.json
            # JSON permits whitespace after the object. Exercise indexes over 1 MiB.
            dd if=/dev/zero bs=1m count=1 2>/dev/null | tr '\000' ' ' >> modrinth.index.json
            zip -qr "$key.mrpack" modrinth.index.json overrides
        ''', "Could not prepare local Modrinth sample")
    else:
        debug_settings(ui, base)
        check(ui, base + r'''
            mkdir "$dir/wrapped"
            cp WoolSource/{instance.cfg,mmc-pack.json} "$dir/wrapped/"
            mkdir "$dir/wrapped/.minecraft"
            cp -R "$src"/{mods,config,saves,logs,asm,datapacks,fancymenu_data,resources,bin,options.txt,options.txt.bak,debug-profile.json,debug-profile.json.bak,user-notes.json} "$dir/wrapped/.minecraft/"
            cd "$dir"
            zip -qr "$file" wrapped
            mkdir -p bad/minecraft/bin/modpack.jar
            cp wrapped/{instance.cfg,mmc-pack.json} bad/
            printf excluded > bad/minecraft/bin/modpack.jar/check
            zip -qr wrongtype.zip bad
        ''', "Could not prepare wrapped instance")


def mixed_zip_import(ui, app):
    with single_pane(ui, app), sample(ui, app) as (ax, base, key):
        tag = ui.shell(base + 'printf %s "$tag"')
        root = "wrapped/.minecraft/"
        entries = [
            ("wrapped/instance.cfg", "InstanceType=OneSix\n", zipfile.ZIP_BZIP2),
            ("wrapped/mmc-pack.json",
             '{"formatVersion":1,"components":[{"uid":"net.minecraft","version":"1.21.1"}]}', zipfile.ZIP_LZMA),
            (root + "config/" + key, tag, zipfile.ZIP_LZMA),
            (root + "mods/check", "original", zipfile.ZIP_STORED),
            (root + "resources/check", tag, zipfile.ZIP_DEFLATED),
            (root + "logs/check", "excluded", zipfile.ZIP_DEFLATED),
        ]
        for path in ("asm/hammercore.xml", "datapacks/check", "fancymenu_data/check",
                     "bin/modpack.jar", "bin/version.json"):
            entries.append((root + path, tag, zipfile.ZIP_BZIP2))
        encoded = encoded_zip(entries)
        check(ui, base + f'printf %s "{encoded}" | /usr/bin/base64 -D > "$file"',
              "Could not stage a synthetic mixed-compression archive")
        import_file(ui, ax, f"/tmp/{key}/{key}.zip")
        persisted(ui, app, ax, base, key)


def local_import(ui, app, *, mrpack):
    with single_pane(ui, app), sample(ui, app) as (ax, base, key):
        prepare_archive(ui, base, mrpack=mrpack)
        if not mrpack:
            open_palette_creation(ui, ax)
            action(ax, "palette-import-instance", "Import Instance…").click(45)
            ax.get_by_id("command-palette").expect_absent()
            identified(ax.get_by_id("creation-dialog", name="Create Instance"), "AXGroup")
            dialog = ax.within("creation-dialog")
            dialog.get_by_id("creation-source/import", name="Import, selected").wait_until_visible()
            browse = action(dialog, "creation-import-browse", "Browse…")
            browse.click()
            chooser = ax.get_by_role("AXButton", name="Open")
            chooser.wait_until_visible(20)
            native(ui)
            browse.wait_until_actionable(20)
            expect_submit_disabled(dialog)
            unchanged(ui, base)
            choose_import_file(ui, dialog, f"/tmp/{key}/{key}.zip")
            name_field(dialog).run("value", value=key)
            submit(dialog).wait_until_actionable()
            unchanged(ui, base)
            choose_import_file(ui, dialog, f"/tmp/{key}/unsupported.txt")
            expect_error(dialog, "Choose an existing .zip or .mrpack file.", input_error=True)
            expect_submit_disabled(dialog)
            source_field(dialog).run("value", value="")
            unchanged(ui, base)
            set_source(dialog, "https://example.invalid/different.zip")
            name_field(dialog).run("value", value="different")
            submit(dialog).wait_until_actionable()
            set_source(dialog, "")
            name_field(dialog).run("value", value="")
            expect_submit_disabled(dialog)
            cancel(ax, dialog)
            unchanged(ui, base)
            for invalid, label in (
                ("unsupported.txt", "Choose an existing .zip or .mrpack file."),
                ("broken.zip", "Could not open the selected ZIP archive."),
                ("wrongtype.zip", "A selected Minecraft content file is not a regular file."),
            ):
                print("Checking rejection of " + invalid, flush=True)
                path = f"/tmp/{key}/{invalid}"
                if invalid == "unsupported.txt":
                    dialog = open_import(ax)
                    choose_import_file(ui, dialog, path)
                    expect_error(dialog, label, input_error=True)
                    expect_submit_disabled(dialog)
                else:
                    dialog = import_file(ui, ax, path)
                    expect_error(dialog, label)
                cancel(ax, dialog)
                unchanged(ui, base)
        import_file(ui, ax, f"/tmp/{key}/{key}." + ("mrpack" if mrpack else "zip"))
        persisted(ui, app, ax, base, key, mrpack, saves=not mrpack)


def checked(element, expected):
    if expected:
        element.expect_checked()
        return
    try:
        element.expect_checked(timeout=0)
    except AXError as error:
        if error.reason == "unchecked":
            return
        raise
    raise AssertionError("Unexpected checked category")


def open_export_dialog(ax):
    action(ax, "sidebar-export-instance", "Export Instance…").click()
    ax.get_by_id("export-instance-dialog", name="Export Instance: WoolSource").wait_until_visible()
    return ax.within("export-instance-dialog")


def open_export(ax):
    dialog = open_export_dialog(ax)
    dialog.get_by_id("export-file-tree", name="Individual files").wait_until_visible()
    return dialog


def retry_export_preview(ui, ax, base):
    check(ui, base + r'''
        test -f "WoolSource/$tag" && test ! -L "$src/bin" || exit 70
        test ! -e "$dir/held" && test ! -L "$dir/held" || exit 71
        mv "$src/bin/modpack.jar" "$dir/held"
        ln -s "$dir/held" "$src/bin/modpack.jar"
    ''', "Could not seed the unavailable file list")
    try:
        dialog = open_export_dialog(ax)
        dialog.get_by_id("export-instance-error", name=(
            "A selected Minecraft content file is linked or is not a regular file."
        )).wait_until_visible()
        retry = action(dialog, "export-retry", "Retry file list")
        retry.wait_until_actionable()
        dialog.get_by_id("export-refresh").expect_absent()
        dialog.get_by_id("export-file-tree").expect_absent()
    finally:
        check(ui, base + r'''
            test "$(readlink "$src/bin/modpack.jar")" = "$dir/held" || exit 72
            test "$(cat "$dir/held")" = "$tag" || exit 73
            unlink "$src/bin/modpack.jar"
            mv "$dir/held" "$src/bin/modpack.jar"
        ''', "Could not restore the tagged bin file for Retry")
    with held_engine(ui):
        retry.click()
        dialog.get_by_id("export-instance-status", name="Reading selected folders…").wait_until_visible()
        retry.expect_absent()
        dialog.get_by_id("export-instance-confirm").expect_disabled()
    dialog.get_by_id("export-file-tree", name="Individual files").wait_until_visible()
    dialog.get_by_id("export-instance-error").expect_absent()
    retry.expect_absent()
    action(dialog, "export-refresh", "Refresh file list").wait_until_actionable()
    check(ui, base + 'test ! -e "$homezip" && test "$(cat "$src/bin/modpack.jar")" = "$tag"',
          "Retry changed the source or published a ZIP")
    print("Recovered an unavailable initial file list using Retry", flush=True)
    return dialog


def export_quit(ui, app):
    with sample(ui, app) as (ax, base, _):
        clear = base + r'''
            test ! -e "$homezip" && test ! -L "$homezip" || exit 65
            for pending in "$HOME"/.sheep-export-*; do
                test ! -e "$pending" && test ! -L "$pending" || exit 66
            done
        '''
        check(ui, clear, "An export destination is already in use")
        check(ui, base + r'''
            cp WoolSource/instance.cfg "$dir/before-cfg"
            cp WoolSource/mmc-pack.json "$dir/before-profile"
        ''', "Could not preserve fixture inputs")
        dialog = open_export(ax)
        save = action(dialog, "export-instance-confirm", "Save ZIP…")

        def stage():
            save.click()
            ax.get_by_role("AXButton", name="Save").click()
            dialog.get_by_id("export-instance-status", name="Exporting instance…").wait_until_visible()
            save.expect_disabled()
            dialog.get_by_id("export-instance-cancel").expect_disabled()
            check(ui, base + r'''
                for attempt in {1..100}; do
                    for pending in "$HOME"/.sheep-export-*; do
                        if test -s "$pending" && test ! -L "$pending" &&
                            test "$(unzip -p "$pending" "minecraft/config/$key" 2>/dev/null || :)" = "$tag"; then
                            test ! -e "$homezip" && test ! -L "$homezip" || exit 67
                            exit 0
                        fi
                    done
                    sleep .05
                done
                exit 68
            ''', "Export never reached the unpublished ZIP")

        replacement = base + r'''
            test -d "$dir" && test ! -L "$dir" && test -f "$dir/$tag" || exit 69
            competing() {
                test -f "$1" && test ! -L "$1" && printf %s "$tag" | cmp -s - "$1"
            }
        '''
        try:
            with held_engine(ui, operation="stage-instance-export"):
                stage()
                check(ui, replacement + r'''
                    for pending in "$HOME"/.sheep-export-*; do
                        if test -s "$pending" && test ! -L "$pending" &&
                            test "$(unzip -p "$pending" "minecraft/config/$key" 2>/dev/null || :)" = "$tag"; then
                            mv -n "$pending" "$dir/original.zip"
                            (set -C; printf %s "$tag" > "$pending")
                            stat -f '%d:%i' "$pending" > "$dir/replacement-id"
                            exit 0
                        fi
                    done
                    exit 70
                ''', "Could not replace the tagged pending ZIP.")
            dialog.get_by_id("export-instance-error", name=(
                "The staged ZIP changed during export. Check the destination and try again."
            )).wait_until_visible()
            save.wait_until_actionable()
            unchanged(ui, base)
            check(ui, replacement + r'''
                test ! -e "$homezip" && test ! -L "$homezip" || exit 71
                test "$(unzip -p "$dir/original.zip" "minecraft/config/$key")" = "$tag" || exit 72
                for pending in "$HOME"/.sheep-export-*; do
                    if competing "$pending"; then
                        stat -f '%d:%i' "$pending" | cmp -s - "$dir/replacement-id"
                        exit 0
                    fi
                done
                exit 73
            ''', "An external file was published, removed or changed instead of rejecting the ZIP.")
        finally:
            check(ui, replacement + r'''
                for pending in "$HOME"/.sheep-export-*; do
                    if competing "$pending"; then
                        stat -f '%d:%i' "$pending" | cmp -s - "$dir/replacement-id" || exit 74
                        rm -- "$pending"
                    fi
                done
            ''', "Could not confirm ownership of the competing ZIP fixture.")
        check(ui, clear, "Export left unexpected files after a staging conflict")
        with held_engine(ui, operation="stage-instance-export"):
            stage()
            ui.stop(app, menu=False, timeout=30)
        for restart in (False, True):
            if restart:
                ui.launch(app)
                ui.ax(app).get_by_id("instance/WoolSource").wait_until_visible(45)
            unchanged(ui, base)
            check(ui, clear + r'''
                cmp -s WoolSource/instance.cfg "$dir/before-cfg"
                cmp -s WoolSource/mmc-pack.json "$dir/before-profile"
            ''', "Quitting during export left partial output or changed the source")
        print("Quit removed the staged ZIP and preserved the source through restart.", flush=True)


def export(ui, app, *, selection):
    with sample(ui, app) as (ax, base, key):
        check(ui, base + '[[ ! -e "$homezip" && ! -L "$homezip" ]]', "Default ZIP target already occupied")
        debug_settings(ui, base)
        dialog = open_export(ax)
        if not selection:
            action(dialog, "export-instance-cancel", "Cancel").click()
            ax.get_by_id("export-instance-dialog").expect_absent()
            unchanged(ui, base)
            tile = ax.get_by_id("instance/WoolSource")
            try:
                tile.focus(1)
            except AXError as error:
                if error.reason != "unsupported":
                    raise
                ui.click("WoolSource", leftmost=True)
            ui.key("shift-f10")
            menu = ax.get_by_id("pane/0/instance-context-menu").wait_until_visible()
            ax.within("pane/0/instance-context-menu").get_by_role("AXMenuItem", "Export Instance…").expect_absent()
            ui.key("esc")
            menu.expect_absent()
            unchanged(ui, base)
            check(ui, base + r'''
                mkdir "$src/config/empty"
                dd if=/dev/urandom of="$src/mods/payload" bs=1m count=96 2>/dev/null
            ''', "Could not prepare synthetic export contents before preview")
            dialog = retry_export_preview(ui, ax, base)
        names = ("asm", "bin", "config", "datapacks", "fancymenu_data", "mods",
                 "resourcepacks", "resources", "shaderpacks", "options.txt", "saves")
        for name in names:
            item = dialog.get_by_role("AXCheckBox", name=name)
            optional = name in ("saves", "options.txt")
            checked(item, not optional)
            if selection:
                item.click()
                checked(item, optional)
        profile = action(dialog, "export-debug-profile", "debug-profile.json", "AXCheckBox")
        checked(profile, False)
        for filename in ("debug-profile.json.bak", "user-notes.json"):
            dialog.get_by_role("AXCheckBox", name=filename).expect_absent()
        if selection:
            profile.click()
            profile.expect_checked()
        print("Verified file tree AX state and actions", flush=True)
        save = action(dialog, "export-instance-confirm", "Save ZIP…")
        if selection:
            save.click()
            native(ui)
            save.wait_until_actionable()
            dialog.get_by_role("AXCheckBox", name="saves").expect_checked()
            dialog.get_by_role("AXCheckBox", name="options.txt").expect_checked()
            profile.expect_checked()
            checked(dialog.get_by_role("AXCheckBox", name="datapacks"), False)
            check(ui, base + 'test ! -e "$homezip"', "Cancelled save created a ZIP")
            # A selected file replaced with a link must fail without writing a partial ZIP.
            check(ui, base + 'mv "$src/saves/Example/check" "$dir/held"; ln -s "$dir/held" "$src/saves/Example/check"', "Cannot seed synthetic link")
            print("Checking rejected linked save entry", flush=True)
            save.click()
            ax.get_by_role("AXButton", name="Save").click()
            dialog.get_by_id("export-instance-error", name=(
                "A selected instance file is linked, unreadable, or exceeds the archive size limit."
            )).wait_until_visible()
            save.wait_until_actionable()
            check(ui, base + r'''
                test ! -e "$homezip"
                test -L "$src/saves/Example/check"
                unlink "$src/saves/Example/check"
                mv "$dir/held" "$src/saves/Example/check"
            ''', "Failed export left a partial ZIP or changed source")
        else:
            check(ui, base + r'''
                mv "$src/bin/modpack.jar" "$src/bin/original"
                ln -s original "$src/bin/modpack.jar"
            ''', "Could not prepare a linked selected bin file")
            save.click()
            ax.get_by_role("AXButton", name="Save").click()
            dialog.get_by_id("export-instance-error", name=(
                "A selected Minecraft content file is linked or is not a regular file."
            )).wait_until_visible()
            save.wait_until_actionable()
            check(ui, base + r'''
                test ! -e "$homezip"
                test -L "$src/bin/modpack.jar"
                unlink "$src/bin/modpack.jar"
                mv "$src/bin/original" "$src/bin/modpack.jar"
                ln -s modpack.jar "$src/bin/unselected-link"
            ''', "Linked bin entry left a ZIP or changed source")
            print("Rejected a linked selected bin file with no partial output", flush=True)
            check(ui, base + 'mv "$src/config/$key" "$dir/held"', "Could not hold a default-selected file")
            refresh = action(dialog, "export-refresh", "Refresh file list")
            search = dialog.get_by_id("export-file-search")
            selected = dialog.get_by_role("AXCheckBox", name=f"config/{key}")
            try:
                save.click()
                ax.get_by_role("AXButton", name="Save").click()
                dialog.get_by_id("export-instance-error", name=(
                    "Some selected files are no longer available. Refresh the file list and try again."
                )).wait_until_visible(45)
                save.wait_until_actionable()
                check(ui, base + 'test ! -e "$homezip" && test ! -L "$homezip"',
                      "A stale default selection left a ZIP")
                search.fill(key)
                selected.expect_checked()
                with held_engine(ui):
                    refresh.click()
                    dialog.get_by_id("export-instance-status", name="Reading selected folders…").wait_until_visible()
                    refresh.expect_disabled()
                    search.expect_disabled()
                    save.expect_disabled()
                refresh.wait_until_actionable()
                dialog.get_by_id("export-instance-error").expect_absent()
                search.run("value", value=key)
                selected.expect_absent()
            finally:
                check(ui, base + 'mv "$dir/held" "$src/config/$key"', "Could not restore the previewed file")
            refresh.click()
            selected.wait_until_actionable()
            checked(selected, False)
            selected.click()
            selected.expect_checked()
            search.fill("")
            dialog.get_by_id("export-preview").expect_absent()
            check(ui, base + r'''
                printf unseen > "$src/config/added-after-preview"
            ''', "Could not seed a file outside the original preview")
        print("Saving synthetic ZIP", flush=True)
        save.click()
        if selection:
            ax.get_by_role("AXButton", name="Save").click()
        else:
            with held_engine(ui):
                ax.get_by_role("AXButton", name="Save").click()
                dialog.get_by_id("export-instance-status", name="Exporting instance…").wait_until_visible()
                save.expect_disabled()
                dialog.get_by_id("export-instance-cancel").expect_disabled()
                profile.expect_disabled()
                for name in ("mods", "datapacks", "options.txt"):
                    dialog.get_by_role("AXCheckBox", name=name).expect_disabled()
        ax.get_by_id("export-instance-dialog").expect_absent(60)
        check(ui, base + r'''
            [[ -s "$homezip" && ! -L "$homezip" && ! -e "$file" && ! -L "$file" ]] || exit 70
            if [[ "$(unzip -p "$homezip" minecraft/config/"$key" 2>/dev/null || :)" != "$tag" &&
                  "$(unzip -p "$homezip" minecraft/saves/Logs/check 2>/dev/null || :)" != "$tag" ]]; then exit 54; fi
            mv -n "$homezip" "$file"
            test -s "$file"
            unzip -tq "$file" >/dev/null
            unzip -Z1 "$file" > "$dir/entries"
            unzip -p "$file" instance.cfg > "$dir/cfg"
            grep -qx 'InstanceType=OneSix' "$dir/cfg"
            if grep -Eqi 'JavaPath|synthetic-only|0123456789abcdef0123456789abcdef|^totalTimePlayed=123' "$dir/cfg"; then exit 46; fi
            unzip -p "$file" mmc-pack.json | grep -q '1.21.1'
            if grep -Eq 'logs|screenshots|options.txt.bak|debug-profile.json.bak|user-notes.json|servers.dat|copy-check-|unrelated.jar|modpack.jar.bak|bin/other|unselected-link|resources/.env' "$dir/entries"; then exit 47; fi
            test "$(cat "$src/saves/Example/check")" = original
            cmp -s "$src/debug-profile.json" "$dir/display-settings"
            test "$(cat "$src/config/$key")" = "$tag"
        ''' + (r'''
            if grep -Eq 'minecraft/(mods|config|resourcepacks|shaderpacks|bin|asm|datapacks|resources|fancymenu_data)/' "$dir/entries"; then exit 48; fi
            test "$(unzip -p "$file" minecraft/options.txt)" = original
            unzip -p "$file" minecraft/debug-profile.json | cmp -s - "$dir/display-settings"
            test "$(unzip -p "$file" minecraft/saves/Example/check)" = original
            test "$(unzip -p "$file" minecraft/saves/Logs/check)" = "$tag"
        ''' if selection else r'''
            for rel in asm/hammercore.xml datapacks/check fancymenu_data/check resources/check bin/modpack.jar bin/version.json; do
                test "$(unzip -p "$file" "minecraft/$rel")" = "$tag"
            done
            if grep -Eq 'minecraft/(saves/|options.txt$|debug-profile.json$|config/added-after-preview$)' "$dir/entries"; then exit 49; fi
            grep -qx 'minecraft/config/empty/' "$dir/entries"
            unzip -p "$file" minecraft/mods/payload | cmp -s - "$src/mods/payload"
            for category in mods config resourcepacks shaderpacks; do
                test "$(unzip -p "$file" minecraft/$category/check)" = original
            done
            test "$(unzip -p "$file" minecraft/config/"$key")" = "$tag"
        '''), "Exported metadata or directory selection differs from the requested ZIP")
        print("ZIP structure, metadata and selected file contents verified", flush=True)
        if not selection:
            dialog = open_import(ax)
            choose_import_file(ui, dialog, f"/tmp/{key}/{key}.zip")
            name_field(dialog).run("value", value=key)
            unchanged(ui, base)
            with held_engine(ui):
                submit(dialog).click()
                busy(ax, "Importing instance…")
            print("Synthetic import pending state verified and backend resumed", flush=True)
            persisted(ui, app, ax, base, key)
