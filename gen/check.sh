#!/bin/bash
# For each fixture: syntax-check a.cpp and b.cpp; count DEPINC warnings
# (dep files' hidden include of y.h) in the observer and in dep.h's own build.
FX=$1; S=/Volumes/AgentWork/slip-helper/.build/review-180/d/gen/chk
for d in $FX/zz_*; do
  n=$(basename $d); w=$S/$n; rm -rf $w; mkdir -p $w; cp -r $d/. $w/
  for f in $w/*.h; do [ "$(basename $f)" = y.h ] || sed -i 's|#include "y.h"|#warning DEPINC|' $f; done
  ok=$(clang++-19 -std=c++20 -fsyntax-only $d/a.cpp 2>&1 | grep -c error); okb=$(clang++-19 -std=c++20 -fsyntax-only $d/b.cpp 2>&1 | grep -c error)
  obs=$(clang++-19 -std=c++20 -fsyntax-only $w/a.cpp 2>&1 | grep -c "DEPINC")
  printf '#define NS legacy\n#include "dep.h"\n' > $w/depbuild.cpp
  dep=$(clang++-19 -std=c++20 -fsyntax-only $w/depbuild.cpp 2>&1 | grep -c "DEPINC")
  echo "$n a.err=$ok b.err=$okb observer_depinc=$obs depbuild_depinc=$dep"
done
