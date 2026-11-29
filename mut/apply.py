import sys, re
root = "/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-172c/crates/slip_digest/src/"
OWN = root + "owned.rs"; KEYS = root + "keys.rs"; OL = root + "owned_lists.rs"; TEMPL = root + "templ.rs"
S1_START = "        let mut cause = n_cause;\n        let chain = self.chain(e);"
S1_END = "        if all { (true, None) } else { (false, cause) }\n"
def block(path, start, end, new):
    s = open(path).read()
    i = s.index(start); j = s.index(end, i) + len(end)
    assert s.count(start) == 1
    open(path, "w").write(s[:i] + new + s[j:])
def rep(path, old, new):
    s = open(path).read()
    assert s.count(old) == 1, (path, old, s.count(old))
    open(path, "w").write(s.replace(old, new))
m = sys.argv[1]
if m == "Q2":
    s = open(OWN).read()
    start = "        } else if self.candidate_namespace(e).is_none() {\n"
    end = "            self.instantiated_existing_res(e, n_cause)\n"
    i = s.index(start); j = s.index(end, i) + len(end)
    open(OWN, "w").write(s[:i] + s[j:])
elif m == "Q8":
    block(OWN, S1_START, S1_END, "        let _ = (e, n_cause);\n        (true, None)\n")
elif m == "S1-undo":
    block(OWN, S1_START, S1_END, "        let _ = e;\n        (false, n_cause)\n")
elif m == "Q4":
    rep(OL, "if w.candidate_namespace(e).is_some() && w.owned(e) {", "if w.key_namespace(e).is_some() && w.owned(e) {")
elif m == "S2-undo":
    rep(KEYS, "if !self.rule_applies(e, view) {", "if !self.rule_applies(e, None) {")
elif m == "no-climb":
    rep(OWN, "let Some(t) = self.instantiating_class(d) else {",
        "let Some(t) = self.ast.decls.lexical_ctx(d).and_then(|c| self.ast.spec_info(c)).map(|(_, si)| self.entity(si.template)) else {")
elif m == "climb-no-spec-check":
    # S1 climb: a class template reached without passing a specialisation counts
    rep(KEYS, "return specialisation.then_some(e);", "return Some(e);")
elif m == "G1-list-given":
    rep(OWN, "let (t_existing, t_cause) = self.existing_res(t);", "let (t_existing, t_cause) = (!self.existing.is_empty(), None::<Cause>); let _ = t;")
elif m == "G2-any":
    block(OWN, S1_START, S1_END, """        let cause = n_cause;
        let mut all = false;
        for d in self.chain(e) {
            let Some(t) = self.instantiating_class(d) else { continue };
            if self.existing_res(t).0 { all = true; break; }
        }
        if all { (true, None) } else { (false, cause) }
""")
elif m == "G3-any-instantiated":
    rep(OWN, "} else if self.candidate_namespace(e).is_none() {",
        "} else if self.chain(e).iter().any(|&d| self.instantiating_class(d).is_some()) {")
elif m == "G4-args":
    rep(OWN, "let (t_existing, t_cause) = self.existing_res(t);",
        """let (mut t_existing, t_cause) = self.existing_res(t);
            if let Some((_, si)) = self.ast.decls.lexical_ctx(d).and_then(|c| self.ast.spec_info(c)) {
                for a in self.ast.types.args(self.ast.types.canonical_args(si.args)) {
                    if let slip_kiln::kiln::ast::types::ArgView::Type(ty) = a.view() && let Some(r) = self.ast.types.as_record(ty) {
                        t_existing &= self.existing_res(self.entity(r)).0;
                    }
                }
            }""")
elif m == "G5-explicit-spec":
    rep(OWN, "} else if self.candidate_namespace(e).is_none() {",
        """} else if self.candidate_namespace(e).is_none() || self.chain(e).iter().all(|&d| self.ast.decls.lexical_ctx(d).and_then(|c| self.ast.spec_info(c)).is_some_and(|(_, si)| si.kind == slip_kiln::kiln::ast::templates::SpecKind::ExplicitSpecialization)) {""")
elif m == "G3-skip-source-decls":
    rep(OWN, "} else if self.candidate_namespace(e).is_none() {",
        "} else if self.chain(e).iter().any(|&d| self.instantiating_class(d).is_some()) {")
    rep(OWN, """let Some(t) = self.instantiating_class(d) else {
                all = false;
                break;
            };""", """let Some(t) = self.instantiating_class(d) else {
                continue;
            };""")
elif m == "R1-climb-none-skipped":
    rep(OWN, """let Some(t) = self.instantiating_class(d) else {
                all = false;
                break;
            };""", """let Some(t) = self.instantiating_class(d) else {
                continue;
            };""")
elif m == "R2-first-decl-only":
    rep(OWN, "        for d in chain {\n            let Some(t) = self.instantiating_class(d)", "        for d in chain.into_iter().take(1) {\n            let Some(t) = self.instantiating_class(d)")
elif m == "R3-defining-decls-only":
    rep(OWN, "        for d in chain {\n            let Some(t) = self.instantiating_class(d)", "        let defs: Vec<DeclId> = chain.iter().copied().filter(|&d| self.ast.definition(d) == Some(d)).collect();\n        let chain = if defs.is_empty() { chain } else { defs };\n        for d in chain {\n            let Some(t) = self.instantiating_class(d)")
elif m == "R4-function-climbs-to-class":
    rep(KEYS, """            if !matches!(
                kind,
                DeclKind::CXXRecord
                    | DeclKind::ClassTemplateSpecialization
                    | DeclKind::ClassTemplate
            ) {
                return None;
            }""", """            if !matches!(
                kind,
                DeclKind::CXXRecord
                    | DeclKind::ClassTemplateSpecialization
                    | DeclKind::ClassTemplate
            ) {
                if info(kind).function {
                    c = ast.decls.get(c).ctx()?;
                    continue;
                }
                return None;
            }""")
elif m == "R5-lexical-class-climb":
    rep(KEYS, "            c = ast.decls.get(c).ctx()?;\n        }\n        None\n    }\n\n    /// What `parent_in` keys", "            c = ast.decls.lexical_ctx(c)?;\n        }\n        None\n    }\n\n    /// What `parent_in` keys")
elif m == "R6-innermost-template":
    rep(KEYS, """                specialisation = true;
                c = si.template;
                continue;""", """                let _ = specialisation;
                return Some(self.entity(si.template));""")
else:
    sys.exit("unknown " + m)
print("applied", m)
