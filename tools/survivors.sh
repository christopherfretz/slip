#!/bin/bash
D=/Volumes/AgentWork/slip-helper/.build/review-126/d
for m in base M3-refs-raw D1-at-least-one D3-bypass-dependent-only D4-mark-in-types D5-spans-dependent-rows D6-redecl-any-form; do
  $D/tools/runmut.sh sv-$m $m "" >> $D/logs/survivors.out 2>&1
  awk '/failed:$/{p=1} p' $D/logs/sv-$m.log | grep -o "^equal/_/zz_d_[a-z0-9_]*" | sort > $D/logs/sv-$m.fail
  echo "$m done" >> $D/logs/survivors.out
done
echo SV-ALLDONE >> $D/logs/survivors.out
