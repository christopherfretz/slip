#!/bin/bash
# runs every case, writes <case>/run.log; prints summary
R=/build/slip-helper/zz-review172s2fu2/cases
for c in "$@"; do
  /Volumes/AgentWork/slip-helper/.build/review-172/s2fu2/zz_run.sh $R/$c > $R/$c/run.log 2>&1
  v=$(grep -E '^verdict' $R/$c/verify.out 2>/dev/null)
  e=$(grep -E '^enumerated' $R/$c/declare.out 2>/dev/null | cut -d' ' -f1-4)
  m=$(grep -E '^members' $R/$c/declare.out 2>/dev/null | tr '\n' ';')
  d=$(head -c 200 $R/$c/declare.err | tr '\n' ' ')
  f=$(grep -E '^finding|^indeterminate' $R/$c/verify.out 2>/dev/null | awk '{print $2, $NF}' | tr '\n' ';')
  echo "$c | $e | $m | ${v:-NO-VERIFY} | $f | $d"
done
