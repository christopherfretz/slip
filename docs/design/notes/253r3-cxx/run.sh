#!/bin/sh
# Rewrites RESULTS.txt: clang++-19 -std=c++20 on every proof here and in review/.
cd "$(dirname "$0")" || exit 1
T=$(mktemp -d) || exit 1
: > RESULTS.txt
for f in *.cpp review/*.cpp; do
  n=${f%.cpp}
  if /usr/bin/clang++-19 -std=c++20 -w -o "$T/a.out" "$f" 2> "$T/err"; then
    "$T/a.out"; echo "$n: exit $?" >> RESULTS.txt
  elif /usr/bin/clang++-19 -std=c++20 -w -c -o "$T/a.o" "$f" 2> /dev/null; then
    echo "$n: COMPILES, LINK FAILS (undefined symbol)" >> RESULTS.txt
  else
    echo "$n: ILL-FORMED: $(grep -m1 'error:' "$T/err" | sed 's/^[^ ]* //')" >> RESULTS.txt
  fi
done
rm -f "$T/a.out" "$T/a.o" "$T/err"; rmdir "$T"
