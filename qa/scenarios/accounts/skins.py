# SPDX-License-Identifier: GPL-3.0-only
"""Signed-in skin wardrobe checks with disposable local fixtures."""
import base64
from contextlib import contextmanager
import struct
import subprocess
import time
import uuid
import zlib

from ax import AXError
from . import verify_profiles
from .launch_account import account_window, stop


def png(tag, height=64):
    def chunk(kind, data):
        return (struct.pack(">I", len(data)) + kind + data
                + struct.pack(">I", zlib.crc32(kind + data)))

    color = bytes.fromhex(tag)
    rows = b"".join(b"\0" + (color[row % 16:] + color[:row % 16]) * 16
                    for row in range(height))
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", 64, height, 8, 6, 0, 0, 0))
            + chunk(b"IDAT", zlib.compress(rows)) + chunk(b"IEND", b""))


LIBRARY = r'''
    set -euo pipefail
    umask 077
    cd "$HOME/SheepQA"
    test -f .guest-only && test -d sheep && test ! -L sheep || exit 61
    cfg=sheep/sheeplauncher.cfg
    test -f "$cfg" && test -r "$cfg" && test ! -L "$cfg" || exit 61
    # The fixture is limited to the default skins directory in QA's guest data.
    if grep '^SkinsDir=' "$cfg" | grep -qv '^SkinsDir=skins$'; then exit 61; fi
    skins=sheep/skins
    test ! -L "$skins"
    index="$skins/index.json"
    guard=".qa-skins-$tag"
    source="$guard/$original.png"
    picker_input="$HOME/$original.png"
    old="$skins/$original.png"
    new="$skins/$renamed.png"

    absent() { test ! -e "$1" && test ! -L "$1"; }
    owned() { test -f "$1" && test ! -L "$1" && cmp -s "$source" "$1"; }
    inventory() {
        find "$skins" -maxdepth 1 -type f -name '*.png' ! -name "$original.png" \
            ! -name "$renamed.png" -exec shasum -a 256 {} + | LC_ALL=C sort
    }
    metadata() {
        if absent "$index"; then
            printf '{}'
            return
        fi
        test -f "$index" && test ! -L "$index" || return 61
        /usr/bin/perl -MJSON::PP -e '
            local $/;
            my ($old, $new) = splice @ARGV, 0, 2;
            my $index = decode_json(<>);
            die unless ref($index) eq "HASH" && ref($index->{skins}) eq "ARRAY";
            $index->{skins} = [grep {
                !defined($_->{name}) || ($_->{name} ne $old && $_->{name} ne $new)
            } @{$index->{skins}}];
            delete $index->{skins} if !@{$index->{skins}};
            print JSON::PP->new->canonical->encode($index);
        ' "$original" "$renamed" "$index"
    }
'''


def guest(ui, script, message):
    try:
        return ui.shell(script)
    except (subprocess.CalledProcessError, subprocess.TimeoutExpired):
        raise RuntimeError(message) from None


# Public Minecraft sample texture. Its content hash also names the direct URL.
TEXTURE = "d5c4ee5ce20aed9e33e866c66caa37178606234b3721084bf01d13320fb2eb3f"


