# SPDX-License-Identifier: GPL-3.0-only
"""Review bundled files and local changes before replacing managed packs."""
from contextlib import contextmanager
import re
import uuid

from ..instance_content.online_resource_common import public_json
from ..instance_content.resource_project_details import browser

from . import live_archives, managed_label, platform_archives
from .archives import (action, check, checked, held_connection, import_file, mark_cancellation, native, persisted,
                       prepare_archive, sample, single_pane)
from .fixture_downloads import downloads
from .import_page import HTTPS_ERROR
from .pack_prompts import MR_TITLE, TRUST_TITLE, approve, prompt, review_rows, row


def choose_update(ui, ax, key, filename):
    ax.get_by_id("managed-pack-update-file").wait_until_actionable(30)
    control = action(ax, "managed-pack-update-file", "Update From File…")
    control.click()
    native(ui, f"/tmp/{key}/{filename}.mrpack", chooser=ax.get_by_role("AXButton", name="Open"))
    return control


def request_update(ui, ax, key, filename):
    control = choose_update(ui, ax, key, filename)
    ax.get_by_role("AXButton", name="Update This Instance").click()
    ax.get_by_role("AXButton", name="Update Modpack").click()
    return control


def mismatch(ui, app):
    with single_pane(ui, app), sample(ui, app) as (ax, base, key):
        prepare_archive(ui, base, mrpack=True)
        other = key + "-other"
        check(ui, base + r"""
            test ! -e "$key-other" && test ! -L "$key-other" || exit 1
            cd "$dir"
            printf '{"formatVersion":1,"game":"minecraft","versionId":"other2","name":"%s-other","files":[],"dependencies":{"minecraft":"1.21.1"}}' "$key" > modrinth.index.json
            printf %s "$tag" > overrides/config/second-only
            zip -qr "$key-other.mrpack" modrinth.index.json overrides
        """, "Could not prepare the mismatched archive")
        import_file(ui, ax, f"/tmp/{key}/{key}.mrpack", wait_for_picker=True)
        persisted(ui, app, ax, base, key, mrpack=True)
        installed = base + r"""
            game="$key/minecraft"
            if test -d "$key/.minecraft"; then game="$key/.minecraft"; fi
        """
        check(ui, installed + r"""
            mkdir -p "$game/saves/Fixture"
            printf %s "$tag" > "$game/saves/Fixture/marker"
            cp "$key/instance.cfg" "$key/mmc-pack.json" "$dir/"
            cp "$key/mrpack/modrinth.index.json" "$dir/installed.json"
        """, "Could not capture the managed fixture before archive selection")
        unchanged = installed + r"""
            cmp -s "$key/instance.cfg" "$dir/instance.cfg"
            cmp -s "$key/mmc-pack.json" "$dir/mmc-pack.json"
            cmp -s "$key/mrpack/modrinth.index.json" "$dir/installed.json"
            test "$(cat "$game/config/$key")" = "$tag"
            test "$(cat "$game/saves/Fixture/marker")" = "$tag"
            test ! -e "$game/config/second-only"
        """
        try:
            ax.get_by_id("sidebar-overview").click()
            for accept in (False, True):
                control = choose_update(ui, ax, key, other)
                separate = ax.get_by_role("AXButton", name="Import Separate Copy").wait_until_actionable(30)
                ax.get_by_role("AXButton", name="Update This Instance").expect_absent()
                ax.get_by_role("AXButton", name="Update Modpack").expect_absent()
                if not accept:
                    ax.get_by_role("AXButton", name="Cancel").click()
                    separate.expect_absent()
                    control.wait_until_actionable(30)
                    check(ui, unchanged + 'test ! -e "$key-other"', "Canceling the mismatch changed an instance")
                else:
                    separate.click()
                    ax.get_by_id("instance-overview-pack-notice",
                                 name="Imported the pack as a separate instance.").wait_until_visible(60)
            ui.stop(app, menu=False)
            ui.launch(app)
            ax.get_by_id("instance/" + key).wait_until_visible(45)
            ax.get_by_id("instance/" + other).click(45)
            ax.get_by_id("instance-sidebar", name="Selected instance: " + other).wait_until_visible()
            check(ui, unchanged + r"""
                cd "$key-other"
                grep -Fxq "name=$key-other" instance.cfg
                grep -Fq '"versionId":"other2"' mrpack/modrinth.index.json
                grep -Fq "\"name\":\"$key-other\"" mrpack/modrinth.index.json
                game=minecraft
                if test -d .minecraft; then game=.minecraft; fi
                test "$(cat "$game/config/second-only")" = "$tag"
                test ! -e "$game/saves/Fixture/marker"
            """, "The separate import altered the source or did not persist independently")
        finally:
            if ui.process and ui.process.poll() is None:
                ui.stop(app, menu=False)
            check(ui, base + r"""
                if [[ -e "$key-other" || -L "$key-other" ]]; then
                    [[ -d "$key-other" && ! -L "$key-other" ]] || exit 70
                    [[ "$(cat "$key-other"/{.,}minecraft/config/second-only 2>/dev/null || :)" == "$tag" ]] || exit 70
                    rm -rf -- "$key-other"
                fi
            """, "Could not verify ownership of the separate fixture")


