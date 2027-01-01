#!/usr/bin/env bash
# collect.sh ROOT OUT SLIP DIR [DIRECTIVES]   (wide/fifth/collect.sh, with its later scripts and sixth.py)
#
# Every table of the report from a finished or stopped run, into DIR. Reads only OUT. The parts are independent,
# so they run side by side; each may fail (a stopped run has no list) and then says so in its own `.err` file.
# DIRECTIVES: the built reader of the directive records (wide/fifth/reach/directives.rs).
set -uo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
w="$here/.."
ROOT="$(realpath "$1")" OUT="$(realpath "$2")" S="$(realpath "$3")" D="$(realpath -m "$4")" R="${5:-}"
mkdir -p "$D"
part() { local f="$D/$1"; shift; "$@" > "$f" 2> "$f.err" || echo "failed: exit $?" >> "$f.err"; sed -i "s|$ROOT/||g; s|$OUT/|OUT/|g; s|$w/|wide/|g" "$f" "$f.err"; [ -s "$f.err" ] || rm -f "$f.err"; }
part steps.md python3 -I "$w/rerun/steps.py" "$OUT" "$w/fifth/analysis/steps.md" &
part listing.md python3 -I "$w/rerun/listing.py" "$OUT" "$ROOT" &
part judgments.md python3 -I "$w/third/judgments.py" "$OUT" "$ROOT" &
part stays.md python3 -I "$w/third/stays.py" "$OUT" "$ROOT" &
part extras.md python3 -I "$w/third/extras.py" "$OUT" "$ROOT" &
part records.md python3 -I "$w/section/records.py" "$S" "$OUT" &
part fourth.md python3 -I "$w/fourth/fourth.py" "$OUT" "$ROOT" "$S" &
part fifth.md python3 -I "$w/fifth/fifth.py" "$OUT" "$ROOT" "$S" 16 &
part first-errors.md python3 -I "$w/fifth/first.py" "$OUT" "$ROOT" "$S" 400 &
part behind.md python3 -I "$w/fifth/behind.py" "$OUT" "$ROOT" "$S" &
part sixth.md python3 -I "$here/sixth.py" "$OUT" "$ROOT" "$S" &
if [ -n "$R" ]; then
  find "$OUT/store/blobs" -type f | "$R" > "$OUT/directive-records.tsv"
  part directives.md python3 -I "$w/fifth/reach/reach.py" "$OUT" "$ROOT" "$S" "$OUT/directive-records.tsv" &
fi
wait
cp "$OUT/counts.txt" "$OUT/result.txt" "$D/" 2>/dev/null
sed -i "s|$ROOT/||g; s|$OUT/|OUT/|g" "$D/counts.txt" "$D/result.txt" 2>/dev/null
ls -la "$D"
