#!/bin/bash
# values.sh [scratch dir]: build, link and run the source and the images that
# were written by hand. No -w: a warning would show.
H=$(cd "$(dirname "$0")" && pwd); W=${1:-$(mktemp -d)}; mkdir -p "$W"
for d in src direct own-file images/qualified images/using images/stays; do
  for c in g++-13 g++-14 clang++-19; do
    line=
    for std in 17 20 23; do
      if $c -std=c++$std "$H/$d/m.cpp" "$H/$d/b.cpp" -o "$W/prog"; then "$W/prog"; v=$?; else v=refused; fi
      line="$line c++$std=$v"
    done
    echo "$d $c:$line"
  done
done
