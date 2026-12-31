#!/usr/bin/env bash
# collect.sh ROOT OUT SLIP DIR
#
# Every table of the report from a finished or stopped run, into DIR. Reads
# only OUT. The parts are independent, so they run side by side; each one may
# fail (a stopped run has no list) and then says so in its own file.
set -uo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(realpath "$1")" OUT="$(realpath "$2")" S="$(realpath "$3")" D="$(realpath -m "$4")"
mkdir -p "$D"
part() { local f="$D/$1"; shift; "$@" > "$f" 2> "$f.err" || echo "failed: $* (exit $?)" >> "$f.err"; sed -i "s|$ROOT/||g; s|$OUT/|OUT/|g" "$f" "$f.err"; [ -s "$f.err" ] || rm -f "$f.err"; }
part steps.md python3 -I "$here/../rerun/steps.py" "$OUT" "$here/../rerun/analysis/steps.md" &
part listing.md python3 -I "$here/../rerun/listing.py" "$OUT" "$ROOT" &
part blocking.md python3 -I "$here/../all/blocking.py" "$OUT" "$ROOT" 25 &
part judgments.md python3 -I "$here/judgments.py" "$OUT" "$ROOT" &
part stays.md python3 -I "$here/stays.py" "$OUT" "$ROOT" &
part extras.md python3 -I "$here/extras.py" "$OUT" "$ROOT" &
part records.md python3 -I "$here/../section/records.py" "$S" "$OUT" &
wait
cp "$OUT/counts.txt" "$OUT/result.txt" "$D/" 2>/dev/null
sed -i "s|$ROOT/||g; s|$OUT/|OUT/|g" "$D/counts.txt" "$D/result.txt" 2>/dev/null
ls -la "$D"
