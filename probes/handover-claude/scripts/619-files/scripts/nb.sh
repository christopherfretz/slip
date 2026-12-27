. $ENV_FILE; export CARGO_TARGET_DIR=$BUILD/target/619t; cd $BUILD/wt/619t; A=$BUILD/619-scratch/a
git checkout -q crates/slip_digest/src; git apply $A/tc.diff || exit 3
python3 - <<'P'
import re
p='crates/slip_digest/src/subst.rs'; s=open(p).read()
a='            s.uv(u64::from(self.own.unwrap_or(0)));\n'; assert s.count(a)==1
s=s.replace(a,'            if self.check {\n                s.uv(u64::from(self.own.unwrap_or(0)));\n            }\n')
s=s.replace('    delegated_positive: bool,\n}','    delegated_positive: bool,\n    check: bool,\n}',1)
a='            delegated_none,\n            delegated_positive,\n'; assert s.count(a)==1
s=s.replace(a,a+'            check: ast.written_refs.subst_key(id).kind == SubstKind::Satisfaction,\n')
open(p,'w').write(s)
P
git diff > $A/nb.diff
nice -n 10 bash $BUILD/heavy.sh cargo build --release -p slip_cli > $A/nb.log 2>&1 && cp $BUILD/target/619t/release/slip $A/slip-nb; echo nb $?; grep -A9 "^error" $A/nb.log | head -30
git checkout -q crates/slip_digest/src
