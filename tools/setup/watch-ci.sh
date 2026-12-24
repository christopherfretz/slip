#!/bin/bash
# watch-ci.sh <owner/repo> <commit>: waits for the hosted checks of that commit; prints a failure at once, the result at the end.
while :; do
  o=$(gh api "repos/$1/commits/$2/check-runs?per_page=50" -q '.check_runs[]|[.name,.status,.conclusion]|@tsv' 2>/dev/null)
  f=$(echo "$o" | awk -F'\t' '$3=="failure"||$3=="cancelled"||$3=="timed_out"{print $1" "$3}'); [ -n "$f" ] && { echo "$2 RED: $f"; exit 1; }
  [ "$(echo "$o" | awk -F'\t' '$1=="check"&&$2=="completed"{print $3}')" = success ] && { echo "$2 GREEN ($(echo "$o" | wc -l) checks)"; exit 0; }
  sleep 45
done
