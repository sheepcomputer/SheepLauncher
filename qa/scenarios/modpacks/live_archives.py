# SPDX-License-Identifier: GPL-3.0-only
"""Download public catalog packs in Sheep, with separately opted-in launch checks."""
from contextlib import contextmanager
import re
import subprocess
import time
import traceback
import uuid

from ax import AXError

from ..fixture_files import cleanup_guard
from ..workspace import open_creation
from .archives import action, checked, import_file, preserve_import_settings
from .pack_prompts import default_optional, prompt


CANDIDATES = {
    "modrinth": [("#fabulously-optimized", "Fabulously Optimized"), ("#sop", "Simply Optimized")],
    "atlauncher": [("Lithium", "Lithium"), ("FilmPack", "FilmPack"), ("3RD LIFE", "3RD LIFE")],
    # This pack supplies a verified empty file, datapacks, resources and FancyMenu data.
    "ftb": [("FTB Unstable 1.20: Fabric", "FTB Unstable 1.20: Fabric")],
    "technic": [("#tekkit-2", "Tekkit 2"), ("#tekkitmain", "Tekkit")],
}
LABEL = {"modrinth":"Modrinth", "atlauncher":"ATLauncher", "ftb":"FTB", "technic":"Technic"}


def guest(ui, base, command, step, timeout=180):
    try:
        return ui.shell(base + command, timeout=timeout)
    except subprocess.CalledProcessError as error:
        raise AssertionError(f"{step} (guest status {error.returncode})") from None
    except subprocess.TimeoutExpired:
        raise TimeoutError(step + " timed out") from None


@contextmanager
def sample(ui, app, provider):
    with preserve_import_settings(ui, app, config=True), catalog_fixture(ui, app, provider) as data:
        yield data


