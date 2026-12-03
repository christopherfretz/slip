#!/bin/sh
# Rewrites RESULTS.txt. clang++-19 -std=c++20 -fsyntax-only unless a value is needed.
cd "$(dirname "$0")" || exit 1
T=$(mktemp -d)
{
for order in "-DDEP_FIRST" ""; do for g in "acme::g" "legacy::g"; do for d in "legacy::D" "acme::D"; do
  printf 'ns1 order=%-11s g=%-10s d=%-10s : ' "${order:-own_first}" "$g" "$d"
  if clang++-19 -std=c++20 -fsyntax-only $order -DG_SPELL=$g -DD_SPELL=$d -x c++ ns1_common.h 2>/dev/null; then echo ok; else echo ill-formed; fi
done; done; done
printf 'ns2 respelled at the alias anchor : '; clang++-19 -std=c++20 -fsyntax-only ns2.cpp 2>/dev/null && echo ok || echo ill-formed
printf 'ns2 kept                          : '; clang++-19 -std=c++20 -fsyntax-only -DKEEP ns2.cpp 2>/dev/null && echo ok || echo ill-formed
for v in "" -DBODY_EDITED -DFOUND_STAYS -DFOUND_AND_HOLDER_STAY; do printf 'mb1 %-24s : ' "${v:-naive}"; clang++-19 -std=c++20 -fsyntax-only $v mb1.cpp 2>/dev/null && echo ok || echo ill-formed; done
printf 'mb2 body kept   : '; clang++-19 -std=c++20 -fsyntax-only mb2.cpp 2>/dev/null && echo ok || echo ill-formed
printf 'mb2 body edited : '; clang++-19 -std=c++20 -fsyntax-only -DEDIT_ROOT mb2.cpp 2>/dev/null && echo ok || echo ill-formed
clang++-19 -std=c++20 mb3.cpp -o "$T/a" 2>/dev/null; "$T/a"; a=$?
clang++-19 -std=c++20 -DEDITED mb3.cpp -o "$T/b" 2>/dev/null; "$T/b"; b=$?
echo "mb3 stringized use: body kept exit $a; body edited exit $b (both compile; the value changes)"
for v in -DWHOLE -DWRAP ""; do printf 'h1 %-8s : ' "${v:-refused}"; clang++-19 -std=c++20 -fsyntax-only $v h1.cpp 2>/dev/null && echo ok || echo ill-formed; done
} > RESULTS.txt
rm -f "$T/a" "$T/b"; rmdir "$T"
cat RESULTS.txt
