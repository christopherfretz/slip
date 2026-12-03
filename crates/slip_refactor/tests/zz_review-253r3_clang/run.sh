#!/bin/sh
# Compile and run each probe with clang++-19; print the exit code or "ill-formed".
cd "$(dirname "$0")"
out=$(mktemp -d "${TMPDIR:-/tmp}/zz253r3.XXXXXX")
for f in *.cpp; do
  if clang++-19 -std=c++20 -w -o "$out/a.out" "$f" 2>"$out/err"; then
    "$out/a.out"; echo "$f: $?"
  else
    echo "$f: ill-formed: $(grep -m1 error "$out/err")"
  fi
done
rm -f "$out/a.out" "$out/err"; rmdir "$out"
