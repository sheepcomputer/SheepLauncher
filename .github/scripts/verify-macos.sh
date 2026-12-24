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

# Use a separate compilation database without Apple Clang precompiled headers.
cmake -S . -B build/sheep-tidy -G Ninja -DCMAKE_DISABLE_PRECOMPILE_HEADERS=ON -DSHEEP_BACKEND=ON -DBUILD_TESTING=ON \
  -DCMAKE_BUILD_TYPE=Release -DCMAKE_POLICY_VERSION_MINIMUM=3.5 \
  -DCMAKE_PREFIX_PATH="$(brew --prefix libarchive)"
cmake --build build/sheep-tidy --target Launcher_logic_autogen sheep-backend_autogen LauncherTests_autogen --parallel 4
llvm_bin="$(brew --prefix llvm)/bin"
git ls-files -z -- 'launcher/sheep/*.cpp' 'launcher/sheep/*.cc' 'launcher/sheep/*.cxx' \
  'launcher/sheep/*.mm' 'launcher/sheep/*.h' 'launcher/sheep/*.hpp' 'launcher/sheep/*.hh' 'launcher/sheep/*.hxx' |
  xargs -0 -P 3 -n 1 "$llvm_bin/clang-tidy" -p build/sheep-tidy --quiet --warnings-as-errors='*' \
    --header-filter='.*/launcher/sheep/.*'

export SHEEP_TEST_BACKEND="$PWD/build/sheep/sheep-backend"
unset SHEEP_QR_CHECK_ONLY SHEEP_QR_LIB_DIR
(
  cd launcher/minecraft-workspace
  export CARGO_TARGET_DIR="$PWD/target"
  cargo clippy --locked --all-targets --no-deps -- -D warnings
  cargo test --locked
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
cc -std=c11 -Wall -Wextra -Werror qa/resource-policy.c -o build/sheep/resource-policy-test
build/sheep/resource-policy-test
qa/resource-audio/verify.sh
clang -fobjc-arc -framework AppKit -framework Carbon -framework CoreGraphics -framework ImageIO \
  -framework OpenGL -framework QuartzCore -framework ScreenCaptureKit qa/resource-pacing.m -o build/sheep/resource-pacing-test
build/sheep/resource-pacing-test
check_revision
echo "Native macOS checks passed for $revision"
