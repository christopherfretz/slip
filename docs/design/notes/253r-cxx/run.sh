#!/bin/sh
# Rewrites RESULTS.txt: every proof of design 253r with clang++-19.
cd "$(dirname "$0")" || exit 1
CXX=/usr/bin/clang++-19
: > RESULTS.txt
for f in p2_pre p2_post_keep p2_post_reroot p4_pre p4_post_keep p4_post_reroot p4_post_direct \
         p5_pre p5_post_keep p5_post_reroot p6_pre p6_post_keep p6_post_reroot p7_pre p7_post \
         p8_pre p8_post_keep p8_post_direct p9_pre p9_post_keep p9_post_direct p11_pre p11_post_reroot \
         p12_pre p12_post_keep p12_post_direct; do
  if $CXX -std=c++20 -fsyntax-only "$f.cpp" 2>/dev/null; then r=ok; else r=REJECTED; fi
  echo "$f $r" >> RESULTS.txt
done
for d in "" "-DUSE_V2"; do
  for s in "acme::f" "acme::v1::f"; do
    if $CXX -std=c++20 -fsyntax-only $d "-DSPELL=$s" p10.cpp 2>/dev/null; then r=ok; else r=REJECTED; fi
    echo "p10 [$d] SPELL=$s $r" >> RESULTS.txt
  done
done
for d in "" "-DUSE_V2"; do
  for s in "acme::f" "legacy::f"; do
    if $CXX -std=c++20 -fsyntax-only $d "-DSPELL=$s" p13.cpp 2>/dev/null; then r=ok; else r=REJECTED; fi
    echo "p13 [$d] SPELL=$s $r" >> RESULTS.txt
  done
done
cat RESULTS.txt
