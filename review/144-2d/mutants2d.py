D = "crates/slip_cli/src/declare.rs"
O = "crates/slip_digest/src/owned.rs"
R = "crates/slip_digest/src/records.rs"
FB = "        let cause = cause.or_else(|| self.existing_state.probe_causes.get(&e).copied());\n        if let Some(c) = cause"
M = [
 # first-review survivors, re-run
 ("R1", "cli", D, "    target_parents.iter().copied().any(under)\n}", "    let _ = (under, target_parents);\n    false\n}"),
 ("R5", "cli", D, "is_some_and(|pk| pk.kind != KeyKind::Namespace)", "is_some_and(|pk| pk.kind == KeyKind::Class)"),
 ("R6", "cli", D, "if pre.keys.get(&pid).is_some_and(|pk| pk.kind != KeyKind::Namespace) {",
                  "if pre.keys.get(&pid).is_some_and(|pk| pk.kind != KeyKind::Namespace) || k.kind == KeyKind::Field {"),
 ("R8s", "digskip", O, "let forced = if flipped.contains(&n) { !*default } else { *default };", "let forced = *default;"),
 ("R9s", "digskip", O, "        if !self.existing_state.in_progress.insert(e) {\n            if let Some((default, flipped)) = &self.existing_state.probe_override {",
                  "        if !self.existing_state.in_progress.insert(e) {\n            if let Some((default, flipped)) = &None::<(bool, std::collections::HashSet<DeclId>)> {"),
 ("R10", "dig", R, "    aborted.extend(cf_all.existing_state.override_hits.iter().copied());\n", ""),
 ("R11", "dig", R, "        for &a in &aborted {\n            let mut cf_only", "        for &a in aborted.iter().take(16) {\n            let mut cf_only"),
 ("R12", "dig", R, "    if aborted.len() > 2 {\n", "    if false && aborted.len() > 2 {\n"),
 # FR1's
 ("MF2-SA5", "cli", D, "    target_parents.iter().copied().any(under)\n}", "    target_parents.iter().copied().any(under) || table.rules().iter().any(|r| under(r.to_parent))\n}"),
 ("SF1-CL", "cli", D, "            Parent::Root | Parent::CLinkage | Parent::Builtin => {\n                let why",
                      "            Parent::CLinkage => {}\n            Parent::Root | Parent::Builtin => {\n                let why"),
 ("SF3-RKC", "dig", O, "    fn resolve_probe_abort(&mut self, e: DeclId, c: Cause, aborts: u64) -> (bool, Option<Cause>) {\n        if let Some((default, flipped)) = &self.existing_state.probe_override {",
                       "    fn resolve_probe_abort(&mut self, e: DeclId, c: Cause, aborts: u64) -> (bool, Option<Cause>) {\n        if let Some((default, flipped)) = self.existing_state.probe_override.as_ref().filter(|_| c != KEY_CYCLE) {"),
 ("LPC", "own", O, FB, "        let cause = cause.or_else(|| if self.ast.decls.get(e).kind() == DeclKind::Namespace { None } else { self.existing_state.probe_causes.get(&e).copied() });\n        if let Some(c) = cause"),
 # mine
 ("O0", "own", O, FB, "        let cause = cause;\n        if let Some(c) = cause"),
 ("O1", "own", O, FB, "        let cause = cause.or_else(|| if self.ast.decls.get(e).kind() == DeclKind::Namespace { self.existing_state.probe_causes.get(&e).copied() } else { None });\n        if let Some(c) = cause"),
 ("O3", "own", O, "        if ans {\n            return None;\n        }\n", ""),
 ("T1", "own", O, "        if ans {\n            return None;\n        }\n", "        if ans {\n            assert!(cause.is_none(), \"ZZTRIP ans with a cause\");\n            return None;\n        }\n"),
 ("T2", "ownnc", O, FB, "        if cause.is_none() && self.existing_state.probe_causes.contains_key(&e) { eprintln!(\"ZZTRIP-FALLBACK ans={ans} depth={} building={} ns={}\", self.depth, self.ns_refs.building, self.ast.decls.get(e).kind() == DeclKind::Namespace); }\n" + FB),
 ("M3a", "cli", D, "            p = pk.parent;\n", "            p = if true { Parent::Root } else { pk.parent };\n"),
 ("M3b", "cli", D, "        for _ in 0..PARENT_LIMIT {\n            let Parent::Unit(id) = p else { return false };\n            if id == k_id {",
                   "        for i in 0..PARENT_LIMIT {\n            let Parent::Unit(id) = p else { return false };\n            if id == k_id && i > 0 {"),
 ("M3c", "cli", D, "    if table.map_traced(probe).1.is_some() {", "    if false && table.map_traced(probe).1.is_some() {"),
 ("M3e", "cli", D, "                if !c_linkage && raw_parent != Parent::Root {", "                if is_ns && !c_linkage && raw_parent != Parent::Root {"),
 ("M3f", "cli", D, "                    target_parents.push(raw_parent);", "                    target_parents.push(new_parent);"),
]
