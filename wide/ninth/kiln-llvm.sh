#!/usr/bin/env bash
# kiln-llvm.sh TREE KILN WORK: after kiln-build.sh: LLVM's own libraries, googletest and the two TableGen programs with kiln++ too,
# and then every clang program linked again. C and assembler files stay with the C compiler.
set -uo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
B="$(realpath "$1")/build" W="$(realpath -m "$3")"; export KILN_CXX="$(realpath -s "$2")" KILN_LOG="$W/calls.jsonl"; mkdir -p "$W"
say() { echo "$(date -u +%H:%M:%S) $*" | tee -a "$W/steps.txt"; }
cd "$B"; date +%s > "$W/began"
find lib utils/TableGen third-party tools/clang/utils/TableGen -name '*.o' -delete
find lib -name '*.a' -not -name 'libclang*' -delete
grep -rlZ --include=build.make --include=link.txt -F /usr/bin/g++-13 . | xargs -0 sed -i "s|/usr/bin/g++-13|$here/kiln-cxx.py|g"
tm_build make -f CMakeFiles/Makefile2 -k --output-sync=target lib/all third-party/unittest/all > "$W/libs.log" 2>&1; say "make -k lib/all: exit $?"
tm_build make -k --output-sync=target LLVMTestingSupport LLVMTestingAnnotations clang-tblgen > "$W/tblgen.log" 2>&1; say "test support, clang-tblgen: exit $?"
git ls-files . | xargs -d '\n' touch
say "generated files that differ from the commit: $(git diff --name-only -- . | wc -l)"
tm_build make -f CMakeFiles/Makefile2 -k --output-sync=target tools/clang/all > "$W/all.log" 2>&1; say "make -k tools/clang/all: exit $?"
[ "$(stat -Lc %Y bin/clang)" -ge "$(cat "$W/began")" ] && say "bin/clang: linked" && bash "$here/hello.sh" "$B" "$W" || say "bin/clang: not linked"
tm_build make -k --output-sync=target ClangUnitTests > "$W/tests.log" 2>&1; say "make -k ClangUnitTests: exit $?"
