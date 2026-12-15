#!/usr/bin/env bash
set -euo pipefail

repo=$(git rev-parse --show-toplevel)
evidence="$repo/evidence/194-r2-placement"
: "${CARGO_TARGET_DIR:?Set this to a local build directory}"
: "${KILN_RESOURCE_DIR:?Set this to the pinned Kiln's resource directory}"
llvm_config=${LLVM_CONFIG:-llvm-config-19}
scratch=$(mktemp -d)
trap 'rm -rf "$scratch"' EXIT

cargo build --locked -p slip_kiln
deps="$CARGO_TARGET_DIR/debug/deps"
externs=()
for name in slip_kiln slip_model kiln_driver; do
    libs=("$deps/lib$name"-*.rlib)
    if (("${#libs[@]}" != 1)); then
        echo "Use a fresh CARGO_TARGET_DIR with one build of $name." >&2
        exit 1
    fi
    externs+=(--extern "$name=${libs[0]}")
done
rustc --edition=2024 -L "dependency=$deps" -L "native=$("$llvm_config" --libdir)" \
    "${externs[@]}" "$evidence/replay.rs" -o "$scratch/replay"
"$scratch/replay" "$scratch"
