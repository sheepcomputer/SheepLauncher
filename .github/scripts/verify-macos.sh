#!/usr/bin/env bash
set -euo pipefail

cd "$(git rev-parse --show-toplevel)"
[[ $(uname -s) == Darwin ]] || { echo "Run this check on macOS." >&2; exit 1; }
revision=$(git rev-parse HEAD)
check_revision() {
  local state
  state=$(git status --porcelain --untracked-files=all --ignore-submodules=none)
  [[ $(git rev-parse HEAD) == "$revision" && -z "$state" ]] ||
    { echo "Verify a clean, unchanged checkout." >&2; exit 1; }
}
check_revision
xcrun -sdk macosx metal -v
unset SHEEP_QR_CHECK_ONLY SHEEP_QR_LIB_DIR
export CARGO_TARGET_DIR="$PWD/build/sheep/cargo"
(
  cd launcher/minecraft-workspace
  cargo clippy --workspace --locked --all-targets --no-deps -- -D warnings
  cargo test --workspace --locked
  cargo clippy --workspace --locked --all-targets --features qa-fixtures --no-deps -- -D warnings
  cargo test --workspace --locked --features qa-fixtures
)
tools/build-sheep.sh
contents=build/sheep/SheepLauncher.app/Contents
plutil -lint "$contents/Info.plist"
test -x "$contents/MacOS/SheepLauncher"
test ! -e "$contents/MacOS/sheep-backend"
test "$(find "$contents/MacOS" -maxdepth 1 -type f -print)" = "$contents/MacOS/SheepLauncher"
cmp build/sheep/SheepLauncher "$contents/MacOS/SheepLauncher"
python3 -B - "$contents/MacOS/SheepLauncher" <<'PY'
import mmap
import sys

markers = (
    b".hold-", b"archive-extraction", b"shortcut-cleanup", b"launch-settings",
    b"no-dependency", b"version-dependency", b"shared-artifact",
    b"resource-published", b"resource-added", b"resource-replacement",
    b"stage-instance-export", b"stage-skin-rename", b"stage-mod-metadata-export",
    b"Launch phase: account-network", b"qa-quilt-version", b"qa-shared-archive",
    b".guest-only", b"SHEEP_ATL_PACK_MOCK_PORT", b"SHEEP_ATL_SHARE_MOCK_PORT",
    b"SHEEP_UPLOAD_MOCK_BASE",
)
try:
    with open(sys.argv[1], "rb") as stream, mmap.mmap(stream.fileno(), 0, access=mmap.ACCESS_READ) as app:
        if any(app.find(marker) >= 0 for marker in markers):
            raise SystemExit("The production app contains a QA fixture")
except (OSError, ValueError):
    raise SystemExit("Could not inspect the production app for QA fixtures") from None
PY
libraries=$(otool -L "$contents/MacOS/SheepLauncher")
if grep -q 'Qt.*framework' <<< "$libraries"; then
  echo "Unexpected Qt dependency in SheepLauncher" >&2
  exit 1
fi
for jar in JavaCheck NewLaunch NewLaunchLegacy; do
  test -s "$contents/Resources/jars/$jar.jar"
  cmp "build/sheep/jars/$jar.jar" "$contents/MacOS/jars/$jar.jar"
done
cc -std=c11 -Wall -Wextra -Werror qa/resource-policy.c -o build/sheep/resource-policy-test
build/sheep/resource-policy-test
qa/resource-audio/verify.sh
clang -fobjc-arc -framework AppKit -framework Carbon -framework CoreGraphics -framework ImageIO \
  -framework OpenGL -framework QuartzCore -framework ScreenCaptureKit qa/resource-pacing.m -o build/sheep/resource-pacing-test
build/sheep/resource-pacing-test
check_revision
echo "Native macOS checks passed for $revision"
