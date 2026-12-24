#!/bin/bash
# SLIP=<slip binary> bash run.sh [standard, c++20 by default]. Prints the stop reason of the engine, then the verdict and the findings of
# `slip verify` on the plain rename. Expected on main 9c3ac6a4d2: "rejected", "not_verified", the rows in rows.json.
set -e
here=$(cd "$(dirname "$0")"; pwd); s=${1:-c++20}; w=$(mktemp -d); mkdir -p $w/src/dep $w/post/dep; export SLIP_HARNESS=1
unset MAKEFLAGS CARGO_MAKEFLAGS TM_JOBSERVER_FIFO SLIP_JOBSERVER_FIFO
cp "$here/m.cpp" $w/src; sed 's/\blegacy\b/acme/g' "$here/m.cpp" > $w/post/m.cpp
echo "[{\"directory\":\"$w/src\",\"file\":\"$w/src/m.cpp\",\"arguments\":[\"clang++-19\",\"-std=$s\",\"-c\",\"$w/src/m.cpp\"]}]" > $w/db.json
"$SLIP" migrate run --from legacy --to acme -j 1 --closed-world --judged-control --judge-rounds 40 --db $w/db.json --owned $w/src --readonly $w/src/dep --store $w/st --summary $w/q.json --relative-to $w/src --patch $w/p --declared $w/d.decl > $w/out 2>&1 || true
python3 -I -c "import json,sys; print('engine', json.load(open(sys.argv[1]))['stop_reason'])" $w/q.json
printf 'relocate legacy => :: acme\nenumerate\n' > $w/rule.txt
plan=$("$SLIP" parse -j 1 --db $w/db.json --store $w/v --owned $w/src --readonly $w/src/dep | sed -n 's/^plan //p' | head -1)
"$SLIP" declare -j 1 --plan $plan --from $w/rule.txt --out $w/rules.out --store $w/v --owned $w/src --readonly $w/src/dep --root $w/src --post $w/post > $w/declare.log 2>&1
"$SLIP" verify -j 1 --plan $plan --declared $w/rules.out --root $w/src --post $w/post --store $w/v --report $w/rep.json > $w/verify.log 2>&1 || true
python3 -I - $w/rep.json <<'P'
import json,sys
v=json.load(open(sys.argv[1])); print('verify', v['verdict']); print(json.dumps({k:v.get(k) for k in('not_verified','causes','findings')},indent=1))
P
echo "files in $w"
