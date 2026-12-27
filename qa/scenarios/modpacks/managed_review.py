# SPDX-License-Identifier: GPL-3.0-only
"""Review bundled files and local changes before replacing managed packs."""
import uuid

from . import live_archives, platform_archives
from .archives import action, check, checked, import_file, native, persisted, sample, single_pane
from .pack_prompts import TRUST_TITLE, approve, prompt, review_rows, row


def request_update(ui, ax, key, filename):
    ax.get_by_id("managed-pack-update-file").wait_until_actionable(30)
    control = action(ax, "managed-pack-update-file", "Update From File…")
    control.click()
    native(ui, f"/tmp/{key}/{filename}.mrpack", chooser=ax.get_by_role("AXButton", name="Open"))
    ax.get_by_role("AXButton", name="Update This Instance").click()
    ax.get_by_role("AXButton", name="Update Modpack").click()
    return control


def updated(ax, timeout=60):
    ax.get_by_id("instance-overview-pack-notice", name="Updated the modpack.").wait_until_visible(timeout)


def exercise(ui, app):
    with single_pane(ui, app), sample(ui, app) as (ax, base, key):
        check(ui, base + r"""
            mkdir -p "$dir/overrides/config"
            cp "$src/config/$key" "$dir/overrides/config/$key"
            cd "$dir"
            printf '{"formatVersion":1,"game":"minecraft","versionId":"wool1","name":"%s","files":[],"dependencies":{"minecraft":"1.21.1"}}' "$key" > modrinth.index.json
            zip -qr "$key.mrpack" modrinth.index.json overrides
            sed -i '' 's/wool1/wool2/' modrinth.index.json
            mkdir -p overrides/mods
            printf %s "$tag" > overrides/mods/updated.jar
            zip -qr update.mrpack modrinth.index.json overrides
        """, "Could not prepare synthetic managed packs")
        import_file(ui, ax, f"/tmp/{key}/{key}.mrpack", wait_for_picker=True)
        persisted(ui, app, ax, base, key, mrpack=True)
        installed = base + r"""
            cd "$key"
            game=minecraft
            if test -d .minecraft; then game=.minecraft; fi
        """
        check(ui, installed + r"""
            mkdir -p "$game/saves/Fixture"
            printf %s "$tag" > "$game/saves/Fixture/marker"
        """, "Could not tag the disposable world")
        ax.get_by_id("sidebar-overview").click()
        for accept in (False, True):
            actions = request_update(ui, ax, key, "update")
            dialog = prompt(ax, TRUST_TITLE)
            review_rows(dialog, "mods/updated.jar")
            if accept:
                approve(dialog)
            else:
                action(dialog, "pack-prompt-cancel", "Cancel").click()
                actions.wait_until_actionable(30)
                check(ui, installed + r"""
                    grep -q '"versionId":"wool1"' mrpack/modrinth.index.json
                    test ! -e "$game/mods/updated.jar"
                    test "$(cat "$game/saves/Fixture/marker")" = "$tag"
                """, "Declined managed update modified the original")
        updated(ax)
        ui.stop(app, menu=False)
        ui.launch(app)
        ax.get_by_id("instance/" + key).wait_until_visible(45)
        check(ui, installed + r"""
            grep -q '"versionId":"wool2"' mrpack/modrinth.index.json
            test "$(cat "$game/mods/updated.jar")" = "$tag"
            test "$(cat "$game/saves/Fixture/marker")" = "$tag"
        """, "Approved managed pack or preserved world did not survive restart")


def review_changes(ax, *choices, timeout=40):
    dialog = prompt(ax, "Review Local Changes", timeout)
    for index, (label, use_pack) in enumerate(choices):
        item = row(dialog, index, label)
        checked(item, False)
        if use_pack:
            item.click()
            checked(item, True)
    dialog.get_by_id(f"pack-prompt-item-{len(choices)}").expect_absent()
    return dialog


