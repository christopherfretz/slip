#!/bin/sh
# usage: sh verify.sh <slip binary> <new output directory> [extra declaration line]
# Example of an extra line: "changed legacy::M"
set -eu
slip=$1 out=$2 extra=${3:-}
here=$(cd "$(dirname "$0")" && pwd)
mkdir -p "$out"; cp -r "$here/before" "$here/after" "$out"; cd "$out"
cat > cdb.json <<J
[{"directory": "$PWD/before", "file": "a.cpp", "command": "clang++-19 -std=c++20 -I. -c a.cpp"},
 {"directory": "$PWD/before", "file": "b.cpp", "command": "clang++-19 -std=c++20 -I. -c b.cpp"}]
J
printf 'relocate legacy => :: acme\nstayer legacy::S\n%s\n' "$extra" > rules.txt
own="--owned before --readonly before/dep"
plan=$("$slip" parse -j 1 --db cdb.json --store store $own | sed -n 's/^plan //p')
"$slip" declare -j 1 --plan "$plan" --from rules.txt --out declared --store store $own --root before --post after > declare.log
"$slip" verify -j 1 --findings 100 --plan "$plan" --declared declared --root before --post after --store store --report report.json > verify.log || true
python3 - <<'P'
import json, os
r = json.load(open("report.json")); base = lambda p: os.path.basename(p or "")
print("verdict", r["verdict"], "| outcome_verdict", r.get("outcome_verdict"), "| observers", {k: v for k, v in r["observers"].items() if v})
for g in r["findings"]["groups"]:
    w = g["where"]; at = lambda s: f"{base(w[s]['file'])}:{w[s]['line']}:{w[s]['column']}"
    print(f"{g['kind']} | {g['name']} | field {g['field']} | before {at('pre')} | after {at('post')} | observers {g['observers']}, first {base(g['first'])}")
P
