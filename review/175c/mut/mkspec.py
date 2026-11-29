import json, sys
W = "/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-175c/"
F = "crates/slip_reduce/src/fold.rs"
M = "crates/slip_refactor/src/relocate/members.rs"
MOD = "crates/slip_refactor/src/relocate/mod.rs"
OWN = "crates/slip_refactor/src/relocate/ownership.rs"
spec = {
 "O2_nested_movers_uncounted": (F, "reduce,refactor", [("                        total_movers[i] += direct_movers[j].len();\n", "")]),
 "O3_nested_skipped_uncounted": (F, "reduce,refactor", [("                        total_skipped[i] |= aj.has_skipped_group;\n", "")]),
 "O5p_rows_of_to_get": (M, "refactor", [("            for m_ext in ast.decl_extents.rows_of(m) {", "            for m_ext in ast.decl_extents.get(m).into_iter() {")]),
 "O6_unit_stops_at_first_class": (MOD, "refactor", [("            _ => {\n                cur = parent_ent;\n            }", "            _ => {\n                return parent_ent;\n            }")]),
 "O7_containment_strict_close": (F, "reduce,refactor", [("if ai.body_lo <= oj && aj.close_offset <= ai.body_hi {", "if ai.body_lo <= oj && aj.close_offset < ai.body_hi {")]),
 "M12p_wildcard_nothing_ok": (F, "reduce,refactor", [("                    if let Some(keys) = by_ns.get(&prefix) {\n                        stay.extend(keys.iter().copied());\n                    } else {\n                        return Err(FoldError::PolicyNamesNothing { entry: entry.clone() });\n                    }", "                    if let Some(keys) = by_ns.get(&prefix) {\n                        stay.extend(keys.iter().copied());\n                    }")]),
 "F2_W1_include_members_dropped": (M, "refactor", [("                    if let Some((ilo, ihi)) =\n                        include_span_in_file(sm, file, body_lo, body_hi, file_incs, m_ext.full.lo)\n                    {\n                        let unit_ent = namespace_scope_unit(ast, keys, m);\n                        if let Ok(key) = keys.key_id(unit_ent) {\n                            members_set.insert(MemberUnit { lo: ilo, hi: ihi, key });\n                        }\n                    }\n", "")]),
 "F2_W4_no_primary_mapping": (MOD, "refactor", [("        && si.kind != SpecKind::ExplicitSpecialization\n        && ast.decls.get(si.template).kind() == DeclKind::ClassTemplate\n    {", "        && false\n        && si.kind != SpecKind::ExplicitSpecialization\n        && ast.decls.get(si.template).kind() == DeclKind::ClassTemplate\n    {")]),
 "F2_SF2_incomplete_pooled": (F, "reduce,refactor", [("            if obs_blobs.iter().any(|b| incomplete_blob_ids.contains(b)) {", "            if !incomplete_blob_ids.is_empty() {")]),
 "F2_SF2_errors_ignored": (F, "reduce,refactor", [("        // every such observer and its first error.\n        if shard.outcome.status != Status::Ok || shard.outcome.errors > 0 {", "        // every such observer and its first error.\n        if false && (shard.outcome.status != Status::Ok || shard.outcome.errors > 0) {")]),
 "F2_N2_in_included_root_dropped": (F, "reduce,refactor", [("                        acc.in_included_root |= op.in_included_root;\n", "")]),
 "C1_include_climb_direct_only": (M, "refactor", [("            return None;\n        }\n        cur = inc_exp;", "            return None;\n        }\n        return None;")]),
 "C2_nested_macro_barrier_dropped": (M, "refactor", [("                    if m_ext.full.lo.is_macro() || m_ext.full.hi.is_macro() {\n                        barriers_set.insert(MemberBarrier {", "                    if false && (m_ext.full.lo.is_macro() || m_ext.full.hi.is_macro()) {\n                        barriers_set.insert(MemberBarrier {")]),
 "C3_macro_opening_not_collapsed": (M, "refactor", [("        if whole_macro_invocation && nested_in_same_file_ns {", "        if false && whole_macro_invocation && nested_in_same_file_ns {")]),
 "C4_anon_not_under_from": (MOD, "refactor", [("            let under_from = path_with_anon.starts_with(&self.rule.from);", "            let under_from = !has_anon && path_with_anon.starts_with(&self.rule.from);")]),
 "C5_explicit_spec_mapped_to_primary": (MOD, "refactor", [("        && si.kind != SpecKind::ExplicitSpecialization\n", "")]),
 "C6_internal_units_never_dependency": (OWN, "refactor", [("            let dependency = !keys.owned(e) || guide_template.is_some_and(|t| !keys.owned(t));", "            let dependency = (!keys.owned(e) && !is_internal_unit) || guide_template.is_some_and(|t| !keys.owned(t));")]),
 "C7_include_split_never_refused": (F, "reduce,refactor", [("                    for &(lo, hi) in &include_spans {\n                        if stayer_spans.contains(&(lo, hi))", "                    for &(lo, hi) in &include_spans {\n                        if false && stayer_spans.contains(&(lo, hi))")]),
 "C8_n3_root_allmovers_not_refused": (F, "reduce,refactor", [("|| (disposition == BlockDisposition::AllMovers && enclosing[i].is_none()))", "|| (false && disposition == BlockDisposition::AllMovers && enclosing[i].is_none()))")]),
}
out = {}
ok = True
for name, (f, tests, edits) in spec.items():
    s = open(W + f).read()
    for old, new in edits:
        n = s.count(old)
        if n != 1:
            print("BAD", name, n, repr(old[:70])); ok = False
    out[name] = {"file": f, "tests": tests, "edits": edits}
json.dump(out, open(sys.argv[1], "w"), indent=1)
print("ok" if ok else "FAIL", len(out))
