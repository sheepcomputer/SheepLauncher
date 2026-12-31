# SPDX-License-Identifier: GPL-3.0-only
"""Explicit game checks, separate from inspection-only archive scenarios."""
from functools import partial
from contextlib import contextmanager
import time

from ..accounts import verify_profiles
from ..instance_management.shortcut_game import wait_before_launch
from . import archives, live_archives, platform_archives, real_archive_import as public


# Only launch reviewed local inputs. A successful import alone conveys no trust.
REVIEWED = {
    "curseforge.zip": "a6debd91cbf64388d4582fe6299951d77927052ba982585e8b1ed5c771e6e12d",
    "modrinth.mrpack": "6c64fbbbc0f57796dfdd6afb203963895cc5940a488b833ca0618ad4bba1b962",
    "modrinth.zip": "6c64fbbbc0f57796dfdd6afb203963895cc5940a488b833ca0618ad4bba1b962",
    "multimc.zip": "ffac456c7bd3954ed302a12ffab8fd2c56ea4b4cb4c33e76c7efb36db4953538",
    "polymc.zip": "5d235e7ea1ad43ac2aaf125c1e5892d02b60c39b6ea0d2e787db4cd7e252be9b",
    "prism.zip": "d95a888de6abc69a47d8f5df13e4241e06960875f52d39b4f1b1bb031b165ec7",
    "technic.zip": "0758d75cf4e447ee296c9e563258160363d322e792820aad32b766bc581c217c",
}


@contextmanager
def automatic_java(ui, app, name):
    """Provision non-bundled Java through Sheep in a disposable managed directory."""
    from . import import_launch

    base = import_launch.fixture(name)
    # The surrounding archive fixture already protects the workspace and
    # config. Nested archive backups are intentionally rejected by the runner.
    with archives.cleanup_guard(ui):
        import_launch.guest(ui, base, r'''
            cfg=../sheeplauncher.cfg
            [[ -f "$cfg" && ! -L "$cfg" && "$(head -1 "$cfg")" == '[General]' ]] || exit 70
            if grep -q '^MetaURLOverride=.' "$cfg"; then exit 71; fi
            managed="../$name-java"
            [[ ! -e "$managed" && ! -L "$managed" ]] || exit 72
            mkdir -m 700 "$managed"
            touch "$managed/$name"
            sed -Ei '' '/^(JavaDir|JavaDirBookmark|JavaPath|PinnedJavaPaths|AutomaticJavaHashes|AutomaticJavaHashFolders|AutomaticJavaSwitch|AutomaticJavaDownload|AutomaticJavaUpdate|IgnoreJavaCompatibility)=/d' "$cfg"
            printf '%s\n' "JavaDir=$name-java" 'JavaPath=' 'PinnedJavaPaths={}' \
                'AutomaticJavaSwitch=true' 'AutomaticJavaDownload=true' 'AutomaticJavaUpdate=false' \
                'IgnoreJavaCompatibility=false' > "$managed/settings"
            sed -i '' "1r $managed/settings" "$cfg"
            grep -Fxq "JavaDir=$name-java" "$cfg"
            grep -Fxq 'AutomaticJavaSwitch=true' "$cfg"
            grep -Fxq 'AutomaticJavaDownload=true' "$cfg"
        ''', "Could not isolate the Java runtime for the imported client.")
    print("Enabled automatic Java selection in a disposable managed directory.", flush=True)
    try:
        yield
    finally:
        if not getattr(ui, "import_launch_fixture", None) and not getattr(ui, "qa_fixture_blocked", False):
            with archives.cleanup_guard(ui):
                import_launch.guest(ui, base, r'''
                    managed="../$name-java"
                    [[ -d "$managed" && ! -L "$managed" && -f "$managed/$name" && ! -L "$managed/$name" ]] || exit 73
                    if pgrep -x SheepLauncher >/dev/null || /usr/sbin/lsof -t +D "$managed" >/dev/null 2>&1; then exit 74; fi
                    rm -rf -- "$managed"
                ''', "Could not verify disposal of the temporary managed Java runtime.")


def start(ui, app, name, *, require_update=False):
    from . import import_launch
    if any(getattr(ui, flag, False) for flag in ("qa_rate_limited", "qa_session_blocked", "qa_fixture_blocked")):
        raise import_launch.LaunchBlocked("A previous launch blocked further client checks.")
    wait_before_launch(ui)
    verify_profiles(ui)
    major = import_launch.prepare(ui, name)
    if major != 17:
        with automatic_java(ui, app, name):
            return launch_prepared(ui, app, name, require_update)
    launch_prepared(ui, app, name, require_update)


