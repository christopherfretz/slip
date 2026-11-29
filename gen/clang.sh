#!/bin/bash
# usage: clang.sh <probe-dir>...   compiles a.cpp (side A) and b.cpp (side B) with clang++-19 -std=c++20 -fsyntax-only
S=/tmp/claude-0/-Volumes-AgentWork-slip-helper/8e88b238-831b-4b87-8be1-13432dea7854/scratchpad/cc
for d in "$@"; do
  n=$(basename $d)
  for side in a b; do
    w=$S/$n/$side; mkdir -p $w; cp $d/* $w/
    if [ $side = a ]; then : > $w/side.h; else echo '#define B 1' > $w/side.h; fi
    out=$(clang++-19 -std=c++20 -fsyntax-only -Wno-everything $w/$side.cpp 2>&1); rc=$?
    run=""
    if [ $rc = 0 ] && grep -q "int main" $w/$side.cpp; then
      clang++-19 -std=c++20 -w -o $w/exe $w/$side.cpp 2>/dev/null && { $w/exe; run=" ran=$?"; }
    fi
    echo "$n $side rc=$rc$run"; [ $rc != 0 ] && echo "$out" | head -5
  done
done
