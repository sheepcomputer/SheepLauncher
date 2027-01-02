# SPDX-License-Identifier: GPL-3.0-only
"""Verify the full path is a single accessible settings button."""


def browse_path(ax, identifier, label, path_id, name):
    control = ax.get_by_id(identifier, name=label).wait_until_actionable(25)
    if not {"AXButton", "id", "AXPress"}.issubset(control.inspect()):
        raise AssertionError(f"Expected a Browse button for {identifier}")
    path = ax.within(identifier).get_by_id(path_id, name=name).wait_until_visible()
    if path.inspect() != ["AXGroup", "id"]:
        raise AssertionError(f"Expected a non-interactive path inside {identifier}")
    frame = control.frame()
    if abs(frame[2] - 225) > 1:
        raise AssertionError(f"Expected a 225-point path button for {identifier}, got {frame[2]}")
    if any(abs(a - b) > 1 for a, b in zip(frame, path.frame())):
        raise AssertionError(f"Browse must cover the full path for {identifier}")
    return control


def placeholder(ui, field, expected):
    """Check the visible hint in the empty field without saving the guest frame."""
    from .workspace import pointer_scale

    field.run("value", value="")
    scale = pointer_scale(ui)
    for _ in range(3):
        x, y, w, h = field.frame()
        box = (x * scale, y * scale, (x + w) * scale, (y + h) * scale)
        words = ui.words()
        labels = [label for label, col, row in words if box[0] <= col < box[2] and box[1] <= row < box[3]]
        labels.extend(label for label, _, _ in ui.enlarged_words(box))
        if any(expected.casefold() in label.casefold() for label in labels):
            return
    raise AssertionError(f"Could not read the placeholder starting with {expected!r} in the empty field")
