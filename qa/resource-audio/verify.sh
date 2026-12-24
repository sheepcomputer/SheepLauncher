#!/usr/bin/env bash
set -euo pipefail

source_dir="$(cd "$(dirname "$0")" && pwd)"
scratch="$(mktemp -d)"
trap 'rm -rf "$scratch"' EXIT

xcrun --sdk macosx clang -std=c11 -Wall -Wextra -Werror \
    "$source_dir/verify.c" -o "$scratch/verify"
"$scratch/verify" "$@"
