#!/bin/bash
# review-265r3 WA-2 probe: rename the kernel crate's lib.rs, point cargo at it, edit kernel A.
cd /Volumes/AgentWork/slip-helper/slip/.worktrees/review-265r3 || exit 1
source /Volumes/AgentWork/slip-helper/scripts/env.sh
export SLIP_TEST_ROOT=/build/slip-helper/zz-review-265r3
L=/Volumes/AgentWork/slip-helper/.build/review-265/r3/logs
O=$L/rename.txt
F="crates/slip_digest/Cargo.toml crates/slip_digest/src/metered.rs crates/slip_digest/src/expr.rs"
echo "before $(sha256sum $F crates/slip_digest/src/lib.rs | awk '{print $1}' | tr '\n' ' ')" > $O
git mv crates/slip_digest/src/lib.rs crates/slip_digest/src/root.rs
python3 -I - <<'PY'
import re
p="crates/slip_digest/Cargo.toml"; s=open(p).read()
assert s.count("[dev-dependencies]\n")==1
open(p,"w").write(s.replace("[dev-dependencies]\n","[lib]\npath = \"src/root.rs\"\n\n[dev-dependencies]\n"))
p="crates/slip_digest/src/metered.rs"; s=open(p).read()
a="    /// Ends the metering: for a list whose walk is over (the numbering's\n"
assert s.count(a)==1
open(p,"w").write(s.replace(a,"    /// zz: an uncounted view of the whole stack.\n    #[inline]\n    pub(crate) fn as_slice(&self) -> &[T] {\n        &self.buf\n    }\n\n"+a))
p="crates/slip_digest/src/expr.rs"; s=open(p).read()
a="                write_node(w, s, e, keep, false, &mut items);\n"
assert s.count(a)==1
open(p,"w").write(s.replace(a,a+"                std::hint::black_box(stack.as_slice().iter().any(|i| matches!(i, Item::Node(x, _) if *x == e)));\n"))
PY
echo "mutated $(sha256sum $F crates/slip_digest/src/root.rs | awk '{print $1}' | tr '\n' ' ')" >> $O
cargo xtask lint > $L/rename-lint.log 2>&1; echo "xtask lint rc=$? metered lines: $(grep -c 'metered' $L/rename-lint.log) total lines: $(wc -l < $L/rename-lint.log)" >> $O
cargo test -p slip_digest --lib wp235 > $L/rename-wp235.log 2>&1; echo "wp235 rc=$? $(grep '^test result' $L/rename-wp235.log)" >> $O
cargo test -p slip_digest --test rules wp180_fr3 > $L/rename-g2.log 2>&1; echo "g2g3 rc=$? $(grep '^test result' $L/rename-g2.log)" >> $O
cargo clippy -p slip_digest --all-targets -- -D warnings > $L/rename-clippy.log 2>&1; echo "clippy slip_digest rc=$?" >> $O
git mv crates/slip_digest/src/root.rs crates/slip_digest/src/lib.rs
git checkout -- $F
echo "restored $(sha256sum $F crates/slip_digest/src/lib.rs | awk '{print $1}' | tr '\n' ' ')" >> $O
git status --short >> $O
echo DONE >> $O
