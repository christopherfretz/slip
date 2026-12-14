#!/usr/bin/env bash
set -euo pipefail

if (( $# < 2 || $# > 3 )); then
    echo "usage: $0 KEPT_RUN OUTPUT_DIR [GROUPS.tsv]" >&2
    exit 2
fi
out=$2
mkdir -p "$out"
cargo build --locked -p slip_model -p slip_exec -p slip_reduce
deps="${CARGO_TARGET_DIR:-target}/debug/deps"
libraries=()
for name in slip_model slip_exec slip_reduce; do
    rlib=$(ls -t "$deps"/lib"$name"-*.rlib | sed -n '1p')
    libraries+=(--extern "$name=$rlib")
done
rustc --edition 2024 -D warnings -L "dependency=$deps" "${libraries[@]}" \
    evidence/219-macro-pins/replay.rs -o "$out/replay"
"$out/replay" "$1" "${@:3}" > "$out/release.tsv" 2> "$out/replay.log"