@contextmanager
def fixture(ui, *, seeded=False, use_picker=False, invalid=False, remote=None):
    tag = uuid.uuid4().hex
    original = remote or f"wool-{tag}-slim"
    renamed = f"wool-{tag}-edited"
    base = f"tag={tag}\noriginal={original}\nrenamed={renamed}\n" + LIBRARY
    if remote:
        if remote not in ("MHF_Steve", TEXTURE):
            raise ValueError("Unknown public sample")
        base += f'owned() {{ test -f "$1" && test ! -L "$1" && test "$(shasum -a 256 "$1" | cut -d" " -f1)" = {TEXTURE}; }}\n'
    previous_guard = getattr(ui, "qa_fixture_blocked", False)
    ui.qa_fixture_blocked = True
    guest(ui, base + r'''
        mkdir -p "$skins"
        absent "$old" && absent "$new" && absent "$picker_input" && test ! -L "$index" || exit 62
        mkdir "$guard"
        (set -C; printf '%s' "$tag" > "$guard/owner")
    ''', "Could not reserve unique guest skin fixture names.")
    safe = base + r'''
        test -d "$guard" && test ! -L "$guard" && test ! -L "$guard/owner" || exit 63
        test -d "$skins" && test -f "$guard/owner" && test "$(cat "$guard/owner")" = "$tag" || exit 63
    '''
    ui.qa_fixture_blocked = previous_guard
    try:
        payload = base64.b64encode(png(tag, 16 if invalid else 64)).decode("ascii")
        guest(ui, safe + f'printf %s {payload} | base64 -D > "$source"\n' + r'''
            inventory > "$guard/inventory"
            metadata > "$guard/metadata"
            if ! absent "$index"; then cp -p "$index" "$guard/index"; fi
            touch "$guard/ready"
        ''' + ('(set -C; cat "$source" > "$old")\n' if seeded else '')
              + ('(set -C; cat "$source" > "$picker_input")\n' if use_picker else ''),
              "Could not prepare the synthetic PNG and skin library baseline.")
        yield safe, original, renamed, f"~/{original}.png"
    finally:
        previous_guard = ui.qa_fixture_blocked
        ui.qa_fixture_blocked = True
        stop(ui)
        guest(ui, safe + r'''
            if /usr/sbin/lsof -a -c SheepLauncher -t sheep/.sheep-frontend.lock >/dev/null 2>&1; then exit 65; fi
            for path in "$old" "$new" "$picker_input" "$guard/alternate.png"; do
                if ! absent "$path"; then
                    owned "$path" || exit 64
                    rm -- "$path"
                fi
            done
            if test -f "$guard/ready"; then
                metadata | cmp -s - "$guard/metadata"
                if test -f "$guard/index"; then
                    if ! cmp -s "$index" "$guard/index"; then
                        replacement="$skins/.qa-index-$tag"
                        absent "$replacement"
                        cp -p "$guard/index" "$replacement"
                        mv -f "$replacement" "$index"
                    fi
                    cmp -s "$index" "$guard/index"
                elif ! absent "$index"; then
                    rm -- "$index"
                    absent "$index"
                fi
                inventory | cmp -s - "$guard/inventory"
            fi
            rm -f -- "$source" "$guard/inventory" "$guard/metadata" "$guard/index" \
                "$guard/appearance" "$guard/new-id" "$guard/ready" "$guard/owner"
            rmdir "$guard"
        ''', "Could not safely clean up the guest skin fixture or confirm library preservation.")
        ui.qa_fixture_blocked = previous_guard


def library_state(ui, base, state):
    paths = {
        "absent": 'absent "$old" && absent "$new"',
        "original": 'owned "$old" && absent "$new"',
        "renamed": 'absent "$old" && owned "$new"',
    }
    guest(ui, base + paths[state] + ' || exit 65\ninventory | cmp -s - "$guard/inventory"\n',
          f"Expected the synthetic skin library state to be {state}.")


def unchanged_index(ui, base):
    guest(ui, base + r'''
        if test -f "$guard/index"; then
            test -f "$index" && test ! -L "$index" && cmp -s "$index" "$guard/index"
        else
            absent "$index"
        fi
    ''', "Cancellation or validation changed the persisted skin index.")


def role(element, *expected):
    element.wait_until_visible()
    if not set(expected).issubset(element.inspect()):
        raise AssertionError("Skin control has an unexpected accessibility role or action.")
    return element


def button(ax, identifier, label):
    return role(ax.get_by_id(identifier, name=label), "AXButton", "id", "AXPress")


def open_skins(ui):
    ax = account_window(ui)
    ax.get_by_role("AXButton", "Signed In, Default Account").click()
    ax.get_by_id("skin-tab", name="Skins").expect_checked()
    ax.get_by_id("import-skin", name="Import Skin").wait_until_actionable(30)
    verify_profiles(ui)
    return ax


