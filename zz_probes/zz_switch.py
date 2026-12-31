# Env switches: ZZ_WAIT=1 no answer counts as held for has(); ZZ_SWAP=1 swaps the first two images of a waiting batch.
p="crates/slip_cli/src/migrate_run/reread/held.rs"
s=open(p).read()
old="        self.know(basis, std::slice::from_ref(question));\n"
assert old in s
s=s.replace(old, old+'        if std::env::var_os("ZZ_WAIT").is_some() {\n            return false;\n        }\n')
open(p,"w").write(s)
p="crates/slip_cli/src/migrate_run/sweep/control/prepare.rs"
s=open(p).read()
old="            let image = self.alone(unit, answered, control)?;\n            each(self, n, image);\n"
new='''            let image = self.alone(unit, answered, control)?;
            let n = if std::env::var_os("ZZ_SWAP").is_some() && units.len() > 1 && n < 2 { 1 - n } else { n };
            eprintln!("zz waiting unit {n} of {}", units.len());
            each(self, n, image);
'''
assert old in s
open(p,"w").write(s.replace(old,new))
