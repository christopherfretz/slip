#!/usr/bin/env bash
# kiln-build.sh TREE KILN WORK: clang's own objects, libraries and programs, built again with kiln++ in a build folder that g++ 13
# has filled. What is not clang's (LLVM's own libraries, googletest, clang-tblgen) stays as g++ 13 made it.
set -uo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
B="$(realpath "$1")/build" W="$(realpath -m "$3")"; export KILN_CXX="$(realpath -s "$2")" KILN_LOG="$W/calls.jsonl"; mkdir -p "$W"
say() { echo "$(date -u +%H:%M:%S) $*" | tee -a "$W/steps.txt"; }
cd "$B"; date +%s > "$W/began"
find tools/clang \( -name '*.o' -o -name '*.a' \) -not -path '*/utils/TableGen/*' -delete
find lib -maxdepth 1 -name 'libclang*' -delete
find bin -maxdepth 1 \( -name 'clang-[0-9]*' -o -name clang \) -delete
find tools/clang/unittests -type f -name '*Tests' -delete
grep -rlZ --include=build.make --include=link.txt -F /usr/bin/g++-13 tools/clang | grep -zv '/utils/TableGen/' |
  xargs -0 sed -i "s|/usr/bin/g++-13|$here/kiln-cxx.py|g"
tm_build make clang-tblgen > "$W/tblgen.log" 2>&1; say "clang-tblgen (linked again): exit $?"
git ls-files . | xargs -d '\n' touch
tm_build make -f CMakeFiles/Makefile2 -k --output-sync=target tools/clang/all > "$W/all.log" 2>&1; say "make -k tools/clang/all: exit $?"
[ -e bin/clang ] && say "bin/clang: linked" || say "bin/clang: not linked"
[ -e bin/clang ] && bash "$here/hello.sh" "$B" "$W"
tm_build make -k --output-sync=target ClangUnitTests > "$W/tests.log" 2>&1; say "make -k ClangUnitTests: exit $?"
say "done"
