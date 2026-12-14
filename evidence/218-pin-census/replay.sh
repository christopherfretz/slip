#!/usr/bin/env bash
set -euo pipefail

if [[ $# -lt 2 || $# -gt 3 ]]; then
    printf 'usage: %s KEPT_RUN_COPY OUTPUT [WORKERS]\n' "$0" >&2
    exit 2
fi
: "${KILN_RESOURCE_DIR:?Set the original run resource directory}"

# A separate target directory keeps the compiler artifacts paired with this probe.
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$(mktemp -d)}"
mkdir -p "$2"
out=$(cd "$2" && pwd)
cargo build -p slip_cli

deps="$CARGO_TARGET_DIR/debug/deps"
model=$(find "$deps" -maxdepth 1 -name 'libslip_model-*.rlib' -print -quit)
exec=$(find "$deps" -maxdepth 1 -name 'libslip_exec-*.rlib' -print -quit)
rustc --edition=2024 -L "dependency=$deps" \
    --extern "slip_model=$model" --extern "slip_exec=$exec" \
    evidence/218-pin-census/census.rs -o "$out/census"

"$out/census" "$1" "$out" "$CARGO_TARGET_DIR/debug/slip" "${3:-4}" | tee "$out/replay.tsv"
