#!/bin/bash
# usage: clang.sh <probe-dir>...  clang++-19 -fsyntax-only and -c on pre/ and post/, flags from <probe>/flags;
# compares GLOBAL/WEAK/LOCAL-func symbols (binding, visibility, section index, demangled name with legacy->acme).
T=${T:-/build/slip-helper/zz-review-268r3/clang-out}; mkdir -p $T
for d in "$@"; do d=${d%/}; n=$(basename $d); f=$( [ -f $d/flags ] && cat $d/flags ); r=""
  for s in pre post; do
    /usr/lib/llvm-19/bin/clang++ -std=c++20 $f -fsyntax-only $d/$s/m.cpp 2>$T/$n.$s.syn; a=$?
    /usr/lib/llvm-19/bin/clang++ -std=c++20 $f -c -o $T/$n.$s.o $d/$s/m.cpp 2>$T/$n.$s.c; b=$?
    rm -f $T/$n.$s.syms
    [ $b = 0 ] && ! readelf -h $T/$n.$s.o >/dev/null 2>&1 && llvm-nm-19 -m $T/$n.$s.o | c++filt | sed 's/legacy/acme/g' | sort > $T/$n.$s.syms
    [ $b = 0 ] && readelf -h $T/$n.$s.o >/dev/null 2>&1 && readelf -sW $T/$n.$s.o | awk 'NR>3 && $8!="" && ($4=="FUNC"||$4=="OBJECT"||$4=="NOTYPE"||$4=="IFUNC") {print $4,$5,$6,($7=="UND"?"UND":"DEF"),$8}' | c++filt | sed 's/legacy/acme/g' | sort > $T/$n.$s.syms
    [ $b = 0 ] && readelf -SW $T/$n.$s.o | grep -oE '\.(mysec|s)\b' | sort -u >> $T/$n.$s.syms
    [ $b = 0 ] && llvm-objdump-19 -d --no-show-raw-insn $T/$n.$s.o 2>/dev/null | grep -cE 'ymm|vpxor' | sed 's/^/avxinsns /' >> $T/$n.$s.syms
    r="$r $s:syn=$a,c=$b"
  done
  if [ -f $T/$n.pre.syms ] && [ -f $T/$n.post.syms ]; then cmp -s $T/$n.pre.syms $T/$n.post.syms && r="$r SYMS=SAME" || r="$r SYMS=DIFF"; fi
  echo "[$n]$r :: $(grep -h 'error:\|warning:' $T/$n.post.syn $T/$n.post.c | head -1 | sed 's/^[^ ]* //' | cut -c1-100)"
done
