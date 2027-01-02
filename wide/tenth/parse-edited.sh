#!/usr/bin/env bash
# parse-edited.sh ROOT OUT SLIP: `slip parse` on every unit that reads a file of the nineteen hand edits or of the three renames.
set -euo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(realpath "$1")" OUT="$(realpath -m "$2")" S="$(realpath "$3")"
mkdir -p "$OUT"; cd "$OUT"
git -C "$ROOT" diff --name-only HEAD~20 HEAD | sed 's|^src/||' > files.txt
k="$(tm_slots 1024)"
tm_fixed "$k" sh -c 'exec python3 -I "$1" "$2" "${TM_JOBS_SLOTS:-1}" $(cat files.txt)' _ "$here/../sixth/readers.py" "$ROOT/wide/clang.json" > units.txt
python3 -I - "$ROOT/wide/clang.json" <<'P'
import json, sys
want = set(open('units.txt').read().split('\n'))
json.dump([e for e in json.load(open(sys.argv[1])) if e['file'] in want], open('db.json', 'w'), indent=0)
P
echo "files edited $(wc -l < files.txt), units that read one $(wc -l < units.txt)"
rc=0; SLIP_HARNESS=1 tm_build "$S" parse --db db.json --store "$OUT/store" > parse.out 2> parse.err || rc=$?
echo "slip parse: exit $rc"; tail -3 parse.out
