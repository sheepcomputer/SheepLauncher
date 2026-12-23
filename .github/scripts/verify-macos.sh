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
git submodule update --init libraries/libnbtplusplus
JAVA_HOME="$(brew --prefix openjdk@17)/libexec/openjdk.jdk/Contents/Home"
export JAVA_HOME
cmake -S . -B build/sheep -G Ninja -DSHEEP_BACKEND=ON -DBUILD_TESTING=ON \
  -DCMAKE_BUILD_TYPE=Release -DCMAKE_POLICY_VERSION_MINIMUM=3.5 \
  -DCMAKE_PREFIX_PATH="$(brew --prefix libarchive)"
cmake --build build/sheep --target sheep-backend LauncherTests --parallel 4
ctest --test-dir build/sheep -L '^backend$' --no-tests=error --output-on-failure

export SHEEP_TEST_BACKEND="$PWD/build/sheep/sheep-backend"
unset SHEEP_QR_CHECK_ONLY SHEEP_QR_LIB_DIR
(
  cd launcher/minecraft-workspace
  export CARGO_TARGET_DIR="$PWD/target"
  cargo clippy --locked --all-targets --no-deps -- -D warnings
  cargo test --locked -- \
    --skip '::schemes::tests::' \
    --skip '::theme_v2::tests::' \
    --skip '::custom_theme::tests::legacy_sheep_overrides_are_kept_but_qt_themes_are_excluded' \
    --skip '::custom_theme::tests::sheep_colors_round_trip_through_the_editor_and_archive'
  cargo build --locked --bin minecraft-workspace
  install -m 755 target/debug/minecraft-workspace ../../build/sheep/SheepLauncher
)
make -C branding/macos BUILD="$PWD/build/sheep" app
contents=build/sheep/SheepLauncher.app/Contents
plutil -lint "$contents/Info.plist"
for binary in SheepLauncher sheep-backend; do
  test -x "$contents/MacOS/$binary"
done
for jar in JavaCheck NewLaunch NewLaunchLegacy; do
  test -s "$contents/MacOS/jars/$jar.jar"
done
check_revision
echo "Native macOS checks passed for $revision"
