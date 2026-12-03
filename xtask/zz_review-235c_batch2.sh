#!/usr/bin/env bash
# Re-check c of WP-235 FR2: probes (thread, Z6), E6 against rules G2, digest perf A/B.
cd "$(dirname "$0")/.." || exit 1
D=/Volumes/AgentWork/slip-helper/.build/review-235/c/b2; mkdir -p "$D"
source /Volumes/AgentWork/slip-helper/scripts/env.sh
export SLIP_TEST_ROOT=/build/slip-helper/zz-review-235c
{
cargo test -p slip_kiln --test zz_review-235b_thread --test zz_review-235c_z6 -- --nocapture > $D/probes.log 2>&1; echo "probes rc=$?"
xtask/zz_review-235c_run.sh E6 $D/E6-rules.log 'cargo test -p slip_digest --test rules wp180_fr3_from_record_is_not_quadratic_g2_g3'
xtask/zz_review-235c_run.sh E5c $D/E5c-rules.log 'cargo test -p slip_digest --test rules wp180_fr3_from_record_is_not_quadratic_g2_g3'
for r in 1 2; do
  cargo test -p slip_digest --test zz_review-235c_perf -- --nocapture > $D/perf-head-$r.log 2>&1; echo "head $r rc=$?"
  git checkout -q 06a0f50a4 -- crates/slip_digest/src crates/slip_kiln/src
  cargo test -p slip_digest --test zz_review-235c_perf -- --nocapture > $D/perf-base-$r.log 2>&1; echo "base $r rc=$?"
  git checkout -q HEAD -- crates/slip_digest/src crates/slip_kiln/src
done
git status --short
} > $D/summary.txt 2>&1
echo BATCH2_DONE >> $D/summary.txt