def updated(ax, timeout=60):
    ax.get_by_id("instance-overview-pack-notice", name="Updated the modpack.").wait_until_visible(timeout)


def exercise(ui, app):
    with single_pane(ui, app), sample(ui, app) as (ax, base, key):
        check(ui, base + r"""
            mkdir -p "$dir/overrides/config"
            cp "$src/config/$key" "$dir/overrides/config/$key"
            cd "$dir"
            digest=$(printf %s "$tag" | shasum -a 512 | cut -d' ' -f1)
            printf '{"formatVersion":1,"game":"minecraft","versionId":"wool1","name":"%s","files":[{"path":"mods/server-only.jar","hashes":{"sha512":"%s"},"env":{"client":"unsupported","server":"required"},"downloads":["https://example.invalid/server-only.jar"]}],"dependencies":{"minecraft":"1.21.1"}}' "$key" "$digest" > modrinth.index.json
            zip -qr "$key.mrpack" modrinth.index.json overrides
            /usr/bin/perl -MJSON::PP -e '
                my ($digest) = @ARGV;
                my $data = decode_json(do { local $/; <STDIN> });
                my @optional = map { +{path => "mods/$_.jar", hashes => {sha512 => $digest},
                    env => {client => "optional"}, downloads => ["https://example.invalid/$_.jar"]} }
                    ("active", "inactive");
                push @{$data->{files}}, @optional;
                open my $old, ">", "old-index.json" or die;
                print $old encode_json($data);
                close $old or die;
                $data->{files} = \@optional;
                $data->{versionId} = "wool2";
                print encode_json($data);
            ' "$digest" < modrinth.index.json > update.json
            mv update.json modrinth.index.json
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
            mkdir -p "$game/saves/Fixture" "$game/mods"
            test ! -e "$game/mods/server-only.jar"
            printf %s "$tag" > "$game/mods/server-only.jar"
            cp "$dir/old-index.json" mrpack/modrinth.index.json
            printf %s "$tag" > "$game/mods/active.jar"
            printf %s "$tag" > "$game/mods/inactive.jar.disabled"
            printf %s "$tag" > "$game/saves/Fixture/marker"
        """, "Could not tag the disposable world and optional files")
        optional_state = r"""
            test "$(cat "$game/mods/active.jar")" = "$tag"
            test "$(cat "$game/mods/inactive.jar.disabled")" = "$tag"
            test ! -e "$game/mods/active.jar.disabled"
            test ! -e "$game/mods/inactive.jar"
        """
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
                    test "$(cat "$game/mods/server-only.jar")" = "$tag"
                    test "$(cat "$game/saves/Fixture/marker")" = "$tag"
                """ + optional_state, "Declined managed update modified the original")
        updated(ax)
        ui.stop(app, menu=False)
        ui.launch(app)
        ax.get_by_id("instance/" + key).wait_until_visible(45)
        check(ui, installed + r"""
            grep -q '"versionId":"wool2"' mrpack/modrinth.index.json
            test "$(cat "$game/mods/updated.jar")" = "$tag"
            test "$(cat "$game/mods/server-only.jar")" = "$tag"
            test "$(cat "$game/saves/Fixture/marker")" = "$tag"
        """ + optional_state, "Approved managed pack, optional mod choices or preserved world did not survive restart")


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


def indexed_transitions(ui, app):
    """Exercise identical indexed files with changed roles and overlapping override history."""
    from ..launcher_settings.mod_behavior import preferences

    with single_pane(ui, app), preferences(ui, app, ModMetadataDisabled=True), sample(ui, app) as (ax, base, key):
        check(ui, base + r"""
            mkdir -p "$dir/overrides/config"
            cp "$src/config/$key" "$dir/overrides/config/$key"
            cd "$dir"
            for name in retained.cfg promoted.jar demoted.jar; do
                printf '%s-indexed' "$name" > "$name"
            done
            printf bundled > overrides/config/retained.cfg
        """, "Could not prepare the indexed transition fixtures")
        with downloads(ui, base, transitions=True) as port:
            check(ui, base + f"port={port}\n" + r"""
                cd "$dir"
                for version in 1 2; do
                    /usr/bin/perl -MJSON::PP -MDigest::SHA -e '
                        my ($key, $port, $version) = @ARGV;
                        my $index = {formatVersion=>1, game=>"minecraft", name=>$key,
                            versionId=>"wool$version", dependencies=>{minecraft=>"1.21.1"}};
                        my $optional = $version == 1 ? "promoted.jar" : "demoted.jar";
                        for my $file (qw(retained.cfg promoted.jar demoted.jar)) {
                            my $folder = $file eq "retained.cfg" ? "config" : "mods";
                            my $use = $file eq $optional ? "optional" : "required";
                            my $sha = Digest::SHA->new(512)->addfile($file)->hexdigest;
                            push @{$index->{files}}, {path=>"$folder/$file", hashes=>{sha512=>$sha},
                                env=>{client=>$use}, downloads=>["http://127.0.0.1:$port/$file"]};
                        }
                        print encode_json($index);
                    ' "$key" "$port" "$version" > modrinth.index.json
                    if test "$version" = 1; then
                        zip -qr "$key.mrpack" modrinth.index.json overrides
                        unlink overrides/config/retained.cfg
                    else
                        zip -qr update.mrpack modrinth.index.json overrides
                    fi
                done
            """, "Could not assemble the two versions of the indexed pack")
            import_file(ui, ax, f"/tmp/{key}/{key}.mrpack", wait_for_picker=True)
            selection = prompt(ax, MR_TITLE)
            checked(row(selection, 0, "mods/promoted.jar"), False)
            selection.get_by_id("pack-prompt-item-1").expect_absent()
            action(selection, "pack-prompt-accept", "OK").click()
            trust = prompt(ax, TRUST_TITLE)
            review_rows(trust, "config/retained.cfg", "mods/promoted.jar.disabled", "mods/demoted.jar")
            approve(trust)
            persisted(ui, app, ax, base, key, mrpack=True)
            installed = base + r"""
                cd "$key"
                game=minecraft
                if test -d .minecraft; then game=.minecraft; fi
                cmp -s "$dir/retained.cfg" "$game/config/retained.cfg"
                test "$(grep -Fxc /retained.cfg "$dir/requests")" = 1
            """
            before = installed + r"""
                test "$(plutil -extract versionId raw -o - mrpack/modrinth.index.json)" = wool1
                cmp -s "$dir/promoted.jar" "$game/mods/promoted.jar.disabled"
                cmp -s "$dir/demoted.jar" "$game/mods/demoted.jar"
                test ! -e "$game/mods/promoted.jar"
                test ! -e "$game/mods/demoted.jar.disabled"
                grep -Fqx config/retained.cfg mrpack/overrides.txt
            """
            check(ui, before, "The initial optional mod or indexed bytes were incorrect")
            ax.get_by_id("sidebar-overview").click()
            for apply in (False, True):
                button = request_update(ui, ax, key, "update")
                trust = prompt(ax, TRUST_TITLE)
                review_rows(trust, "mods/promoted.jar", "mods/demoted.jar.disabled")
                if apply:
                    approve(trust)
                    updated(ax)
                else:
                    action(trust, "pack-prompt-cancel", "Cancel").click()
                    button.wait_until_actionable(30)
                    check(ui, before, "Cancelling changed the previously installed files")
        ui.stop(app, menu=False)
        ui.launch(app)
        ax.get_by_id("instance/" + key, name=key).wait_until_visible(45)
        check(ui, installed + r"""
            test "$(plutil -extract versionId raw -o - mrpack/modrinth.index.json)" = wool2
            cmp -s "$dir/promoted.jar" "$game/mods/promoted.jar"
            cmp -s "$dir/demoted.jar" "$game/mods/demoted.jar.disabled"
            test ! -e "$game/mods/promoted.jar.disabled"
            test ! -e "$game/mods/demoted.jar"
            for file in promoted.jar demoted.jar; do
                test "$(grep -Fxc "/$file" "$dir/requests")" = 2
            done
            if grep -Fq config/retained.cfg mrpack/overrides.txt; then exit 85; fi
            /usr/bin/perl -MJSON::PP -e '
                my $hashes = decode_json(do { local $/; <STDIN> });
                die if exists $hashes->{"config/retained.cfg"};
            ' < mrpack/override-hashes.json
        """, "Updated file roles or the retained indexed file did not survive restart")


def indexed_overrides(ui, app):
    with single_pane(ui, app), sample(ui, app) as (ax, base, key):
        check(ui, base + r'''
            mkdir -p "$dir/overrides/config"
            cp "$src/config/$key" "$dir/overrides/config/$key"
            cd "$dir"
            for file in kept.cfg replaced.cfg restored.cfg; do
                printf original > "overrides/config/$file"
                printf "%s-downloaded" "$file" > "$file"
            done
            printf '{"formatVersion":1,"game":"minecraft","versionId":"wool1","name":"%s","files":[],"dependencies":{"minecraft":"1.21.1"}}' "$key" > modrinth.index.json
            zip -qr "$key.mrpack" modrinth.index.json overrides
            rm overrides/config/kept.cfg overrides/config/replaced.cfg overrides/config/restored.cfg
        ''', "Could not prepare the base pack with bundled configurations")
        import_file(ui, ax, f"/tmp/{key}/{key}.mrpack", wait_for_picker=True)
        persisted(ui, app, ax, base, key, mrpack=True)
        installed = base + r'''
            cd "$key"
            game=minecraft
            if test -d .minecraft; then game=.minecraft; fi
            config="$game/config"
        '''
        check(ui, installed + r'''
            for file in kept.cfg replaced.cfg restored.cfg; do test "$(cat "$config/$file")" = original; done
            printf local > "$config/kept.cfg"
            printf local > "$config/replaced.cfg"
            rm "$config/restored.cfg"
            cp -p mrpack/override-hashes.json "$dir/baseline"
        ''', "Could not edit and remove the installed overrides")
        ax.get_by_id("sidebar-overview").click()
        with downloads(ui, base) as port:
            check(ui, base + f"port={port}\n" + r'''
                cd "$dir"
                /usr/bin/perl -MJSON::PP -MDigest::SHA -e '
                    my $port = shift;
                    my $data = decode_json(do { local $/; <STDIN> });
                    $data->{versionId} = "wool2";
                    for my $file (qw(kept.cfg replaced.cfg restored.cfg)) {
                        open my $f, "<", $file or die;
                        my $hash = Digest::SHA->new(512)->addfile($f)->hexdigest;
                        push @{$data->{files}}, {path=>"config/$file", hashes=>{sha512=>$hash},
                            downloads=>["http://127.0.0.1:$port/$file"]};
                    }
                    print encode_json($data);
                ' "$port" < modrinth.index.json > next.json
                mv next.json modrinth.index.json
                zip -qr update.mrpack modrinth.index.json overrides
            ''', "Could not convert bundled configurations to indexed downloads")
            choices = (("Replace: config/kept.cfg", False), ("Replace: config/replaced.cfg", True),
                       ("Restore: config/restored.cfg", False))
            for apply in (False, True):
                button = request_update(ui, ax, key, "update")
                trust = prompt(ax, TRUST_TITLE)
                review_rows(trust, "config/kept.cfg", "config/replaced.cfg", "config/restored.cfg")
                approve(trust)
                dialog = review_changes(ax, *choices)
                if apply:
                    action(dialog, "pack-prompt-accept", "Continue").click()
                    updated(ax)
                else:
                    action(dialog, "pack-prompt-cancel", "Cancel").click()
                    button.wait_until_actionable(30)
                    check(ui, installed + r'''
                        cmp -s "$dir/baseline" mrpack/override-hashes.json
                        test "$(plutil -extract versionId raw -o - mrpack/modrinth.index.json)" = wool1
                        test "$(cat "$config/kept.cfg")" = local
                        test "$(cat "$config/replaced.cfg")" = local
                        test ! -e "$config/restored.cfg"
                    ''', "Cancel changed the original overrides or their baseline")
        ui.stop(app, menu=False)
        ui.launch(app)
        ax.get_by_id("instance/" + key, name=key).wait_until_visible(45)
        check(ui, installed + r'''
            test "$(plutil -extract versionId raw -o - mrpack/modrinth.index.json)" = wool2
            test "$(cat "$config/kept.cfg")" = local
            cmp -s "$dir/replaced.cfg" "$config/replaced.cfg"
            test ! -e "$config/restored.cfg"
            for file in kept.cfg replaced.cfg restored.cfg; do
                test "$(grep -Fxc "/$file" "$dir/requests")" -ge 2
            done
        ''', "Reviewed keep, replace and decline-restore decisions did not survive restart")


def override_conflicts(ui, app, *, quit_at_review=False):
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
            test ! -e "$config/missing" && test ! -e "$config/restore" || exit 1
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
        if quit_at_review:
            check(ui, base + r"""
                cp -R "$key" "$dir/baseline"
                stat -f %i "$key" > "$dir/original"
                find . -maxdepth 1 -name '.sheep-pack-*' | sort > "$dir/staging"
            """, "Could not capture the original managed pack")
        control = request_update(ui, ax, key, "update")
        dialog = review_changes(ax, *conflicts)
        if quit_at_review:
            check(ui, base + r"""
                unzip -p "$dir/update.mrpack" modrinth.index.json > "$dir/submitted.json" || exit 84
                test "$(plutil -extract versionId raw -o - "$dir/submitted.json")" = wool2 || exit 85
                matches=0
                for index in .sheep-pack-*/incoming/mrpack/modrinth.index.json; do
                    if test -f "$index" && test ! -L "$index" && cmp -s "$dir/submitted.json" "$index"; then
                        matches=$((matches + 1))
                    fi
                done
                test "$matches" -eq 1
            """, "No active replacement was staged at the review prompt")
            ui.stop(app, menu=False, timeout=35)
            unchanged = base + r"""
                test "$(stat -f %i "$key")" = "$(cat "$dir/original")"
                find . -maxdepth 1 -name '.sheep-pack-*' | sort | cmp -s - "$dir/staging"
                diff -qr "$dir/baseline" "$key" >/dev/null
            """
            check(ui, unchanged, "Quitting left a staged replacement or changed the installed pack")
            ui.launch(app)
            ax.get_by_id("instance/" + key).click(45)
            ax.get_by_id("sidebar-overview").click()
            ax.get_by_id("managed-pack-update-file").wait_until_actionable(30)
            ax.get_by_id("pack-prompt").expect_absent()
            verify_hashes(ui, installed, 1)
            check(ui, installed + local_edits, "Quitting lost a local edit or a saved world")
            check(ui, unchanged, "Restart changed the original instance or left update files behind")
            return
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


def dismiss_direct_download(ui, ax, base):
    action(ax, "managed-pack-update-url", "Update From URL…").click()
    link = platform_archives.field(ax, "managed-pack-link", "Modpack download URL")
    link.fill("http://example.invalid/update.mrpack")
    resolve = action(ax, "managed-pack-resolve-link", "Check Link")
    resolve.click()
    ax.get_by_id("instance-overview-pack-notice", name=HTTPS_ERROR).wait_until_visible()
    resolve.wait_until_actionable()
    with held_connection(ui, base) as url:
        link.fill(url)
        resolve.click()
        ax.get_by_id("instance-overview-pack-notice", name="Downloading the modpack…").wait_until_visible()
        resolve.expect_disabled()
        mark_cancellation(ui, base)
        ui.command_key("w")
        ax.get_by_id("managed-pack-link").expect_absent()
    check(ui, base + r"""
        cd "$key"
        grep -Fxq 'ManagedPackVersionID=QAPack01' instance.cfg
        test "$(cat ".minecraft/config/$key")" = local
        test "$(cat .minecraft/saves/Fixture/marker)" = "$key"
        grep -Fq '"versionId":"wool1"' mrpack/modrinth.index.json
    """, "A rejected or canceled link changed the installed pack")
    print("Rejected an HTTP link and verified that closing the editor released the stalled HTTPS connection.", flush=True)


@contextmanager
def managed_fixture(ui, app):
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
        """, "Could not prepare an older managed project for an update")
        ui.launch(app)
        ax.get_by_id("instance/" + key).click(45)
        ax.get_by_id("sidebar-overview").click()
        ax.get_by_id("managed-pack-update-url").wait_until_actionable(60)
        managed_label(ax, "id", "Pack ID: BYfVnHa7")
        managed_label(ax, "current-version", "Current version: Wool fixture")
        managed_label(ax, "version-id", "Version ID: QAPack01")
        project = ax.get_by_id("managed-pack-project", name="Open Modrinth").wait_until_actionable(45)
        project.run("visible", role="AXLink")
        if not {"id", "AXPress"}.issubset(project.inspect()):
            raise AssertionError("The Modrinth project must expose an actionable project link.")
        yield ax, base, key, project


