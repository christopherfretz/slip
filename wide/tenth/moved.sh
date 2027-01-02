#!/usr/bin/env bash
# moved.sh ROOT TREE PATCH KILN WORK: the moved tree, wholly by kiln++, after prebuild.sh has made LLVM's part in TREE's build folder.
#
# TREE (a copy by twin.sh) gets ROOT's last commit, PATCH (checked on a fresh copy first) and wide/ninth/hand/after. Then clang's
# objects, libraries, programs and unit tests, the hello programs (C++ ten times at each of -O0 to -O3) and the tests. WORK is the
# work directory of prebuild.sh, so calls.jsonl has all calls.
set -uo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(realpath "$1")" T="$(realpath "$2")" P="$(realpath "$3")" W="$(realpath -m "$5")"; B="$T/build"
export KILN_CXX="$(realpath -s "$4")" KILN_LOG="$W/calls.jsonl"; mkdir -p "$W"
declare -F tm_build >/dev/null || { echo "source the recipe env.sh first" >&2; exit 2; }
say() { echo "$(date -u +%H:%M:%S) $*" | tee -a "$W/steps.txt"; }
git -C "$T" fetch -q "$ROOT" main && git -C "$T" merge -q --ff-only FETCH_HEAD || { say "the tree does not follow ROOT: STOP"; exit 1; }
p=-p1; grep -q '^--- a/' "$P" || p=-p0
git -C "$T" worktree add -q --detach "$W/copy" HEAD
git -C "$W/copy" apply "$p" --check "$P"; say "git apply --check on a copy: exit $?"
git -C "$T" apply "$p" --numstat "$P" > "$W/numstat"
say "files $(wc -l < "$W/numstat"), generated ones $(grep -c "	build/" "$W/numstat"), lines $(awk '{a+=$1; d+=$2} END {print "+" a " -" d}' "$W/numstat")"
git -C "$T" apply "$p" "$P" || { say "git apply: failed: STOP"; exit 1; }
git -C "$T" add -A && git -C "$T" commit -qm "The move" && say "the move: committed"
for h in "$here"/../ninth/hand/after/*.patch; do git -C "$T" apply --index "$h"; say "$(basename "$h"): exit $?"; done
git -C "$T" commit -qm "The edits after the move"
date +%s > "$W/began"
cd "$B"
grep -rlZ --include=build.make --include=link.txt -F /usr/bin/g++-13 . | xargs -0 -r sed -i "s|/usr/bin/g++-13|$here/kiln-cxx.py|g"
# Only through Makefile2: see prebuild.sh.
mk() { tm_build make -f CMakeFiles/Makefile2 -k --output-sync=target "$@"; }
# Both generators before the touch: a generator linked later writes its files again, from the .td files. One of them, Options.td, still
# names TargetOptions, which an earlier rename made TargetOptions_clang in the generated file only.
mk tools/clang/utils/TableGen/CMakeFiles/clang-tblgen.dir/all utils/TableGen/CMakeFiles/llvm-tblgen.dir/all > "$W/tblgen.log" 2>&1; say "the generators: exit $?"
git ls-files . | xargs -d '\n' touch -c
mk tools/clang/all > "$W/all.log" 2>&1; say "make -k tools/clang/all: exit $?"
say "generated files that differ from the commit: $(git diff --name-only -- . | wc -l)"
if [ -e bin/clang ] && [ "$(stat -Lc %Y bin/clang)" -ge "$(cat "$W/began")" ]; then
  say "bin/clang: linked"; bash "$here/../ninth/hello.sh" "$B" "$W"
  cd "$W/hello"; crash=0
  for o in -O0 -O1 -O2 -O3; do
    n=0; for i in 1 2 3 4 5 6 7 8 9 10; do "$B/bin/clang++" $o x.cpp -o "x$o.$i" > "x$o.$i.log" 2>&1 && [ "$("./x$o.$i")" = "hello from C++ 6" ] || n=$((n + 1)); done
    say "hello in C++ at $o, ten times: $n failed"; crash=$((crash + n))
  done
  say "hello in C++: $crash of 40 failed"; cd "$B"
else say "bin/clang: not linked"; fi
mk tools/clang/unittests/CMakeFiles/ClangUnitTests.dir/all > "$W/tests.log" 2>&1; say "make -k ClangUnitTests: exit $?"
say "$(python3 -I "$here/who-made.py" "$B" "$W/calls.jsonl")"
k="${TEST_SLOTS:-$(tm_slots 1024)}"
tm_fixed "$k" sh -c 'exec python3 -I "$@" "${TM_JOBS_SLOTS:-1}"' _ "$here/../ninth/run-tests.py" "$B" "$W/began" "$W/ran" "${TEST_SECONDS:-1200}" > "$W/tests.md" 2> "$W/tests.err"
say "tests: $(head -1 "$W/tests.md")"
say "finished"
