#!/usr/bin/env bash
set -euo pipefail

if (( $# != 2 )); then
    echo "usage: $0 KEPT_RUN PREVIOUS_OUTPUT_DIR" >&2
    exit 2
fi
out=$2
cargo build --locked -p slip_model -p slip_exec -p slip_kiln
deps="${CARGO_TARGET_DIR:-target}/debug/deps"
libraries=()
for name in slip_model slip_exec slip_kiln; do
    rlib=$(ls -t "$deps"/lib"$name"-*.rlib | sed -n '1p')
    libraries+=(--extern "$name=$rlib")
done
rustc --edition 2024 -D warnings -L "dependency=$deps" "${libraries[@]}" \
    evidence/219-macro-pins/shapes.rs -o "$out/shapes"
"$out/shapes" "$1" "$out/release.tsv" > "$out/shapes.tsv" 2> "$out/shapes.log"
python3 evidence/219-macro-pins/partition.py "$out"
"$out/replay" "$1" "$out/partition.tsv" > "$out/shape-release.tsv" 2> "$out/shape-release.log"
