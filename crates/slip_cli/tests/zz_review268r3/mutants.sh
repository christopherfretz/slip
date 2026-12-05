#!/bin/bash
set -u
W=/Volumes/AgentWork/slip-helper/slip/.worktrees/review-268r3
L=/Volumes/AgentWork/slip-helper/.build/review-268/r3/logs
cd $W && source /Volumes/AgentWork/slip-helper/scripts/env.sh
export SLIP_TEST_ROOT=/build/slip-helper/zz-review-268r3
R=crates/slip_verify/src/run.rs; V=crates/slip_cli/tests/verify.rs
B=/build/slip-helper/zz-review-268r3/mut; mkdir -p $B; cp $R $B/run.rs; cp $V $B/verify.rs
: > $L/mutants.txt
mut() { # name file python-replacement(old,new)
  f=$2; before=$(sha256sum $f | cut -c1-16)
  python3 -I -c 'import sys;p,o,n=sys.argv[1:];s=open(p).read();assert s.count(o)==1,(o,s.count(o));open(p,"w").write(s.replace(o,n))' "$f" "$3" "$4" || { echo "$1 apply-fail" >> $L/mutants.txt; return; }
  mid=$(sha256sum $f | cut -c1-16)
  cargo test -p slip_cli --test verify > $L/mut-$1.log 2>&1
  cp $B/$(basename $f) $f; after=$(sha256sum $f | cut -c1-16)
  echo "$1 $f $before -> $mid -> $after; $(grep '^test result' $L/mut-$1.log); killed: $(grep -E '^test .* FAILED$' $L/mut-$1.log | awk '{print $2}' | tr '\n' ' ')" >> $L/mutants.txt
}
mut spelling $R '            State::NotParsed => "not_parsed",' '            State::NotParsed => "not_parsed_x",'
mut fr2state $R '            let state = if map.is_some_and(MapShard::is_ok) {
                State::NotParsed' '            let state = if map.is_some_and(MapShard::is_ok) {
                State::Mismatch'
mut msgdrop $R '                text(n.message.lines().next().unwrap_or(""))' '                String::new()'
mut fr3reason $V '            .any(|line| line.starts_with("slip: not_parsed: ") && line.ends_with(&suffix))' '            .any(|line| line.starts_with("slip: not_parsed: "))'
echo done >> $L/mutants.txt