def catalog_links(ui, app):
    with managed_fixture(ui, app) as (ax, base, key, project):
        project.click()
        browser(ui, "BYfVnHa7", modpack=True)
        releases = public_json(ui, "project/BYfVnHa7/version", include_changelog="false")
        available = []
        for release in releases:
            files = release.get("files") or []
            if not files:
                continue
            file = next((item for item in files if item.get("primary")), files[-1])
            if file["filename"].lower().endswith(".mrpack") and release.get("game_versions"):
                available.append(release)
        if not available:
            raise AssertionError("No public releases available for the managed catalog fixture")
        newest = max(row["date_published"] for row in available)
        first = min(row["id"] for row in available if row["date_published"] == newest)
        if not re.fullmatch(r"[A-Za-z0-9_-]{1,64}", first):
            raise AssertionError("Invalid public release identifier")
        action(ax, "managed-pack-open-versions", "Choose Version…").click()
        ax.get_by_id("managed-pack-version/" + first).expect_selected(60)
        ax.get_by_id("managed-pack-feedback").expect_absent()
        ax.get_by_id("managed-pack-version-search").fill("6.0")
        version = ax.get_by_id("managed-pack-version/12lXTVh0")
        version.click(60)
        version.expect_selected()
        ax.get_by_id("editor-nav-Overview").click()
        change = ax.get_by_id("managed-pack-changelog", name="Open Changelog").wait_until_actionable(30)
        ax.get_by_id("managed-pack-feedback").expect_absent()
        change.run("visible", role="AXLink")
        if not {"id", "AXPress"}.issubset(change.inspect()):
            raise AssertionError("The selected release needs an actionable changelog link")
        change.click()
        browser(ui, "BYfVnHa7", modpack=True, release="12lXTVh0")
        managed_label(ax, "version-id", "Version ID: QAPack01")
        check(ui, base + r"""
            cd "$key"
            grep -Fxq 'ManagedPackVersionID=QAPack01' instance.cfg
            test "$(cat ".minecraft/config/$key")" = local
            test "$(cat .minecraft/saves/Fixture/marker)" = "$key"
            test ! -e .minecraft/mods && test ! -L .minecraft/mods || exit 1
        """, "Inspecting a release altered the installed project")


