#!/bin/sh
# usage: run.sh <slip> <program directory> <standard> [empty work directory]
# Hand verify of before/ against after/ with `dep/` read-only, then the
# ordinary run and the site ladders on before/.
set -eu
export SLIP_HARNESS=1
slip=$1; prog=$(cd "$2" && pwd); std=$3; w=${4:-$(mktemp -d)}
cp -r "$prog/dep" "$prog/before" "$prog/after" "$w"; cd "$w"
printf 'relocate legacy => :: acme\n' > rule
printf '[{"directory":"%s","file":"m.cpp","arguments":["clang++","-std=%s","-I%s","-c","m.cpp"]}]\n' "$w/before" "$std" "$w/dep" > cdb.json
plan=$("$slip" plan --db cdb.json --store st | awk '/^plan /{print $2}')
"$slip" parse --plan "$plan" --store st > parse.log 2>&1
"$slip" declare --plan "$plan" --store st --from rule --out rule.decl --owned before --readonly dep --root before --post after > declare.log 2>&1
echo "== verify"; "$slip" verify --plan "$plan" --store st --root before --post after --declared rule.decl --findings 100 --report verify.json || true
for m in ordinary site-ladders; do
    opt=; [ $m = ordinary ] || opt='--site-ladders --judge-rounds 10'
    "$slip" migrate run --closed-world --db cdb.json --from legacy --to acme --owned before --readonly dep \
        --store "st-$m" --patch "$m.patch" --summary "$m.json" --relative-to before $opt > "$m.log" 2>&1 || true
    if [ -s "$m.patch" ]; then echo "== $m: published"; else echo "== $m: nothing published"; fi
done