@contextmanager
def catalog_fixture(ui, app, provider, *, mock_artwork=False):
    key = "wool" + uuid.uuid4().hex[:12]
    base = f"key={key}\nprovider={provider}\nartwork={LABEL[provider]}\n" + r'''
        set -euo pipefail
        umask 077
        cd "$HOME/SheepQA/sheep/instances"
        test -f ../../.guest-only
        dir=/tmp/$key
        archive="$HOME/$key.zip"
        dst="${key}copy"
    '''
    guest(ui,base,r'''
        for item in "$key" "$dst" "$archive" "$dir"; do [[ ! -e "$item" && ! -L "$item" ]] || exit 70; done
        mkdir "$dir"
        touch "$dir/$key"
        touch "$dir/prior-icons"
        if [[ -d ../icons && ! -L ../icons ]]; then
            find ../icons -name "$artwork-*.png" -type f > "$dir/prior-icons"
        fi
    ''',"Guard new catalog paths")
    try:
        if mock_artwork:
            command = 'SHEEP_MODRINTH_ARTWORK_FIXTURE=1 /bin/bash "$HOME/SheepQA/runtime/guest.sh" sheep'
            ui.app = app
            ui.process = subprocess.Popen([*ui.remote, command], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        else:
            ui.launch(app)
        ax = ui.ax(app)
        ax.get_by_id("pane/0/library").wait_until_visible(60)
        yield ax, base, key
    finally:
        with cleanup_guard(ui):
            if ui.process and ui.process.poll() is None:
                ui.key("esc")
                ui.stop(app, menu=False)
            if getattr(ui, "import_launch_fixture", None):
                from .import_launch import LaunchBlocked
                raise LaunchBlocked("Could not confirm shutdown. Preserved the imported fixture.")
            guest(ui, base, r'''
                [[ -d "$dir" && ! -L "$dir" && -f "$dir/$key" && ! -L "$dir/$key" ]] || exit 70
                if [[ -e "$archive" || -L "$archive" ]]; then
                    [[ -f "$archive" && ! -L "$archive" ]] || exit 70
                    unzip -p "$archive" instance.cfg | grep -Fxq "name=$key"
                    rm -- "$archive"
                fi
                for item in "$key" "$dst"; do
                    if [[ -e "$item" || -L "$item" ]]; then
                        [[ -d "$item" && ! -L "$item" && ! -L "$item/instance.cfg" ]] || exit 70
                        grep -Fxq "name=$item" "$item/instance.cfg"
                        if [[ "$item" == "$key" && ! -L ../icons ]]; then
                            icon=$(sed -n 's/^iconKey=//p' "$item/instance.cfg")
                            file="../icons/$icon.png"
                            if echo "$icon" | grep -Eq "^$artwork-[a-f0-9]{16}$" && [[ -f "$file" && ! -L "$file" && -r "$dir/prior-icons" ]] &&
                                ! grep -Fxq "$file" "$dir/prior-icons"; then
                                rm -- "$file"
                            fi
                        fi
                        rm -rf -- "$item"
                    fi
                done
                rm -rf -- "$dir"
                sync
            ''',"Could not confirm disposable catalog instance cleanup")


def present(locator):
    try:
        locator.wait_until_visible(0)
        return True
    except AXError as e:
        if e.reason in ("missing", "window", "starting"):
            return False
        raise


def check_pack_limit(ui, ax, stage, *keys):
    messages = (
        "The pack server returned HTTP 429.",
        "Could not load the Technic pack. The pack server returned HTTP 429.",
        "Modrinth download failed with HTTP 429 Too Many Requests.",
    )
    limited = getattr(ui, "qa_rate_limited", False) or any(
        present(ax.get_by_id(key, name=message)) for key in keys for message in messages
    )
    words = "" if limited else " ".join(w.casefold() for w, _, _ in ui.words())
    if limited or re.search(r"\b(?:http\s*429|rate limit(?:ed)?|too many requests)\b", words):
        ui.qa_rate_limited = True
        raise RuntimeError(stage + " stopped after a service rate limit")
    return words


def wait_done(ui, ax, key, error, stage, timeout, *, optional_provider=None, reject_prompt=False,
              name=None, separate_catalog_copy=False):
    deadline = time.monotonic() + timeout
    update = time.monotonic() + 45
    separate_requested = False
    while time.monotonic() < deadline:
        if present(ax.get_by_id(key, name=name)):
            return
        if (optional_provider or reject_prompt) and present(ax.get_by_id("pack-prompt")):
            if reject_prompt:
                raise RuntimeError(stage + " opened an unexpected pack prompt")
            if separate_catalog_copy:
                title = "Similar Modpack Found"
                duplicate = ax.get_by_id("pack-prompt", name=title)
                if present(duplicate):
                    if separate_requested:
                        raise AssertionError("The catalog repeated the duplicate decision.")
                    try:
                        chooser = prompt(ax, title)
                        action(chooser, "pack-prompt-create-separate", "Create Separate Instance").click()
                        duplicate.expect_absent(30)
                    except AXError as failure:
                        raise AssertionError("Could not create a separate catalog instance.") from failure
                    print("Selected a separate instance for an existing Modrinth project.", flush=True)
                    separate_requested = True
                    continue
            default_optional(ax, optional_provider)
            optional_provider = None
        if present(ax.get_by_id(error)):
            # Only print known categories, never arbitrary pack messages, paths or links.
            words = check_pack_limit(ui, ax, stage, error)
            kinds = [w for w in ("failed", "download", "request", "invalid", "blocked", "unsupported",
                                  "network", "custom launcher", "components", "resolution", "permission",
                                  "not found", "unavailable", "forbidden", "timeout", "metadata", "manifest",
                                  "resolve", "optional", "version", "hash", "unknown", "review", "error",
                                  "403", "404", "500", "502", "503") if w in words]
            raise RuntimeError(stage + " alert " + ", ".join(kinds))
        if time.monotonic() > update:
            print("Still waiting for " + stage, flush=True)
            update += 45
        time.sleep(.8)
    raise TimeoutError(stage + " timed out")


def submit_install(ax, key, provider, query, title, *, version_name=None):
    print(f"Catalog {provider} query {query} target {title}", flush=True)
    panel = open_creation(ax)
    confirm = panel.get_by_id("confirm-dialog", name="Create Instance")
    confirm.wait_until_actionable(60)
    source = "creation-source/" + provider
    action(panel, source, LABEL[provider]).click()
    panel.get_by_id(source, name=LABEL[provider]+", selected").wait_until_visible()
    confirm.expect_disabled()
    browse_label = f"Browse {LABEL[provider]} modpacks"
    action(panel, "creation-modpack", browse_label).click()
    search = panel.get_by_id("pack-query", name="Search modpacks").wait_until_visible()
    save = panel.get_by_id("creation-save-modpack", name="Choose Modpack")
    save.expect_disabled()
    search.fill(query)
    result = panel.get_by_id("pack-result/0", name=title)
    try:
        result.wait_until_actionable(28)
    except AXError as error:
        if error.reason != "missing" or not present(panel.get_by_id("pack-loading")):
            raise
        panel.get_by_id("pack-loading").expect_absent(timeout=180)
        result.wait_until_actionable(10)
    if not {"AXButton","AXPress","id"}.issubset(result.inspect()):
        raise AssertionError("Missing actionable project result")
    result.click()
    panel.get_by_id("pack-project-name", name=title).wait_until_visible()
    if provider == "modrinth" and query == "#Jkb29YJU":
        alternate = panel.get_by_id("pack-version/1").wait_until_actionable(45)
        alternate.click()
        alternate.expect_checked()
        save.wait_until_actionable(60).click()
        for direction in ("back", "forward", "back", "forward", "back"):
            panel.get_by_id(f"creation-{direction}").wait_until_actionable().click()
        alternate.wait_until_actionable(60).expect_checked()
    version = panel.get_by_id("pack-version/0", name=version_name)
    if provider == "technic" and query == "#sodium-121-minimap":
        version = panel.get_by_id("pack-version/0", name="1.0  ·  Recommended")
        panel.get_by_id("pack-version/1").expect_absent()
    elif provider == "technic":
        build = {"#tekkit-2":"1.2.6", "#tekkitmain":"1.2.9i"}[query]
        version = panel.get_by_id("pack-version/0", name=build + "  ·  Recommended")
        version.wait_until_actionable()
        print(f"Technic Solder {query} version {build} verified via AX", flush=True)
    version.wait_until_actionable()
    print("Checking first catalog version selection", flush=True)
    version.click()
    version.expect_checked()
    if not {"AXRadioButton","AXPress","id"}.issubset(version.inspect()):
        raise AssertionError("Missing pack version AX selection")
    save.wait_until_actionable(60).click()
    panel.get_by_id("creation-modpack", name=browse_label).wait_until_actionable()
    panel.get_by_id("pack-version/0").expect_absent()
    confirm.wait_until_actionable(60)
    if provider == "modrinth" and query == "#Jkb29YJU":
        print("Checking catalog artwork selection", flush=True)
        preview = panel.get_by_id("creation-icon-open", name="Instance icon: Modrinth artwork")
        preview.click()
        focused = panel.within(None)
        focused.get_by_id("creation-icon-choices").wait_until_visible()
        print("Catalog icon menu opened", flush=True)
        artwork = focused.get_by_id("creation-icon-modrinth")
        artwork.expect_checked()
        print("Modrinth artwork selected by default", flush=True)
        grass = focused.get_by_id("creation-icon-default")
        grass.click()
        grass.expect_checked()
        print("Grass artwork selection verified", flush=True)
        artwork.click()
        artwork.expect_checked()
        focused.get_by_id("creation-icon-use").click()
        preview.wait_until_visible()
    panel.get_by_id("creation-instance-name").fill(key)
    print("Catalog project and first version selected, submitting download", flush=True)
    confirm.click()
    return panel, confirm


def install(ui, ax, key, provider, query, title):
    try:
        submit_install(ax, key, provider, query, title)
    except (AXError, RuntimeError, TimeoutError) as error:
        step = next((frame.lineno for frame in traceback.extract_tb(error.__traceback__)
                     if frame.name == "submit_install"), None)
        if step is not None:
            print(f"Catalog selection stopped at submit_install line {step}", flush=True)
        check_pack_limit(ui, ax, "pack catalog", "pack-status", "pack-filter-status", "creation-error")
        markers = (
            ("loading", "pack-loading", None),
            ("no matches", "pack-status", "No matching modpacks."),
            ("connection failed", "pack-status", "Could not load the Technic pack. Could not connect to the pack server."),
            ("retry available", "pack-retry", None),
            ("expected result", "pack-result/0", title),
            ("first result", "pack-result/0", None),
            ("selected project", "pack-project-name", title),
            ("first version", "pack-version/0", None),
        )
        visible = [label for label, key_id, name in markers if present(ax.get_by_id(key_id, name=name))]
        print("Catalog state when selection failed:", ", ".join(visible) or "no recognized state", flush=True)
        raise
    ax.get_by_id("creation-dialog").expect_absent(30)
    optional_provider = provider if provider in ("modrinth", "atlauncher") else None
    wait_done(ui, ax, "instance/"+key, "creation-error", "pack installation", 650,
              optional_provider=optional_provider, separate_catalog_copy=provider == "modrinth")
    ax.get_by_id("instance/"+key).click()
    ax.get_by_id("instance-sidebar", name="Selected instance: "+key).wait_until_visible()


def technic_zip(ui, app):
    with sample(ui, app, "technic") as (ax, base, key):
        install(ui, ax, key, "technic", "#sodium-121-minimap", "Sodium 1.21 + Minimap")
        ui.stop(app, menu=False)
        ui.launch(app)
        ax.get_by_id("instance/" + key, name=key).click(45)
        ax.get_by_id("instance-sidebar", name="Selected instance: " + key).wait_until_visible()
        ui.stop(app, menu=False)
        # Fingerprint the sorted SHA-256 inventory from the reviewed technic.zip.
        guest(ui, base, r'''
            cd "$key"
            test -f instance.cfg && test ! -L instance.cfg && test -f mmc-pack.json && test ! -L mmc-pack.json || exit 1
            grep -Fxq "name=$key" instance.cfg
            test "$(plutil -extract components.0.uid raw mmc-pack.json)" = net.minecraft
            test "$(plutil -extract components.0.version raw mmc-pack.json)" = 1.21
            test "$(plutil -extract components.1.uid raw mmc-pack.json)" = net.fabricmc.fabric-loader
            test "$(plutil -extract components.1.version raw mmc-pack.json)" = 0.15.11
            if test -d minecraft; then cd minecraft; else cd .minecraft; fi
            test -z "$(find bin mods -type l -print -quit)"
            test "$(find bin mods -type f | wc -l)" -eq 7
            inventory=$(find bin mods -type f | LC_ALL=C sort | while IFS= read -r path; do
                shasum -a 256 -- "$path"
            done | shasum -a 256 | cut -d' ' -f1)
            test "$inventory" = 5376f3c3e16cc2cf83fd1c9f3168bfa3d27e8f3854e1d75266a8b894002b21ce
            test ! -e logs/latest.log
        ''', "Single-ZIP catalog install did not preserve the reviewed components and files")
        print("Verified the single Technic release, Fabric loader and all seven source digests after restart.", flush=True)


COBBLEVERSE_CONTENTS = r"""
    /usr/bin/perl - "$key" <<'PERL'
use strict;
use warnings;
use Digest::SHA;
use JSON::PP;

sub open_file {
    my ($path) = @_;
    my @parts = split m{/}, $path, -1;
    my $current = "";
    for my $part (@parts) {
        die if $part eq "" || $part eq "." || $part eq "..";
        $current .= length($current) ? "/$part" : $part;
        die if -l $current;
    }
    die unless -f $path;
    open my $file, '<:raw', $path or die;
    return $file;
}

sub read_json {
    my $file = open_file($_[0]);
    local $/;
    return decode_json(<$file>);
}

my ($instance) = @ARGV;
my $profile = read_json("$instance/mmc-pack.json");
my %components = map { $_->{uid} => $_->{version} } @{$profile->{components}};
die unless ($components{"net.minecraft"} // "") eq "1.21.1"
    && ($components{"net.fabricmc.fabric-loader"} // "") eq "0.19.5";

my $game = -d "$instance/minecraft" ? "$instance/minecraft" : "$instance/.minecraft";
my $bundle = "mods/cobblemon-battle-positions-1.1.3.jar";
my $bundled_hash = Digest::SHA->new(256)->addfile(open_file("$game/$bundle"))->hexdigest;
die unless $bundled_hash eq "d76bbd753763dde4a552d1a86b8bc6ceee9abcb00fa1bd29b6c2e389079437ed";
my $overrides = open_file("$instance/mrpack/overrides.txt");
die unless grep { chomp; $_ eq $bundle } <$overrides>;

my $index = read_json("$instance/mrpack/modrinth.index.json");
my ($checked, $mods) = (0, 0);
for my $entry (@{$index->{files}}) {
    my $path = $entry->{path};
    $path =~ tr{\\}{/};
    die if $path eq $bundle;
    my $env = $entry->{env} // {};
    my $client = %$env ? ($env->{client} // "unsupported") : "required";
    next if $client eq "unsupported";
    $path .= ".disabled" if $client eq "optional";
    my $expected = $entry->{hashes}->{sha512};
    die unless $expected =~ /\A[0-9a-f]{128}\z/i;
    my $actual = Digest::SHA->new(512)->addfile(open_file("$game/$path"))->hexdigest;
    die unless $actual eq lc $expected;
    ++$checked;
    ++$mods if $path =~ m{^mods/.+\.jar$}i;
}
die unless $mods;
print "Minecraft 1.21.1 and Fabric 0.19.5 persisted. Bundled mod SHA-256 and $checked indexed file SHA-512 checks matched.";
PERL
"""


def verify_modrinth_artwork(ui, base):
    # The catalog can supply artwork through either archive path or the project logo.
    # Check the selected release before deciding which result should have persisted.
    result = guest(ui, base, r'''
        icon=$(sed -n 's/^iconKey=//p' "$key/instance.cfg")
        [[ "$icon" =~ ^Modrinth-[a-f0-9]{16}$ ]] || exit 70
        cd "$dir"
        fetch() {
            local attempt status limit=${3:-8388608} seconds=${4:-30}
            for attempt in 1 2 3; do
                if /usr/bin/curl --proto '=https' --http1.1 -fsS --connect-timeout 8 --max-time "$seconds" \
                    --max-filesize "$limit" -A 'SheepLauncher QA' --output "$2" "$1"; then
                    return 0
                else
                    status=$?
                fi
                # Retry interrupted connections only, never an HTTP rejection.
                case "$status" in
                    18|28|52|55|56) sleep "$attempt" ;;
                    *) return "$status" ;;
                esac
            done
            return "$status"
        }
        fetch https://api.modrinth.com/v2/version/3H4vNHWe release.json
        /usr/bin/perl -MJSON::PP -e '
            my $release = decode_json(do {local $/; <>});
            die unless $release->{project_id} eq "Jkb29YJU" && $release->{id} eq "3H4vNHWe";
            my @files = @{$release->{files}};
            my ($pack) = grep { $_->{primary} } @files;
            $pack //= $files[-1];
            die unless $pack->{url} =~ m{^https://cdn[.]modrinth[.]com/data/Jkb29YJU/versions/3H4vNHWe/[^/]+[.]mrpack$}
                && $pack->{hashes}{sha512} =~ /^[a-f0-9]{128}$/
                && $pack->{size} =~ /^[1-9][0-9]*$/ && $pack->{size} <= 2147483648;
            print "$pack->{url}\n$pack->{hashes}{sha512}\n$pack->{size}\n";
        ' release.json > source
        # Use the published byte count, bounded by Sheep's pack archive limit.
        size=$(tail -1 source)
        fetch "$(head -1 source)" release.mrpack "$size" 90
        [[ "$(stat -f %z release.mrpack)" == "$size" ]] || exit 75
        [[ "$(shasum -a 512 release.mrpack | cut -d' ' -f1)" == "$(sed -n '2p' source)" ]] || exit 71
        for file in icon.png overrides/icon.png; do
            if unzip -p release.mrpack "$file" > bundled.png 2>/dev/null &&
                sips -g format bundled.png | grep -q 'format: png'; then
                installed="$HOME/SheepQA/sheep/icons/$icon.png"
                for image in bundled.png "$installed"; do
                    sips -s format png "$image" --out "${image##*/}.normalized.png" >/dev/null
                done
                cmp -s bundled.png.normalized.png "$icon.png.normalized.png" || exit 72
                printf 'Verified bundled Modrinth artwork from %s.' "$file"
                exit 0
            fi
        done
        fetch https://api.modrinth.com/v2/project/Jkb29YJU project.json
        logo=$( /usr/bin/perl -MJSON::PP -MDigest::SHA=sha256_hex -e '
            my $project = decode_json(do {local $/; <>});
            die unless $project->{id} eq "Jkb29YJU" && $project->{icon_url} =~ m{^https://cdn[.]modrinth[.]com/};
            print substr(sha256_hex($project->{icon_url}), 0, 16);
        ' project.json )
        [[ "$icon" == "Modrinth-$logo" ]] || exit 73
        printf 'Verified the Modrinth provider logo fallback for a release without bundled artwork.'
    ''', "Verify persisted artwork against the checksum-verified release and project logo", timeout=480)
    print(result, flush=True)


def bundled_modrinth_artwork(ui, app):
    with preserve_import_settings(ui, app, config=True):
        guest(ui, "", r'''
            set -euo pipefail
            cd "$HOME/SheepQA/sheep"
            [[ -f ../.guest-only && ! -L ../.guest-only && -f sheeplauncher.cfg && ! -L sheeplauncher.cfg ]]
            sed -i '' '/^DownloadGameFilesDuringInstanceCreation=/d' sheeplauncher.cfg
            printf '\nDownloadGameFilesDuringInstanceCreation=false\n' >> sheeplauncher.cfg
        ''', "Disable game prefetch for the synthetic artwork fixture")
        with catalog_fixture(ui, app, "modrinth", mock_artwork=True) as (ax, base, key):
            install(ui, ax, key, "modrinth", "#WoolIcon", "Wool Artwork")
            ui.stop(app, menu=False)
            guest(ui, base, r'''
                grep -Fxq "name=$key" "$key/instance.cfg"
                grep -Fxq 'ManagedPackID=WoolIcon' "$key/instance.cfg"
                grep -Fxq 'ManagedPackVersionID=WoolArt1' "$key/instance.cfg"
                icon=$(sed -n 's/^iconKey=//p' "$key/instance.cfg")
                [[ "$icon" =~ ^Modrinth-[a-f0-9]{16}$ ]] || exit 70
                file="../icons/$icon.png"
                [[ -s "$file" && ! -L "$file" && ! -L ../icons ]] || exit 71
                ! grep -Fxq "$file" "$dir/prior-icons" || exit 72
                cmp -s "$file" "$key/minecraft/expected.png" || exit 73
                [[ -s "$key/minecraft/icon.png" && ! -L "$key/minecraft/icon.png" ]] || exit 74
                ! cmp -s "$file" "$key/minecraft/icon.png" || exit 74
                sips -g format "$file" | grep -q 'format: png'
            ''', "The installed icon must match the bundled root artwork and differ from overrides/icon.png")
            print("Verified that the installed Modrinth icon matches the root image over the override.", flush=True)


def cobbleverse(ui, app):
    bundled_modrinth_artwork(ui, app)
    with sample(ui, app, "modrinth") as (ax, base, key):
        install(ui, ax, key, "modrinth", "#Jkb29YJU", "COBBLEVERSE - Pokemon Adventure [Cobblemon]")
        ui.stop(app, menu=False)
        ui.launch(app)
        ax.get_by_id(f"instance/{key}").click(55)
        ax.get_by_id("instance-sidebar", name=f"Selected instance: {key}").wait_until_visible()
        ui.stop(app, menu=False)
        guest(ui, base, r'''
            [[ -d "$key" && ! -L "$key" && -f "$key/instance.cfg" && ! -L "$key/instance.cfg" ]] || exit 70
            grep -Fxq "name=$key" "$key/instance.cfg"
            grep -Fxq 'ManagedPackType=modrinth' "$key/instance.cfg"
            grep -Fxq 'ManagedPackID=Jkb29YJU' "$key/instance.cfg"
            icon=$(sed -n 's/^iconKey=//p' "$key/instance.cfg")
            echo "$icon" | grep -Eq '^Modrinth-[a-f0-9]{16}$'
            [[ -s "../icons/$icon.png" && ! -L "../icons/$icon.png" ]] || exit 70
            sips -g format "../icons/$icon.png" | grep -q 'format: png'
        ''', "Verify persisted Modrinth project and disposable instance name")
        guest(ui, base, r'''
            grep -Fxq 'ManagedPackVersionID=3H4vNHWe' "$key/instance.cfg"
        ''', "COBBLEVERSE catalog fixture changed or the version ID failed to persist. Expected first version 1.8.1 (3H4vNHWe)")
        print(guest(ui, base, COBBLEVERSE_CONTENTS,
                    "Verify persisted Minecraft and Fabric versions, bundled mod, and indexed downloads"), flush=True)
        verify_modrinth_artwork(ui, base)


COMPARE = r"""
    /usr/bin/perl - "$key" "$dir/zip" "$dst" "$provider" <<'PERL'
use strict;
use warnings;
use File::Find;
use Digest::SHA;
use JSON::PP;
my ($src,$zip,$copy,$provider)=@ARGV;
sub text {
    open my $fh, '<', $_[0] or exit 90;
    local $/;
    return <$fh>;
}
sub components {
    my $profile=decode_json(text("$_[0]/mmc-pack.json"));
    my @parts;
    for my $c (@{$profile->{components}}) {
        my $id=$c->{uid};
        my $v=$c->{version} // "";
        exit 91 unless $id =~ /\A[a-z0-9_.-]+\z/i && $v =~ /\A[a-z0-9_.+-]*\z/i;
        push @parts,"$id=$v";
    }
    return join(" ",sort @parts);
}
sub cfg {
    my $s=text("$_[0]/instance.cfg");
    my %result=$s =~ /^([A-Za-z0-9]+)=(.*)$/mg;
    return \%result;
}
my $a=cfg($src);
my $b=cfg($copy);
my $c=cfg($zip);
exit 92 unless $a->{name} eq $src && $b->{name} eq $copy && $c->{name} eq $src;
exit 93 unless $a->{uuid} && $b->{uuid} && $a->{uuid} ne $b->{uuid} && !$c->{uuid};
for my $field (qw(ManagedPackID ManagedPackType ManagedPackVersionID ManagedPackURL)) {
    exit 94 if $c->{$field} || $b->{$field};
}
if ($provider ne 'technic') {
    exit 95 unless $a->{ManagedPackType} eq $provider && $a->{ManagedPackID} && $a->{ManagedPackVersionID};
}
for my $field (qw(ManagedPackName ManagedPackID ManagedPackVersionName ManagedPackVersionID)){
    my $v=$a->{$field} // "";
    print "$field=$v " if $v =~ /\A[A-Za-z0-9 ._+()\[\]-]{1,90}\z/;
}
my $profile=components($src);
exit 96 unless $profile =~ /net.minecraft=\S+/ && $profile eq components($zip) && $profile eq components($copy);
print "components: $profile\n";
sub inventory {
    my ($root,$source)=@_;
    my $game=(-d "$root/minecraft") ? "$root/minecraft" : "$root/.minecraft";
    exit 97 unless -d $game;
    my (%files,%counts);
    find({no_chdir=>1,wanted=>sub {
        exit 98 if -l $_;
        return unless -f $_;
        my $path=substr($_,length($game)+1);
        my ($folder)=split m{/},$path;
        # Hash every game file, including content outside previously supported categories.
        # Never forward file or folder names except fixed public-pack category labels.
        $folder = "other" unless $folder =~ /\A(?:mods|coremods|nilmods|config|defaultconfigs|kubejs|
            scripts|resourcepacks|texturepacks|shaderpacks|datapacks|resources|fancymenu_data|asm|bin|options\.txt|debug-profile\.json)\z/x;
        open my $fh,'<',$_ or exit 99;
        binmode $fh;
        $files{$path}=Digest::SHA->new(256)->addfile($fh)->hexdigest;
        $counts{$folder}++;
    }},$game);
    if($source) {
        print "Source game files: ",join(" ",map {"$_=$counts{$_}"} sort keys %counts),"\n";
    }
    return \%files;
}
my $files=inventory($src,1);
exit 100 unless grep {m{^(?:mods|coremods|nilmods)/.*\.jar$}i} keys %$files;
if ($provider eq "technic") {
    exit 101 unless exists $files->{"asm/hammercore.xml"} && exists $files->{"bin/modpack.jar"};
}
if ($provider eq "ftb") {
    exit 112 unless $a->{ManagedPackID} eq "109";
    exit 113 unless ($files->{"mods/.gitkeep"} // "") eq Digest::SHA::sha256_hex("");
    for my $dir (qw(datapacks resources fancymenu_data)) {
        exit 102 unless grep {index($_,"$dir/") == 0} keys %$files;
    }
}
if ($provider eq "atlauncher" && $a->{ManagedPackID} eq "Lithium") {
    exit 103 unless exists $files->{"options.txt"};
}
for my $root ($zip,$copy) {
    my $dest=inventory($root,0);
    my $reason = $root eq $zip ? 104 : 108;
    for my $path (keys %$files) {
        if (!exists $dest->{$path}) {
            exit($root eq $zip ? 114 : 115) if $path eq "debug-profile.json";
            exit($reason + 1) if $path eq "options.txt" || $path =~ m{^saves/};
            exit($reason);
        }
        exit($reason + 2) unless $dest->{$path} eq $files->{$path};
    }
    exit($reason + 3) unless scalar(keys %$dest) == scalar(keys %$files);
}
print "SHA-256 matched ",scalar(keys %$files)," game files across source, ZIP, and restarted import (none omitted)";
PERL
"""


COMPARISON_FAILURES = {
    90: "read instance metadata",
    91: "component identifier or version",
    92: "instance names",
    93: "copy identity or exported UUID",
    94: "managed fields retained by ZIP or copy",
    95: "source managed provider, project or version",
    96: "Minecraft or loader component mismatch",
    97: "missing game directory",
    98: "linked file in game directory",
    99: "read game file",
    100: "missing installed mods",
    101: "missing Technic pack data",
    102: "missing FTB pack data",
    103: "missing ATLauncher options",
    104: "ZIP missing source file",
    105: "ZIP missing optional file",
    106: "ZIP changed file digest",
    107: "ZIP unexpected extra file",
    108: "restarted import missing source file",
    109: "restarted import missing optional file",
    110: "restarted import changed file digest",
    111: "restarted import unexpected extra file",
    112: "wrong FTB project",
    113: "missing or changed verified empty FTB file",
    114: "ZIP missing the selected debug display settings",
    115: "restarted import missing the selected debug display settings",
}


def roundtrip(ui, app, ax, base, key, provider):
    print("Real instance installed, opening ZIP export", flush=True)
    action(ax, "sidebar-export-instance", "Export Instance…").click()
    ax.get_by_id("export-instance-dialog", name="Export Instance: "+key).wait_until_visible()
    dialog = ax.within("export-instance-dialog")
    dialog.get_by_id("export-file-tree", name="Individual files").wait_until_visible()
    optional = guest(ui, base, r"""
        game="$key/minecraft"
        if [[ ! -d "$game" ]]; then game="$key/.minecraft"; fi
        [[ -d "$game" && ! -L "$game" ]] || exit 70
        for setting in options.txt debug-profile.json; do
            if [[ -f "$game/$setting" && ! -L "$game/$setting" ]]; then echo "$setting"; fi
        done
        if [[ -d "$game/saves" && ! -L "$game/saves" ]] && [[ -n "$(find "$game/saves" -type f -print)" ]]; then
            echo saves
        fi
    """, "Check optional files in the synthetic pack").splitlines()
    if not set(optional) <= {"options.txt", "debug-profile.json", "saves"}:
        raise AssertionError("Unexpected export category")
    if provider == "atlauncher" and "options.txt" not in optional:
        raise AssertionError("Missing the ATLauncher options fixture")
    for category in optional:
        item = (action(dialog, "export-debug-profile", category, "AXCheckBox")
                if category == "debug-profile.json" else dialog.get_by_role("AXCheckBox", name=category))
        checked(item, False)
        item.click()
        item.expect_checked()
        print("Opted into", category, "for", provider, flush=True)
    action(dialog,"export-instance-confirm","Save ZIP…").click()
    ax.get_by_role("AXButton",name="Save").click()
    try:
        ax.get_by_id("export-instance-dialog").expect_absent(240)
    except AssertionError:
        for message in (
                "Instances with custom launcher components cannot be exported.",
                "Instance archives support standard Minecraft and loader components.",
                "The instance has an invalid Minecraft component profile.",
                "A selected instance file is linked or is not a regular file."):
            if present(dialog.get_by_id("export-instance-error", name=message)):
                raise AssertionError(message) from None
        if present(dialog.get_by_id("export-instance-error")):
            raise AssertionError("Pack export returned an unrecognized alert") from None
        raise
    guest(ui,base,r'''
        [[ -s "$archive" && ! -L "$archive" && -d "$key" && ! -L "$key" ]] || exit 70
        unzip -p "$archive" instance.cfg | grep -Fxq "name=$key"
        mv -n "$archive" "$dir/$dst.zip"
        mkdir "$dir/zip"
        ditto -x -k "$dir/$dst.zip" "$dir/zip"
    ''',"Inspecting exported archive")
    print("Exported archive unpacked, reimporting separately", flush=True)
    import_file(ui, ax, f"/tmp/{key}/{key}copy.zip")
    wait_done(ui,ax,"instance/"+key+"copy","creation-error","ZIP reimport",240)
    ui.stop(app, menu=False)
    ui.launch(app)
    for item in (key,key+"copy"):
        ax.get_by_id("instance/"+item).click(55)
        ax.get_by_id("instance-sidebar",name="Selected instance: "+item).wait_until_visible()
    ui.stop(app,menu=False)
    try:
        comparison = ui.shell(base + COMPARE, timeout=180)
    except subprocess.CalledProcessError as error:
        failure = COMPARISON_FAILURES.get(error.returncode, f"guest status {error.returncode}")
        raise AssertionError(f"Archive comparison failed at {failure}") from None
    except subprocess.TimeoutExpired:
        raise TimeoutError("Archive comparison timed out") from None
    print(comparison, flush=True)


def exercise(ui, app, *, provider, after_import=None, after_roundtrip=None):
    for i, (query,title) in enumerate(CANDIDATES[provider]):
        with sample(ui,app,provider) as (ax,base,key):
            try:
                install(ui,ax,key,provider,query,title)
            except (AXError,RuntimeError,TimeoutError) as exc:
                check_pack_limit(ui, ax, "pack catalog", "pack-status", "pack-filter-status", "creation-error")
                print(f"{provider} attempt for {title}: {exc}", flush=True)
                failed_before_install = guest(ui,base,'if [[ ! -e "$key" && ! -L "$key" ]]; then echo absent; fi',
                                              "Check failed candidate did not commit")
                if (failed_before_install != "absent" or i+1 == len(CANDIDATES[provider])
                        or "timed out" in str(exc) or "rate limit" in str(exc)):
                    raise
                continue
            # Once an instance exists, never hide export or persistence failures with a retry.
            roundtrip(ui,app,ax,base,key,provider)
            if after_import:
                after_import(ui, app, key + "copy")
            if after_roundtrip:
                after_roundtrip(ui, app, base, key)
            return
