#!/bin/bash
# run575.sh <slip> <out dir>: the original probe through `migrate run`, then `slip verify` of the image.
set -u; SLIP=$1; O=$2; mkdir -p "$O"; S=$O/src
[ -d "$S" ] || cp -r $BUILD/briefs/575-probes/probes/lost-candidate/src "$S"
printf '[{"directory":"%s","file":"%s/json.cpp","arguments":["/usr/bin/clang++-19","-std=c++20","-I%s","-c","%s/json.cpp"]}]' "$S" "$S" "$S" "$S" > "$O/cdb.json"
own="--owned $S --readonly $S/dep"
if [ ! -f "$O/final.patch" ]; then
SLIP_HARNESS=1 "$SLIP" migrate run --from llvm --to mason -j 1 --db "$O/cdb.json" $own --store "$O/ms" --patch "$O/final.patch" --vfs "$O/vfs.json" --declared "$O/declared.decl" --summary "$O/summary.json" --relative-to "$S" > "$O/migrate.log" 2>&1; echo "migrate exit $?"
diff "$O/final.patch" $BUILD/briefs/575-probes/probes/lost-candidate/final.patch && echo "patch as the probe's"
fi
[ -d "$O/post" ] || { cp -r "$S" "$O/post"; (cd "$O/post" && patch -s -p0 < "$O/final.patch"); }
V=$O/vs-$(basename "$SLIP")${3:-}
PLAN=$("$SLIP" parse -j 1 --db "$O/cdb.json" --store "$V" $own | sed -n 's/^plan *//p'); echo "$PLAN" > "$O/plan"
"$SLIP" verify --round 1 --findings 1000 -j 1 --plan "$PLAN" --store "$V" --declared "$O/declared.decl" --root "$S" --post "$O/post" --report "$O/report${3:-}.json"; echo "verify exit $?"
