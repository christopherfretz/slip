#!/bin/sh
# Rewrites RESULTS.txt: clang++-19 -std=c++20; "run" = compile, link, exit status.
cd "$(dirname "$0")" || exit 1
out=RESULTS.txt; : > "$out"
for f in *.cpp; do
  if clang++-19 -std=c++20 -w "$f" -o "./a.$$.out" 2> "./err.$$.txt"; then
    ./a.$$.out; echo "$f: compiles, exit $?" >> "$out"
  else
    echo "$f: ERROR: $(grep -m1 'error:' ./err.$$.txt | sed 's/^[^:]*:[0-9]*:[0-9]*: //') [$(grep -c 'error:' ./err.$$.txt) error(s)]" >> "$out"
  fi
done
rm -f "./a.$$.out" "./err.$$.txt"
cat "$out"
