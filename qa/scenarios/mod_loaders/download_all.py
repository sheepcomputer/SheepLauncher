# SPDX-License-Identifier: GPL-3.0-only
"""Exercise Download All without launching Minecraft."""
import json
import shlex

from ..accounts.instance_profile import select_instance
from ..instance_content.world_refresh import guest_check
from ..instance_management.copy import fixture
from ..launching.download_failures import local_downloads, synthetic_version
from ..launching.restart import wait_for_marker


def replaced_game(ui, app):
    with fixture(ui, app, "download-all", unique=True) as root:
        with local_downloads(ui, root) as (source, tag, base_url):
            metadata = json.loads(synthetic_version(f"qa.downloads.{tag}", base_url))
            metadata["libraries"] = []
            del metadata["mainJar"]["downloads"]["artifact"]["sha1"]
            guest_check(ui, source + r'''
                mkdir patches
                mkdir -p "../../libraries/qa/downloads/$tag/accepted/1"
                printf 'short' > "../../libraries/qa/downloads/$tag/accepted/1/accepted-1.jar"
                printf '%s\n' '{"formatVersion":1,"components":[{"uid":"net.minecraft","version":"1.20.1","important":true}]}' > mmc-pack.json
                touch download-wait
            ''' + f'''
                printf '%s' {shlex.quote(json.dumps(metadata))} > patches/net.minecraft.json
                cp patches/net.minecraft.json patch-before
            ''', "Could not prepare the isolated client transfer")
            ax = select_instance(ui, app)
            ax.get_by_id("sidebar-overview").click()
            ax.get_by_id("editor-nav-Version", name="Version").click()
            download = ax.get_by_id("instance-version-download", name="Download")
            download.click(45)
            wait_for_marker(ui, source, "grep -Fqx accepted.jar download-counts 2>/dev/null",
                            "Download All did not reach the held client transfer", timeout=60)
            download.expect_disabled()
            ax.get_by_id("instance-version-download-cancel").wait_until_actionable()
            guest_check(ui, source + r'''
                test -d .minecraft && test ! -L .minecraft || exit 1
                mv .minecraft original-game
                cp -R original-game original-before
                mkdir .minecraft
                printf 'replacement' > .minecraft/check
                cp -R .minecraft replacement-before
                touch download-release
            ''', "Could not substitute the tagged game directory during transfer")
            ax.get_by_id("instance-version-download-status",
                         name="The instance was removed while downloading.").wait_until_visible(45)
            ax.get_by_id("instance-version-download-cancel").expect_absent()
            download.wait_until_actionable()
            ui.stop(app, menu=False)
            guest_check(ui, source + r'''
                test "$(cat "../../libraries/qa/downloads/$tag/accepted/1/accepted-1.jar")" = fixture
                cmp -s patches/net.minecraft.json patch-before
                diff -qr .minecraft replacement-before >/dev/null
                diff -qr original-game original-before >/dev/null
            ''', "The completed client transfer changed a replaced or detached game directory")
            print("Download All rejected a replaced game directory and preserved both trees.", flush=True)


