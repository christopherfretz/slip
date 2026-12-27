#!/usr/bin/env bash
# one.sh VARIANT OUT : copies programs/VARIANT to the new folder OUT; symbols before, the run, symbols after, exit values
set -u; source "$RECIPE_DIR/env.sh" > /dev/null; S=$STANDIN; d=$(dirname "$(realpath "$0")")/programs/$1; r=$(realpath -m "$2"); [ ! -e "$r" ] || { echo "exists $r"; exit 2; }
mkdir -p "$r"; cp -r "$d" "$r/tree"; cd "$r/tree"
python3 -I - "$PWD" > cdb.json <<'P'
import json,sys
d=sys.argv[1]
print(json.dumps([{'directory':d,'file':f'{d}/own/{n}.cpp','command':f'/usr/bin/clang++-19 -Iown -O3 -std=c++17 -c {d}/own/{n}.cpp -o {n}.o'} for n in ('add','builder','main')],indent=1))
P
sym() { mkdir -p "$r/$1"; for n in add builder main; do clang++-19 -Iown -O3 -std=c++17 -c own/$n.cpp -o "$r/$1/$n.o" || return 1; done
 clang++-19 -Iown -O3 -std=c++17 -S own/add.cpp -o "$r/$1/add.s"; nm "$r/$1/add.o" | grep '3add' > "$r/$1/nm.txt"; grep -E '^[^[:space:]].*3add.*:$' "$r/$1/add.s" > "$r/$1/asm.txt"
 clang++-19 "$r/$1"/*.o -o "$r/$1/prog" && { "$r/$1/prog"; echo "value $1 $?"; }; echo "nm $1:"; cat "$r/$1/nm.txt"; echo "asm labels $1:"; cat "$r/$1/asm.txt"; }
sym before
pol=(); [ -f policy ] && pol=(--policy policy)
SLIP_HARNESS=1 SLIP_REQUAL_CENSUS=1 SLIP_MUT_ADL=none SLIP_TRIAL_ROWS="$r/trial-rows.txt" tm_build "$S/bin/slip" migrate run --db cdb.json --from legacy --to acme --owned own --closed-world --placement-assumptions --judged-control --judge-rounds 40 --max-rounds 12 "${pol[@]}" --relative-to "$PWD" --store "$r/store" --patch "$r/final.patch" --summary "$r/summary.json" > "$r/migrate.log" 2>&1; echo "engine rc $?"
grep -v '^\(plan\|parse\)' "$r/migrate.log" | cut -c1-420 | tail -22
if [ -s "$r/final.patch" ]; then patch -s -p0 -i "$r/final.patch" && sym after; else echo "no patch"; fi