def prompt(ax, action, label, title, submit):
    button(ax, action, label).click()
    role(ax.get_by_id("skin-prompt", name=title), "AXGroup", "id")
    scoped = ax.within("skin-prompt")
    return (button(scoped, "skin-cancel", "Cancel"),
            button(scoped, "skin-confirm", submit))


def notice(ax, message):
    role(ax.get_by_id("skin-notice", name=message), "id")


def skin_item(ax, name):
    # Saved item IDs are assigned by the wardrobe. Resolve the unique synthetic
    # name, then require the row to expose an identifier and an actionable role.
    return role(ax.get_by_role("AXRadioButton", name), "AXRadioButton", "id", "AXPress")


def model_is_slim(ax):
    role(ax.get_by_id("skin-slim", name="Slim"), "AXRadioButton", "id", "AXPress").expect_checked()


def picker(ui, ax, path=None):
    button(ax, "import-skin", "Import Skin").click()
    cancel = ax.get_by_role("AXButton", "Cancel")
    try:
        cancel.wait_until_actionable(3)
    except AXError as error:
        if error.reason not in ("missing", "unsupported", "window"):
            raise
        print(f"Sheep native skin picker uses keyboard input ({error.reason})", flush=True)
        ui.wait("Cancel", exact=True)
        if path is None:
            ui.key("esc")
            return
    else:
        if path is None:
            cancel.click()
            return
        print("Sheep native skin picker uses Go to Folder keyboard navigation", flush=True)

    ui.command_key("shift-g")
    time.sleep(.4)
    ui.command_key("a")
    ui.key("shift-`")
    ui.type(path.removeprefix("~"))
    time.sleep(.8)
    ui.key("enter")
    time.sleep(.8)
    ui.key("enter")


def file_import(ui, ax, base, original, path, *, invalid):
    if not invalid:
        picker(ui, ax)
        library_state(ui, base, "absent")
        unchanged_index(ui, base)
    picker(ui, ax, path)
    if invalid:
        notice(ax, "Choose a 64 × 64 or 64 × 32 Minecraft PNG skin.")
        library_state(ui, base, "absent")
        unchanged_index(ui, base)
    else:
        notice(ax, "Skin saved.")
        skin_item(ax, original).expect_checked()
        model_is_slim(ax)
        preview = ax.get_by_id("skin-preview", name="Skin Preview").wait_until_visible()
        reset = ax.get_by_id("reset-view", name="Reset View")
        reset.expect_disabled()
        preview.focus()
        ui.key("right")
        reset.wait_until_actionable().click()
        reset.expect_disabled()
        library_state(ui, base, "original")
        stop(ui)
        ax = open_skins(ui)
        item = skin_item(ax, original)
        item.click()
        item.expect_checked()
        model_is_slim(ax)
        library_state(ui, base, "original")


def remote_import(ui, app, *, player):
    name = "MHF_Steve" if player else TEXTURE
    with fixture(ui, remote=name) as (base, _, _, _):
        ax = open_skins(ui)
        action, label, title = (("skin-player", "Player", "Import from player") if player
                                else ("skin-url", "URL", "Import from URL"))
        _, confirm = prompt(ax, action, label, title, "Import")
        source = name if player else f"https://textures.minecraft.net/texture/{TEXTURE}"
        ax.within("skin-prompt").get_by_id("skin-input").fill(source)
        confirm.click()
        ax.get_by_id("skin-notice", name="Skin saved.").wait_until_visible(55)
        skin_item(ax, name).expect_checked()
        library_state(ui, base, "original")
        stop(ui)
        ax = open_skins(ui)
        skin_item(ax, name).click()
        skin_item(ax, name).expect_checked()
        library_state(ui, base, "original")


