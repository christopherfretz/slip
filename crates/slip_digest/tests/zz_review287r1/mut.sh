#!/usr/bin/env bash
# Review 287 r1 mutants. Run with env.sh sourced.
set -u
cd /Volumes/AgentWork/slip-helper/slip/.worktrees/review-287r1
K=crates/slip_digest/tests/head_coverage/k7-partial
R=/Volumes/AgentWork/slip-helper/.build/review-287/r1
OUT=$R/mut.txt
: > $OUT
sh() { if [ -e "$1" ]; then sha256sum "$1" | cut -c1-64; else echo absent; fi; }
run() { # name test filter...
  local name=$1 test=$2; shift 2
  SLIP_TEST_ROOT=/build/slip-helper/zz-review-287r1 cargo test -q -p slip_digest --test $test -- "$@" > $R/mut-$name.log 2>&1
  local st=$?
  local msg=$(grep -E '^test .* FAILED|test result' $R/mut-$name.log | tr '\n' ' ')
  echo "$name test=$test [$*] exit=$st ${msg}" >> $OUT
}
record() { echo "  $1 $2 before=$3 mutated=$4 after=$(sh $2)" >> $OUT; }

# FR-a: delete the poison printf line
f=$K/prove-clang.sh; b=$(sh $f)
sed -i "/printf '#pragma GCC poison push_macro pop_macro\\\\n'/d" $f; m=$(sh $f)
run poison k7_partial_clang clang_proof_
git checkout -q -- $f; record poison $f $b $m

# FR-b: NtInTmpl row uses Scope::Template
f=$K/hosts.rs; b=$(sh $f)
sed -i 's/("NtInTmpl", Host::Member(Scope::OrdinaryInTemplate,/("NtInTmpl", Host::Member(Scope::Template,/' $f; m=$(sh $f)
run nttmpl head_coverage k7_derived_host_sources_match_their_names k7_partial_host_wrapper_form_matrix
git checkout -q -- $f; record nttmpl $f $b $m

# R1: swap MemberVar and MemberVarOut placements (identical literal rows)
f=$K/hosts.rs; b=$(sh $f)
sed -i 's/("MemberVar", Host::Member(Scope::Template, Placement::Inside,/("MemberVar", Host::Member(Scope::Template, Placement::TMPX,/; s/("MemberVarOut", Host::Member(Scope::Template, Placement::Outside,/("MemberVarOut", Host::Member(Scope::Template, Placement::Inside,/; s/Placement::TMPX/Placement::Outside/' $f; m=$(sh $f)
run swapvar head_coverage k7_derived_host_sources_match_their_names k7_partial_host_wrapper_form_matrix
git checkout -q -- $f; record swapvar $f $b $m

# R2: swap NtInTmpl and NtInTmplVar kinds
f=$K/hosts.rs; b=$(sh $f)
sed -i 's/("NtInTmpl", Host::Member(Scope::OrdinaryInTemplate, Placement::Inside, Kind::Class))/("NtInTmpl", Host::Member(Scope::OrdinaryInTemplate, Placement::Inside, Kind::TMPK))/; s/("NtInTmplVar", Host::Member(Scope::OrdinaryInTemplate, Placement::Inside, Kind::Variable))/("NtInTmplVar", Host::Member(Scope::OrdinaryInTemplate, Placement::Inside, Kind::Class))/; s/Kind::TMPK/Kind::Variable/' $f; m=$(sh $f)
run swapkind head_coverage k7_derived_host_sources_match_their_names k7_partial_host_wrapper_form_matrix
git checkout -q -- $f; record swapkind $f $b $m

# R3: drop the trailing #undef loop of the protected macros
f=$K/prove-clang.sh; b=$(sh $f)
python3 -I - "$f" <<'PY'
import sys
p=sys.argv[1]; s=open(p).read()
old="""    printf '#line 1 "%s/macro-region"\\n#include "%s/proof.h"\\n#include "%s/main.cpp"\\n' "$name" "$name" "$name"
    for macro in "${fixture_macros[@]}"; do
        printf '#undef %s\\n' "$macro"
    done
"""
assert old in s
s=s.replace(old, old.split("\n")[0]+"\n",1)
open(p,'w').write(s)
PY
m=$(sh $f)
run notrail k7_partial_clang
git checkout -q -- $f; record notrail $f $b $m

# R4: END check off (N-4)
f=$K/prove-clang.sh; b=$(sh $f)
sed -i 's/if (entered\[name\] != 1 || left\[name\] != 1)/if (0)/' $f; m=$(sh $f)
run noend k7_partial_clang clang_proof_
git checkout -q -- $f; record noend $f $b $m

git status --short >> $OUT
echo finished >> $OUT
