#!/usr/bin/env bash
set -eu
deps=${1:?usage: build.sh TARGET/PROFILE/deps [OUTPUT]}
args=()
for crate in slip_model slip_reduce; do
    matches=("$deps"/lib"$crate"-*.rlib)
    if [[ ${#matches[@]} != 1 || ! -f "${matches[0]}" ]]; then
        echo "Expected one $crate rlib in $deps. Select a clean matching build." >&2
        exit 1
    fi
    args+=(--extern "$crate=${matches[0]}")
done
rustc --edition=2024 -C opt-level=2 ${FAMILY_RUSTFLAGS:-} -L "dependency=$deps" "${args[@]}" "$(dirname "$0")/main.rs" -o "${2:-family-cost}"
