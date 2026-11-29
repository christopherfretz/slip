#!/bin/bash
# usage: clangcheck.sh dir...  prints error counts for A, B, and with -DCHECK
I=/Volumes/AgentWork/slip-helper/.build/review-211/tools/inc
for d in "$@"; do
  n=$(basename $d)
  a=$(clang++-19 -std=c++20 -fsyntax-only -I$I -I$d $d/t.cpp 2>&1 | grep -c "error:")
  b=$(clang++-19 -std=c++20 -fsyntax-only -DB -I$I -I$d $d/t.cpp 2>&1 | grep -c "error:")
  ca=$(clang++-19 -std=c++20 -fsyntax-only -DCHECK -I$I -I$d $d/t.cpp 2>&1 | grep -c "error:")
  cb=$(clang++-19 -std=c++20 -fsyntax-only -DCHECK -DB -I$I -I$d $d/t.cpp 2>&1 | grep -c "error:")
  echo "$n A=$a B=$b checkA=$ca checkB=$cb"
done
