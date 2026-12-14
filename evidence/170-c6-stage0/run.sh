#!/usr/bin/env bash
set -euo pipefail
if (( $# != 3 )); then
    echo "usage: $0 MIGRATE_STORE VERIFY_DECLARED OUTPUT_DIR" >&2
    exit 2
fi
store=$1
declared=$2
out=$3
probe=evidence/170-c6-stage0
mkdir -p "$out"
cargo build -p slip_refactor -p slip_reduce -p slip_exec
deps="${CARGO_TARGET_DIR:-target}/debug/deps"
scan_deps=()
fold_deps=()
library() {
    local name=$1
    ls -t "$deps"/lib"$name"-*.rlib | sed -n '1p'
}
for name in slip_digest slip_model slip_exec slip_kiln slip_refactor; do
    scan_deps+=(--extern "$name=$(library "$name")")
done
for name in slip_model slip_exec slip_reduce; do
    fold_deps+=(--extern "$name=$(library "$name")")
done
rustc --edition 2024 -D warnings -L "dependency=$deps" "${scan_deps[@]}" "$probe/scan.rs" -o "$out/scan"
rustc --edition 2024 -D warnings -L "dependency=$deps" "${fold_deps[@]}" "$probe/replay.rs" -o "$out/replay"
"$out/scan" "$store" "$declared" > "$out/scan.tsv" 2> "$out/scan.log"
SLIP_PROBE_C6_GRAPH=1 "$out/replay" "$store" "$out/scan.tsv" > "$out/fold.tsv" 2> "$out/graph.log"
python3 "$probe/components.py" "$out/fold.tsv" "$out/graph.log" > "$out/components.tsv"
awk -F '\t' '$1 ~ /^(prototype|observed|census|result)$/' "$out/fold.tsv" > "$out/census-summary.tsv"
