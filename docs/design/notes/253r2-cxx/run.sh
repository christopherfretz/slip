#!/bin/sh
# Rewrites RESULTS.txt: for every proof, whether clang++-19 accepts it and, when it has a main, its exit code.
# Usage: sh run.sh   (from this directory)
CXX=${CXX:-/usr/bin/clang++-19}
OUT=${TMPDIR:-/tmp}/fable-253r2-cxx.$$
mkdir -p "$OUT"
{
for f in *.cpp; do
  if err=$($CXX -std=c++20 -fsyntax-only "$f" 2>&1); then
    if grep -q 'int main' "$f"; then
      $CXX -std=c++20 "$f" -o "$OUT/a.out" 2>/dev/null; "$OUT/a.out"; echo "$f: ok, exit $?"
    else
      echo "$f: ok"
    fi
  else
    echo "$f: ILL-FORMED: $(printf '%s\n' "$err" | grep -m1 'error:' | sed 's/^[^:]*:[0-9]*:[0-9]*: //')"
  fi
done
for s in 'acme::a::f' 'acme::b::f' 'f'; do
  for m in m1 m2; do
    if err=$($CXX -std=c++20 -fsyntax-only -DSPELL="$s" "ck/$m.cpp" 2>&1); then echo "ck/$m.cpp SPELL=$s: ok"
    else echo "ck/$m.cpp SPELL=$s: ILL-FORMED: $(printf '%s\n' "$err" | grep -m1 'error:' | sed 's/^[^:]*:[0-9]*:[0-9]*: //')"; fi
  done
done
} > RESULTS.txt
rm -f "$OUT/a.out"; rmdir "$OUT"
