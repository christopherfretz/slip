#!/bin/bash
# verify.sh <slip binary> <new scratch dir>: `slip verify` on the images that were
# written by hand, for a declaration that enumerates what is new in each image.
H=$(cd "$(dirname "$0")" && pwd); S=$1; export SLIP_HARNESS=1
for i in qualified using stays; do
  for std in 17 20 23; do
    W=$2/$i-$std; mkdir -p "$W"; cp -r "$H/src" "$W/src"; cp -r "$H/images/$i" "$W/post"
    python3 - "$W" $std <<'P'
import json, sys
d, std = sys.argv[1:]
unit = lambda f: {"directory": d + "/src", "file": f, "arguments": ["clang++-19", "-std=c++" + std, "-c", f]}
json.dump([unit("m.cpp"), unit("b.cpp")], open(d + "/cdb.json", "w"))
P
    "$S" parse -j 1 --db "$W/cdb.json" --owned "$W/src" --store "$W/store" > "$W/parse" 2>&1
    plan=$(sed -n 's/^plan //p' "$W/parse")
    { echo 'relocate legacy => :: acme'; echo 'kept legacy::Arg'
      [ $i = stays ] && echo 'kept legacy::take(legacy::Arg)'
      [ $i = using ] && printf 'placed %s\n' 'legacy::<using ::acme::take>' 'legacy::<shadow acme::take(legacy::Arg)>'
      echo enumerate; } > "$W/rule"
    "$S" declare --plan "$plan" --from "$W/rule" --out "$W/decl" --owned "$W/src" --root "$W/src" --post "$W/post" \
      --store "$W/store" --existing-list "$W/existing" > "$W/declare" 2>&1
    "$S" verify -j 1 --plan "$plan" --declared "$W/decl" --root "$W/src" --post "$W/post" --findings 20 --locate 20 \
      --report "$W/report.json" --store "$W/store" > "$W/out" 2>&1
    echo "$i c++$std: exit $?, $(grep '^verdict' "$W/out")"
    grep -h '^finding\|^slip' "$W/declare" "$W/out" | cut -c1-240 | sort -u | sed 's/^/    /'
  done
done
