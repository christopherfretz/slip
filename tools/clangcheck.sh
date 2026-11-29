#!/bin/bash
# usage: clangcheck.sh dir...   prints A/B ok|ERR per probe
I=/Volumes/AgentWork/slip-helper/.build/review-126/d/tools/inc
for d in "$@"; do
  n=$(basename $d)
  a=$(clang++-19 -std=c++20 -fsyntax-only -I$I -I$d $d/t.cpp 2>&1 | grep -c "error:")
  b=$(clang++-19 -std=c++20 -fsyntax-only -DB -I$I -I$d $d/t.cpp 2>&1 | grep -c "error:")
  echo "$n A=$a B=$b"
done
