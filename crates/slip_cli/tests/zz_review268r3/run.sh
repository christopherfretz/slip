#!/bin/bash
# usage: run.sh <probe-dir> [rule]   (default rule: relocate legacy => :: acme)
# Runs an existing slip binary (no cargo) over pre/ post/ dep/ of the probe; compile flags from <probe>/flags.
set -u
SLIP=${SLIP:-/build/slip-helper/target-review-268r3/debug/slip}
P=$(cd "$1" && pwd); rule=${2:-"relocate legacy => :: acme"}; name=$(basename $P)
EXTRA=$( [ -f $P/flags ] && cat $P/flags || true)
W=${RUNS:-/build/slip-helper/zz-review-268r3/runs-mine}/probe-$name
[ -d "$W" ] && find "$W" -mindepth 1 -delete
mkdir -p $W/s $W/post
cp $P/pre/* $W/s/; cp $P/post/* $W/post/
inc=""; ro=""
if [ -d "$P/dep" ]; then mkdir -p $W/dep; cp $P/dep/* $W/dep/; inc="-I$W/dep "; ro="--readonly $W/dep"; fi
{ echo "["; first=1
  for f in $P/pre/*.cpp; do b=$(basename $f)
    [ $first = 1 ] || echo ","; first=0
    printf '{"directory": "%s", "file": "%s", "command": "clang++ -std=c++20 %s%s -c %s"}' "$W/s" "$b" "$inc" "$EXTRA " "$b"
  done; echo "]"; } > $W/cdb.json
cd $W
out=$($SLIP parse --db cdb.json --store store -j 2 2>&1); plan=$(echo "$out" | awk '$1=="plan"{print $2}')
[ -z "$plan" ] && { echo "[$name] PARSE FAILED: $out"; exit 1; }
echo "$rule" > reloc.txt
$SLIP declare --plan $plan --store store --from reloc.txt --out d.decl --owned s $ro --root $W/s --post $W/post > decl.log 2>&1 || { echo "[$name] DECLARE FAILED"; cat decl.log; exit 1; }
$SLIP verify --plan $plan --store store -j 2 --root $W/s --post $W/post --declared d.decl --report report.json > verify.log 2>&1
echo "[$name] slip exit=$? $(tail -1 verify.log)"
grep '^slip: ' verify.log | head -3 | sed 's/^/   /'
python3 -I -c 'import json,sys; r=json.load(open(sys.argv[1])); [print("  ", g["kind"], g["name"]) for g in r["findings"]["groups"]]' report.json
