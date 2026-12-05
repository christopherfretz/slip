#!/usr/bin/env bash
# Review 287 mutants. Run from the head worktree with env.sh sourced.
set -u
cd /Volumes/AgentWork/slip-helper/slip/.worktrees/review-287
K=crates/slip_digest/tests/head_coverage/k7-partial
OUT=/Volumes/AgentWork/slip-helper/.build/review-287/mut.txt
: > $OUT
sh() { if [ -e "$1" ]; then sha256sum "$1" | cut -c1-64; else echo absent; fi; }
run() { # name test filter files...
  local name=$1 test=$2 filter=$3; shift 3
  SLIP_TEST_ROOT=/build/slip-helper/zz-review-287 cargo test -q -p slip_digest --test $test -- --exact $filter > /Volumes/AgentWork/slip-helper/.build/review-287/mut-$name.log 2>&1
  local st=$?
  local msg=$(grep -m1 -o 'panicked at.*\|assertion.*\|K7 [a-z ]*\|left: .*' /Volumes/AgentWork/slip-helper/.build/review-287/mut-$name.log | head -1)
  echo "$name test=$test::$filter exit=$st ${msg}" >> $OUT
}
record() { echo "  $1 $2 before=$3 mutated=$4 after=$(sh $2)" >> $OUT; }

# M1 N-3: drop d_member_x2_mx registration and source
f=$K/fixtures.rs; c=$K/d_member_x2_mx.cpp; b1=$(sh $f); b2=$(sh $c)
sed -i '/fixture!("d_member_x2_mx", Mismatch, 0, 1),/d' $f; rm $c; m1=$(sh $f); m2=$(sh $c)
run N3 head_coverage k7_partial_fixed_fixture_inventory
git checkout -q -- $f $c; record N3 $f $b1 $m1; record N3 $c $b2 $m2

# M2: unregistered .cpp
c=$K/zz_unregistered.cpp; cp $K/d_member_x1.cpp $c; m=$(sh $c)
run unregistered head_coverage k7_partial_fixed_fixture_inventory
rm $c; record unregistered $c absent $m

# M3: change a kind (miss -> row) for d_member_x2_mx
f=$K/fixtures.rs; b=$(sh $f)
sed -i 's/fixture!("d_member_x2_mx", Mismatch, 0, 1)/fixture!("d_member_x2_mx", Mismatch, 1, 0)/' $f; m=$(sh $f)
run kind head_coverage k7_partial_fixed_fixture_inventory
git checkout -q -- $f; record kind $f $b $m

# M4: drop representative NtOutClass (list entry and literal row)
f=$K/hosts.rs; b=$(sh $f)
python3 -I - "$f" <<'PY'
import sys,re
p=sys.argv[1]; s=open(p).read()
s=s.replace('    ("NtOutClass", Host::Member(Scope::Ordinary, Placement::Outside, Kind::Class)),\n','',1)
s=re.sub(r'    \(\n        "NtOutClass",\n[^\n]*\n[^\n]*\n    \),\n','',s,count=1)
open(p,'w').write(s)
PY
m=$(sh $f)
run droprep head_coverage k7_partial_host_wrapper_form_matrix
git checkout -q -- $f; record droprep $f $b $m

# M5 (mine): drop the per-region check from compile_mode
f=$K/prove-clang.sh; b=$(sh $f)
sed -i '/^    check_fixture_macros "\$mode" "\$@"$/d' $f; m=$(sh $f)
run noregion k7_partial_clang clang_proof_cohort_rejects_a_later_undef_of_a_leak
git checkout -q -- $f; record noregion $f $b $m

# M6 (mine): ignore #undef inside a region
f=$K/prove-clang.sh; b=$(sh $f)
sed -i '/active != "" \&\& \$1 == "#undef" { delete defined\[\$2\] }/d' $f; m=$(sh $f)
run noundef k7_partial_clang clang_proof_fixture_can_undefine_its_own_macro
git checkout -q -- $f; record noundef $f $b $m

# M7 (mine): drop the region-end check of an early end (attribute by file instead of sequence): drop entered[] count check
f=$K/prove-clang.sh; b=$(sh $f)
sed -i 's/if (entered\[name\] != 1 || left\[name\] != 1)/if (0)/' $f; m=$(sh $f)
run noend k7_partial_clang clang_proof_cohort_rejects_a_macro_leak
git checkout -q -- $f; record noend $f $b $m
git status --short >> $OUT
echo finished >> $OUT