def rejected_input(ui, ax, base, *, player):
    if player:
        action, label = "skin-player", "Player"
        title, field_label = "Import from player", "Minecraft player name"
        invalid = "wool player!"
        warning = "Enter a Minecraft player name of up to 16 letters, digits or underscores."
    else:
        action, label = "skin-url", "URL"
        title, field_label = "Import from URL", "HTTPS skin URL"
        invalid = "file:///sheep-qa-synthetic.png"
        warning = "Enter a direct HTTPS link to a PNG skin."
    cancel, _ = prompt(ax, action, label, title, "Import")
    cancel.click()
    ax.get_by_id("skin-prompt").expect_absent()
    library_state(ui, base, "absent")
    unchanged_index(ui, base)
    _, confirm = prompt(ax, action, label, title, "Import")
    field = role(ax.within("skin-prompt").get_by_id("skin-input", name=field_label), "AXTextField", "id")
    field.fill(invalid)
    confirm.click()
    notice(ax, warning)
    field.run("value", value=invalid)
    ui.key("esc")
    ax.get_by_id("skin-prompt").expect_absent()
    library_state(ui, base, "absent")
    unchanged_index(ui, base)


def export_skin(ui, ax, base, original):
    item = skin_item(ax, original)
    item.click()
    item.expect_checked()
    model_is_slim(ax)
    classic = role(ax.get_by_id("skin-classic", name="Classic"), "AXRadioButton", "id", "AXPress")
    classic.click()
    classic.expect_checked()
    ax.get_by_id("skin-slim").click()
    model_is_slim(ax)
    output = base + r'''
        destination="$HOME/$original-export"
        copy="$destination/$original-Slim.png"
    '''
    previous_guard = ui.qa_fixture_blocked
    ui.qa_fixture_blocked = True
    guest(ui, output + 'absent "$destination" && mkdir "$destination"\n',
          "Could not reserve a synthetic skin export folder.")
    output += 'test -d "$destination" && test ! -L "$destination" || exit 67\n'
    save = button(ax, "save-skin", "Save Skin")

    def panel():
        save.click()
        cancel = ax.get_by_role("AXButton", "Cancel")
        try:
            cancel.wait_until_actionable(3)
        except AXError as error:
            if error.reason not in ("missing", "unsupported", "window"):
                raise
            ui.wait("Cancel", exact=True)
            return None
        return cancel

    try:
        cancel = panel()
        if cancel is None:
            print("Used native Save dialog keyboard cancellation", flush=True)
            ui.key("esc")
        else:
            cancel.click()
        save.wait_until_actionable()
        guest(ui, output + 'absent "$copy"', "Cancelling Save created a PNG.")
        library_state(ui, base, "original")
        panel()
        print("Using native Go to Folder navigation in the Save dialog", flush=True)
        ui.command_key("shift-g")
        time.sleep(.4)
        ui.command_key("a")
        ui.key("shift-`")
        ui.type("/" + original + "-export/")
        time.sleep(.8)
        ui.key("enter")
        time.sleep(.8)
        ui.key("enter")
        notice(ax, "Saved a copy of the skin.")
        guest(ui, output + 'owned "$copy"', "Exported PNG differs from the selected synthetic skin.")
        library_state(ui, base, "original")
        unchanged_index(ui, base)
        stop(ui)
        ax = open_skins(ui)
        skin_item(ax, original).click()
        model_is_slim(ax)
        guest(ui, output + 'owned "$copy"', "Exported PNG changed after restart.")
        library_state(ui, base, "original")
        unchanged_index(ui, base)
    finally:
        guest(ui, output + r'''
            if ! absent "$copy"; then owned "$copy" || exit 67; rm -- "$copy"; fi
            rmdir "$destination"
        ''', "Could not safely remove the synthetic export.")
        ui.qa_fixture_blocked = previous_guard


