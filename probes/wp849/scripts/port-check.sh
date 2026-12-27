#!/usr/bin/env bash
# port-check.sh OUT BASE_SLIP PORT_SLIP : the hand programs of reach_holds.rs (the folders that the failing tests kept in
# $SLIP_TEST_ROOT) with the tool before the port, with the port and the switch off, and with the port and the switch on
set -u
out=$1; base=$2; port=$3; mkdir "$out"
one() { # PROGRAM-DIR WHO TOOL [VAR=1]
  local d=$1 n; n=$(basename "$d" | sed 's/.*reach-holds-//; s/-c++20.*//'); local o=$out/$n/$2; mkdir -p "$o"
  env -u SLIP_TRIAL_REACH_HOLDS SLIP_HARNESS=1 ${4:+"$4"} "$3" migrate run --from llvm --to mason -j 1 --closed-world --judged-control \
    --judge-rounds 40 --db "$d/src/compile_commands.json" --owned "$d/src" --readonly "$d/src/dep" --policy "$d/policy" \
    --store "$o/store" --summary "$o/summary.json" --relative-to "$d/src" --patch "$o/final.patch" > "$o/out" 2>&1; echo $? > "$o/rc"; }
for d in "$SLIP_TEST_ROOT"/*-unset-true-*; do
  one "$d" base "$base" & one "$d" off "$port" & one "$d" on "$port" SLIP_TRIAL_REACH_HOLDS=1 & wait
done
python3 -I - "$out" <<'P'
import json, os, sys
o = sys.argv[1]
def judged(s):
    if isinstance(s, dict):
        for k, v in s.items():
            if k == 'judged_control' and isinstance(v, dict): yield v
            else: yield from judged(v)
    elif isinstance(s, list):
        for v in s: yield from judged(v)
def end(d):
    s = json.load(open(d + '/summary.json')); c = s['stayer_census']; j = list(judged(s))[-1]
    p = d + '/final.patch'
    st = [[(u['name'], u['reason']) for u in x['units']] for x in j['stays']]
    return dict(rc=open(d + '/rc').read().strip(), stop=s['stop_reason'], movers=c['movers'], stayers=sorted(r['name'] for r in c['rows']), stays=st, plans=1 + sum('unpublished' in x for x in j['stays'])), open(p, 'rb').read() if os.path.exists(p) else b''
for n in sorted(os.listdir(o)):
    b, f, w = (end(f'{o}/{n}/{x}') for x in ('base', 'off', 'on'))
    print(f'{n}: off equals base: {b == f} (patch {len(f[1])} bytes); on differs from off: {w[0] != f[0]}')
    for x, e in (('base', b), ('off', f), ('on', w)): print('  ', x, json.dumps(e[0]))
P
