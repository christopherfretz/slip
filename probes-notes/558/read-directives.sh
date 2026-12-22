#!/usr/bin/env bash
# Read a retained migrate-run store with the matching Slip model library.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
if [[ -n ${SLIP_MODEL_RLIB:-} ]]; then
    model=$SLIP_MODEL_RLIB
    deps=$(dirname "$model")
else
    deps=${CARGO_TARGET_DIR:-target}/${SLIP_PROFILE:-release}/deps
    shopt -s nullglob
    models=("$deps"/libslip_model-*.rlib)
    if (( ${#models[@]} != 1 )); then
        echo "Expected one libslip_model rlib in $deps. Set SLIP_MODEL_RLIB to the matching file." >&2
        exit 2
    fi
    model=${models[0]}
fi
test -f "$model"
probe=$(mktemp -d)
trap 'rm -f "$probe/read_directives"; rmdir "$probe"' EXIT
rustc --edition 2024 "$here/read_directives.rs" -L "dependency=$deps" --extern "slip_model=$model" -o "$probe/read_directives"
"$probe/read_directives" "$@"
