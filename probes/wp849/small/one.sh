#!/usr/bin/env bash
# one.sh PROGRAM OUT [LEVEL] : LEVEL is the optimisation in the database, -O3 if not given, REACH=0 leaves the switch out; copies programs/PROGRAM to the new folder OUT, compiles it, runs the tool on it, compiles the result.
# STANDIN and RECIPE_DIR as for ../scripts. The destination `acme` and the third namespace are in dep/, which is read-only.
set -u; source "$RECIPE_DIR/env.sh" > /dev/null; d=$(dirname "$(realpath "$0")")/programs/$1; r=$(realpath -m "$2"); [ ! -e "$r" ] || { echo "exists $r"; exit 2; }
mkdir -p "$r"; cp -r "$d" "$r/tree"; cd "$r/tree"
printf '[{"directory":"%s","file":"%s/own/main.cpp","command":"/usr/bin/clang++-19 -Idep %s -std=c++17 -c %s/own/main.cpp -o main.o"}]\n' "$PWD" "$PWD" "${3:--O3}" "$PWD" > cdb.json
sym() { clang++-19 -Idep -O0 -std=c++17 -S own/main.cpp -o "$r/$1.s" && clang++-19 "$r/$1.s" -o "$r/$1" && { "$r/$1"; echo "$1: exit value $?"; }
 grep -oE '^_ZNSt[A-Za-z0-9_.$]*(6legacy|4acme)[A-Za-z0-9_.$]*:' "$r/$1.s" | tr -d : | sort -u > "$r/$1.symbols"
 echo "$1: symbols with Tn: $(grep -c Tn "$r/$1.symbols"); left mangled by c++filt: $(c++filt < "$r/$1.symbols" | grep -c '^_Z')"; c++filt < "$r/$1.symbols" | grep '^_Z'; }
[ "${REACH:-1}" = 1 ] && export SLIP_TRIAL_REACH_HOLDS=1
sym before
pol=(); [ -f policy ] && pol=(--policy policy)
SLIP_HARNESS=1 SLIP_REQUAL_CENSUS=1 SLIP_MUT_ADL=none SLIP_TRIAL_ROWS="$r/trial-rows.txt" "$STANDIN/bin/slip" migrate run --db cdb.json --from legacy --to acme --owned own --readonly dep --closed-world --placement-assumptions --judged-control --judge-rounds 40 --max-rounds 12 "${pol[@]}" --relative-to "$PWD" --store "$r/store" --patch "$r/final.patch" --summary "$r/summary.json" > "$r/migrate.log" 2>&1; echo "tool: rc $?"
grep -E '^(migrate run|not confirmed|judged control|stays|round|slip|error|released)' "$r/migrate.log" | cut -c1-900
if [ -s "$r/final.patch" ]; then patch -s -p0 -i "$r/final.patch" && sym after; else echo "no patch"; fi
