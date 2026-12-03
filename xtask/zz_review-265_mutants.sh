#!/usr/bin/env bash
# Review of WP-265 (probe): head runs, then each mutant with SHA-256 before,
# mutant and after, and the named test's result.
cd "$(dirname "$0")/.." || exit 1
D=/Volumes/AgentWork/slip-helper/.build/review-265/logs; mkdir -p "$D"
source /Volumes/AgentWork/slip-helper/scripts/env.sh
export SLIP_TEST_ROOT=/build/slip-helper/zz-review-265
S=$D/mutants.txt; : > "$S"
run() { # name log cmd...
  local n=$1 log=$2; shift 2
  "$@" > "$D/$log" 2>&1; local rc=$?
  echo "$n rc=$rc $(grep -E '^test result|FAILED|panicked' "$D/$log" | tr '\n' ' ' | cut -c1-400)" >> "$S"
}
if [ "${1:-}" != mutants-only ]; then
run head-pool head-pool.log cargo test -p slip_exec --test pool
run head-relocate head-relocate.log cargo test -p slip_refactor --test relocate_blocks
run head-session head-session.log cargo test -p slip_kiln --test session
run head-rules-g2 head-rules-g2.log cargo test -p slip_digest --test rules wp180_fr3_from_record_is_not_quadratic_g2_g3 -- --nocapture
fi
mut() { # name test-cmd...
  local n=$1; shift

  local path
  case $n in Z*) path=crates/slip_refactor/tests/common/migrate_driver.rs;; C|E|K) path=crates/slip_exec/tests/pool.rs;; N10) path=crates/slip_kiln/src/inclusions.rs;; esac
  local before mutant after
  before=$(sha256sum "$path" | cut -d' ' -f1)
  python3 -I xtask/zz_review-265_mutate.py "$n" >/dev/null || { echo "$n APPLY FAILED" >> "$S"; return; }
  mutant=$(sha256sum "$path" | cut -d' ' -f1)
  run "mutant-$n" "mut-$n.log" "$@"
  git checkout -q -- "$path"
  after=$(sha256sum "$path" | cut -d' ' -f1)
  echo "  $n $path before=$before mutant=$mutant after=$after same=$([ "$before" = "$after" ] && echo yes || echo NO)" >> "$S"
}
mut Z6 cargo test -p slip_refactor --test relocate_blocks driver_cpu_backstop
mut Z6-start cargo test -p slip_refactor --test relocate_blocks driver_cpu_backstop
mut Z7 cargo test -p slip_refactor --test relocate_blocks
mut Z8 cargo test -p slip_refactor --test relocate_blocks
mut C cargo test -p slip_exec --test pool -- s6_ s5_2_
mut E cargo test -p slip_exec --test pool -- s6_ s5_2_
mut K cargo test -p slip_exec --test pool
mut N10 bash -c 'cargo test -p slip_digest --test rules wp180_fr3_from_record_is_not_quadratic_g2_g3 -- --nocapture; r1=$?; cargo test -p xtask --test lint s3_metered; r2=$?; cargo run -q -p xtask -- lint 2>&1 | grep -c "metered:"; echo "rules=$r1 lint-tests=$r2"; exit $((r1+r2))'
git status --short >> "$S"
echo MUTANTS_DONE >> "$S"
