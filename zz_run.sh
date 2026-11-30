#!/bin/bash
# zz probe driver (review of WP-172 Stage 2).
# usage: zz_run.sh <case dir>  -- the dir holds pre/, post/, decl.txt, tus (one main file per line, relative to pre/),
# optional: parse.args, declare.args, verify.args (extra args, one per line), skip-verify
set -u
C=$1
SLIP=${SLIP:-/build/slip-helper/target-review-172s2fu2/debug/slip}
cd "$C" || exit 9
rm -rf store out.decl review.txt
items=()
while read -r f; do
  [ -z "$f" ] && continue
  extra=""
  [ -f "flags.$f" ] && extra=" $(cat flags.$f)"
  items+=("{\"directory\": \"$C\", \"file\": \"pre/$f\", \"command\": \"clang++ -std=c++20$extra -c pre/$f\"}")
done < tus
( IFS=,; echo "[${items[*]}]" ) > cdb.json
readarray -t PA < <( [ -f parse.args ] && cat parse.args )
readarray -t DA < <( [ -f declare.args ] && cat declare.args )
readarray -t VA < <( [ -f verify.args ] && cat verify.args )
OWN=(--owned "$C/pre")
[ -f owned.args ] && readarray -t OWN < owned.args
echo "### parse"
"$SLIP" parse --db cdb.json --store store "${OWN[@]}" -j${PJ:-2} "${PA[@]}" > parse.out 2> parse.err; echo "exit $?"
grep -E '^(plan|ok|diagnosed|failed|rejected)' parse.out | head
PLAN=$(awk '/^plan /{print $2}' parse.out)
echo "### declare"
"$SLIP" declare --plan "$PLAN" --from decl.txt --out out.decl --existing-list review.txt "${OWN[@]}" --root "$C/pre" --post "$C/post" --store store ${DJ:+-j $DJ} "${DA[@]}" > declare.out 2> declare.err; echo "exit $?"
cat declare.out; cat declare.err | head -20
[ -f review.txt ] && { echo "--- review"; cat review.txt; }
[ -f skip-verify ] && exit 0
echo "### verify"
"$SLIP" verify --plan "$PLAN" --declared out.decl --root "$C/pre" --post "$C/post" --store store --report report.json -j2 "${VA[@]}" > verify.out 2> verify.err; echo "exit $?"
cat verify.out | grep -v '^$' | head -40; head -20 verify.err
