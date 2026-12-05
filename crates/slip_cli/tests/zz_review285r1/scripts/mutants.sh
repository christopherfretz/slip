#!/bin/bash
# mutants.sh: each mutant applied, the binding tests run, restored.
W=/Volumes/AgentWork/slip-helper/slip/.worktrees/review-285r1
R=/Volumes/AgentWork/slip-helper/.build/review-285/r1
M="python3 -I $R/scripts/mutant.py"
cd $W; source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1
run() { # name file old new
  echo "== $1 ($2)"
  $M apply "$2" "$3" "$4" || { echo "APPLY FAILED"; return; }
  SLIP_TEST_ROOT=/build/slip-helper/zz-review-285r1 cargo test -p slip_cli --test verify -- wp285_pins_cover wp268_fr4_pins_match wp285_changed_group > $R/mut-$1.log 2>&1
  grep -E '^test .*(ok|FAILED)$' $R/mut-$1.log
  grep -E "^error|panicked|assertion|problems:|left:|right:|needs an ignored|stale|full axis|exact:|extra:|other-spec" $R/mut-$1.log | head -4 | cut -c1-220
  $M restore "$2"
}
T=crates/slip_cli/tests/verify/wp285_shapes.rs
E=docs/requests/evidence/wp285-attr-shapes.tsv
run G1-drop-static-template-first $T '    "ctsm-first",\n' ''
run G2-unpin-member-unavailable $E "unav-gnu-ctmem-def-aa\tSR\tSR\tSR\tV\t'a' is unavailable: not available on Android\t'a' is unavailable: not available on Android\t'a' is unavailable: not available on Android\t-\tWP-4306\t-" "unav-gnu-ctmem-def-aa\tSR\tSR\tSR\tV\t'a' is unavailable: not available on Android\t'a' is unavailable: not available on Android\t'a' is unavailable: not available on Android\t-\t-\t-"
run G3-flip-union-control-kiln22 $E "unav-rrecord-union-def-aa\tSS\tSS\tSS\tV\t-\t-\t-\t-\t-\t-" "unav-rrecord-union-def-aa\tSS\tSR\tSS\tV\t-\t-\t-\t-\t-\t-"
run G4-clang-fallback-unscoped $T "            let attribute = shape.attribute().split('(').next().unwrap();\n            let shown = super::shown(shape, attribute);\n            self.clang_error.replacen(&format!(\"'{attribute}'\"), &format!(\"'{shown}'\"), 1)\n" "            let _ = shape;\n            self.clang_error.to_owned()\n"
run G5-any-changed-group $T "        && findings\n            .iter()\n            .map(|(kind, name)| (kind.as_str(), name.as_str()))\n            .eq(expected.iter().copied())\n" "        && findings.iter().any(|(kind, name)| {\n            let decl = name.rsplit(\"::\").next().unwrap_or(name);\n            let matches_decl = if shape.entity == \"var\" {\n                decl == \"v\"\n            } else {\n                decl.starts_with(\"a(\") || decl.starts_with(\"a<\")\n            };\n            kind == \"changed\" && name.starts_with(\"legacy::\") && matches_decl\n        })\n"
run R1-superset-groups $T "        && findings\n            .iter()\n            .map(|(kind, name)| (kind.as_str(), name.as_str()))\n            .eq(expected.iter().copied())\n" "        && expected.iter().all(|e| findings.iter().any(|(k, n)| (k.as_str(), n.as_str()) == *e))\n"
run R2-wrong-scope-clang-only $T "            let shown = super::shown(shape, attribute);\n" "            let shown = format!(\"clang::{attribute}\");\n"
run R3-scope-only-cxxclang $T "            let shown = super::shown(shape, attribute);\n" "            let shown = if shape.spelling == \"cxxclang\" { super::shown(shape, attribute) } else { attribute.to_owned() };\n"
echo done
