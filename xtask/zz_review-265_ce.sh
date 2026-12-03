#!/usr/bin/env bash
# Review of WP-265 (probe): mutants C and E re-run (cargo filter syntax fixed).
cd "$(dirname "$0")/.." || exit 1
D=/Volumes/AgentWork/slip-helper/.build/review-265/logs
source /Volumes/AgentWork/slip-helper/scripts/env.sh
export SLIP_TEST_ROOT=/build/slip-helper/zz-review-265
S=$D/mutants-ce.txt; : > "$S"
P=crates/slip_exec/tests/pool.rs
for n in C E; do
  b=$(sha256sum $P | cut -d' ' -f1)
  python3 -I xtask/zz_review-265_mutate.py $n > /dev/null
  m=$(sha256sum $P | cut -d' ' -f1)
  cargo test -p slip_exec --test pool -- s6_ s5_2_ > $D/mut2-$n.log 2>&1; rc=$?
  git checkout -q -- $P
  a=$(sha256sum $P | cut -d' ' -f1)
  echo "$n rc=$rc $(grep -E 'FAILED|test result' $D/mut2-$n.log | tr '\n' ' ' | cut -c1-300) before=$b mutant=$m after=$a" >> "$S"
done
echo CE_DONE >> "$S"
