#!/usr/bin/env bash
# rename-three.sh ROOT OUT SLIP: the three classes that clash with a class of an LLVM library, renamed by one `slip rename --write`.
#
# The `rename` lines of a run's steps file do not rename: the run only checks that it was done. The rename reads the units that can
# hold a use and not all 1,242: every source of clang that has one of the three words, every unit of lib/Interpreter, its tests and
# clang-repl, and one unit of lib/AST (`Dependence` is used in one header only, AST/DependenceFlags.h). What the other units read is
# checked by a search for the words that are left (OUT/left.txt) and by parse-edited.sh.
set -euo pipefail
ROOT="$(realpath "$1")" OUT="$(realpath -m "$2")" S="$(realpath "$3")"
declare -F tm_build >/dev/null || { echo "source the recipe env.sh first" >&2; exit 2; }
[ ! -e "$OUT" ] || { echo "$OUT exists" >&2; exit 2; }
mkdir -p "$OUT"; cd "$OUT"
cat > three.renames <<'R'
rename clang::LiveVariables ClangLiveVariables class
rename clang::Interpreter ClangInterpreter class
rename clang::Dependence ClangDependence class
R
python3 -I - "$ROOT/wide/clang.json" <<'P'
import json, re, sys
word = re.compile(r'\b(LiveVariables|Interpreter|Dependence)\b')
def take(f):
    return '/Interpreter/' in f or '/clang-repl/' in f or f.endswith('lib/AST/ComputeDependence.cpp') or (
        '/AST/Interp/' not in f and word.search(re.sub(r'//.*', '', open(f, errors='replace').read())))
db = [e for e in json.load(open(sys.argv[1])) if take(e['file'])]
json.dump(db, open('db.json', 'w'), indent=0)
print('units that the rename reads: %d' % len(db))
open('units.txt', 'w').writelines(e['file'].split('/src/')[-1] + '\n' for e in db)
P
owned=()
while read -r d; do owned+=(--owned "$d"); done < "$ROOT/wide/owned.txt"
export SLIP_HARNESS=1; rc=0
tm_build /usr/bin/time -v -o rename.time "$S" rename --renames three.renames --free-in llvm --write \
  --candidate-patch "$OUT/candidate.patch" --relative-to "$ROOT" --db db.json --store "$OUT/store" "${owned[@]}" \
  --memory 60G --report "$OUT/report.json" > rename.out 2> rename.err || rc=$?
echo "slip rename: exit $rc; $(git -C "$ROOT" diff --shortstat)"
git -C "$ROOT" grep -nwE 'LiveVariables|Interpreter|Dependence' -- src/clang/lib src/clang/include src/clang/tools src/clang/unittests build > left.txt || true
echo "lines that still have one of the words: $(wc -l < left.txt)"
