#!/bin/bash
# usage: clang.sh <probe-dir>: compiles pre and post with clang++-19 and prints, for each, the number of
# -Wdeprecated-declarations warnings and the global symbols (visibility:mangled name), so that a changed
# meaning shows as a difference between the two lines (apart from legacy -> acme in the names).
P=$1
for side in pre post; do for f in $P/$side/*.cpp; do
  o=$(mktemp --suffix=.o)
  if clang++-19 -std=c++20 -Wno-everything -Wdeprecated-declarations -I$P/dep -I$P/$side -c $f -o $o 2>$o.err; then
    echo "$(basename $P) $side: depr=$(grep -c 'is deprecated' $o.err) $(readelf -sW $o | awk '$5=="GLOBAL"||$5=="WEAK"{print $6":"$8}' | sort | tr '\n' ' ')"
  else echo "$(basename $P) $side: DOES NOT COMPILE"; fi
  rm -f "$o" "$o.err"
done; done
