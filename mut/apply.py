import sys
root = "/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-209/crates/slip_digest/src/"
DS = root + "decl_scope.rs"; KEYS = root + "keys.rs"; NS = root + "ns_refs.rs"; OWN = root + "owned.rs"; REFS = root + "refs.rs"
def rep(path, old, new):
    s = open(path).read()
    assert s.count(old) == 1, (path, old[:80], s.count(old))
    open(path, "w").write(s.replace(old, new))
GUARD = """                    if ast.decls.get(scope).kind() == DeclKind::Namespace
                        && w.ns_rules()
                        && w.probe == 0
                        && !crate::local::numbering_mode(w) =>"""
VIEW_CALL = """                    if let Some((view, cause)) = w.key_namespace_view(x) {
                        w.write_ns_in_view(&mut one, scope, view, cause);
                    } else {
                        w.write_ref(&mut one, scope);
                    }"""
SPEC_ARMS = """            match ast.templ_link(r).get() {
                Some((TemplLinkKind::Specialization, _))
                    if let Some((_, si)) = ast.spec_info(r) =>
                {
                    let next = self.entity(si.template);
                    if next == cur {
                        return None;
                    }
                    cur = next;
                    continue;
                }
                Some((TemplLinkKind::PartialSpecialization, _))
                    if let Some((_, pi)) = ast.partial_spec_info(r) =>
                {
                    let next = self.entity(pi.template);
                    if next == cur {
                        return None;
                    }
                    cur = next;
                    continue;
                }
                Some(_) | None => {}
            }
            match self.parent_scope(r) {
                Scope::Namespace(_) => {"""
m = sys.argv[1]
if m == "M1":   # lexical_ctx in its own view again
    rep(DS, GUARD, GUARD.replace("&& w.ns_rules()", "&& w.ns_rules()\n                        && false"))
elif m == "M2a":  # mapped unconditionally
    rep(DS, VIEW_CALL, """                    let _ = x;
                    w.write_ns_in_view(&mut one, scope, true, None);""")
elif m == "M2b":  # mapped by owned(x), ignoring existing
    rep(DS, VIEW_CALL, """                    let v = w.owned(w.entity(x));
                    w.write_ns_in_view(&mut one, scope, v, None);""")
elif m == "M3":   # no specialisation / partial specialisation climb
    rep(KEYS, SPEC_ARMS, """            let _ = ast;
            match self.parent_scope(r) {
                Scope::Namespace(_) => {""")
elif m == "R1":
    rep(OWN, """let Some(t) = self.instantiating_class(d) else {
                all = false;
                break;
            };""", """let Some(t) = self.instantiating_class(d) else {
                continue;
            };""")
elif m == "R2":
    rep(OWN, "        for d in chain {\n            let Some(t) = self.instantiating_class(d)", "        for d in chain.into_iter().take(1) {\n            let Some(t) = self.instantiating_class(d)")
elif m == "R4":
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
elif m == "N1":  # no climb at all: the view of the declared entity itself
    rep(KEYS, "        let mut cur = self.entity(d);\n", """        let mut cur = self.entity(d);
        if ast.decls.get(cur).kind() != DeclKind::Namespace {
            return Some(self.entity_view_res(cur));
        }
""")
elif m == "N2":  # climb stops at the first class
    rep(KEYS, """                Scope::Unit(p) => {
                    let next = self.entity(p);
                    if next == cur {
                        return None;
                    }
                    cur = next;
                }
                Scope::Builtin | Scope::Local | Scope::CLinkage | Scope::Root | Scope::Bad(_) => {
                    return None;""", """                Scope::Unit(p) => {
                    let next = self.entity(p);
                    return Some(self.entity_view_res(next));
                }
                Scope::Builtin | Scope::Local | Scope::CLinkage | Scope::Root | Scope::Bad(_) => {
                    return None;""")
elif m == "N3":  # probe_causes not merged
    rep(KEYS, """                    let cause =
                        cause.or_else(|| self.existing_state.probe_causes.get(&cur).copied());
                    return Some((view, cause));""", """                    return Some((view, cause));""")
elif m == "N4":  # probe == 0 dropped (both places)
    rep(DS, GUARD, GUARD.replace("                        && w.probe == 0\n", ""))
    rep(NS, "        if self.probe > 0 || !self.ns_rules() || crate::local::numbering_mode(self) {\n            self.write_ref(s, ns);\n            return;\n        }\n        self.op_refs += 1;",
            "        if !self.ns_rules() || crate::local::numbering_mode(self) {\n            self.write_ref(s, ns);\n            return;\n        }\n        self.op_refs += 1;")
elif m == "N5":  # anchor not found: default to the mapped view
    rep(DS, """                    } else {
                        w.write_ref(&mut one, scope);
                    }""", """                    } else {
                        w.write_ns_in_view(&mut one, scope, true, None);
                    }""")
elif m == "N6":  # every namespace reference written by write_ns_in_view in the mapped view
    rep(REFS, """        let ast = self.ast;
        let d = ast.strip_shadow(d);
        match crate::units::failed_substitution(ast, d) {""", """        let ast = self.ast;
        let d = ast.strip_shadow(d);
        if ast.decls.get(d).kind() == slip_kiln::kiln::ast::decl::DeclKind::Namespace
            && self.ns_rules()
            && self.probe == 0
        {
            self.write_ns_in_view(s, d, true, None);
            return;
        }
        match crate::units::failed_substitution(ast, d) {""")
else:
    sys.exit("unknown " + m)
print("applied", m)