def download_all(ui, app):
    replaced_game(ui, app)
    with fixture(ui, app, "download-all", unique=True) as root:
        source = root + '''
            cd WoolSource
            test -f "$tag"
        '''

        def write_profile(version):
            ui.shell(source + f'''
                cat > mmc-pack.next <<'JSON'
{{"formatVersion":1,"components":[{{"uid":"net.minecraft","version":"{version}","important":true}}]}}
JSON
                mv -- mmc-pack.next mmc-pack.json
            ''')

        write_profile("1.20.2")
        ui.shell(source + '''
            test ! -e minecraft && test ! -L minecraft || exit 1
            mv -- .minecraft fixture-content
        ''')
        client = "libraries/com/mojang/minecraft/1.20.2/minecraft-1.20.2-client.jar"
        cached = ui.shell(source + f"cd ../..; if test -s {client}; then echo yes; fi")
        print("Download client already cached." if cached else "Download client absent initially.", flush=True)
        ax = select_instance(ui, app)
        ax.get_by_id("sidebar-overview").click()
        ax.get_by_id("editor-nav-Version", name="Version").click()
        download = ax.get_by_id("instance-version-download", name="Download")
        download.wait_until_actionable(45)
        if not {"AXButton", "AXPress"}.issubset(download.inspect()):
            raise AssertionError("Download All lacks an accessible button action.")

        print("Download button accessible.", flush=True)
        status = "instance-version-download-status"
        ui.shell(source + '''
            printf '%s' '{invalid' > invalid.json
            cp invalid.json mmc-pack.next
            mv -- mmc-pack.next mmc-pack.json
        ''')
        download.click()
        ax.get_by_id(status, name="Could not reload the instance’s component profile.").wait_until_visible()
        ui.shell(source + '''
            cmp -s mmc-pack.json invalid.json
            test ! -e minecraft
        ''')

        if "AXGroup" not in ax.get_by_id(status).inspect():
            raise AssertionError("Unexpected error role.")
        print("Download rejected malformed profile without changes.", flush=True)
        # Use a cold client so repeated runs still have time to cancel.
        cancellation_release = ui.shell(source + r"""
            cd ../..
            for release in 1.16.5 1.16.4 1.16.3 1.16.2 1.16.1 1.15.2; do
                if [[ ! -s "libraries/com/mojang/minecraft/$release/minecraft-$release-client.jar" ]]; then
                    printf '%s\n' "$release"
                    exit
                fi
            done
        """).strip()
        if cancellation_release not in {"1.16.5", "1.16.4", "1.16.3", "1.16.2", "1.16.1", "1.15.2"}:
            raise RuntimeError("No uncached release is available for the cancellation check.")
        write_profile(cancellation_release)
        download.click()
        cancel = ax.get_by_id("instance-version-download-cancel", name="Cancel Download")
        cancel.wait_until_actionable(15)
        download.expect_disabled()
        if not {"AXButton", "AXPress"}.issubset(cancel.inspect()):
            raise AssertionError("The cancel action is inaccessible.")
        print("Download busy and cancellation available.", flush=True)
        # In Tart's VNC, Alt sends macOS Command.
        ui.key("alt-w")
        cancel.click()
        print("Download editor remained open and accepted cancellation.", flush=True)
        ax.get_by_id(status, name="Download canceled.").wait_until_visible(150)
        cancel.expect_absent()
        ui.shell(source + "test ! -e minecraft/logs/latest.log")

        write_profile("1.20.2")
        print("Download canceled.", flush=True)
        download.click(30)
        complete = ax.get_by_id(status, name="Minecraft files downloaded.")
        complete.wait_until_visible(360)
        if "AXGroup" not in complete.inspect():
            raise AssertionError("Download completion has an unexpected accessibility role.")
        cancel.expect_absent()
        download.wait_until_actionable(30)
        print("Download completion confirmed.", flush=True)
        ax.get_by_id("instance-version-reload", name="Refresh").click(30)
        ax.get_by_id("instance-version-reload-status", name="Components reloaded.").wait_until_visible(90)
        ax.get_by_id(status).expect_absent()
        print("Download status cleared on reload.", flush=True)
        ui.stop(app, menu=False)
        ui.shell(source + r'''
            test -d minecraft && test ! -L minecraft || exit 1
            test ! -e minecraft/logs/latest.log
            osascript -l JavaScript -e '
                ObjC.import("Foundation");
                const data = ObjC.unwrap($.NSString.stringWithContentsOfFileEncodingError("mmc-pack.json", $.NSUTF8StringEncoding, null));
                if (!JSON.parse(data).components.some(c => c.uid === "net.minecraft" && c.version === "1.20.2")) throw Error();
            '
        ''')
        print("Download verified instance and profile.", flush=True)
        ui.shell(source + r'''
            cd ../..
            test -s libraries/com/mojang/minecraft/1.20.2/minecraft-1.20.2-client.jar
        ''')
        print("Download verified client.", flush=True)
        ui.shell(source + r'''
            cd ../..
            index="$(plutil -extract assetIndex.id raw -o - meta/net.minecraft/1.20.2.json)"
            test -s "assets/indexes/$index.json"
            hash="$(osascript -l JavaScript -e '
                ObjC.import("Foundation");
                function run(args) {
                    const text = ObjC.unwrap($.NSString.stringWithContentsOfFileEncodingError(
                        args[0], $.NSUTF8StringEncoding, null));
                    return Object.values(JSON.parse(text).objects)[0].hash;
                }
            ' "$PWD/assets/indexes/$index.json")"
            [[ "$hash" =~ ^[a-f0-9]{40}$ ]] || exit 70
            prefix="$(printf %.2s "$hash")"
            test -s "assets/objects/$prefix/$hash"
        ''', timeout=30)