def launch_prepared(ui, app, name, require_update):
    from . import import_launch

    ui.import_launch_fixture = name
    try:
        ui.launch(app)
        ax = ui.ax(app)
        ax.get_by_id("instance/" + name, name=name).click(60)
        ax.get_by_id("instance-sidebar", name="Selected instance: " + name).wait_until_visible()
        ui.next_game_launch = time.monotonic() + 90
        import_launch.launch(ui, app, ax, name, require_update=require_update)
    finally:
        public.stop(ui, app)
        import_launch.ensure_stopped(ui, name)
        if getattr(ui, "qa_fixture_blocked", False):
            raise import_launch.LaunchBlocked("The launch cleanup was unverified. Preserved the fixture.")
        ui.import_launch_fixture = None
        verify_profiles(ui)
    if name.endswith("multimc"):
        import_launch.check_loader_update(ui, name)


def compare_technic(ui, app, base, key):
    """Compare two cold launches of a single verified install and its ZIP copy."""
    # The first client can write game files. Recheck the untouched copy before
    # launching it, including its own metadata and any files outside minecraft.
    def copy_digest():
        return live_archives.guest(ui, base, r'''
            [[ -d "$dst" && ! -L "$dst" && -z "$(find "$dst" -type l -print -quit)" ]] || exit 70
            find "$dst" -type f -print0 | xargs -0 shasum -a 256 -- | LC_ALL=C sort | shasum -a 256
        ''', "Could not verify the untouched Technic copy")

    before = copy_digest()
    failures = []
    for label, name in (("original", key), ("reimport", key + "copy")):
        if label == "reimport" and copy_digest() != before:
            raise AssertionError("The Technic copy changed before its launch.")
        print(f"Technic {label} launch starting.", flush=True)
        try:
            start(ui, app, name)
        except AssertionError as error:
            # Only a completed, safely cleaned-up launch can be compared.
            if any(getattr(ui, flag, False) for flag in ("qa_rate_limited", "qa_session_blocked",
                                                        "qa_fixture_blocked", "import_launch_fixture")):
                raise
            failures.append(f"{label} failed. {error}")
            print(f"Technic {label} failed. {error}", flush=True)
        else:
            print(f"Technic {label} passed.", flush=True)
    if failures:
        raise AssertionError("Technic launch comparison. " + " ".join(failures))


def local(ui, app, *, sample, skip, current_fabric=False):
    filename, kind, suffix = sample
    if suffix == "prism" and skip:
        suffix = "prismskip"
    with public.fixtures(ui, app) as (base, tag):
        expected = REVIEWED[filename]
        public.guest_check(ui, base + f'''
            test ! -L "$share/{filename}"
            test "$(shasum -a 256 "$share/{filename}" | cut -d" " -f1)" = "{expected}"
        ''', "Unreviewed or missing public launch archive")
        result, detail = public.run_sample(ui, app, base, tag, filename, kind, suffix,
                                          setup="skipped" if skip else "approved",
                                          separate_only=kind == "modrinth")
        if result != "PASS":
            raise AssertionError("Import before launch failed. " + detail)
        print("Verified imported files and settings after restart.", flush=True)
        if skip:
            print("Launching bundled files only, with Packwiz omitted.", flush=True)
        if current_fabric:
            from . import import_launch
            import_launch.align_fabric(ui, tag + suffix)
        start(ui, app, tag + suffix, require_update=suffix == "multimc" and not current_fabric)


def technic_comparison(ui, app):
    with archives.single_pane(ui, app):
        live_archives.exercise(ui, app, provider="technic", after_roundtrip=compare_technic)


def cases(scenario):
    for sample in public.SAMPLES:
        filename, kind, suffix = sample
        if kind == "server":
            continue
        for skip in ((False, True) if suffix == "prism" else (suffix == "polymc",)):
            key = suffix + ("skip" if skip and suffix == "prism" else "")
            yield scenario("modpacks.launch_import_" + key,
                           "Launch " + filename + (" without Packwiz" if skip else "") + " after import and restart",
                           partial(local, sample=sample, skip=skip), manages_app=True, game=True)
        if suffix == "multimc":
            yield scenario("modpacks.launch_import_multimc_current_fabric",
                           "Launch a fresh MultiMC import with the current Packwiz Fabric version applied separately",
                           partial(local, sample=sample, skip=False, current_fabric=True), manages_app=True, game=True)
    yield scenario("modpacks.launch_import_https", "Launch the direct HTTPS Modrinth import after restart",
                   partial(platform_archives.direct, after_import=start), manages_app=True, game=True)
    yield scenario("modpacks.launch_compare_technic", "Compare the original Technic install and its reimported ZIP copy",
                   technic_comparison, manages_app=True, game=True)
    for provider in live_archives.CANDIDATES:
        yield scenario("modpacks.launch_reimport_" + provider, "Launch the " + provider + " ZIP copy after reimport",
                       partial(live_archives.exercise, provider=provider, after_import=start), manages_app=True, game=True)
