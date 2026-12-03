#!/bin/bash
# usage: run.sh <name> <pre.cpp> <post.cpp> <rule> [dep.h|-] [extra clang flags]
# prints verdict and finding groups
set -u
SLIP=${SLIP:-/build/slip-helper/target-review-251/debug/slip}
name=$1; pre=$2; post=$3; rule=$4; dep=${5:--}; extra=${6:-}
W=/build/slip-helper/zz-review-251/probe-$name
[ -d "$W" ] && find "$W" -mindepth 1 -delete
mkdir -p $W/s $W/post
cp "$pre" $W/s/m.cpp; cp "$post" $W/post/m.cpp
inc=""; ro=""
if [ "$dep" != "-" ]; then mkdir -p $W/dep; cp "$dep" $W/dep/d.h; inc="-I$W/dep "; ro="--readonly $W/dep"; fi
printf '[{"directory": "%s", "file": "m.cpp", "command": "clang++ -std=c++20 %s%s -c m.cpp"}]\n' "$W/s" "$inc" "$extra" > $W/cdb.json
cd $W
out=$($SLIP parse --db cdb.json --store store -j 2 2>&1); plan=$(echo "$out" | awk '$1=="plan"{print $2}')
[ -z "$plan" ] && { echo "PARSE FAILED: $out"; exit 1; }
echo "$rule" > reloc.txt
$SLIP declare --plan $plan --store store --from reloc.txt --out d.decl --owned s $ro --root $W/s --post $W/post > decl.log 2>&1 || { echo "DECLARE FAILED"; cat decl.log; exit 1; }
$SLIP verify --plan $plan --store store -j 2 --root $W/s --post $W/post --declared d.decl --report report.json > verify.log 2>&1
echo "[$name] exit=$? $(tail -1 verify.log)"
python3 -I -c 'import json,sys; r=json.load(open(sys.argv[1])); print(" observers", {k:v for k,v in r["observers"].items() if v}); [print("  ", g["kind"], g["name"]) for g in r["findings"]["groups"]]' report.json
