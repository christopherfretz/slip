#!/usr/bin/env bash
set -euo pipefail

repo=$(git rev-parse --show-toplevel)
sources=$(cd -- "$(dirname -- "$0")" && pwd)
fixture_root=$(mktemp -d)
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-"$fixture_root/target"}
export KILN_RESOURCE_DIR=${KILN_RESOURCE_DIR:-"$repo/kiln/resource"}

cfg=()
if [[ ${PLACEMENT_CENSUS:-1} == 1 ]]; then
    cfg=(--cfg placement_census)
fi
if [[ ${BUILD_REPLAY_DEPS:-1} == 1 ]]; then
    cargo build --locked -p slip_kiln -p slip_model
fi

deps="$CARGO_TARGET_DIR/debug/deps"
externs=()
for name in slip_kiln slip_model kiln_driver; do
    libraries=("$deps/lib$name"-*.rlib)
    test "${#libraries[@]}" -eq 1 && test -f "${libraries[0]}"
    externs+=(--extern "$name=${libraries[0]}")
done
llvm_libdir=$("${LLVM_CONFIG:-llvm-config-19}" --libdir)
compile() {
    rustc --edition=2024 -L "dependency=$deps" -L "native=$llvm_libdir" \
        "${externs[@]}" "${cfg[@]}" "$sources/$1.rs" -o "$fixture_root/$1"
}

case "${1:-reduced}" in
    reduced)
        if (( $# )); then shift; fi
        compile repro
        "$fixture_root/repro" "$fixture_root" "$@"
        if [[ -n ${CHECK_CLANG:-} ]]; then
            include=()
            for directory in "$@"; do include+=(-I "$directory"); done
            find "$fixture_root" -name main.cpp -exec \
                "$CHECK_CLANG" -std=c++17 -fsyntax-only "${include[@]}" {} +
        fi
        ;;
    exact)
        shift
        compile exact
        "$fixture_root/exact" "$@"
        ;;
    *)
        echo "usage: $0 reduced [gtest-include llvm-include generated-include] | exact PLAN OBSERVER FILE:OFFSET..." >&2
        exit 2
        ;;
esac
