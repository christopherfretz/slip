#!/usr/bin/env bash
# trial-units.sh ROOT: the 30 units of the trial and four that declare names of the steps file
# (a `rename` line whose name no unit declares ends the run), a comma list for run.sh --only
python3 -I - "$1" <<'PY'
import json
import sys
db = sorted(e['file'].split('/src/clang/')[-1] for e in json.load(open(sys.argv[1] + '/wide/clang.json')) if '/src/clang/' in e['file'])
pick = lambda n, *d: (lambda v: [v[i * len(v) // n] for i in range(n)])([f for f in db if f.startswith(d)])  # noqa: E731
got = pick(5, 'lib/ASTMatchers/') + pick(5, 'unittests/ASTMatchers/') + pick(10, 'lib/Sema/') + pick(10, 'lib/Driver/')
if 'lib/Sema/SemaLookup.cpp' not in got:  # the unit of a hand edit
    got[10] = 'lib/Sema/SemaLookup.cpp'
assert len(set(got)) == len(got), got
got += ['lib/Format/FormatToken.cpp', 'lib/AST/CommentSema.cpp', 'lib/Interpreter/Value.cpp', 'lib/Analysis/Dominators.cpp']
print(','.join('src/clang/' + x for x in got))
PY
