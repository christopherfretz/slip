#!/bin/bash
# zz_var.sh <case dir>: parse once, then declare + verify each v-<name>.txt
set -u
C=$1
SLIP=${SLIP:-/build/slip-helper/target-review-172s2fu4/debug/slip}
cd "$C" || exit 9
rm -rf store; rm -f cdb.json
items=()
while read -r f; do [ -z "$f" ] && continue
  items+=("{\"directory\": \"$C\", \"file\": \"pre/$f\", \"command\": \"clang++ -std=c++20 -Ipre -c pre/$f\"}")
done < tus
( IFS=,; echo "[${items[*]}]" ) > cdb.json
"$SLIP" parse --db cdb.json --store store --owned "$C/pre" -j${PJ:-2} > parse.out 2> parse.err; echo "### parse exit $?"
PLAN=$(awk '/^plan /{print $2}' parse.out)
r=0
for v in v-*.txt; do
  n=${v%.txt}; n=${n#v-}
  echo "### $n: $(grep -vE '^(relocate|enumerate)' $v | tr '\n' ';')"
  "$SLIP" declare --plan "$PLAN" --from $v --out $n.decl --existing-list $n.rev --owned "$C/pre" --root "$C/pre" --post "$C/post" --store store -j${DJ:-2} > $n.dout 2> $n.derr; echo "declare exit $?"
  grep -E '^(members|enumerated|existing|kept)' $n.dout; head -5 $n.derr
  [ -f $n.decl ] || continue
  "$SLIP" verify --plan "$PLAN" --round $r --declared $n.decl --root "$C/pre" --post "$C/post" --store store -j2 > $n.vout 2> $n.verr; echo "verify exit $?"; r=$((r+1))
  grep -E '^(verdict|mismatch|stale|finding)' $n.vout | head -8; head -5 $n.verr
  sha256sum $n.decl | cut -c1-16
done
