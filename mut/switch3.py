import pathlib
WK = pathlib.Path("/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-180d/crates/slip_digest/src/walk.rs")
s = WK.read_text()
def rep(old, new, count=1):
    global s
    n = s.count(old); assert n == count, (old, n); s = s.replace(old, new)
rep("ZZ_AFTER.with(std::cell::Cell::get)", "self.zz_after.get()", 3)
rep("            ZZ_HIDDEN.with(|c| c.set(true));\n", "            self.zz_hidden.set(true);\n")
rep("    ZZ_AFTER.with(|c| c.set(true));\n    if ZZ_HIDDEN.with(|c| c.replace(false)) {", "    w.zz_after.set(true);\n    if w.zz_hidden.replace(false) {")
rep("    pub rule_decided: std::cell::Cell<bool>,\n", "    pub rule_decided: std::cell::Cell<bool>,\n    pub zz_after: std::cell::Cell<bool>,\n    pub zz_hidden: std::cell::Cell<bool>,\n")
rep("            rule_decided: std::cell::Cell::new(false),\n", "            rule_decided: std::cell::Cell::new(false),\n            zz_after: std::cell::Cell::new(false),\n            zz_hidden: std::cell::Cell::new(false),\n")
WK.write_text(s); print("ok")
