#!/bin/sh
# Compile and run every *.cpp here with clang++-19 (read-only use); print the outcome.
out=$(mktemp -d /tmp/zz-r2-cl.XXXXXX)
for f in "$@"; do
  b=$(basename "$f" .cpp)
  if clang++-19 -std=c++20 -w -o "$out/$b" "$f" 2>"$out/$b.err"; then
    "$out/$b"; echo "$b: exit $?"
  else
    echo "$b: ILL-FORMED: $(grep -m1 'error:' "$out/$b.err" | sed 's/^[^ ]* //')"
  fi
done
rm -rf "$out"
