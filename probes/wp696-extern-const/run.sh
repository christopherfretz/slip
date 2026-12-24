#!/bin/bash
# Usage: run.sh <compiler>...   Prints the exit value of each image: the value a user sees.
cd "$(dirname "$0")" || exit 1
t=$(mktemp -d)
for cc in "$@"; do for std in 17 20 23; do for o in -O0 -O2; do for dir in . twin; do
  line="$cc c++$std $o $dir:"
  for i in before after; do
    if "$cc" -std=c++$std $o -I"$dir" "$dir/$i.cpp" "$dir/b.cpp" -o "$t/x" 2>"$t/e"; then "$t/x"; line="$line $i=$?"; else line="$line $i=error"; fi
  done
  echo "$line"
done; done; done; done
