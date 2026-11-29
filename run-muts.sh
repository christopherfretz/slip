#!/bin/bash
cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-174d && source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1
export SLIP_TEST_ROOT=/build/slip-helper/zz-174g/testroot
mkdir -p $SLIP_TEST_ROOT
B=/Volumes/AgentWork/slip-helper/.build/review-174/g
mkdir -p $B/muts
S=$B/muts/muts.status
: > $S
for script in ${SCRIPTS:-mut12.py mut11.py mut9.py mut10.py}; do
  ONLY=J python3 -I $B/$script --list > $B/muts/list.tmp
  [ "$script" = mut12.py ] || python3 -I $B/$script --list > $B/muts/list.tmp
  while IFS= read -r m; do
    out=$(python3 -I $B/$script "$m") || { echo "$script $m | APPLYFAIL" >> $S; continue; }
    res=""
    for c in "-p slip_apply --lib" "-p slip_apply --test insertions"; do
      tag=$(echo "$script $m $c" | tr -c 'A-Za-z0-9\n' '_')
      log=$B/muts/$tag.log
      timeout 900 cargo test $c --no-fail-fast < /dev/null > $log 2>&1; e=$?
      failed=$(grep -E "^    [a-z_0-9:]+$" $log | tr -d ' ' | sort -u | tr '\n' ',')
      res="$res [$c exit=$e failed=$failed]"
    done
    git checkout -- crates/slip_apply/src
    echo "$script $m |$res" >> $S
  done < $B/muts/list.tmp
done
rm -f /Volumes/AgentWork/slip-helper/.build/review-174/g/muts/list.tmp
echo MUTSDONE >> $S
