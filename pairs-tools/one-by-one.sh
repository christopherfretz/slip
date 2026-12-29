#!/bin/bash
# one-by-one.sh FRONT_END_CHECKOUT PAIRS_DIR OUT_DIR
#
# Runs the harness `outcome_pairs` of a scratch checkout of the front end on each pair of PAIRS_DIR alone, because
# a panic in one pair ends the harness's run over all of them. Writes OUT_DIR/<pair>.txt, one per pair, with the
# harness's own output. While it runs, `tests/outcome` of the checkout holds one pair at a time; its own pairs are
# put back at the end.
set -eu
fe=$(cd "$1" && pwd); pairs=$(cd "$2" && pwd); mkdir -p "$3"; out=$(cd "$3" && pwd)
cd "$fe"
cargo test --no-run -p kiln_driver --test outcome_pairs
mv tests/outcome tests/outcome.own
trap 'rm -rf tests/outcome; mv tests/outcome.own tests/outcome' EXIT
for p in "$pairs"/*/; do
  n=$(basename "$p")
  mkdir tests/outcome
  cp -r "$p" "tests/outcome/$n"
  cargo test -q -p kiln_driver --test outcome_pairs > "$out/$n.txt" 2>&1 || true
  rm -rf tests/outcome
done
mkdir -p tests/outcome
