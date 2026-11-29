#!/bin/bash
W=/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-175c
F=/Volumes/AgentWork/slip-helper/.build/review-175/f
cd "$W" || exit 1
source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1
export SLIP_TEST_ROOT=/build/slip-helper/zz-175f SLIP_REQUIRE_ALL=1
python3 -I $F/gen/q5patch.py crates/slip_refactor/tests/relocate_render.rs
cargo test -p slip_refactor --test relocate_render > $F/q5.baseline.log 2>&1; echo "q5 baseline exit $?" >> $F/q5.txt
python3 -I $F/../e/mut/apply.py $F/mut/spec.json E2_block_refused_not_set_along_chain
cargo test -p slip_refactor --test relocate_render > $F/q5.e2.log 2>&1; echo "q5 with E2 exit $?" >> $F/q5.txt
grep -E "^    [a-z_0-9:]+$" $F/q5.e2.log | sort -u >> $F/q5.txt
git checkout -- crates/slip_reduce/src/fold.rs crates/slip_refactor/tests/relocate_render.rs
# instrumentation
python3 -I $F/gen/instr.py crates/slip_reduce/src/fold.rs
cargo test -p slip_refactor --test relocate_render -- --nocapture --test-threads 1 > $F/instr.render.log 2>&1; echo "instr render exit $?" >> $F/q5.txt
cargo test -p slip_refactor --test zz_probe_175f -- --nocapture --test-threads 1 > $F/instr.probe.log 2>&1; echo "instr probe exit $?" >> $F/q5.txt
git checkout -- crates/slip_reduce/src/fold.rs
git status --short >> $F/q5.txt
echo Q5DONE >> $F/q5.txt
