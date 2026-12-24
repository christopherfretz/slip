#!/bin/bash
# SLIP=<slip binary> [GCC=<installation of libstdc++ 13>] bash run.sh <out> [gnu++23 [g++-13]] [header...]
# For each header one line: what the engine says, then what `slip verify` says of the plain rename, and the keys it does not waive.
set -e
here=$(cd "$(dirname "$0")"; pwd); out=$1; s=${2:-gnu++23}; cc=${3:-g++-13}; shift; shift || true; shift || true
gcc=${GCC:-/usr/lib/gcc/x86_64-linux-gnu/13}; export SLIP_HARNESS=1
unset MAKEFLAGS CARGO_MAKEFLAGS TM_JOBSERVER_FIFO SLIP_JOBSERVER_FIFO
mkdir -p "$out"; out=$(cd "$out"; pwd)
for h in ${@:-memory iterator iostream vector functional algorithm}; do
w=$(mktemp -d "$out/$h.XXXX"); mkdir $w/src $w/post; cp "$here/$h.cpp" $w/src/m.cpp; sed 's/\blegacy\b/acme/g' "$here/$h.cpp" > $w/post/m.cpp
echo "[{\"directory\":\"$w/src\",\"file\":\"$w/src/m.cpp\",\"arguments\":[\"$cc\",\"-std=$s\",\"--gcc-install-dir=$gcc\",\"-c\",\"$w/src/m.cpp\"]}]" > $w/db.json
"$SLIP" migrate run --from legacy --to acme -j 1 --closed-world --judged-control --judge-rounds 40 --db $w/db.json --owned $w/src --store $w/st --summary $w/q.json --relative-to $w/src --patch $w/p > $w/migrate.log 2>&1 || true
printf 'relocate legacy => :: acme\nenumerate\n' > $w/rule.txt
plan=$("$SLIP" parse -j 1 --db $w/db.json --store $w/v --owned $w/src 2> $w/parse.log | sed -n 's/^plan //p' | head -1)
"$SLIP" declare -j 1 --plan $plan --from $w/rule.txt --out $w/rules.out --store $w/v --owned $w/src --root $w/src --post $w/post > $w/declare.log 2>&1
"$SLIP" verify -j 1 --plan $plan --declared $w/rules.out --root $w/src --post $w/post --store $w/v --report $w/rep.json > $w/verify.log 2>&1 || true
python3 -I - $h $w/q.json $w/rep.json <<'P'
import json,os,sys
h,q,r=sys.argv[1:]; v=json.load(open(r)); print(h, '| engine', json.load(open(q))['stop_reason'], '| verify', v['verdict'])
no={}
for n in v.get('not_verified') or []:
    for c in n.get('not_waived') or []: no[c['cause']]=c; print('  not waived:', c['cause'], '| kind', c['kind'], '| keys', c['keys'])
for g in v['findings']['groups']:
    if g['cause'] in no:
        p=(g.get('where') or {}).get('pre') or {}
        same='equal' if g['pre']==g['post'] else 'different'
        print('   ', g['key'][:16], '|', g.get('name') or '(no name)', '|', os.path.basename(g.get('file') or '?'), p.get('line') or '-', '| before and after', same)
P
done
