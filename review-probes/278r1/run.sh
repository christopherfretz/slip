#!/bin/bash
source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1
export SLIP_TEST_ROOT=/build/slip-helper/zz-review-278r1
D=/Volumes/AgentWork/slip-helper/.build/review-278/r1
S=$D/scripts
L=$D/run.log
H=/Volumes/AgentWork/slip-helper/slip/.worktrees/review-278r1
M=/Volumes/AgentWork/slip-helper/slip/.worktrees/review-278r1-main
TIMEFORMAT='%R wall %U user %S sys'
cd $H || exit 1
echo "start $(date)" >> $L
cargo test -q -p xtask --test zz_review257c --test zz_review257d --test zz_review278 > $D/hist.out 2>&1; echo "hist rc=$? $(grep -E 'test result' $D/hist.out | tr '\n' ' ')" >> $L
cargo test -q -p xtask --lib --test ci --test ci_toolchain --test corpus_rename --test corpus_migrate --test transform > $D/touched.out 2>&1; echo "touched rc=$? $(grep -E 'test result' $D/touched.out | tr '\n' ' ')" >> $L
m() { # py name tests...
  local py=$1 name=$2; shift 2
  python3 -I $S/$py $name apply >> $L || { echo "$name APPLY-FAIL" >> $L; return; }
  local rc=0
  : > $D/mut.$name.out
  while [ $# -gt 0 ]; do
    local t=$1 f=$2; shift 2
    cargo test -q -p xtask --test $t -- $f >> $D/mut.$name.out 2>&1 || rc=1
  done
  python3 -I $S/$py $name restore >> $L
  echo "$name anyfail=$rc $(grep -E 'test result' $D/mut.$name.out | tr '\n' ' ') failed: $(grep -E '^    [a-z0-9_]+$' $D/mut.$name.out | tr -d ' ' | sort -u | tr '\n' ',')" >> $L
}
m mutate2.py M-JUDGE1 corpus_rename wp278_fu2
m mutate2.py M-JUDGE-LAST corpus_rename wp278_fu2
m mutate2.py M-JUDGE-SKIP1 corpus_rename wp278_fu2
m mutate2.py M-JUDGE-EMPTY corpus_rename wp278_fu2
m mutate2.py M-QPATH corpus_rename "" corpus_migrate ""
m mutate2.py M-QCWD corpus_migrate "" corpus_rename ""
m mutate2.py M-MIG1 corpus_migrate "" zz_review278r1_migrate zz_review278r1_migrate_each_driver
m mutate2.py M-MIG-LAST corpus_migrate "" zz_review278r1_migrate zz_review278r1_migrate_each_driver
m mutate2.py M-MIG-NONE corpus_migrate ""
m mutate2.py M-MIG-NOCLANGXX corpus_migrate "" zz_review278r1_migrate zz_review278r1_migrate_toolchain
m mutate1.py R-TRIM ci_toolchain wp257_strict_v_parser_fails_closed
m mutate1.py M-DONE ci_toolchain wp257_strict_v_parser_fails_closed
m mutate1.py M-FU1-XF ci_toolchain wp257_step_
m mutate1.py M-LIST ci_toolchain wp257_step_
m mutate1.py M-SF1-LATER ci_toolchain wp257_failing_oracle_probe_is_named_not_missing
m mutate1.py M-FU2a corpus_rename wp278_fu2
sha256sum xtask/src/ci.rs xtask/src/corpus/rename.rs xtask/src/corpus/migrate.rs >> $L
git status --short >> $L
# timing: build both, then back to back
cd $H && cargo test -q -p xtask --lib --test ci --test ci_toolchain --test corpus_rename --test corpus_migrate --test transform --no-run > $D/build-head2.out 2>&1
cd $M && cargo test -q -p xtask --lib --test ci --test corpus_rename --test corpus_migrate --test transform --no-run > $D/build-main.out 2>&1
run() { cd "$2"; local t; t=$( { time cargo test -q -p xtask $3 > "$D/t.$1.out" 2>&1 ; } 2>&1 ); echo "T $1 $t $(grep -E 'test result' "$D/t.$1.out" | tr '\n' ' ')" >> "$L"; }
for r in 1 2; do
 run main-ci-$r $M "--test ci"; run head-ci-$r $H "--test ci"; run head-ci_toolchain-$r $H "--test ci_toolchain"
 run main-corpus_rename-$r $M "--test corpus_rename"; run head-corpus_rename-$r $H "--test corpus_rename"
 run main-corpus_migrate-$r $M "--test corpus_migrate"; run head-corpus_migrate-$r $H "--test corpus_migrate"
 run main-transform-$r $M "--test transform"; run head-transform-$r $H "--test transform"
 run main-lib-$r $M "--lib"; run head-lib-$r $H "--lib"
done
echo "end $(date)" >> $L
