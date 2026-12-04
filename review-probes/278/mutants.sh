#!/bin/bash
source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1
export SLIP_TEST_ROOT=/build/slip-helper/zz-review-278
D=/Volumes/AgentWork/slip-helper/.build/review-278
L=$D/mutants.log
cd /Volumes/AgentWork/slip-helper/slip/.worktrees/review-278 || exit 1
m() { # name test filter...
  local name=$1 t=$2; shift 2
  python3 -I $D/scripts/mutate.py $name apply >> $L || { echo "$name APPLY-FAIL" >> $L; return; }
  cargo test -q -p xtask --test $t -- "$@" > $D/mut.$name.out 2>&1
  local rc=$?
  python3 -I $D/scripts/mutate.py $name restore >> $L
  echo "$name rc=$rc $(grep -E 'test result' $D/mut.$name.out | tr '\n' ' ') failed: $(grep -E '^    [a-z0-9_]+$' $D/mut.$name.out | tr -d ' ' | tr '\n' ',')" >> $L
}
m R-TRIM ci_toolchain wp257_strict_v_parser_fails_closed
m M-DONE ci_toolchain wp257_strict_v_parser_fails_closed
m M-FU1-XF ci_toolchain wp257_step_transform_alone_refuses_unidentified_oracle wp257_step_clang_lint_alone_refuses_unidentified_oracle
m M-LIST ci_toolchain wp257_step_transform_alone_refuses_unidentified_oracle wp257_step_clang_lint_alone_refuses_unidentified_oracle
m M-SF1-LATER ci_toolchain wp257_failing_oracle_probe_is_named_not_missing
m M-FU2a corpus_rename wp278_fu2
m M-JUDGE1 corpus_rename wp278_fu2
sha256sum xtask/src/ci.rs xtask/src/corpus/rename.rs >> $L
echo end >> $L
