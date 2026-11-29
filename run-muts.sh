#!/bin/bash
W=/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-174d
cd $W && source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1
export SLIP_TEST_ROOT=/build/slip-helper/zz-174f/testroot
B=/Volumes/AgentWork/slip-helper/.build/review-174/f
mkdir -p $B/muts
S=$B/muts/muts.status
: > $S
for script in ${SCRIPTS:-mut6.py mut7.py mut5.py mut8e.py mut9.py mut10.py}; do
  python3 -I $B/$script --list > $B/muts/list.tmp 2>/dev/null || python3 -I -c "
import re,sys
s=open('$B/$script').read()
m=re.search(r'^M = \{(.*?)^\}', s, re.S|re.M).group(1)
print('\n'.join(re.findall(r'^ \"([^\"]+)\":', m, re.M)))" > $B/muts/list.tmp
  while IFS= read -r m; do
    out=$(python3 -I $B/$script "$m") || { echo "$script $m | APPLYFAIL" >> $S; continue; }
    case "$out" in
      *landings.rs*) cmds=("-p slip_apply --test insertions" "-p slip_model --test insertions" "-p slip_reduce --test insertions") ;;
      *slip_reduce*) cmds=("-p slip_reduce --test insertions") ;;
      *) cmds=("-p slip_apply --lib" "-p slip_apply --test insertions") ;;
    esac
    res=""
    for c in "${cmds[@]}"; do
      tag=$(echo "$script $m $c" | tr -c 'A-Za-z0-9\n' '_')
      log=$B/muts/$tag.log
      timeout 900 cargo test $c --no-fail-fast < /dev/null > $log 2>&1; e=$?
      failed=$(grep -E "^    [a-z_0-9:]+$" $log | tr -d ' ' | sort -u | tr '\n' ',')
      res="$res [$c exit=$e failed=$failed]"
    done
    git checkout -- crates/slip_apply/src crates/slip_model/src crates/slip_reduce/src
    echo "$script $m |$res" >> $S
  done < $B/muts/list.tmp
done
rm -f /Volumes/AgentWork/slip-helper/.build/review-174/f/muts/list.tmp
echo MUTSDONE >> $S
