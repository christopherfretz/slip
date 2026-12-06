#!/bin/bash
# zz review-318 driver: mirrors verify_wrong_images.rs run_with_post for one probe.
# usage: zz_run.sh <slip-binary> <probe-dir> <work-dir>
set -u
SLIP=$1; DIR=$(cd "$2" && pwd); WORK=$3
mkdir -p "$WORK"; cd "$WORK"
PRE=$DIR/pre; POST=$DIR/post
printf '[\n{"directory": "%s", "file": "a.cpp", "command": "clang++ -std=c++20 -I. -Idep -c a.cpp"}\n]\n' "$PRE" > cdb.json
out=$("$SLIP" parse --db cdb.json --store store -j 1) || { echo "parse failed"; exit 2; }
plan=$(printf '%s\n' "$out" | sed -n 's/^plan //p')
cp "$DIR/rule" rule.txt
refused=""
for i in 1 2 3 4; do
  args=(declare --plan "$plan" --store store --from rule.txt --out d.decl --owned "$PRE")
  [ -d "$PRE/dep" ] && args+=(--readonly "$PRE/dep")
  args+=(--root "$PRE" --post "$POST")
  if err=$("$SLIP" "${args[@]}" 2>&1 >/dev/null); then break; fi
  n=$(printf '%s\n' "$err" | sed -n 's/.*rule.txt:\([0-9]*\): no unit: .*/\1/p' | head -1)
  [ -z "$n" ] && { echo "declare error: $err"; exit 3; }
  refused="$refused [$(sed -n "${n}p" rule.txt)]"; sed -i "${n}s/.*//" rule.txt
done
"$SLIP" verify --plan "$plan" --store store --round 1 --declared d.decl --root "$PRE" --post "$POST" \
  --findings 100000 --locate 100000 --report rep.json >/dev/null 2>verify.err
echo "verify_exit=$? refused=${refused:-none}"
python3 -I -c '
import json,sys
r=json.load(open("rep.json"))
print("verdict", r["verdict"])
print("states", {k:v for k,v in r["observers"].items() if k not in ("plan","selected") and v})
for g in r["findings"]["groups"]: print("finding", g.get("kind"), "|", g.get("name"))
'
