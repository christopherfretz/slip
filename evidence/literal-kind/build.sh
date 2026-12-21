#!/usr/bin/env bash
# Use a matching completed Cargo build. No Slip or Kiln crate is rebuilt.
set -eu
deps=${1:?usage: build.sh TARGET/PROFILE/deps [OUTPUT [SOURCE]]}
output=${2:-literal-store}
args=()
for crate in slip_model slip_kiln slip_digest kiln_driver; do
    matches=("$deps"/lib"$crate"-*.rlib)
    if [[ ${#matches[@]} != 1 || ! -f "${matches[0]}" ]]; then
        echo "Expected one $crate rlib in $deps. Select a clean build of this revision." >&2
        exit 1
    fi
    args+=(--extern "$crate=${matches[0]}")
done
rustc --edition=2024 -L "dependency=$deps" "${args[@]}" "$(dirname "$0")/${3:-store.rs}" -o "$output"
