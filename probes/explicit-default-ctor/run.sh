#!/bin/sh
# Compiles and runs every program with both compilers. CLANG and GCC name them.
cd "$(dirname "$0")" || exit 1
t=$(mktemp -d)
for std in c++17 c++20 c++23; do
  for f in plain_call requires_call req_bound.before req_bound.after sfi_bound.before sfi_bound.after; do
    case "$std $f" in "c++17 req"*) continue ;; esac
    for cc in "${CLANG:-clang++}" "${GCC:-g++}"; do
      if "$cc" -w "-std=$std" -Idep "$f.cpp" -o "$t/x" 2>"$t/err"; then "$t/x"; r="returns $?"; else r="error: $(grep -m1 -o 'error: .*' "$t/err")"; fi
      echo "$std $f $cc: $r"
    done
  done
done
rm -f "$t/x" "$t/err"; rmdir "$t"