def broken_catalog_link(ui, ax, base):
    action(ax, "managed-pack-update-url", "Update From URL…").click()
    link = platform_archives.field(ax, "managed-pack-link", "Modpack download URL")
    invalid = platform_archives.URL + "?invalid"
    link.fill(invalid)
    check_link = action(ax, "managed-pack-resolve-link", "Check Link")
    feedback = ax.get_by_id("managed-pack-feedback", name="Modpack status")
    feedback.expect_absent()
    before = (check_link.frame(), link.frame())
    check_link.click()
    message = "Enter a direct HTTPS download link from Modrinth for a .mrpack file."
    ax.get_by_id("instance-overview-pack-notice", name=message).run("visible", 30, role="AXGroup")
    feedback.run("visible", role="AXGroup")
    link.run("value", value=invalid)
    action(ax, "managed-pack-reload", "Reload Versions").wait_until_actionable()
    if before != (check_link.frame(), link.frame()):
        raise AssertionError("A catalog error moved the overview or link controls")
    check(ui, base + r"""
        cd "$key"
        grep -Fxq 'ManagedPackVersionID=QAPack01' instance.cfg
        test "$(cat ".minecraft/config/$key")" = local
        test "$(cat .minecraft/saves/Fixture/marker)" = "$key"
        grep -Fq '"versionId":"wool1"' mrpack/modrinth.index.json
    """, "A rejected catalog link changed the installed project")
    return link


