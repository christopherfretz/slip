#!/usr/bin/env bash
# parse-units.sh ROOT OUT SLIP [SOURCE-SUBSTRING...]
#
# `slip parse` over the units of clang (all, or those whose source has one of
# the substrings), with a new store. Prints the units with errors.
set -euo pipefail
ROOT="$(realpath "$1")"; OUT="$(realpath -m "$2")"; S="$(realpath "$3")"; shift 3
declare -F tm_build >/dev/null || { echo "parse-units.sh: source the recipe env.sh first" >&2; exit 2; }
[ ! -e "$OUT" ] || { echo "parse-units.sh: $OUT exists" >&2; exit 2; }
mkdir -p "$OUT"; cd "$OUT"
python3 -I -c 'import json, sys
db = [e for e in json.load(open(sys.argv[1])) if not sys.argv[2:] or any(x in e["file"] for x in sys.argv[2:])]
json.dump(db, open("units.json", "w"), indent=0)
print("units asked: %d" % len(db))' "$ROOT/wide/clang.json" "$@"
export SLIP_HARNESS=1
rc=0; t0=$(date +%s)
tm_build /usr/bin/time -v -o parse.time "$S" parse --db units.json --store "$OUT/store" > parse.out 2> parse.err || rc=$?
echo "exit $rc, $(($(date +%s) - t0)) s"
grep -E '^slip: (diagnosed|rejected|failed): ' parse.err | sed "s|$ROOT/||g" | sort > refused.txt || true
echo "units with errors: $(wc -l < refused.txt)"
