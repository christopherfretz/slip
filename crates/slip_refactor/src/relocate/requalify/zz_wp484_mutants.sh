#!/usr/bin/env bash
# Run each WP-484 call-site mutant: replace one written_holder( call with an
# identity (raw holder), run the PR's tests, revert. Run from work/head.
# Needs, appended to crates/slip_refactor/src/relocate/mod.rs:
#   pub(crate) fn nop_holder(_refs: &WrittenRefs, raw: Option<DeclId>) -> Option<DeclId> { raw }
# The "wp484" test filter also matches the zz probes; read the PR tests' lines.
set -u
out=${OUT:-mutants.txt}; : > "$out"
sites=(
 crates/slip_refactor/src/relocate/requalify/claims.rs:1321
 crates/slip_refactor/src/relocate/requalify/claims.rs:2407
 crates/slip_refactor/src/relocate/requalify/claims.rs:2693
 crates/slip_refactor/src/relocate/requalify/s2_linkage.rs:310
 crates/slip_refactor/src/relocate/keyless.rs:109
 crates/slip_refactor/src/relocate/keyless.rs:140
 crates/slip_refactor/src/relocate/mod.rs:1186
 crates/slip_refactor/src/relocate/requalify/world.rs:710
 crates/slip_refactor/src/relocate/requalify/rows.rs:682
 crates/slip_refactor/src/relocate/requalify/rows.rs:1048
 crates/slip_refactor/src/relocate/requalify/mod.rs:202
 crates/slip_refactor/src/relocate/requalify/mod.rs:464
 crates/slip_refactor/src/relocate/requalify/mod.rs:613
 crates/slip_refactor/src/relocate/survey_pp.rs:139
)
for s in "${sites[@]}"; do
  f=${s%%:*}; l=${s##*:}
  cp "$f" "$f.bak"
  python3 - "$f" "$l" <<'PY'
import re,sys
f,l=sys.argv[1],int(sys.argv[2])
lines=open(f).read().split('\n')
new,n=re.subn(r'(?:super::)*written_holder\(', 'crate::relocate::nop_holder(', lines[l-1], count=1)
assert n==1,(f,l)
lines[l-1]=new
open(f,'w').write('\n'.join(lines))
PY
  r1=$(cargo test -p slip_refactor --lib -- wp484 2>&1 | grep -E "test result|panicked at|error\[" | tr '\n' ' ')
  r2=$(cargo test -p slip_cli --test verify -- wp484 2>&1 | grep -E "test result|panicked at|error\[" | tr '\n' ' ')
  cp "$f.bak" "$f"
  echo "MUT $s | refactor: $r1 | verify: $r2" >> "$out"
done
git status --short >> "$out"; git diff --stat >> "$out"