def verify_hashes(ui, installed, version):
    # Compare against effective archive bytes, including overrides the user declined.
    check(ui, installed + f"version={version}\n" + r"""
        test "$(plutil -extract versionId raw mrpack/modrinth.index.json)" = "wool$version"
        /usr/bin/perl -MJSON::PP -MDigest::SHA -e '
            my ($root, $version) = @ARGV;
            my $hashes = decode_json(do { local $/; <STDIN> });
            for my $folder (qw(overrides client-overrides)) {
                my $dir = "$root/$version/$folder/";
                for my $file (glob("${dir}config/*")) {
                    my $path = substr($file, length($dir));
                    $expected{$path} = Digest::SHA->new(256)->addfile($file)->hexdigest;
                }
            }
            die "Incorrect override baseline" unless encode($hashes) eq encode(\%expected);
            sub encode { JSON::PP->new->canonical->encode(shift) }
        ' "$dir" "$version" < mrpack/override-hashes.json
    """, "Saved override hashes differ from the effective pack files")


def override_conflicts(ui, app):
    with single_pane(ui, app), sample(ui, app) as (ax, base, key):
        check(ui, base + r"""
            mkdir -p "$dir/1/overrides/config" "$dir/1/client-overrides/config"
            cp "$src/config/$key" "$dir/1/overrides/config/"
            cd "$dir/1"
            printf '{"formatVersion":1,"game":"minecraft","versionId":"wool1","name":"%s","files":[],"dependencies":{"minecraft":"1.21.1"}}' "$key" > modrinth.index.json
            for name in edited missing delete removed keep replace restore same updated; do
                printf old > "overrides/config/$name"
            done
            printf client > client-overrides/config/updated
            zip -qr "../$key.mrpack" modrinth.index.json overrides client-overrides
            cd ..
            cp -R 1 2
            cd 2
            sed -i '' 's/wool1/wool2/' modrinth.index.json
            rm overrides/config/delete overrides/config/removed
            for name in keep replace restore same collision updated; do
                printf new > "overrides/config/$name"
            done
            printf newer > client-overrides/config/updated
            zip -qr ../update.mrpack modrinth.index.json overrides client-overrides
            sed -i '' 's/wool2/wool3/' modrinth.index.json
            zip -qr ../repeat.mrpack modrinth.index.json overrides client-overrides
            cd ..
            cp -R 2 3
            cp -R 2 4
            cd 4
            sed -i '' 's/wool3/wool4/' modrinth.index.json
            printf legacy > overrides/config/replace
            zip -qr ../legacy.mrpack modrinth.index.json overrides client-overrides
            sed -i '' 's/"files":\[\]/"files":[{"path":"mods\/missing.jar","hashes":{"sha512":"00"},"downloads":[]}]/' modrinth.index.json
            zip -qr ../broken.mrpack modrinth.index.json overrides client-overrides
        """, "Could not prepare the managed override fixtures")
        import_file(ui, ax, f"/tmp/{key}/{key}.mrpack", wait_for_picker=True)
        persisted(ui, app, ax, base, key, mrpack=True)
        installed = base + r"""
            cd "$key"
            game=minecraft
            if test -d .minecraft; then game=.minecraft; fi
            config="$game/config"
        """
        verify_hashes(ui, installed, 1)
        local_edits = r"""
            for name in edited delete keep replace collision extra; do
                test "$(cat "$config/$name")" = local
            done
            test ! -e "$config/missing" && test ! -e "$config/restore"
            test "$(cat "$config/same")" = new
            test "$(cat "$config/updated")" = client
            test "$(cat "$config/removed")" = old
            test "$(cat "$game/saves/Fixture/marker")" = "$tag"
        """
        check(ui, installed + r"""
            mkdir -p "$game/saves/Fixture"
            printf %s "$tag" > "$game/saves/Fixture/marker"
            for name in edited delete keep replace collision extra; do
                printf local > "$config/$name"
            done
            rm "$config/missing" "$config/restore"
            printf new > "$config/same"
        """ + local_edits, "Could not prepare local edits and deletions")
        ax.get_by_id("sidebar-overview").click()
        conflicts = (
            ("Replace: config/collision", False),
            ("Delete: config/delete", True),
            ("Replace: config/keep", False),
            ("Replace: config/replace", True),
            ("Restore: config/restore", True),
        )
        control = request_update(ui, ax, key, "update")
        dialog = review_changes(ax, *conflicts)
        action(dialog, "pack-prompt-all", "Select All").click()
        for index, (label, _) in enumerate(conflicts):
            checked(row(dialog, index, label), True)
        action(dialog, "pack-prompt-none", "Deselect All").click()
        for index, (label, _) in enumerate(conflicts):
            checked(row(dialog, index, label), False)
        action(dialog, "pack-prompt-cancel", "Cancel").click()
        control.wait_until_actionable(30)
        verify_hashes(ui, installed, 1)
        check(ui, installed + local_edits, "Cancel changed the installed files")
        request_update(ui, ax, key, "update")
        dialog = review_changes(ax, *conflicts)
        action(dialog, "pack-prompt-accept", "Continue").click()
        updated(ax)
        ui.stop(app, menu=False)
        ui.launch(app)
        ax.get_by_id("instance/" + key).click(45)
        ax.get_by_id("sidebar-overview").click()
        merged = r"""
            for name in edited keep collision extra; do
                test "$(cat "$config/$name")" = local
            done
            for name in replace restore same; do
                test "$(cat "$config/$name")" = new
            done
            for name in missing delete removed; do
                test ! -e "$config/$name"
            done
            test "$(cat "$config/updated")" = newer
            test "$(cat "$game/saves/Fixture/marker")" = "$tag"
        """
        verify_hashes(ui, installed, 2)
        check(ui, installed + merged, "Mixed conflict choices did not survive restart")
        request_update(ui, ax, key, "repeat")
        updated(ax)
        verify_hashes(ui, installed, 3)
        check(ui, installed + merged, "Unchanged upstream files replaced local edits or deletions")
        request_update(ui, ax, key, "broken")
        error = "The file 'mods/missing.jar' is missing a download link. This is invalid in the pack format."
        ax.get_by_id("instance-overview-pack-notice", name=error).wait_until_visible(60)
        verify_hashes(ui, installed, 3)
        check(ui, installed + merged, "A failed update changed the original")
        ui.stop(app, menu=False)
        check(ui, installed + 'rm mrpack/override-hashes.json', "Could not simulate an older managed installation")
        ui.launch(app)
        ax.get_by_id("instance/" + key).click(45)
        ax.get_by_id("sidebar-overview").click()
        request_update(ui, ax, key, "legacy")
        dialog = review_changes(ax,
            ("Replace: config/collision", False),
            ("Replace: config/edited", False),
            ("Replace: config/keep", False),
            ("Restore: config/missing", False),
            ("Replace: config/replace", True),
        )
        action(dialog, "pack-prompt-accept", "Continue").click()
        updated(ax)
        ui.stop(app, menu=False)
        verify_hashes(ui, installed, 4)
        check(ui, installed + r"""
            test "$(cat "$config/replace")" = legacy
            test "$(cat "$config/keep")" = local
            test ! -e "$config/missing"
            test "$(cat "$game/saves/Fixture/marker")" = "$tag"
        """, "Older installation did not retain the chosen files and deletions")


