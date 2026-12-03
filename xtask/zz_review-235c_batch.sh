#!/usr/bin/env bash
# Re-check c of WP-235 FR2: the mutant batch (one cargo call at a time).
cd "$(dirname "$0")/.." || exit 1
D=/Volumes/AgentWork/slip-helper/.build/review-235/c/mut; mkdir -p "$D"
R=xtask/zz_review-235c_run.sh
RB='cargo test -p slip_refactor --test relocate_blocks driver_cpu_backstop_counts_the_front_end_thread'
EC='cargo test -p slip_digest --test expr_chains an_operator_chain_is_linear'
LINT='cargo xtask lint; echo lint_rc=$?'
CHK='cargo check -p slip_digest -p slip_kiln --lib; echo check_rc=$?'
{
$R MF1-orig $D/MF1-orig.log "$RB"
$R Z6 $D/Z6.log "$RB"
$R Y3 $D/Y3.log 'cargo test -p slip_digest --lib units::tests::wp235_mf2_chain_counts_inside_loop'
$R Y2 $D/Y2.log 'for i in $(seq 12); do cargo test -p slip_kiln --test session s5_cancel_handshake_returns_when_run_ends_early 2>&1 | grep -E "^test result|panicked at|must not cancel"; done; true'
$R Z5 $D/Z5.log "$LINT"
$R Y1 $D/Y1.log "$LINT; $EC"
$R Y5 $D/Y5.log "$CHK; $LINT"
$R Z1 $D/Z1.log "$CHK; $LINT"
$R X1 $D/X1.log 'cargo test -p slip_digest --test rules wp180_fr3_from_record_is_not_quadratic_g2_g3'
$R X2 $D/X2.log "$EC"
$R R1 $D/R1.log "$CHK; $LINT; $EC"
$R R2 $D/R2.log "$CHK; $LINT; cargo test -p slip_digest --lib -- units:: order::"
$R E1b $D/E1b.log "$CHK; $LINT"
$R E2 $D/E2.log "$CHK; $LINT; $EC"
$R E3 $D/E3.log "$CHK; $LINT; $EC"
$R E4 $D/E4.log "$CHK; $LINT; cargo test -p slip_digest --lib wp235_mf1"
$R E5a $D/E5a.log "$CHK; $LINT"
$R E5b $D/E5b.log "$CHK; $LINT"
$R E5c $D/E5c.log "$CHK; $LINT"
$R E6 $D/E6.log "$CHK; $LINT"
$R E7 $D/E7.log "$CHK; $LINT; $EC"
$R Y4 $D/Y4.log 'cargo test -p slip_digest --lib'
} > $D/summary.txt 2>&1
echo BATCH_DONE >> $D/summary.txt
