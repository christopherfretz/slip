#!/usr/bin/env bash
# survey.sh ROOT OUT SLIP
#
# `slip parse` over the joined database of all four clang sections, before the
# run: its standard error (OUT/parse.err) names the units the front end
# refuses, which run.sh then leaves out. Also says which library it read.
set -euo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(realpath "$1")"; OUT="$(realpath -m "$2")"; S="$(realpath "$3")"
declare -F tm_build >/dev/null || { echo "survey.sh: source the recipe env.sh first" >&2; exit 2; }
[ ! -e "$OUT" ] || { echo "survey.sh: $OUT exists: give a new directory" >&2; exit 2; }
mkdir -p "$OUT"; cd "$OUT"
top="$(git -C "$here" rev-parse --show-toplevel)"
git -C "$top" archive "${WIDE_KIT_REF:-origin/probes/onboarding}" onboarding | tar x -C "$OUT"
K="$OUT/onboarding"
export SLIP_HARNESS=1
python3 -I "$here/../all/join.py" "$ROOT" "$OUT"
python3 -I "$K/mkwhich.py" section.json "$K/which.cpp" which.json
tm_build "$S" parse --db which.json --store "$OUT/store-which" > which.out 2> which.err || true
echo "library read: $(grep -o 'front_end_reads<[^>]*>' which.err | head -1)"
rc=0; t0=$(date +%s)
tm_build /usr/bin/time -v -o parse.time "$S" parse --db section.json --store "$OUT/store-a" > parse.out 2> parse.err || rc=$?
echo "survey: exit $rc, $(($(date +%s) - t0)) s"
python3 -I "$K/counts.py" --parse-out parse.out --parse-err parse.err || true
