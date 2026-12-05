#!/bin/bash
# judge.sh <probe-dir>...: clang 19 and Kiln main (22, 19) syntax + -c on pre and post; first error.
K=/build/slip-helper/target-kiln-main/debug/kiln
C=/usr/lib/llvm-19/bin/clang++
O=/build/slip-helper/zz-review-285/judge; mkdir -p $O
for d in "$@"; do d=${d%/}; n=$(basename $d); f=$(cat $d/flags)
  line="[$n]"
  for j in "clang:$C:" "kiln22:$K:-fclang-compat=22" "kiln19:$K:-fclang-compat=19"; do
    IFS=: read lab exe compat <<<"$j"
    r=""
    for ph in pre post; do
      if $exe -std=c++20 $f $compat -fsyntax-only $d/$ph/m.cpp > $O/$n.$lab.$ph 2>&1; then
        if $exe -std=c++20 $f $compat -c $d/$ph/m.cpp -o $O/$n.$lab.$ph.o >> $O/$n.$lab.$ph 2>&1; then r="${r}S"; else r="${r}C"; fi
      else r="${r}R"; fi
    done
    e=$(grep -h 'error: ' $O/$n.$lab.post | head -1 | sed 's/^.*error: //')
    if [ "$r" = SS ]; then a=$(/usr/lib/llvm-19/bin/llvm-readelf -sW $O/$n.$lab.pre.o | awk '$5!="LOCAL" && $4!="FILE" && $4!="SECTION" && NF>=8 {print $4,$5,$6,($7=="UND"?"UND":"DEF"),$8}' | sed -E 's/6legacy|4acme/scope/' | sort); b=$(/usr/lib/llvm-19/bin/llvm-readelf -sW $O/$n.$lab.post.o | awk '$5!="LOCAL" && $4!="FILE" && $4!="SECTION" && NF>=8 {print $4,$5,$6,($7=="UND"?"UND":"DEF"),$8}' | sed -E 's/6legacy|4acme/scope/' | sort); [ "$a" != "$b" ] && r="SD"; fi
    line="$line $lab=$r${e:+ ($e)}"
  done
  echo "$line"
done
