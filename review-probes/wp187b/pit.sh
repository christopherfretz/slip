#!/bin/bash
W=/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-187b
L=/Volumes/AgentWork/slip-helper/.build/review-187/b
F=crates/slip_cli/src/verify_job.rs
cd $W
source /Volumes/AgentWork/slip-helper/scripts/env.sh
export SLIP_TEST_ROOT=/build/slip-helper/test-rev187b
mkdir -p $SLIP_TEST_ROOT
run() {
  name=$1
  SLIP_PITFALLS_KEEP=1 cargo test -p slip_cli --test pitfalls -- --nocapture > $L/pit-$name.log 2>&1; echo "EXIT $?" >> $L/pit-$name.log
  B=$(grep "work directory" $L/pit-$name.log | awk '{print $NF}')
  D=$L/pit-$name-reports
  mkdir -p $D
  if [ -n "$B" ] && [ -d "$B" ]; then
    (cd "$B" && find . -path '*/store' -prune -o -type f \( -name '*.json' -o -name '*.txt' \) -print | while read f; do mkdir -p "$D/$(dirname "$f")"; cp "$f" "$D/$f"; done)
  fi
  n=$(find $D -type f | wc -l); echo "STEP $name done files=$n $(date +%T) work=$B" >> $L/pit-chain.log
}
run head
python3 - <<'PY'
p='crates/slip_cli/src/verify_job.rs'; s=open(p).read()
old='    declared.rules().rules().iter().any(|r| r.kind == KeyKind::Namespace)\n}'
assert s.count(old)==1
open(p,'w').write(s.replace(old,'    let _ = declared;\n    false\n}'))
PY
run nsfalse
git checkout -- $F
python3 - <<'PY'
p='crates/slip_cli/src/verify_job.rs'; s=open(p).read()
old='    Relax::any_site_enabled() && has_namespace_rule(declared)\n'
assert s.count(old)==1
open(p,'w').write(s.replace(old,'    has_namespace_rule(declared)\n'))
PY
run relaxon
git checkout -- $F
git status --short >> $L/pit-chain.log
echo "CHAIN DONE" >> $L/pit-chain.log
