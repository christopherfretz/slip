#!/usr/bin/env bash
# Review 287 r2 mutants. Run with env.sh sourced.
set -u
cd /Volumes/AgentWork/slip-helper/slip/.worktrees/review-287r2
K=crates/slip_digest/tests/head_coverage/k7-partial
R=/Volumes/AgentWork/slip-helper/.build/review-287/r2
Z=/build/slip-helper/zz-review-287r2
OUT=$R/mut.txt
: > $OUT
sh() { if [ -e "$1" ]; then sha256sum "$1" | cut -c1-64; else echo absent; fi; }
run() { # name test filter...
  local name=$1 test=$2; shift 2
  SLIP_TEST_ROOT=$Z cargo test -q -p slip_digest --test $test -- "$@" > $R/mut-$name.log 2>&1
  local st=$?
  local msg=$(grep -E '^test .* FAILED|^    [a-z_0-9]+$|test result' $R/mut-$name.log | tr '\n' ' ')
  echo "$name test=$test [$*] exit=$st ${msg}" >> $OUT
}
record() { echo "  $1 $2 before=$3 mutated=$4 after=$(sh $2)" >> $OUT; }
f=$K/prove-clang.sh
for m in m1 m2a m3 m4a m5 m9 m10 m11 m12; do
  b=$(sh $f); cp $Z/$m.sh $f; mm=$(sh $f)
  run $m k7_partial_clang
  git checkout -q -- $f; record $m $f $b $mm
done
f=$K/hosts.rs
b=$(sh $f)
sed -i 's/("NtInTmpl", Host::Member(Scope::OrdinaryInTemplate,/("NtInTmpl", Host::Member(Scope::Template,/' $f; m=$(sh $f)
run nttmpl head_coverage k7_derived_host_sources_match_their_names k7_partial_host_wrapper_form_matrix
git checkout -q -- $f; record nttmpl $f $b $m
b=$(sh $f)
sed -i 's/("MemberVar", Host::Member(Scope::Template, Placement::Inside,/("MemberVar", Host::Member(Scope::Template, Placement::TMPX,/; s/("MemberVarOut", Host::Member(Scope::Template, Placement::Outside,/("MemberVarOut", Host::Member(Scope::Template, Placement::Inside,/; s/Placement::TMPX/Placement::Outside/' $f; m=$(sh $f)
run swapvar head_coverage k7_derived_host_sources_match_their_names k7_partial_host_wrapper_form_matrix
git checkout -q -- $f; record swapvar $f $b $m
b=$(sh $f)
sed -i 's/("NtInTmpl", Host::Member(Scope::OrdinaryInTemplate, Placement::Inside, Kind::Class))/("NtInTmpl", Host::Member(Scope::OrdinaryInTemplate, Placement::Inside, Kind::TMPK))/; s/("NtInTmplVar", Host::Member(Scope::OrdinaryInTemplate, Placement::Inside, Kind::Variable))/("NtInTmplVar", Host::Member(Scope::OrdinaryInTemplate, Placement::Inside, Kind::Class))/; s/Kind::TMPK/Kind::Variable/' $f; m=$(sh $f)
run swapkind head_coverage k7_derived_host_sources_match_their_names k7_partial_host_wrapper_form_matrix
git checkout -q -- $f; record swapkind $f $b $m
git status --short >> $OUT
echo finished >> $OUT
