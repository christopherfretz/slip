#!/usr/bin/env bash
# Run once per original R2 keep from the root of a clean disposable checkout.
set -euo pipefail
: "${KILN_RESOURCE_DIR:?set the original R2 resource directory}"
test -d "$KILN_RESOURCE_DIR/predefines"
: "${CARGO_TARGET_DIR:?set a fresh task-specific target}"
d=evidence/225-four-directives
keep=$(realpath "${1:?parent of migrate-store or migrate-store itself}")
if [[ ${keep##*/} = migrate-store ]]; then keep=$(dirname "$keep"); fi
test -f "$keep/summary.json"
test -d "$keep/migrate-store/blobs"
test "$(git rev-parse HEAD:kiln)" = bc441d23de26d433ef8306c01ec99b41d78fa433
test "$(git -C kiln rev-parse HEAD)" = "$(git rev-parse HEAD:kiln)"
mkdir "${2:?fresh output directory}"
out=$(realpath "$2")
git diff --exit-code -- crates
git apply --check "$d/instrument.patch"
git apply "$d/instrument.patch"
trap 'git apply -R "$d/instrument.patch"' EXIT
cargo build --locked -p slip_cli --bin slip
deps="$CARGO_TARGET_DIR/debug/deps"
args=()
for dep in slip_model slip_exec; do
    libraries=("$deps/lib$dep"-*.rlib)
    test "${#libraries[@]}" = 1 && test -f "${libraries[0]}" || exit 2
    args+=(--extern "$dep=${libraries[0]}")
done
rustc --edition 2024 -L "dependency=$deps" "${args[@]}" "$d/replay.rs" -o "$out/replay"
"$out/replay" "$keep" "$out" "$CARGO_TARGET_DIR/debug/slip" | tee "$out/replay.tsv"
python3 "$d/sanitize.py" "$out"
