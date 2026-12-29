#!/bin/bash
# SPDX-License-Identifier: GPL-3.0-only
set -euo pipefail
cd "$(dirname "$0")/.."
build="$PWD/build/sheep"
if [[ -n ${1:-} && $1 != -* ]]; then
    build=$1
    shift
fi
mkdir -p "$build"
build=$(cd "$build" && pwd)
target="${CARGO_TARGET_DIR:-$PWD/build/sheep/cargo}"
export JAVA_HOME="${SHEEP_BUILD_JDK:-$(brew --prefix openjdk@17)/libexec/openjdk.jdk/Contents/Home}"
for tool in java javac jar; do
    if [[ ! -f "$JAVA_HOME/bin/$tool" || ! -x "$JAVA_HOME/bin/$tool" ]]; then
        echo "Missing $tool. Set SHEEP_BUILD_JDK to the home directory of a JDK." >&2
        exit 1
    fi
done
cmake -S tools/java -B "$build/helpers" -G Ninja -U 'Java_*_EXECUTABLE'
cmake --build "$build/helpers" --parallel "${CMAKE_BUILD_PARALLEL_LEVEL:-5}"
mkdir -p "$build/jars"
for jar in JavaCheck NewLaunch NewLaunchLegacy; do
    install -m644 "$build/helpers/jars/$jar.jar" "$build/jars/"
done
cargo build --locked --manifest-path launcher/minecraft-workspace/Cargo.toml \
    --target-dir "$target" --bin minecraft-workspace "$@" \
    --message-format=json-render-diagnostics | python3 -B -c '
import json, os, shutil, sys, tempfile
artifacts = (json.loads(line) for line in sys.stdin)
binary, = (item["executable"] for item in artifacts
           if item.get("executable") and item["target"]["name"] == "minecraft-workspace"
           and item["target"]["kind"] == ["bin"] and not item["profile"]["test"])
destination = sys.argv[1]
with tempfile.TemporaryDirectory(dir=os.path.dirname(destination)) as stage:
    launcher = os.path.join(stage, "SheepLauncher")
    shutil.copyfile(binary, launcher)
    os.chmod(launcher, 0o755)
    os.replace(launcher, destination)
' "$build/SheepLauncher"
make -s -C branding/macos BUILD="$build" app
