#!/bin/bash
# usage: clang.sh <probe-dir>: compiles every pre/post TU with clang++-19 under the probe's flags
P=$1; for side in pre post; do for f in $P/$side/*.cpp; do b=$(basename $f); extra=""
  [ -f $P/flags ] && extra=$(awk -v b="$b" '$1==b{ $1=""; print }' $P/flags)
  clang++-19 -std=c++20 -fsyntax-only -Wno-everything $extra -I$P/dep -I$P/$side $f >/dev/null 2>&1; echo "$P $side/$b clang=$?"; done; done
