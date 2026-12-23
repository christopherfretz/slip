#!/bin/sh
# Print the exit code of both images for each compiler and standard.
cd "$(dirname "$0")" || exit 1
t=$(mktemp) || exit 1
for i in before after; do for s in c++17 c++20 c++23; do for c in clang++-19 g++-14; do
  if "$c" -w "-std=$s" "$i/m.cpp" "$i/b.cpp" -o "$t"; then "$t"; echo "$i $s $c $?"; else echo "$i $s $c does not build"; fi
done; done; done
rm -f "$t"
