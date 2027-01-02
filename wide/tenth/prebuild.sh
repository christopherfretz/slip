#!/usr/bin/env bash
# prebuild.sh TREE KILN WORK: LLVM's own libraries, googletest and both TableGen programs, by kiln++, in TREE's build folder (a copy by
# twin.sh, configured for g++ 13 and never filled). No clang name reaches them, so they can be made before the run has ended.
set -uo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
B="$(realpath "$1")/build" W="$(realpath -m "$3")"; export KILN_CXX="$(realpath -s "$2")" KILN_LOG="$W/calls.jsonl"; mkdir -p "$W"
say() { echo "$(date -u +%H:%M:%S) $*" | tee -a "$W/steps.txt"; }
cd "$B"; date +%s > "$W/began"
find . \( -name '*.o' -o -name '*.a' \) -delete
find bin -type f -delete
grep -rlZ --include=build.make --include=link.txt -F /usr/bin/g++-13 . | xargs -0 sed -i "s|/usr/bin/g++-13|$here/kiln-cxx.py|g"
say "start"
tm_build make -f CMakeFiles/Makefile2 -k --output-sync=target lib/all third-party/unittest/all > "$W/libs.log" 2>&1; say "make -k lib/all: exit $?"
# Only through Makefile2: the top Makefile may run CMake again, which writes g++ 13 back into every rule and removes generated files.
tm_build make -f CMakeFiles/Makefile2 -k --output-sync=target lib/Testing/Support/CMakeFiles/LLVMTestingSupport.dir/all \
  lib/Testing/Annotations/CMakeFiles/LLVMTestingAnnotations.dir/all > "$W/testing.log" 2>&1; say "test support: exit $?"
git ls-files . | xargs -d '\n' touch -c
say "$(python3 -I "$here/who-made.py" "$B" "$W/calls.jsonl")"
say "generated files of clang that differ from the commit: $(git diff --name-only -- . | wc -l)"
python3 -I - "$W/calls.jsonl" <<'P' | tee -a "$W/steps.txt"
import json, sys
last = {}
for l in open(sys.argv[1]):
    g = json.loads(l)
    if g['src']: last[g['dir'], g['out']] = g
v = list(last.values())
print('objects %d, failed %d, at gnu++20 %d, by g++ %s' % (len(v), sum(g['rc'] != 0 for g in v), sum(g.get('std20', False) for g in v), [g['src'].split('/')[-1] for g in v if g.get('gxx')]))
P
