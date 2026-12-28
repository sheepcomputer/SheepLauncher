#!/bin/bash
# Called only after integration_build.py prepares the preview source.
set -euo pipefail
src=$1
cache=$2
build="$cache/objects"
unset SHEEP_CURSEFORGE_API_KEY SHEEP_IMGUR_CLIENT_ID
cd "$src"
if [[ -n "${LAUNCHER_MSA_CLIENT_ID+x}" && ! "$LAUNCHER_MSA_CLIENT_ID" =~ ^[a-fA-F0-9-]{36}$ ]]; then
    echo 'Configure the local public Microsoft application ID first.' >&2
    exit 1
fi
stage=$(mktemp -d "$cache/package.XXXXXX")
trap 'rm -rf -- "$stage"' EXIT
CARGO_TARGET_DIR="$build/cargo" tools/build-sheep.sh "$stage" --offline
app=SheepLauncher.app
contents="$stage/$app/Contents"
for jar in JavaCheck NewLaunch NewLaunchLegacy; do
    test -s "$contents/Resources/jars/$jar.jar"
done
test -x "$contents/MacOS/SheepLauncher"
test ! -e "$contents/MacOS/sheep-backend"
cmp "$stage/SheepLauncher" "$contents/MacOS/SheepLauncher"
plutil -lint "$contents/Info.plist"
codesign --force --sign - "$stage/$app"
codesign --verify --strict "$stage/$app"
if [[ -d "$cache/$app" ]]; then
    mv "$cache/$app" "$stage/previous.app"
fi
if ! mv "$stage/$app" "$cache/$app"; then
    if [[ -d "$stage/previous.app" ]]; then mv "$stage/previous.app" "$cache/$app"; fi
    exit 1
fi
