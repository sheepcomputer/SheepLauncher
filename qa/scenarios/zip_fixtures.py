# SPDX-License-Identifier: GPL-3.0-only
"""Small synthetic archives for signed-in guest checks."""
import base64
import io
import zipfile


def encoded_zip(entries):
    data = io.BytesIO()
    with zipfile.ZipFile(data, "w") as archive:
        for name, contents, method in entries:
            archive.writestr(name, contents, method)
    return base64.b64encode(data.getvalue()).decode("ascii")
