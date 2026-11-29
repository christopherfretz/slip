#!/bin/bash
cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-174b && source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1
export SLIP_TEST_ROOT=/build/slip-helper/zzc-174c/testroot
B=/Volumes/AgentWork/slip-helper/.build/review-174/c
L=$B/logs; S=$L/muts.status
for m in "$@"; do
  out=$(python3 -I $B/mut3.py $m) || { echo "$m APPLYFAIL" >> $S; continue; }
  files=$(echo "$out" | cut -d' ' -f3-)
  case $m in
    MF1a|MF1b) cmds=("-p slip_apply --test insertions" "-p slip_reduce --test insertions" "-p slip_apply --test zz_review174c_apply" "-p slip_reduce --test zz_review174c_reduce") ;;
    N2) cmds=("-p slip_apply --lib" "-p slip_apply --test insertions" "-p slip_apply --test zz_review174c_apply") ;;
    *) cmds=("-p slip_apply --test insertions" "-p slip_apply --test zz_review174c_apply" "-p slip_apply --test zz_review174b_apply") ;;
  esac
  res=""
  for c in "${cmds[@]}"; do
    log=$L/mut-$m-$(echo $c | tr ' ' '_').log
    timeout 900 cargo test $c --no-fail-fast -- --test-threads=4 > $log 2>&1; e=$?
    failed=$(grep -E "^    [a-z_0-9:]+$" $log | tr -d ' ' | sort -u | tr '\n' ',')
    res="$res [$c exit=$e failed=$failed]"
  done
  git checkout -- $files
  echo "$m$res" >> $S
done
echo MUTSDONE >> $S
