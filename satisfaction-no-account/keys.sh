#!/bin/sh
# usage: sh keys.sh <absolute path of kiln++>
# Writes the satisfaction keys of every program beside it, as <program>.keys (the same at C++20 and C++23, or it says so)
cd "$(dirname "$0")/programs" || exit 1
dump() { "$1" -std="$2" -fsyntax-only -fkiln-written-ref-keys -fkiln-dump-written-refs "$3" 2>&1 || echo "rejected"; }
for p in *.cpp; do
  a=$(dump "$1" c++20 "$p" | grep -E 'key=sat:|rejected')
  b=$(dump "$1" c++23 "$p" | grep -E 'key=sat:|rejected')
  [ "$a" = "$b" ] || echo "$p: C++20 and C++23 differ"
  printf '%s\n' "$b" > "${p%.cpp}.keys"
done
