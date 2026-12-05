#!/bin/bash
# usage: kiln.sh <probe-dir>...  Kiln main (8b81b8c0a) on post/ (pre/ too): -fsyntax-only at the default level and at
# -fclang-compat=19; -c of the post-image when syntax passes; first error; undefined acme symbols with binding.
K=${KILN:-/build/slip-helper/zz-review-268r4/kiln-target/debug/kiln}
T=${T:-/build/slip-helper/zz-review-268r4/kiln-out}; mkdir -p $T
for d in "$@"; do d=${d%/}; n=$(basename $d); f=$( [ -f $d/flags ] && cat $d/flags )
  $K -std=c++20 $f -fsyntax-only $d/pre/m.cpp > $T/$n.pre 2>&1; a=$?
  $K -std=c++20 $f -fsyntax-only $d/post/m.cpp > $T/$n.post 2>&1; b=$?; c=-; u=-
  $K -std=c++20 $f -fclang-compat=19 -fsyntax-only $d/post/m.cpp > $T/$n.post19 2>&1; b19=$?
  if [ $b = 0 ]; then rm -f $T/$n.o; $K -std=c++20 $f -c -o $T/$n.o $d/post/m.cpp >> $T/$n.post 2>&1; c=$?
    [ -f $T/$n.o ] && u=$(/usr/lib/llvm-19/bin/llvm-readelf -sW $T/$n.o | awk '$7=="UND" && $8 ~ /acme/ {print $5" "$8}' | paste -sd, -); fi
  echo "[$n] pre=$a post=$b c=$c post19=$b19 und=${u:--} :: $(grep -h 'rror:' $T/$n.post | head -1 | sed 's/^.*error: //') :: $(grep -h 'rror:' $T/$n.post19 | head -1 | sed 's/^.*error: //')"
done
