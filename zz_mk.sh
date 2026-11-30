#!/bin/bash
# zz_mk.sh <case> <decl> <pre a.cpp> <post a.cpp>   (one TU a.cpp)
C=/build/slip-helper/zz-review172s2fu2/cases/$1; mkdir -p $C/pre $C/post
printf '%s\n' "$2" > $C/decl.txt; printf '%s\n' "$3" > $C/pre/a.cpp; printf '%s\n' "$4" > $C/post/a.cpp; echo a.cpp > $C/tus
for s in pre post; do clang++-19 -std=c++20 -fsyntax-only $C/$s/a.cpp || echo "COMPILE-FAIL $1 $s"; done
