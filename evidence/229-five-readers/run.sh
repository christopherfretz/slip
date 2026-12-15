#!/usr/bin/env bash
set -euo pipefail
: "${KILN_RESOURCE_DIR:?use the original R2 resource directory}"
: "${CARGO_TARGET_DIR:?set a task-specific target}"
d=evidence/229-five-readers
keep=$(realpath "$1")
mkdir "$2"
out=$(realpath "$2")
git apply --check "$d/instrument.patch"
git apply "$d/instrument.patch"
trap 'git apply -R "$d/instrument.patch"' EXIT
cargo build --locked -p slip_cli --bin slip
deps="$CARGO_TARGET_DIR/debug/deps"
args=()
for dep in slip_model slip_exec slip_reduce; do
    library=$(find "$deps" -maxdepth 1 -name "lib${dep}-*.rlib" -print -quit)
    args+=(--extern "$dep=$library")
done
rustc --edition 2024 -L "dependency=$deps" "${args[@]}" "$d/replay.rs" -o "$out/replay"
"$out/replay" "$keep" "$out" "$CARGO_TARGET_DIR/debug/slip" | tee "$out/replay.tsv"
for r in 1 2; do
    for trace in "$out/round-$r/"*.trace; do
        id=$(basename "$trace" .trace)
        awk -v r="$r" -v id="$id" 'BEGIN{OFS="\t"} /^wp229\t/{print r,id,$0}' "$trace"
    done
done > "$out/traces.tsv"
test "$(grep -c '^checked' "$out/replay.tsv")" = 10
test -s "$out/traces.tsv"