def rename_quit(ui, ax, base, original, renamed):
    from ..engine import held_engine

    clean = base + r'''
        for pending in "$skins"/.sheep-skin-*; do
            absent "$pending" || exit 67
        done
    '''
    guest(ui, clean, "A skin operation was already in progress.")

    def begin(ax):
        skin_item(ax, original).click()
        skin_item(ax, original).expect_checked()
        model_is_slim(ax)
        _, confirm = prompt(ax, "skin-rename", "Rename", "Rename skin", "Rename")
        ax.within("skin-prompt").get_by_id("skin-input", name="New skin name").fill(renamed)
        confirm.click()
        guest(ui, base + r'''
            for attempt in {1..100}; do
                if absent "$old" && owned "$new"; then
                    for pending in "$skins"/.sheep-skin-*; do
                        if owned "$pending"; then exit 0; fi
                    done
                fi
                sleep .05
            done
            exit 68
        ''', "The original skin was never staged for renaming.")
        unchanged_index(ui, base)

    with held_engine(ui, operation="stage-skin-rename"):
        begin(ax)
        guest(ui, base + r'''
            owned "$new" && absent "$guard/alternate.png" && absent "$guard/new-id" || exit 70
            (set -C; cat "$source" > "$guard/alternate.png")
            mv -f "$guard/alternate.png" "$new"
            stat -f '%d:%i' "$new" > "$guard/new-id"
        ''', "Could not swap the tagged destination with a byte-identical PNG.")
    notice(ax, "The selected file changed. Reopen the skin library and try again.")
    ax.within("skin-prompt").get_by_id("skin-cancel").click()
    stop(ui)
    for restart in (False, True):
        if restart:
            ax = open_skins(ui)
            skin_item(ax, original).click()
            model_is_slim(ax)
        unchanged_index(ui, base)
        guest(ui, clean + r'''
            owned "$old" && owned "$new" || exit 71
            stat -f '%d:%i' "$new" | cmp -s - "$guard/new-id"
        ''', "A competing skin was changed or the original was not restored.")
    stop(ui)
    guest(ui, base + r'''
        owned "$new" && stat -f '%d:%i' "$new" | cmp -s - "$guard/new-id" || exit 72
        rm -- "$new" "$guard/new-id"
    ''', "Could not verify and remove the competing synthetic skin.")
    ax = open_skins(ui)
    with held_engine(ui, operation="stage-skin-rename"):
        begin(ax)
        ui.stop("sheep", menu=False, timeout=30)
    for restart in (False, True):
        if restart:
            ax = open_skins(ui)
            ax.get_by_role("AXRadioButton", original).expect_absent()
            skin_item(ax, renamed).click()
            skin_item(ax, renamed).expect_checked()
            model_is_slim(ax)
        library_state(ui, base, "renamed")
        guest(ui, clean + r'''
            test -f "$index" && test ! -L "$index" || exit 69
            /usr/bin/perl -MJSON::PP -e '
                local $/;
                my ($old, $new) = splice @ARGV, 0, 2;
                my @skins = @{decode_json(<>)->{skins}};
                die if grep { ($_->{name} // "") eq $old } @skins;
                my @saved = grep { ($_->{name} // "") eq $new } @skins;
                die unless @saved == 1 && $saved[0]->{model} eq "SLIM";
            ' "$original" "$renamed" "$index"
        ''', "The skin file and model index did not finish together on quit.")


