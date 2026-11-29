D = "crates/slip_cli/src/declare.rs"
O = "crates/slip_digest/src/owned.rs"
R = "crates/slip_digest/src/records.rs"
M = [
 # implementer's, re-run
 ("I-1b", "cli", D, "|| table.rules().iter().any(|r| under(r.parent) || under(r.to_parent))",
                    "|| table.rules().iter().any(|r| under(r.parent))"),
 ("I-3", "cli", D, "    if matching.iter().any(|r| !r.local) {\n", "    if false {\n"),
 ("I-5", "cli", D, "    if matching.iter().any(|r| r.files.is_empty()) {\n", "    if matching[0].files.is_empty() {\n"),
 ("I-8", "cli", D, "if non_ns_parent || k.kind == KeyKind::Field {", "if false {"),
 ("I-7a", "rec", R, "                        let Some(fid) = w.buffer_of(loc) else {\n                            files.clear();\n",
                    "                        let Some(fid) = w.buffer_of(loc) else {\n"),
 # mine
 ("R1", "cli", D, "    target_parents.iter().copied().any(under)\n        || table", "    table"),
 ("R2", "cli", D, "if id == k_id || id == probe_id {", "if id == k_id {"),
 ("R3", "cli", D, "let Some(pk) = post.keys.get(&id).or_else(|| pre.keys.get(&id)) else {", "let Some(pk) = post.keys.get(&id) else {"),
 ("R4", "cli", D, "any(|r| under(r.parent) || under(r.to_parent))", "any(|r| under(r.to_parent))"),
 ("R5", "cli", D, "is_some_and(|pk| pk.kind != KeyKind::Namespace)", "is_some_and(|pk| pk.kind == KeyKind::Class)"),
 ("R6", "cli", D, "if non_ns_parent || k.kind == KeyKind::Field {", "if non_ns_parent {"),
 ("R7", "cli", D, "    } else if matching.iter().any(|r| r.local) {\n        record_existing_local", "    } else if matching[0].local {\n        record_existing_local"),
 ("R8", "dig", O, "let forced = if flipped.contains(&n) { !*default } else { *default };", "let forced = *default;"),
 ("R9", "dig", O, "        if !self.existing_state.in_progress.insert(e) {\n            if let Some((default, flipped)) = &self.existing_state.probe_override {",
                  "        if !self.existing_state.in_progress.insert(e) {\n            if let Some((default, flipped)) = &None::<(bool, std::collections::HashSet<DeclId>)> {"),
 ("R10", "dig", R, "    aborted.extend(cf_all.existing_state.override_hits.iter().copied());\n", ""),
 ("R11", "dig", R, "        for &a in &aborted {\n            let mut cf_only", "        for &a in aborted.iter().take(16) {\n            let mut cf_only"),
 ("R12", "dig", R, "    if aborted.len() > 2 {\n", "    if false && aborted.len() > 2 {\n"),
 ("fr2K", "dig", "crates/slip_digest/src/ns_refs.rs",
  "                            if let Some(c) = n_cause {\n                                i.holds1_cause",
  "                            if let Some(c) = n_cause.filter(|_| false) {\n                                i.holds1_cause"),
]
