#!/usr/bin/env bash
set -euo pipefail

if (( $# != 5 )); then
    echo "usage: $0 MIGRATE_STORE PLAN_ID FINAL_ROUND TRANSFORM.trfm OUTPUT_DIR" >&2
    exit 2
fi
out=$5
mkdir -p "$out"
cargo build --locked -p slip_model -p slip_exec -p slip_reduce
deps="${CARGO_TARGET_DIR:-target}/debug/deps"
libraries=()
for name in slip_model slip_exec slip_reduce; do
    rlib=$(ls -t "$deps"/lib"$name"-*.rlib | sed -n '1p')
    libraries+=(--extern "$name=$rlib")
done
rustc --edition 2024 -D warnings -L "dependency=$deps" "${libraries[@]}" \
    evidence/208-d2a-stage0/replay.rs -o "$out/replay"
"$out/replay" "${@:1:4}" > "$out/census.tsv" 2> "$out/replay.log"
awk -F '\t' '$1 != "request"' "$out/census.tsv" > "$out/summary.tsv"