def local_edit(ui, ax, base, original, renamed, *, delete):
    action, label = ("skin-delete", "Delete") if delete else ("skin-rename", "Rename")
    control = ax.get_by_id(action, name=label)
    control.wait_until_visible().expect_disabled()
    item = skin_item(ax, original)
    item.click()
    item.expect_checked()
    model_is_slim(ax)
    title = f"{label} skin"
    cancel, _ = prompt(ax, action, label, title, label)
    cancel.click()
    ax.get_by_id("skin-prompt").expect_absent()
    library_state(ui, base, "original")
    unchanged_index(ui, base)
    _, confirm = prompt(ax, action, label, title, label)
    if not delete:
        field = role(ax.within("skin-prompt").get_by_id("skin-input", name="New skin name"),
                     "AXTextField", "id")
        field.run("value", value=original)
        field.fill(renamed)
    alternate = base64.b64encode(png(uuid.uuid4().hex)).decode("ascii")
    swap = base + 'replacement="$guard/changed.png"\n'
    guest(ui, swap + f'(set -C; printf %s {alternate} | base64 -D > "$replacement")\n' + r'''
        owned "$old" && ! cmp -s "$source" "$replacement" || exit 66
        cp "$replacement" "$old"
    ''', "Could not replace the tagged skin while confirmation was open.")
    try:
        confirm.click()
        notice(ax, "The selected file changed. Reopen the skin library and try again.")
        if not delete:
            ax.within("skin-prompt").get_by_id("skin-input").run("value", value=renamed)
            button(ax.within("skin-prompt"), "skin-cancel", "Cancel").click()
        ax.get_by_id("skin-prompt").expect_absent()
        skin_item(ax, original).expect_checked()
        unchanged_index(ui, base)
    finally:
        guest(ui, swap + r'''
            test -f "$old" && test ! -L "$old" && absent "$new" || exit 66
            test -f "$replacement" && test ! -L "$replacement" && cmp -s "$replacement" "$old" || exit 66
            cp "$source" "$old"
            rm -- "$replacement"
        ''', "A stale skin action changed the replacement or created another file.")
    library_state(ui, base, "original")
    stop(ui)
    ax = open_skins(ui)
    skin_item(ax, original).click()
    skin_item(ax, original).expect_checked()
    _, confirm = prompt(ax, action, label, title, label)
    if not delete:
        ax.within("skin-prompt").get_by_id("skin-input").fill(renamed)
    confirm.click()
    notice(ax, "Skin deleted." if delete else "Skin saved.")
    ax.get_by_role("AXRadioButton", original).expect_absent()
    state = "absent" if delete else "renamed"
    library_state(ui, base, state)
    stop(ui)
    ax = open_skins(ui)
    ax.get_by_role("AXRadioButton", original).expect_absent()
    if not delete:
        item = skin_item(ax, renamed)
        item.click()
        item.expect_checked()
        model_is_slim(ax)
    library_state(ui, base, state)


APPEARANCE = r'''
    account=sheep/accounts.json
    test -s "$account" && test ! -L "$account" || exit 66
    active=
    i=0
    while kind=$(plutil -extract "accounts.$i.type" raw "$account" 2>/dev/null); do
        if [[ "$kind" == MSA && $(plutil -extract "accounts.$i.active" raw "$account" 2>/dev/null || true) == true ]]; then
            test -z "$active"
            active=$i
        fi
        i=$((i+1))
    done
    test -n "$active"
    appearance_digest() {
        local skin
        skin=$(plutil -extract "accounts.$active.profile.skin" json -o - "$account" |
            /usr/bin/perl -MJSON::PP -e 'local $/; print JSON::PP->new->canonical->encode(decode_json(<>))'
        ) || return 66
        {
            printf '%s\n' "$tag"
            printf '%s\n' "$skin"
            plutil -extract "accounts.$active.profile.cape" raw "$account" 2>/dev/null || true
        } | shasum -a 256
    }
'''


