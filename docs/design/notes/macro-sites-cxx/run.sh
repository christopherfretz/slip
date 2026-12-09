#!/bin/sh
# clang++-19 proof set for research/designs/fable-macro-sites-2026-12-08.md. Rewrites RESULTS.txt.
cd "$(dirname "$0")" || exit 1
T=$(mktemp -d); CXX="clang++-19 -std=c++20 -w"
c() { if $CXX "$@" -o "$T/a" 2>/dev/null; then "$T/a"; echo "compiles, exit $?"; else echo "ill-formed"; fi; }
{
echo "a1 two meanings   as written : $(c a1_two_meanings.cpp)"
echo "a1 two meanings   edited     : $(c -DEDITED a1_two_meanings.cpp)"
echo "a2 gtest shape    as written : $(c a2_gtest_shape.cpp)"
echo "a2 gtest shape    edited     : $(c -DEDITED a2_gtest_shape.cpp)"
echo "a3 paste edge     as written : $(c -DEDGE a3_paste.cpp)"
echo "a3 paste edge     edited     : $(c -DEDGE_EDITED a3_paste.cpp)"
echo "a3 paste interior as written : $(c a3_paste.cpp)"
echo "a3 paste interior edited     : $(c -DINTERIOR_EDITED a3_paste.cpp)"
echo "a4 stringize only as written : $(c a4_stringize_only.cpp)"
echo "a4 stringize only edited     : $(c -DEDITED a4_stringize_only.cpp)"
echo "b1 local body     naive      : $(c b1_local_body.cpp)"
echo "b1 local body     body edited: $(c -DBODY_EDITED b1_local_body.cpp)"
echo "b2 two contexts   unrooted   : $(c b2_body_two_contexts.cpp)"
echo "b2 two contexts   rooted     : $(c -DROOTED b2_body_two_contexts.cpp)"
} > RESULTS.txt
rm -f "$T/a"; rmdir "$T"; cat RESULTS.txt
