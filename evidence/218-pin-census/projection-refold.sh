#!/usr/bin/env bash
set -euo pipefail

if [[ $# -lt 2 || $# -gt 3 ]]; then
    printf 'usage: %s KEPT_RUN OUTPUT [lookup-only|lookup-and-stringized|lookup-stringized-memorybuffer]\n' "$0" >&2
    exit 2
fi
mode=${3:-lookup-only}
case "$mode" in
    lookup-only) count=68 ;;
    lookup-and-stringized) count=104 ;;
    lookup-stringized-memorybuffer) count=141 ;;
    *) printf 'unknown projection mode: %s\n' "$mode" >&2; exit 2 ;;
esac
mkdir -p "$2"
out=$(cd "$2" && pwd)
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$out/target}"
cargo build --locked -p slip_reduce -p slip_exec

deps="$CARGO_TARGET_DIR/debug/deps"
model=$(find "$deps" -maxdepth 1 -name 'libslip_model-*.rlib' -print -quit)
exec=$(find "$deps" -maxdepth 1 -name 'libslip_exec-*.rlib' -print -quit)
reduce=$(find "$deps" -maxdepth 1 -name 'libslip_reduce-*.rlib' -print -quit)
rustc --edition=2024 -L "dependency=$deps" \
    --extern "slip_model=$model" --extern "slip_exec=$exec" --extern "slip_reduce=$reduce" \
    evidence/218-pin-census/projection-refold.rs -o "$out/projection-refold"

"$out/projection-refold" "$1" "evidence/218-pin-census/typed/206c/projection-$mode.keys" "$count" \
    | tee "$out/projection-refold.tsv"
