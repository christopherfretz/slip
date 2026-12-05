#!/bin/bash
# Regenerate docs/requests/evidence/wp268-clang19-r2-probes.tsv rows: probe flags syntax/-c per image, first post error, undefined symbols.
# usage: ev_r2.sh <probe-dir> [extra-flags]   (extra flags override the probe's flags file; '--' = none)
C=/usr/lib/llvm-19/bin/clang++; O=/build/slip-helper/zz-review-268r4/ev-out; mkdir -p $O
d=${1%/}; n=$(basename $d); f=${2:-$( [ -f $d/flags ] && cat $d/flags || echo -- )}; ff=$f; [ "$f" = "--" ] && ff=""
row="$n	$f"
for s in pre post; do $C -std=c++20 $ff -fsyntax-only $d/$s/m.cpp 2>$O/$n.$s.e; a=$?; $C -std=c++20 $ff -c -o $O/$n.$s.o $d/$s/m.cpp 2>>$O/$n.$s.e; b=$?; row="$row	$a	$b"; done
e=$(grep -h 'error:' $O/$n.post.e | head -1 | sed 's/^.*error: //'); row="$row	${e:--}"
for s in pre post; do u=-; [ -f $O/$n.$s.o ] && u=$(/usr/lib/llvm-19/bin/llvm-readelf -sW $O/$n.$s.o | awk '$7=="UND" && $8 ~ /acme|legacy/ {print $5" "$8}' | paste -sd, -); row="$row	${u:--}"; rm -f $O/$n.$s.o; done
echo "$row"