def preview(ui, app):
    from io import BytesIO
    from PIL import Image, ImageChops
    from ..workspace import pointer_scale

    def different(a, b):
        delta = ImageChops.difference(a, b).convert("L")
        return sum(delta.histogram()[10:]) / (delta.width * delta.height)

    with fixture(ui, seeded=True) as (base, original, _, _):
        ax = open_skins(ui)
        guest(ui, base + APPEARANCE + 'appearance_digest > "$guard/appearance"\n',
              "Could not capture the profile appearance inside the guest.")
        item = skin_item(ax, original)
        item.click()
        item.expect_checked()
        model_is_slim(ax)
        image = ax.get_by_id("skin-preview", name="Skin Preview")
        image.run("visible", role="AXImage", timeout=25)
        scale = pointer_scale(ui)
        x, y, width, height = image.frame()
        if width < 80 or height < 100:
            raise AssertionError("The synthetic skin preview is too small to inspect")
        box = tuple(value * scale for value in (x + 8, y + 8, x + width - 8, y + height - 8))

        def settled(reference=None):
            prior = None
            since = time.monotonic()
            deadline = since + 16
            while time.monotonic() < deadline:
                time.sleep(.3)
                ui.words()
                with Image.open(BytesIO(ui.frame)) as frame:
                    current = frame.crop(box).convert("RGB")
                if prior is None or different(current, prior) >= .001:
                    prior, since = current, time.monotonic()
                elif time.monotonic() - since >= 1.5:
                    if reference is None or different(reference, current) <= .005:
                        return current
            if reference is not None and prior is not None:
                raise AssertionError(f"Preview did not return to the original view (difference {different(reference, prior):.4f})")
            raise AssertionError("The synthetic preview did not settle")

        reset = role(ax.get_by_id("reset-view", name="Reset View"), "AXButton", "id")

        def expect_default(phase):
            deadline = time.monotonic() + 5
            while True:
                try:
                    reset.expect_disabled()
                except AssertionError:
                    if time.monotonic() >= deadline:
                        raise AssertionError(f"Reset View remained enabled {phase}") from None
                    time.sleep(.15)
                else:
                    print("Verified disabled Reset View " + phase, flush=True)
                    return

        expect_default("on initial selection")
        image.focus()
        front = settled()
        ui.key("right")
        ui.key("right")
        reset.wait_until_actionable()
        if different(front, settled()) < .01:
            raise AssertionError("The focused preview did not rotate with the arrow keys")
        image.focus()
        # Use the native macOS Home key, as in the library navigation checks.
        guest(ui, r"""
            test -f "$HOME/SheepQA/.guest-only" || exit 71
            test "$("$HOME/SheepQA/runtime/window-bounds" launcher-active)" = yes || exit 72
            osascript -l JavaScript -e '
                ObjC.import("CoreGraphics")
                for (const down of [true, false]) {
                    const event = $.CGEventCreateKeyboardEvent(null, 115, down)
                    $.CGEventSetFlags(event, 0)
                    $.CGEventPost(0, event)
                }' >/dev/null
        """, "Could not deliver Home to the focused Sheep preview.")
        expect_default("after Home")
        settled(front)
        classic = role(ax.get_by_id("skin-classic", name="Classic"), "AXRadioButton", "id", "AXPress")
        classic.click()
        classic.expect_checked()
        if different(front, settled()) < .001:
            raise AssertionError("Switching models did not change the preview")
        ax.get_by_id("skin-slim", name="Slim").click()
        model_is_slim(ax)
        item.expect_checked()
        expect_default("after switching back to Slim")
        settled(front)
        stop(ui)
        ax = open_skins(ui)
        skin_item(ax, original).click()
        model_is_slim(ax)
        stop(ui)
        guest(ui, base + APPEARANCE + 'appearance_digest | cmp -s - "$guard/appearance"\n',
              "Inspecting the preview changed the saved profile skin or cape.")
        library_state(ui, base, "original")
        unchanged_index(ui, base)
        verify_profiles(ui)
        print("Verified arrow-key rotation, Home and both models in memory on a local synthetic skin.", flush=True)


