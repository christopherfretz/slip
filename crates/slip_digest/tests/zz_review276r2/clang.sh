#!/bin/bash
# usage: clang.sh <dir-of-cpp> <proof.h> ; prints name A B P PB (ok/err/diag)
dir=$1; proof=$2; CXX=/usr/lib/llvm-19/bin/clang++
for f in "$dir"/*.cpp; do
  n=$(basename "$f" .cpp)
  r=""
  for m in "" "-DB" "-DPROOF" "-DPROOF -DB"; do
    out=$($CXX -std=c++20 -fsyntax-only -I"$dir" -include "$proof" $m "$f" 2>&1)
    if [ -z "$out" ]; then r="$r ok"; elif echo "$out" | grep -q 'binds Base::X'; then r="$r diag"; else r="$r err"; fi
  done
  echo "$n$r"
done
