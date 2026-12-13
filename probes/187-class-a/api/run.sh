#!/usr/bin/env bash
# run.sh <Kiln 269 debug/deps> [input.cpp [file containing proposed pair]]
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
deps=$(cd "${1:?pass the directory of the prebuilt Kiln debug rlibs}" && pwd)
shift
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
shopt -s nullglob
externs=()
for crate in kiln_ast kiln_driver kiln_source; do
    libs=("$deps/lib$crate-"*.rlib)
    if [[ ${#libs[@]} != 1 ]]; then
        printf 'Expected one %s rlib in %s\n' "$crate" "$deps" >&2
        exit 2
    fi
    externs+=(--extern "$crate=${libs[0]}")
done
read -r -a rust_flags <<< "${RUSTFLAGS:-}"
rustc --edition=2024 -C debuginfo=0 "${rust_flags[@]}" -L "dependency=$deps" \
    "${externs[@]}" "$here/probe.rs" -o "$work/probe"

if [[ $# != 0 ]]; then
    "$work/probe" "$@"
else
    "$work/probe" "$here/minimal.cpp"
    sed 's/return n ==/return n !=/' "$here/minimal.cpp" > "$work/rewritten.cpp"
    "$work/probe" "$work/rewritten.cpp"
fi
