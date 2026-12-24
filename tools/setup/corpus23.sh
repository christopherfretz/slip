#!/bin/bash
# corpus23.sh: a second copy of the corpus whose compile database says C++23, in $SLIP_CORPUS_DIR with 23 appended. Run corpus.sh first, then
# this in the same worktree. The generated headers are still built at C++17: one of LLVM's own headers does not compile at C++23
# with clang 19 and libstdc++ 14 (a unique_ptr to an incomplete type). For that reason 4 of the 143 C++ files of lib/Support do not either;
# they are printed at the end.
set -e; . "$(dirname "${BASH_SOURCE[0]}")/../env.sh"; A=$SLIP_CORPUS_DIR/llvm; export SLIP_CORPUS_DIR=${SLIP_CORPUS_DIR%/}23; C=$SLIP_CORPUS_DIR/llvm
mkdir -p "$C"; [ -d "$C/src" ] || cp -a "$A/src" "$A/fetch.stamp" "$A/fetch.log" "$C/"
[ -s "$C/generate.stamp" ] || bash "$SLIP_TOOLS/setup/heavy.sh" cargo xtask corpus configure llvm
[ -e "$C/compile_commands.cxx17.json" ] || cp "$C/build/compile_commands.json" "$C/compile_commands.cxx17.json"
sed -i -E 's/-std=(c|gnu)\+\+17/-std=\1++23/g' "$C/build/compile_commands.json"
grep -oE 'std=[a-z0-9+]+' "$C/build/compile_commands.json" | sort | uniq -c
python3 - "$C/build/compile_commands.json" <<'P'
import json,sys,subprocess,shlex
from concurrent.futures import ThreadPoolExecutor
l=[e for e in json.load(open(sys.argv[1])) if '/lib/Support/' in e['file'] and e['file'].endswith('.cpp')]
def f(e):
    a=e.get('arguments') or shlex.split(e['command']); i=a.index('-o'); a=a[:i]+a[i+2:]+['-fsyntax-only','-w']
    r=subprocess.run(a,cwd=e['directory'],capture_output=True,text=True)
    m=[x for x in r.stderr.split('\n') if 'error:' in x]
    return e['file'],r.returncode,(m or [''])[0]
with ThreadPoolExecutor(4) as p: o=list(p.map(f,l))
print('units',len(l),'that do not compile',sum(1 for x in o if x[1]))
for x in o:
    if x[1]: print(*x)
P
