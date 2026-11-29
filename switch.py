import pathlib
W = pathlib.Path("/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-180c")
O = W / "crates/slip_digest/src/owned.rs"; K = W / "crates/slip_kiln/src/inclusions.rs"
ZZ = ("/// review-180c runtime mutation switch (untracked edit, reverted).\npub(crate) fn zz(n: &str) -> bool {\n"
      "    static M: std::sync::OnceLock<String> = std::sync::OnceLock::new();\n"
      "    M.get_or_init(|| std::env::var(\"ZZ_MUT\").unwrap_or_default()) == n\n}\n\n")
E = [
 (O, "const PROBE_ABORT: Cause", ZZ + "const PROBE_ABORT: Cause"),
 (K, "use crate::kiln::source::{FileId, Loc, SourceManager};\n", "use crate::kiln::source::{FileId, Loc, SourceManager};\n\n" + ZZ),
 # re-check 1 (b) killed-only-by-probes
 (O, "                opener = inc.main_skipped_conds.first().map(|c| c.hash);",
     "                if !zz(\"n1\") {\n                    opener = inc.main_skipped_conds.first().map(|c| c.hash);\n                }"),
 (K, "            if !matches!(cond.outcome(), CondOutcome::NotTaken | CondOutcome::NotEvaluated) {\n",
     "            if !matches!(cond.outcome(), CondOutcome::NotTaken | CondOutcome::NotEvaluated)\n                || (zz(\"n7\") && cond.outcome() == CondOutcome::NotEvaluated)\n            {\n"),
 (K, "    if cond.kind() == CondKind::Else\n", "    if !zz(\"n8\") && cond.kind() == CondKind::Else\n"),
 # FR2 mutants
 (O, "        self.check_read_only_skipped_groups(inc, &row_sites, &tainted);",
     "        if !zz(\"F_wa1drop\") {\n            self.check_read_only_skipped_groups(inc, &row_sites, &tainted);\n        }"),
 (K, "            visit(step);\n", "            if !zz(\"F_earlier\") {\n                visit(step);\n            }\n"),
 (O, "            let is_seed = row.outcome.is_skipped() || row.is_header_import || body_not_read[idx];",
     "            let is_seed = row.outcome.is_skipped() || (!zz(\"F_mf2seed\") && row.is_header_import) || body_not_read[idx];"),
 (O, "        let undef_hit = read_undefs.iter().any(|u| {\n",
     "        let undef_hit = !zz(\"F_undef\") && read_undefs.iter().any(|u| {\n"),
 (O, "                        if cond.reads_earlier_self && row_tainted { row.file } else { None };",
     "                        if cond.reads_earlier_self && (zz(\"c1\") || row_tainted) { row.file } else { None };"),
 (O, "                .is_some_and(|f| tainted.contains_key(&f))\n    }",
     "                .is_some_and(|f| !zz(\"F_tainted_import\") && tainted.contains_key(&f))\n    }"),
 # own mutants
 (O, "            .any(|&df| self.file_class(df) != Class::ReadOnly && exempt_self != Some(df));",
     "            .any(|&df| {\n                let c = self.file_class(df);\n                (if zz(\"c7\") { c == Class::Owned } else { c != Class::ReadOnly }) && exempt_self != Some(df)\n            });\n        if zz(\"F_compound\") && exempt_self.is_some() {\n            return false;\n        }"),
 (O, "                && u.ended_file.is_none_or(|ef| self.file_class(ef) == Class::ReadOnly)",
     "                && (zz(\"c2\") || u.ended_file.is_none_or(|ef| self.file_class(ef) == Class::ReadOnly))"),
 (K, "                    if !is_before_in_tu(ctx.record, ctx.sm, ctx.row_hashes, ev.at, cond_hash) {",
     "                    if !zz(\"c3\") && !is_before_in_tu(ctx.record, ctx.sm, ctx.row_hashes, ev.at, cond_hash) {"),
 (O, "                if !on_ro_chain && !is_ro_file {", "                if (zz(\"c5\") || !on_ro_chain) && (zz(\"c4\") || !is_ro_file) {"),
 (O, "        if inc.main_file.is_some_and(|m| self.file_class(m) == Class::ReadOnly) {",
     "        if !zz(\"c6\") && inc.main_file.is_some_and(|m| self.file_class(m) == Class::ReadOnly) {"),
 (K, "            cur = prev_replaced.get(i).copied().flatten();", "            cur = if zz(\"c8\") { None } else { prev_replaced.get(i).copied().flatten() };"),
]
for p, old, new in E:
    s = p.read_text(); n = s.count(old)
    assert n == 1, (str(p), old[:70], n)
    p.write_text(s.replace(old, new))
print("applied", len(E))
