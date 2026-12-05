#!/usr/bin/env bash
# Replay a set of generated K7 fixtures. Each directory has main.cpp, the proof
# header selected by the Rust fixture catalog, and any included fixture headers.
set -euo pipefail
export LC_ALL=C

cases=$1
expected_count=$2
shopt -s nullglob
sources=("$cases"/*/main.cpp)
if (( ${#sources[@]} != expected_count )); then
    printf 'expected %s proof inputs, found %s\n' "$expected_count" "${#sources[@]}" >&2
    exit 1
fi

for source in "${sources[@]}"; do
    dir=${source%/main.cpp}
    case_name=${dir##*/}
    command=(clang++-19 -std=c++20 -fsyntax-only -include "$dir/proof.h")
    "${command[@]}" "$source" || { printf '%s: image A\n' "$case_name" >&2; exit 1; }
    "${command[@]}" -DB "$source" || { printf '%s: image B\n' "$case_name" >&2; exit 1; }
    "${command[@]}" -DPROOF "$source" || { printf '%s: proof image A\n' "$case_name" >&2; exit 1; }
    status=0
    diagnostics=$("${command[@]}" -DPROOF -DB "$source" 2>&1) || status=$?
    if (( status != 1 )) || ! grep -q 'error: static assertion failed.*binds Base::X' <<< "$diagnostics"; then
        printf '%s: proof image B (exit %s)\n%s\n' "$case_name" "$status" "$diagnostics" >&2
        exit 1
    fi
done

printf 'clang++-19 proved %s changed bindings\n' "${#sources[@]}"