def recover_catalog(ui, ax, base):
    from ..engine import held_engine

    link = broken_catalog_link(ui, ax, base)
    check_link = action(ax, "managed-pack-resolve-link", "Check Link")
    overview = (check_link.frame(), link.frame())
    action(ax, "managed-pack-open-versions", "Choose Version…").click()
    search = ax.get_by_id("managed-pack-version-search").wait_until_visible()
    search.fill("6.0")
    apply = ax.get_by_id("managed-pack-apply", name="Update Modpack")
    apply.expect_disabled()
    reload_versions = action(ax, "managed-pack-reload", "Reload Versions")
    before = (search.frame(), apply.frame())
    with held_engine(ui):
        reload_versions.click()
        loading = ax.get_by_id("managed-pack-loading", name="Loading Modrinth versions…")
        loading.run("visible", role="AXProgressIndicator")
        reload_versions.expect_disabled()
        apply.expect_disabled()
        ax.get_by_id("instance-overview-pack-notice").expect_absent()
        if before != (search.frame(), apply.frame()):
            raise AssertionError("Reloading the catalog moved the version controls")
    loading.expect_absent(90)
    ax.get_by_id("managed-pack-version/12lXTVh0").wait_until_actionable(60)
    reload_versions.expect_absent()
    ax.get_by_id("instance-overview-pack-notice").expect_absent()
    ax.get_by_id("managed-pack-feedback").expect_absent()
    search.run("value", value="6.0")
    if before != (search.frame(), apply.frame()):
        raise AssertionError("A successful catalog reload moved the version controls")
    action(ax, "history-back", "Back").click()
    check_link.wait_until_actionable()
    ax.get_by_id("managed-pack-feedback").expect_absent()
    if overview != (check_link.frame(), link.frame()):
        raise AssertionError("Clearing the catalog error moved the Overview controls")
    action(ax, "history-forward", "Forward").click()
    search.run("value", value="6.0")


