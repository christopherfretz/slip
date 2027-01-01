#!/usr/bin/env bash
# hello.sh BUILD WORK: `clang --version`, and a program in C and one in C++ compiled with the built clang, and run.
set -uo pipefail
B="$(realpath "$1")" W="$(realpath "$2")"
say() { echo "$(date -u +%H:%M:%S) $*" | tee -a "$W/steps.txt"; }
mkdir -p "$W/hello"; cd "$W/hello"
find . -mindepth 1 -delete
printf '#include <stdio.h>\nint main(void) { puts("hello from C"); return 0; }\n' > c.c
printf '#include <iostream>\n#include <vector>\nint main() { std::vector<int> v{1, 2, 3}; int s = 0; for (int x : v) s += x; std::cout << "hello from C++ " << s << "\\n"; }\n' > x.cpp
"$B/bin/clang" --version > version.txt 2>&1; say "clang --version: exit $?; $(head -1 version.txt | sed 's/ (.*//')"
"$B/bin/clang" c.c -o c > c.log 2>&1 && ./c > c.out 2>&1; say "hello in C: exit $?; $(cat c.out 2>/dev/null)"
"$B/bin/clang++" -O2 x.cpp -o x > x.log 2>&1 && ./x > x.out 2>&1; say "hello in C++: exit $?; $(cat x.out 2>/dev/null)"
