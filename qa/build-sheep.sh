#!/bin/bash
# SPDX-License-Identifier: GPL-3.0-only
set -euo pipefail
cd "$(dirname "$0")/.."
unset SHEEP_MSA_APP_NAME SHEEP_IMGUR_CLIENT_ID SHEEP_CURSEFORGE_API_KEY
mode="${1:---accounts}"
case "$mode" in
  --offline)
    export LAUNCHER_MSA_CLIENT_ID=
    build="$PWD/build/qa/sheep"
    ;;
  --accounts)
    build="$PWD/build/qa/account-sheep"
    if [[ -n "${LAUNCHER_MSA_CLIENT_ID+x}" && ! "$LAUNCHER_MSA_CLIENT_ID" =~ ^[a-fA-F0-9-]{36}$ ]]; then
        echo 'Configure a public Microsoft application ID before building signed-in QA.' >&2
        exit 1
    fi
    ;;
  *) echo "Usage: $0 [--accounts|--offline]" >&2; exit 2 ;;
esac
tools/build-sheep.sh "$build" --offline --features qa-fixtures
if [[ "$mode" == --accounts ]]; then
    cargo test --no-run --locked --offline --manifest-path launcher/minecraft-workspace/Cargo.toml \
        --target-dir "${CARGO_TARGET_DIR:-$PWD/build/sheep/cargo}" --bin minecraft-workspace \
        --features qa-fixtures --message-format=json | python3 -B -c '
import json, shutil, sys
artifacts = (json.loads(line) for line in sys.stdin)
binary, = (item["executable"] for item in artifacts
           if item.get("executable") and item["target"]["name"] == "minecraft-workspace")
shutil.copy2(binary, sys.argv[1])
' "$build/engine-checks"
    shasum -a 256 "$build/SheepLauncher" "$build/engine-checks" | awk '{print $1}' > "$build/registered-pair.sha256"
    head -n 1 "$build/registered-pair.sha256" > "$build/registered.sha256"
fi
