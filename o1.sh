W=/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-186; L=/Volumes/AgentWork/slip-helper/.build/review-186/b
cd $W && source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1; export SLIP_TEST_ROOT=/build/slip-helper/rev186b-test
cargo test -p slip_digest --test zz_probe2 -- --nocapture --test-threads 1 q02 q07 > $L/o1_base.log 2>&1; echo base $?
python3 - <<'PY'
p='/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-186/crates/slip_digest/src/claims/eval.rs'
s=open(p).read(); o='v = EvalValue::Int { signed: dst_s, width: dst_w, bits: coerced };'
assert s.count(o)==1; open(p,'w').write(s.replace(o,'let _ = (dst_s, dst_w, coerced);'))
PY
cargo test -p slip_digest --test zz_probe2 -- --nocapture --test-threads 1 q02 q07 > $L/o1_mut.log 2>&1; echo mut $?
git checkout -- crates/slip_digest/src/claims/eval.rs
cd $L/mut && python3 run2.py M2
echo O1DONE
