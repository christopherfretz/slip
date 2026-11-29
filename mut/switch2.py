import pathlib
W = pathlib.Path("/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-180d/crates")
O = W / "slip_digest/src/owned.rs"; WK = W / "slip_digest/src/walk.rs"
Z = "crate::owned::zz"
E = [
 # c7b: the walk's file class also owned-only (with c7: both sites)
 (O, "        let mut file_nonro = |f: FileId| self.file_class(f) != Class::ReadOnly;",
     "        let mut file_nonro = |f: FileId| {\n            let c = self.file_class(f);\n            if zz(\"c7\") && zz_also(\"c7b\") { c == Class::Owned } else { c != Class::ReadOnly }\n        };"),
 (O, "const UNMATCHED_SKIPPED: Cause", "pub(crate) fn zz_also(n: &str) -> bool {\n    std::env::var(\"ZZ_MUT2\").unwrap_or_default() == n\n}\n\nconst UNMATCHED_SKIPPED: Cause"),
 # trace + HIDEALL
 (WK, "    fn note_match(&self) {\n",
      "    fn note_match(&self) {\n        if " + Z + "(\"HIDEALL\") && !ZZ_AFTER.with(std::cell::Cell::get) {\n            ZZ_HIDDEN.with(|c| c.set(true));\n            return;\n        }\n        if !self.rule_matched.get() && ZZ_AFTER.with(std::cell::Cell::get) {\n            eprintln!(\"ZZTRACE first match after apply_taints (decided={})\", self.rule_decided.get());\n        }\n"),
 (WK, "    ZZ_AFTER.with(|c| c.set(true));\n",
      "    ZZ_AFTER.with(|c| c.set(true));\n    if ZZ_HIDDEN.with(|c| c.replace(false)) {\n        w.note_match();\n    }\n"),
 (WK, "    static ZZ_AFTER: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };\n",
      "    static ZZ_AFTER: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };\n    static ZZ_HIDDEN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };\n"),
 (WK, "    ZZ_AFTER.with(|c| c.set(false));\n", "    ZZ_AFTER.with(|c| c.set(false));\n    ZZ_HIDDEN.with(|c| c.set(false));\n"),
 (WK, "        #[cfg(test)]\n        late_tests::rerun();\n", "        #[cfg(test)]\n        late_tests::rerun();\n        eprintln!(\"ZZTRACE rerun\");\n"),
]
for p, old, new in E:
    s = p.read_text(); n = s.count(old)
    assert n == 1, (str(p), old[:90], n)
    p.write_text(s.replace(old, new))
print("applied", len(E))
