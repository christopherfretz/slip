#!/bin/bash
# proof.sh DIR... : clang++-19 -std=c++20 -fsyntax-only on both sides with -DPROOF (static_asserts of each side's meaning)
INC=/Volumes/AgentWork/slip-helper/.build/review-106/d/tools/inc; mkdir -p $INC; : > $INC/side.h
for d in "$@"; do
  a=$(clang++-19 -std=c++20 -fsyntax-only -w -DPROOF -I$INC -I$d $d/t.cpp 2>&1 | grep -m1 error); 
  b=$(clang++-19 -std=c++20 -fsyntax-only -w -DPROOF -DB -I$INC -I$d $d/t.cpp 2>&1 | grep -m1 error);
  p=$(grep -c "static_assert" $d/t.cpp)
  echo "$(basename $d) A:${a:-ok} B:${b:-ok} asserts=$p"
done
