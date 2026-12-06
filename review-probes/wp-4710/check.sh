#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")"
clang=${CLANGXX:-clang++-19}
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
"$clang" -std=c++17 pre/main.cpp -o "$tmp/pre"
"$tmp/pre"

cp post/lookup.h "$tmp/lookup.h"
check_form() {
    local form=$1 diagnostic=${2:-}
    sed "s|Box<int> ::legacy::vfs::f()|$form|" post/main.cpp > "$tmp/main.cpp"
    if "$clang" -std=c++17 "$tmp/main.cpp" -o "$tmp/post" 2> "$tmp/diagnostic"; then
        test -z "$diagnostic"
        "$tmp/post"
    else
        test -n "$diagnostic"
        grep -F "$diagnostic" "$tmp/diagnostic"
    fi
}

check_form 'Box<int> vfs::f()' "reference to 'vfs' is ambiguous"
check_form 'Box<int> ::legacy::vfs::f()' "no member named 'legacy' in 'Box<int>'"
check_form 'Box<int> legacy::vfs::f()'
check_form 'Box<int> (::legacy::vfs::f)()'
check_form 'auto ::legacy::vfs::f() -> Box<int>'

for tree in pre post; do
    "$clang" -std=c++17 "same-offset/$tree/main.cpp" -o "$tmp/same-offset"
    "$tmp/same-offset"
done