def skin_folder(ui, app):
    with fixture(ui, seeded=True) as (base, original, _, _):
        ax = open_skins(ui)
        skin_item(ax, original).click()
        button(ax, "open-skins", "Open Skins Folder").click()
        deadline = time.monotonic() + 15
        while ui.shell("""osascript -l JavaScript -e '
            ObjC.import("AppKit");
            ObjC.unwrap($.NSWorkspace.sharedWorkspace.frontmostApplication.bundleIdentifier)
                === "com.apple.finder" ? "finder" : "other"' """) != "finder":
            if time.monotonic() >= deadline:
                raise AssertionError("Open Skins Folder did not activate Finder")
            time.sleep(.25)
        ui.command_key("2")
        previous_guard = ui.qa_fixture_blocked
        ui.qa_fixture_blocked = True
        guest(ui, base + 'mkdir "$skins/WoolGallery"\n', "Could not add a synthetic folder marker.")
        try:
            ui.wait("WoolGallery", timeout=18)
        finally:
            guest(ui, base + 'rmdir "$skins/WoolGallery"\n', "Could not remove the synthetic folder marker.")
            ui.qa_fixture_blocked = previous_guard
        ui.wait_gone("WoolGallery")
        ui.command_key("w")
        stop(ui)
        library_state(ui, base, "original")
        unchanged_index(ui, base)
        verify_profiles(ui)
        print("Verified the guest Finder destination by adding and removing a synthetic marker.", flush=True)


def account_cancel(ui, ax, base, original, *, reset):
    item = skin_item(ax, original)
    item.click()
    item.expect_checked()
    model_is_slim(ax)
    guest(ui, base + APPEARANCE + 'appearance_digest > "$guard/appearance"\n',
          "Could not compare the saved profile appearance inside the guest.")
    action, label, title = (("skin-reset", "Reset skin", "Reset skin") if reset
                            else ("skin-apply", "Apply", "Apply skin"))
    # The signed-in account remains read-only. Only Cancel is dispatched.
    cancel, _ = prompt(ax, action, label, title, label)
    cancel.click()
    ax.get_by_id("skin-prompt").expect_absent()
    item.expect_checked()
    stop(ui)
    guest(ui, base + APPEARANCE + 'appearance_digest | cmp -s - "$guard/appearance"\n',
          "Cancel changed the saved profile skin or cape.")
    library_state(ui, base, "original")
    unchanged_index(ui, base)


def exercise(ui, app, *, case):
    if app != "sheep" or not getattr(ui, "_default_profile_guard", None):
        raise RuntimeError("Skin checks require the signed-in Sheep preflight.")
    seeded = case in {"rename", "rename_quit", "delete", "export", "apply_cancel", "reset_cancel"}
    use_picker = case in {"file", "file_invalid"}
    with fixture(ui, seeded=seeded, use_picker=use_picker,
                 invalid=case == "file_invalid") as (base, original, renamed, path):
        ax = open_skins(ui)
        if use_picker:
            file_import(ui, ax, base, original, path, invalid=case == "file_invalid")
        elif case in {"url_invalid", "player_invalid"}:
            rejected_input(ui, ax, base, player=case == "player_invalid")
        elif case == "export":
            export_skin(ui, ax, base, original)
        elif case == "rename_quit":
            rename_quit(ui, ax, base, original, renamed)
        elif case in {"rename", "delete"}:
            local_edit(ui, ax, base, original, renamed, delete=case == "delete")
        elif case in {"apply_cancel", "reset_cancel"}:
            account_cancel(ui, ax, base, original, reset=case == "reset_cancel")
        else:
            raise ValueError("Unknown skin QA case.")
    verify_profiles(ui)
    print(f"PASS Sheep signed-in skin wardrobe {case}", flush=True)


def refresh(ui, app):
    """Require an actual persisted refresh of the signed-in default."""
    with fixture(ui) as (base, _, _, _):
        ax = open_skins(ui)
        mark = base + 'marker="$guard/refresh"\n'
        guest(ui, mark + 'touch "$marker"', "Could not mark the account refresh baseline.")
        try:
            action = button(ax, "refresh-account", "Refresh Account")
            action.click()
            action.wait_until_actionable(90)
            ax.get_by_id("accounts-error").expect_absent(30)
            ax.get_by_id("accounts-status").expect_absent(30)
            ax.get_by_role("AXButton", "Signed In, Default Account").wait_until_visible()
            guest(ui, mark + APPEARANCE + 'test "$account" -nt "$marker"',
                  "The refreshed account was not persisted.")
            verify_profiles(ui)
        finally:
            guest(ui, mark + 'rm -f -- "$marker"', "Could not remove the refresh marker.")
