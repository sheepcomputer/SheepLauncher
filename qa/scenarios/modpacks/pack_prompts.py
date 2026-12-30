# SPDX-License-Identifier: GPL-3.0-only
"""AX controls shared by catalog installs and archive imports."""
from .archives import action, checked

MR_TITLE = "Select Optional Mods"
ATL_TITLE = "Select Mods To Install"
TRUST_TITLE = "Easy There!"
TRUST_LABEL = "I trust this modpack and wish to proceed regardless"


def prompt(ax, title, timeout=40, *, identifier="pack-prompt"):
    dialog = ax.get_by_id(identifier, name=title).wait_until_visible(timeout)
    role, identity, *_ = dialog.inspect()
    if role != "AXWindow" or identity != "id":
        raise AssertionError("Missing accessible pack dialog")
    panel = ax.within(identifier)
    if identifier == "pack-prompt" and title != TRUST_TITLE:
        feedback(panel, visible=title == "Review Local Changes")
    return panel


def feedback(panel, *, visible):
    if not visible:
        panel.get_by_id("pack-prompt-feedback").expect_absent()
        return
    slot = panel.get_by_id("pack-prompt-feedback", name="Status")
    slot.run("visible", role="AXGroup")
    if "AXPress" in slot.inspect() or min(slot.frame()[2:]) <= 0:
        raise AssertionError("The pack feedback area must be visible and read-only")


def layout(panel, *controls):
    return tuple(panel.get_by_id(key).frame() for key in ("pack-prompt", *controls))


def row(dialog, index, name):
    key = f"pack-prompt-item-{index}"
    dialog.get_by_id(key, name=name).wait_until_actionable()
    return action(dialog, key, name, "AXCheckBox")


def review_rows(dialog, *names):
    for name in names:
        item = dialog.get_by_role("AXStaticText", name=name).wait_until_visible()
        if "id" not in item.inspect():
            raise AssertionError("Missing stable ID for untrusted file")


def check_trust_delay(dialog):
    trust = dialog.get_by_id("pack-prompt-trust", name=TRUST_LABEL)
    trust.expect_disabled()
    controls = ("pack-prompt-trust", "pack-prompt-accept", "pack-prompt-cancel")
    before = layout(dialog, *controls)
    status = dialog.get_by_id("pack-prompt-status", name="Review the listed files before continuing.")
    status.run("visible", 0, role="AXGroup")
    feedback(dialog, visible=True)
    trust.wait_until_actionable(10)
    dialog.get_by_id("pack-prompt-status").expect_absent()
    feedback(dialog, visible=False)
    if layout(dialog, *controls) != before:
        raise AssertionError("The trust dialog moved when the review delay ended")
    checked(trust, False)
    dialog.get_by_id("pack-prompt-accept", name="OK").expect_disabled()


def approve(dialog):
    accept = dialog.get_by_id("pack-prompt-accept", name="OK").wait_until_visible()
    accept.expect_disabled()
    dialog.get_by_id("pack-prompt-trust", name=TRUST_LABEL).wait_until_actionable(10)
    dialog.get_by_id("pack-prompt-status").expect_absent()
    feedback(dialog, visible=False)
    trust = action(dialog, "pack-prompt-trust", TRUST_LABEL, "AXCheckBox")
    checked(trust, False)
    trust.click()
    checked(trust, True)
    accept.wait_until_actionable()
    action(dialog, "pack-prompt-accept", "OK").click()


def default_optional(ax, provider):
    title, label = {
        "modrinth": (MR_TITLE, "OK"),
        "atlauncher": (ATL_TITLE, "Install"),
    }[provider]
    dialog = prompt(ax, title)
    action(dialog, "pack-prompt-accept", label).click()
