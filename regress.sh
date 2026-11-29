cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-186 && source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1
export SLIP_TEST_ROOT=/build/slip-helper/rev186b-test
L=/Volumes/AgentWork/slip-helper/.build/review-186/b
cargo test -p slip_digest --test zz_probe2 -- --nocapture --test-threads 1 q10 > $L/probe4.log 2>&1; echo "probe4 EXIT $?"
for t in "slip_digest --lib" "slip_digest --test claims" "slip_digest --test fold_differential" "slip_model --test claims" "slip_model --test declared" "slip_model --test formats" "slip_verify --test claims"; do
  n=$(echo $t | tr ' ' '_' | tr -d '-')
  cargo test -p $t > $L/reg_$n.log 2>&1; echo "$t EXIT $? $(grep 'test result' $L/reg_$n.log | tail -1)"
done
echo REGDONE
