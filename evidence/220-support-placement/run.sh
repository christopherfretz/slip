#!/usr/bin/env bash
set -euo pipefail

repo=$(git rev-parse --show-toplevel)
fixture_root=$(mktemp -d)
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-"$fixture_root/target"}
export KILN_RESOURCE_DIR="$repo/kiln/resource"

cargo build --locked -p slip_kiln -p slip_model

deps="$CARGO_TARGET_DIR/debug/deps"
externs=()
for name in slip_kiln slip_model kiln_driver; do
    libraries=("$deps/lib$name"-*.rlib)
    test "${#libraries[@]}" -eq 1 && test -f "${libraries[0]}"
    externs+=(--extern "$name=${libraries[0]}")
done

llvm_libdir=$("${LLVM_CONFIG:-llvm-config-19}" --libdir)
rustc --edition=2024 -L "dependency=$deps" -L "native=$llvm_libdir" "${externs[@]}" \
    "$repo/evidence/220-support-placement/repro.rs" -o "$fixture_root/repro"
"$fixture_root/repro" "$fixture_root"
