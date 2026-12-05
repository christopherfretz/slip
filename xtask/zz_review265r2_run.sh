#!/bin/bash
# review-265r2 mutant runs: the FR2 handback's 21 by exact text, plus our own.
# Run from the worktree with env.sh sourced. Full SHA-256 before/mutated/restored.
L=/Volumes/AgentWork/slip-helper/.build/review-265/r2/logs/mut
M=xtask/zz_review265r2_mutate.py
mkdir -p $L
export SLIP_TEST_ROOT=/build/slip-helper/zz-review-265r2
LINTF=xtask/src/lint/metered.rs
files_of() { python3 -c "
import sys; src=open('$M').read().split('name = sys.argv[1]')[0]; g={}; exec(src,g)
print(' '.join(dict.fromkeys(p for p,_ in g['MUTANTS']['$1'])))"; }
run() { # name repin marker expect(kill|survive) cmd...
  name=$1; repin=$2; marker=$3; shift 3
  files=$(files_of $name)
  before=$(sha256sum $files | awk '{print $1}' | paste -sd/)
  python3 $M $name > /dev/null || { echo "$name APPLY-FAILED"; return; }
  mutated=$(sha256sum $files | awk '{print $1}' | paste -sd/)
  extra=""
  if [ "$repin" = repin ]; then
    cargo xtask lint > $L/$name.lint.log 2>&1
    for d in $(grep -o 'BLAKE3 [0-9a-f]*, pinned [0-9a-f]*' $L/$name.lint.log | awk '{print $2","$4}'); do
      sed -i "s/${d#*,}/${d%,*}/" $LINTF
    done
    extra=" $LINTF"
  fi
  "$@" > $L/$name.log 2>&1; rc=$?
  if [ $rc -ne 0 ] && grep -q -- "$marker" $L/$name.log; then verdict=KILLED; else verdict="SURVIVED(rc=$rc)"; fi
  git checkout -- $files$extra
  restored=$(sha256sum $files | awk '{print $1}' | paste -sd/)
  [ "$restored" = "$before" ] && ok=same || ok=DIFF
  echo "$name | before $before | mutated $mutated | restored $ok | $verdict | marker: $marker"
}
case_backstop() { local n=0
  for i in 1 2 3 4 5; do
    cargo test -p slip_refactor --test relocate_blocks driver_cpu_backstop_counts_the_front_end_thread || n=$((n+1))
  done
  echo "failed runs: $n of 5"; [ $n -eq 5 ] && return 1 || return 0; }
# Our store mutants: every guard that could see them, in order; survive = all pass.
store_guards() {
  cargo xtask lint; a=$?
  cargo test -p slip_digest --lib wp235_mf; b=$?
  cargo test -p slip_digest --test rules wp180_fr3_from_record_is_not_quadratic_g2_g3; c=$?
  echo "lint=$a mf=$b g2g3=$c"; [ $a -eq 0 ] && [ $b -eq 0 ] && [ $c -eq 0 ] && return 0 || { echo GUARD-FAILED; return 1; }; }
check_then_lint() { local pkg=$1; cargo check -p $pkg --message-format short; a=$?; cargo xtask lint; b=$?; echo "check=$a lint=$b"; [ $a -eq 0 ] && [ $b -eq 0 ]; }
root_redirect() {
  sed 's/^mod metered;$/#[path = "zz_metered.rs"]\nmod metered;/' crates/slip_digest/src/lib.rs > crates/slip_digest/src/zz_lib.rs
  printf 'compile_error!("zz: zz_lib.rs is the crate root");\n' >> crates/slip_digest/src/zz_lib.rs
  cp crates/slip_digest/src/metered.rs crates/slip_digest/src/zz_metered.rs
  cargo check -p slip_digest --message-format short; a=$?
  cargo xtask lint; b=$?
  rm -f crates/slip_digest/src/zz_lib.rs crates/slip_digest/src/zz_metered.rs
  echo "check=$a lint=$b"
  grep -q 'zz: zz_lib.rs is the crate root' $L/$name.log 2>/dev/null; return $b; }
for m in "$@"; do
case $m in
  WA-use-as|WA-generic) run $m no "E0308" cargo check -p slip_kiln --message-format short ;;
  N10-param) run $m no "E0061" cargo check -p slip_kiln --message-format short ;;
  WA-forward-method|R1|R2) run $m no "kernel changed" cargo xtask lint ;;
  N10-view) run $m no "G2 n=" cargo test -p slip_digest --test rules wp180_fr3_from_record_is_not_quadratic_g2_g3 ;;
  K-witer) run $m repin "panicked" cargo test -p slip_digest --lib wp235_mf ;;
  K-miter|K-get|K-scalar) run $m repin "panicked" cargo test -p slip_kiln --lib wp265_view_accessors ;;
  M-pin|M-mount|M-extern) run $m no "panicked" cargo test -p xtask --test lint s3_metered ;;
  M-marks) run $m no "panicked" cargo test -p xtask --test metered_boundary ;;
  C) run $m no "panicked" cargo test -p slip_exec --test pool s6_sampler_rejects_ ;;
  K) run $m no "panicked" cargo test -p slip_exec --test pool s6_sampler_rejects_ ;;
  E) run $m no "panicked" cargo test -p slip_exec --test pool s6_sampler_rejects_empty_environ ;;
  Z6|Z6-start|Z7|Z8) run $m no "failed runs: 5 of 5" case_backstop ;;
  WA-store-push|WA-store-len|TAKE-discard|TAKE-discard2) run $m no "GUARD-FAILED" store_guards ;;
  WA-store-probe) run $m no "panicked" cargo test -p slip_digest --lib zz_review265r2 -- --nocapture ;;
  MOUNT2-A|INCLUDE-A) run $m no "error" check_then_lint slip_digest ;;
  MOUNT2-B) run $m no "E0592" check_then_lint slip_kiln ;;
  ROOT-quoted|ROOT-inline|ROOT-dotted) run $m no "the kernel.s crate root" root_redirect ;;
esac
done
