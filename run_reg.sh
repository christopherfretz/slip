L=/Volumes/AgentWork/slip-helper/.build/review-186/d/reg.log
cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-186d && source /Volumes/AgentWork/slip-helper/scripts/env.sh && export SLIP_TEST_ROOT=/build/slip-helper/zz-186d
for t in "slip_digest --lib" "slip_digest --test claims" "slip_digest --test fold_differential" "slip_model --test claims" "slip_model --test declared" "slip_model --test formats" "slip_verify --test claims"; do
  echo "##### $t" >> $L
  if [ "$t" = "slip_digest --test fold_differential" ]; then
    cargo test -p $t -- --nocapture >> $L 2>&1
  else
    cargo test -p $t >> $L 2>&1
  fi
  echo "##### END $t exit=$?" >> $L
done
echo "REGDONE" >> $L