def direct_url(ui, app):
    with single_pane(ui, app), live_archives.sample(ui, app, "modrinth") as (ax, base, key):
        ui.stop(app, menu=False)
        check(ui, base + f"uuid={uuid.uuid4().hex}\n" + r"""
            mkdir -p "$key/.minecraft/config" "$key/.minecraft/saves/Fixture" "$key/mrpack"
            cd "$key"
            printf '%s\n' 'InstanceType=OneSix' "name=$key" "uuid=$uuid" 'ManagedPack=true' \
                'ManagedPackType=modrinth' 'ManagedPackID=BYfVnHa7' 'ManagedPackVersionID=QAPack01' \
                'ManagedPackVersionName=Wool fixture' > instance.cfg
            printf '%s' '{"formatVersion":1,"components":[{"uid":"net.minecraft","version":"1.21.1","important":true}]}' > mmc-pack.json
            printf '%s' '{"formatVersion":1,"game":"minecraft","versionId":"wool1","name":"Wool fixture","files":[],"dependencies":{"minecraft":"1.21.1"}}' > mrpack/modrinth.index.json
            printf 'config/%s\n' "$key" > mrpack/overrides.txt
            hash=$(printf old | shasum -a 256 | cut -d' ' -f1)
            printf '{"config/%s":"%s"}' "$key" "$hash" > mrpack/override-hashes.json
            printf local > ".minecraft/config/$key"
            printf %s "$key" > .minecraft/saves/Fixture/marker
        """, "Could not prepare an older managed project for a direct URL update")
        ui.launch(app)
        ax.get_by_id("instance/" + key).click(45)
        ax.get_by_id("sidebar-overview").click()
        ax.get_by_id("managed-pack-update-url").wait_until_actionable(60)
        action(ax, "managed-pack-update-url", "Update From URL…").click()
        link = platform_archives.field(ax, "managed-pack-link", "Modpack download URL")
        link.fill(platform_archives.URL)
        action(ax, "managed-pack-resolve-link", "Check Link").click()
        ax.get_by_id("managed-pack-version/12lXTVh0").expect_selected(60)
        action(ax, "managed-pack-apply", "Update Modpack").click()
        action(ax, "managed-pack-confirm", "Update Modpack").click()
        live_archives.wait_done(ui, ax, "pack-prompt", "launcher-error",
                                "direct URL review", 240, name="Review Local Changes")
        dialog = review_changes(ax, (f"Delete: config/{key}", False))
        action(dialog, "pack-prompt-accept", "Continue").click()
        # The catalog refresh replaces the transient success notice. Wait for
        # the return to Overview, then check the installed version after restart.
        live_archives.wait_done(ui, ax, "managed-pack-open-versions", "launcher-error",
                                "return to Overview", 240, name="Choose Version…")
        live_archives.guest(ui, base, r"""
            for attempt in {1..450}; do
                if grep -Fxq 'ManagedPackVersionID=12lXTVh0' "$key/instance.cfg" 2>/dev/null; then
                    exit 0
                fi
                sleep 1
            done
            exit 1
        """, "The direct update did not commit the selected version", timeout=460)
        ax.get_by_id("managed-pack-update-file", name="Update From File…").wait_until_actionable(60)
        ui.stop(app, menu=False)
        ui.launch(app)
        ax.get_by_id("instance/" + key).click(45)
        check(ui, base + r"""
            cd "$key"
            grep -Fxq 'ManagedPackVersionID=12lXTVh0' instance.cfg
            test "$(cat ".minecraft/config/$key")" = local
            test "$(cat .minecraft/saves/Fixture/marker)" = "$key"
            test "$(shasum ".minecraft/mods/AsyncParticles-3.3.11+1.21.1.jar" | cut -d' ' -f1)" = 52d8dbe80cf49400d8bf4571e7f70dfe21f91273
            /usr/bin/perl -MJSON::PP -MDigest::SHA -e '
                my $hashes = decode_json(do { local $/; <STDIN> });
                die "Removed override retained in baseline" if exists $hashes->{"config/$ARGV[0]"};
                for my $path (keys %$hashes) {
                    my $hash = Digest::SHA->new(256)->addfile(".minecraft/$path")->hexdigest;
                    die "Incorrect installed digest" unless $hash eq $hashes->{$path};
                }
            ' "$key" < mrpack/override-hashes.json
        """, "Direct update lost local changes, the save or the downloaded release")
        ax.get_by_id("sidebar-overview").click()
        ax.get_by_id("managed-pack-update-file").wait_until_actionable(60)
        action(ax, "managed-pack-open-versions", "Choose Version…").click()
        ax.get_by_id("managed-pack-version-search").fill("6.0")
        release = ax.get_by_id("managed-pack-version/12lXTVh0").wait_until_actionable(60)
        release.click()
        release.expect_selected()
        ax.get_by_id("managed-pack-apply", name="Update Modpack").expect_disabled()
