#!/usr/bin/env bash
# finish.sh ROOT OUT SLIP PATCH_NAME OLD NEW
#
# After rename.sh: one commit in the stand-in and one patch, or nothing when
# the rename was refused. A `not_verified` result: Slip's own proposal
# (candidate.patch) is applied, and every reader it touches must still parse:
# with FINISH_PARSE=now that is checked here, else by the next step, for the map
# of the next rename parses every unit of the tree (as the last parse does).
set -euo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(realpath "$1")"; OUT="$(realpath "$2")"; S="$(realpath "$3")"; NAME="$4" OLD="$5" NEW="$6"
line="$(python3 -I "$here/figures.py" "$OUT" --readers "$OUT/readers.txt")"
cd "$ROOT"
rc="$(cut -d' ' -f2 "$OUT/exit.txt")"
how="by \`slip rename\`"
if [ "$rc" != 0 ]; then
  if ! grep -q '^state not_verified$' "$OUT/rename.out" || [ ! -s "$OUT/candidate.patch" ]; then
    printf -- '- `%s`: **refused**, nothing written. %s.\n' "$NAME" "$line" >> "$here/LOG.md"; exit 0
  fi
  [ -z "$(git status --porcelain)" ] || { echo "finish.sh: the tree is not clean" >&2; exit 1; }
  patch -p0 --batch --forward < "$OUT/candidate.patch" > "$OUT/apply.txt"
  n="$(python3 -I -c 'import json, sys; print(json.load(open(sys.argv[1]))["not_accepted"])' "$OUT/figures.json")"
  mapfile -t units < "$OUT/readers.txt"
  how="by \`slip rename\`, **tool defect sidestepped: $n readers** (Slip's own proposal applied; it touches ${#units[@]} readers"
  if [ "${FINISH_PARSE:-later}" = now ]; then
    "$here/parse-units.sh" "$ROOT" "$OUT/parse" "$S" "${units[@]}" > "$OUT/parse.txt"
    bad="$(sed -n 's/^units with errors: //p' "$OUT/parse.txt")"
    how="$how, of which $bad do not parse)"
    [ "$bad" = 0 ] || { git checkout -q -- .; printf -- '- `%s`: %s; NOT kept. %s.\n' "$NAME" "$how" "$line" >> "$here/LOG.md"; exit 0; }
  else
    how="$how; that they parse is shown by the next step over all units, see below)"
  fi
fi
git add -u
git commit -qm "slip rename: $OLD is called $NEW"
git format-patch -1 --stdout --no-signature HEAD > "$here/patches/$NAME.patch"
printf -- '- `%s`: %s. %s.\n' "$NAME" "$how" "$line" >> "$here/LOG.md"
