#!/bin/bash
# usage: percell.sh <case-dir> <proof-header> ; prints "name A B P PB" (ok/warn/err/diag)
d=$1; proof=$2; n=$(basename "$d"); r=""
for m in "" "-DB" "-DPROOF" "-DPROOF -DB"; do
  out=$(cd "$d" && clang++-19 -std=c++20 -fsyntax-only -include "$proof" $m main.cpp 2>&1); st=$?
  if echo "$out" | grep -q 'binds Base::X'; then r="$r diag"
  elif [ $st -ne 0 ]; then r="$r err"
  elif [ -n "$out" ]; then r="$r warn"
  else r="$r ok"; fi
done
echo "$n$r"