def direct_url(ui, app, *, catalog=False):
    with managed_fixture(ui, app) as (ax, base, key, _):
        if catalog:
            recover_catalog(ui, ax, base)
            row = ax.get_by_id("managed-pack-version/12lXTVh0").wait_until_actionable(60)
            if not {"AXStaticText", "id", "AXPress"}.issubset(row.inspect()):
                raise AssertionError("The managed release lacks an actionable, identified list option.")
            row.click()
            row.expect_selected()
            action(ax, "managed-pack-apply", "Update Modpack").click()
            action(ax, "managed-pack-cancel", "Cancel").click()
            ax.get_by_id("managed-pack-confirm").expect_absent()
            row.expect_selected()
            check(ui, base + r"""
                cd "$key"
                grep -Fxq 'ManagedPackVersionID=QAPack01' instance.cfg
                test "$(cat ".minecraft/config/$key")" = local
                test "$(cat .minecraft/saves/Fixture/marker)" = "$key"
                test ! -e .minecraft/mods && test ! -L .minecraft/mods || exit 1
                grep -Fq '"versionId":"wool1"' mrpack/modrinth.index.json
            """, "Canceling the selected catalog update changed the installed pack")
        else:
            dismiss_direct_download(ui, ax, base)
            ax.get_by_id("sidebar-overview").click()
            ax.get_by_id("managed-pack-update-url").wait_until_actionable(60)
            link = broken_catalog_link(ui, ax, base)
            link.fill(platform_archives.URL)
            action(ax, "managed-pack-resolve-link", "Check Link").click()
        ax.get_by_id("managed-pack-version/12lXTVh0").expect_selected(60)
        action(ax, "managed-pack-apply", "Update Modpack").click()
        action(ax, "managed-pack-confirm", "Update Modpack").click()
        live_archives.wait_done(ui, ax, "pack-prompt", "launcher-error",
                                "managed update review", 240, name="Review Local Changes")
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
        """, "The update did not commit the selected version", timeout=460)
        ax.get_by_id("managed-pack-update-file", name="Update From File…").wait_until_actionable(60)
        managed_label(ax, "version-id", "Version ID: 12lXTVh0")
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
        """, "Update lost local changes, the save or the downloaded release")
        ax.get_by_id("sidebar-overview").click()
        ax.get_by_id("managed-pack-update-file").wait_until_actionable(60)
        managed_label(ax, "version-id", "Version ID: 12lXTVh0")
        action(ax, "managed-pack-open-versions", "Choose Version…").click()
        ax.get_by_id("managed-pack-version-search").fill("6.0")
        release = ax.get_by_id("managed-pack-version/12lXTVh0").wait_until_actionable(60)
        release.click()
        release.expect_selected()
        ax.get_by_id("managed-pack-apply", name="Update Modpack").expect_disabled()
