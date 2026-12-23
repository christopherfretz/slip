#!/bin/sh
# Each program before and after its published patch, with both compilers.
here=$(cd "$(dirname "$0")" && pwd); w=$(mktemp -d)
for p in ordinary-mode-41-42 ordinary-mode-control ladders-using-71-72 ladders-using-control; do
  cp -r "$here/$p/before" "$w/$p-before"; cp -r "$here/$p/before" "$w/$p-after"
  patch -s -p0 -d "$w/$p-after" -i "$here/$p/published.patch"
  for s in 20 23; do for i in before after; do for cc in clang++-19 g++-14; do
    "$cc" -std=c++$s -w -I"$w/$p-$i" "$w/$p-$i/m.cpp" "$w/$p-$i/b.cpp" -o "$w/prog" 2>/dev/null && { "$w/prog"; v=$?; } || v="does not link"
    echo "$p c++$s $i $cc $v"
  done; done; done
done
