#!/bin/bash
# Regression and determinism runs, one cargo command at a time.
E=/Volumes/AgentWork/slip-helper/.build/review-122/e
cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-122e || exit 1
source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1
export SLIP_TEST_ROOT=/build/slip-helper/zz-122e
mkdir -p $SLIP_TEST_ROOT
run() { n=$1; shift; "$@" > $E/logs/q6-$n.log 2>&1; echo "$n EXIT $? $(grep -h '^test result' $E/logs/q6-$n.log | tr '\n' ' ')" >> $E/logs/q6.sum; }
for step in "$@"; do
case $step in
reach) run reach cargo test -p slip_digest --test reach -- --nocapture ;;
gate1) SLIP_TEST_THREADS=1 RUST_TEST_THREADS=1 run gate1 cargo test -p slip_digest --test reach -- reach_gate_all_pairs --nocapture ;;
gate7) SLIP_TEST_THREADS=7 RUST_TEST_THREADS=3 run gate7 cargo test -p slip_digest --test reach -- reach_gate_all_pairs --nocapture ;;
lib) run lib cargo test -p slip_digest --lib ;;
written) run written cargo test -p slip_digest --test written_on_off ;;
differ) run differ cargo test -p slip_digest --test differ ;;
equal) run equal cargo test -p slip_digest --test equal ;;
rules) run rules cargo test -p slip_digest --test rules ;;
clilib) run clilib cargo test -p slip_cli --lib ;;
pitfalls) run pitfalls cargo test -p slip_cli --test pitfalls ;;
esac
done
echo "ALLDONE $*" >> $E/logs/q6.sum
