#!/bin/bash
# Re-runs the Stage 2 review's cases with this head's slip and diffs the key outputs.
R=/build/slip-helper/zz-172s2fu/rerun
O=/build/slip-helper/zz-172s2fu/old/cases
for c in $(ls $R); do
  [ "$c" = A_corrupt ] && continue; [ "$c" = A_tworuns ] && continue
  /build/slip-helper/zz-172s2fu/zz_run.sh $R/$c > $R/$c/run.log 2>&1
  norm() { grep -v -E '^(plan|declared|image|source|run|job|report|store|wall|cpu|peak|time)' "$1" 2>/dev/null | sed -e 's#zz-172s2fu/rerun#X#g' -e 's#zz-172s2/cases#X#g' -e 's/[0-9a-f]\{64\}/H/g'; }
  dv=$(diff <(norm $O/$c/verify.out) <(norm $R/$c/verify.out) | head -20)
  dd=$(diff <(norm $O/$c/declare.out) <(norm $R/$c/declare.out) | head -20)
  dr=$(diff <(norm $O/$c/review.txt) <(norm $R/$c/review.txt) | head -20)
  if [ -z "$dv$dd$dr" ]; then echo "SAME $c"; else echo "DIFF $c"; echo "$dd"; echo "$dr"; echo "$dv"; fi
done
