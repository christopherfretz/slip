#!/bin/bash
# mutants.sh: each mutant applied, the two binding tests run, restored.
W=/Volumes/AgentWork/slip-helper/slip/.worktrees/review-285
R=/Volumes/AgentWork/slip-helper/.build/review-285
M="python3 -I $R/scripts/mutant.py"
cd $W; source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1
run() { # name file old new
  echo "== $1 ($2)"
  $M apply "$2" "$3" "$4" || { echo "APPLY FAILED"; return; }
  SLIP_TEST_ROOT=/build/slip-helper/zz-review-285 cargo test -p slip_cli --test verify -- wp285_pins_cover wp268_fr4_pins_match > $R/mut-$1.log 2>&1
  grep -E '^test .*(ok|FAILED)$' $R/mut-$1.log
  grep -E "panicked|assertion|problems:|^[a-z0-9-]+: (pinned|wrong|expects)|left:|right:|needs an ignored|stale|full axis" $R/mut-$1.log | grep -v '^\s*$' | head -4 | cut -c1-200
  $M restore "$2"
}
T=crates/slip_cli/tests/verify/wp285_shapes.rs
E=docs/requests/evidence/wp285-attr-shapes.tsv
L=crates/slip_cli/tests/verify/wp268_neighbours.rs
LE=docs/requests/evidence/wp268-fr4-neighbours.tsv
run G1-drop-static-template-first $T '    "ctsm-first",\n' ''
run G2-unpin-member-unavailable $E "unav-gnu-ctmem-def-aa\tSR\tSR\tSR\tV\t'a' is unavailable: not available on Android\t'a' is unavailable: not available on Android\t'a' is unavailable: not available on Android\t-\tWP-4306\t-" "unav-gnu-ctmem-def-aa\tSR\tSR\tSR\tV\t'a' is unavailable: not available on Android\t'a' is unavailable: not available on Android\t'a' is unavailable: not available on Android\t-\t-\t-"
run G3-flip-union-control-kiln22 $E "unav-rrecord-union-def-aa\tSS\tSS\tSS\tV\t-\t-\t-\t-\t-\t-" "unav-rrecord-union-def-aa\tSS\tSR\tSS\tV\t-\t-\t-\t-\t-\t-"
run R1-narrow-legacy-reinit-pin $L 'keys: || cross(&["reinit"], &["gnu", "cxxclang"], EVERYWHERE, TARGETS),' 'keys: || cross(&["reinit"], &["gnu"], EVERYWHERE, TARGETS),'
run R2-flip-legacy-tsv-slip $LE "unav-gnu-fn-first\tRRSS\tVVVV" "unav-gnu-fn-first\tRRSS\tNVVV"
run R3-generator-ctspec-use $T '+ &call("X<int>().x")' '+ &call("X<int>().x + 0")'
run R4-drop-pragma-rule-place $T '&["enum-def", "enr-def"]' '&["enum-def"]'
echo done
