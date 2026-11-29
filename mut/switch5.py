import pathlib, sys
W = pathlib.Path("/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-180d/crates")
O = W / "slip_digest/src/owned.rs"; K = W / "slip_kiln/src/inclusions.rs"; M = W / "slip_digest/src/macro_walk.rs"
WK = W / "slip_digest/src/walk.rs"; R = W / "slip_digest/src/rule_use.rs"; KY = W / "slip_digest/src/keys.rs"
OR = W / "slip_digest/src/order.rs"; WR = W / "slip_cli/src/worker.rs"
def zzfn(vis):
    return (f"/// review-180e runtime mutation switch (untracked edit, reverted).\n{vis}fn zz(n: &str) -> bool {{\n"
      "    static M: std::sync::OnceLock<String> = std::sync::OnceLock::new();\n"
      "    M.get_or_init(|| std::env::var(\"ZZ_MUT\").unwrap_or_default()) == n\n}\n\n")
Z = "crate::owned::zz"
E = [
 (O, "const UNMATCHED_SKIPPED: Cause", zzfn("pub(crate) ") + "const UNMATCHED_SKIPPED: Cause"),
 (K, "use crate::kiln::source::{FileId, Loc, SourceManager};\n", "use crate::kiln::source::{FileId, Loc, SourceManager};\n\n" + zzfn("")),
 (WR, "use std::process::ExitCode;\n", "use std::process::ExitCode;\n\n" + zzfn("")),
 # n1
 (O, "                opener = inc.main_skipped_conds.first().map(|c| c.hash);",
     "                if !zz(\"n1\") {\n                    opener = inc.main_skipped_conds.first().map(|c| c.hash);\n                }"),
 # n7 (both sites)
 (K, "        let skipped = matches!(cond.outcome(), CondOutcome::NotTaken | CondOutcome::NotEvaluated);\n",
     "        let skipped = matches!(cond.outcome(), CondOutcome::NotTaken | CondOutcome::NotEvaluated)\n            && !(zz(\"n7\") && cond.outcome() == CondOutcome::NotEvaluated);\n"),
 (M, "                let skipped = matches!(outcome, CondOutcome::NotTaken | CondOutcome::NotEvaluated);\n",
     "                let skipped = matches!(outcome, CondOutcome::NotTaken | CondOutcome::NotEvaluated)\n                    && !(" + Z + "(\"n7\") && outcome == CondOutcome::NotEvaluated);\n"),
 # n8 / F_earlier: elif/else forgets earlier reads
 (M, "        *acc |= own;\n        *acc_exempt |= own_exempt;\n",
     "        if " + Z + "(\"n8\") || " + Z + "(\"F_earlier\") {\n            *acc = own;\n            *acc_exempt = own_exempt;\n        } else {\n            *acc |= own;\n            *acc_exempt |= own_exempt;\n        }\n"),
 (M, "        *infl = *outer || (taken && *ro && *acc);",
     "        *infl = *outer || (!" + Z + "(\"R_wac1\") && !" + Z + "(\"R_wac1_elif\") && taken && *ro && *acc);"),
 (M, "            infl: here || (taken && ro_ctx && own),",
     "            infl: here || (!" + Z + "(\"R_wac1\") && taken && ro_ctx && own),"),
 (M, "            PpEventKind::Enter => stack.push(Frame::Inst { infl: here }),",
     "            PpEventKind::Enter => stack.push(Frame::Inst { infl: here && !" + Z + "(\"R_wac1_inc\") }),"),
 (M, "                    PpCtx::Main => classes.main_ro,\n",
     "                    PpCtx::Main => classes.main_ro || " + Z + "(\"R_wac1_ctx\"),\n"),
 (M, "                    PpCtx::Builtin | PpCtx::Unknown => false,",
     "                    PpCtx::Builtin | PpCtx::Unknown => " + Z + "(\"R_wac1_ctx\"),"),
 # R_sfc1: builtin (no-file) definitions owned
 (M, "        let file_nonro = ev.file.is_some_and(|f| (classes.file_nonro)(f));",
     "        let file_nonro = match ev.file {\n            Some(f) => (classes.file_nonro)(f),\n            None => " + Z + "(\"R_sfc1\"),\n        };"),
 # M_infl_def / R_wac2_owndef / c8
 (M, "                if let Some(x) = def_nonro.get_mut(d) {\n                    *x = nonro;\n                }",
     "                if let Some(x) = def_nonro.get_mut(d) {\n                    *x = if " + Z + "(\"M_infl_def\") { file_nonro } else { nonro };\n                }"),
 (M, "                    *x = !nonro || prev_ro;",
     "                    *x = !nonro || (prev_ro && !" + Z + "(\"c8\"));"),
 (M, "                    if !nonro {\n                        n.cleared = false;\n                        n.epoch = seq;\n                    }",
     "                    if !nonro || " + Z + "(\"R_wac2_owndef\") {\n                        n.cleared = false;\n                    }\n                    if !nonro {\n                        n.epoch = seq;\n                    }"),
 # c2 (owned undef clears whatever chain) / R_wac2_roundef
 (M, "                    && (chain_ro.get(e as usize).copied().unwrap_or(true) || n.tainted)\n                {\n                    n.cleared = true;\n                }",
     "                    && (" + Z + "(\"c2\") || chain_ro.get(e as usize).copied().unwrap_or(true) || n.tainted)\n                {\n                    n.cleared = true;\n                }\n                if !nonro && " + Z + "(\"R_wac2_roundef\") {\n                    n.cleared = false;\n                }"),
 # M_push_nonro
 (M, "                let saved = Saved { nonro, cleared: n.cleared, tainted: n.tainted, epoch: n.epoch };",
     "                let saved = Saved { nonro: nonro && !" + Z + "(\"M_push_nonro\"), cleared: n.cleared, tainted: n.tainted, epoch: n.epoch };"),
 # M_taint_read / F_undef
 (M, "                (owned_def || n.tainted, n.tainted || (owned_def && !own_file))\n            }\n            None => (n.cleared, n.cleared),",
     "                let t = n.tainted && !" + Z + "(\"M_taint_read\");\n                (owned_def || t, t || (owned_def && !own_file))\n            }\n            None => (n.cleared && !" + Z + "(\"F_undef\"), n.cleared && !" + Z + "(\"F_undef\")),"),
 # R_wac2_pop, M_stolen
 (M, "            Some(s) if s.nonro == nonro && (!nonro || s.epoch == self.epoch) => Some(s),",
     "            Some(s) if " + Z + "(\"R_wac2_pop\") || (s.nonro == nonro && (!nonro || s.epoch == self.epoch)) => Some(s),"),
 (M, "                if nonro && !s.nonro {\n                    self.stolen += 1;",
     "                if nonro && !s.nonro && !" + Z + "(\"M_stolen\") {\n                    self.stolen += 1;"),
 # F_wa1drop
 (O, "        self.check_read_only_skipped_groups(inc, &row_sites, &tainted);",
     "        if !zz(\"F_wa1drop\") {\n            self.check_read_only_skipped_groups(inc, &row_sites, &tainted);\n        }"),
 (O, "            let is_seed = row.outcome.is_skipped() || row.is_header_import || body_not_read[idx];",
     "            let is_seed = row.outcome.is_skipped() || (!zz(\"F_mf2seed\") && row.is_header_import) || body_not_read[idx];"),
 (O, "                        if cond.reads_earlier_self && row_tainted { row.file } else { None };",
     "                        if cond.reads_earlier_self && (zz(\"c1\") || row_tainted) { row.file } else { None };"),
 (O, "                .is_some_and(|f| tainted.contains_key(&f))\n    }",
     "                .is_some_and(|f| !zz(\"F_tainted_import\") && tainted.contains_key(&f))\n    }"),
 (O, "            .any(|&df| self.file_class(df) != Class::ReadOnly && exempt_self != Some(df))\n        {\n            return true;\n        }",
     "            .any(|&df| {\n                let c = self.file_class(df);\n                (if zz(\"c7\") { c == Class::Owned } else { c != Class::ReadOnly }) && exempt_self != Some(df)\n            })\n        {\n            return true;\n        }\n        if zz(\"F_compound\") && exempt_self.is_some() {\n            return false;\n        }"),
 (O, "        if inc.stream.unordered {\n            return true;", "        if inc.stream.unordered && !zz(\"c3u\") {\n            return true;"),
 (O, "                if !on_ro_chain && !is_ro_file {", "                if (zz(\"c5\") || !on_ro_chain) && (zz(\"c4\") || !is_ro_file) {"),
 (O, "        if inc.main_file.is_some_and(|m| self.file_class(m) == Class::ReadOnly) {",
     "        if !zz(\"c6\") && inc.main_file.is_some_and(|m| self.file_class(m) == Class::ReadOnly) {"),
 (O, "        if self.owned_state.skipped_group_opener.is_none() {\n            self.owned_state.skipped_group_opener = self.owned_state.pending_opener.clone();",
     "        if self.owned_state.skipped_group_opener.is_none() && !zz(\"D_opener\") {\n            self.owned_state.skipped_group_opener = self.owned_state.pending_opener.clone();"),
 # R_sfc3
 (OR, "        if key.starts_with('\"') {\n            s.indeterminate(HEADER_IMPORT);",
      "        if key.starts_with('\"') && !crate::owned::zz(\"R_sfc3\") {\n            s.indeterminate(HEADER_IMPORT);"),
 # deferral
 (WK, "    if force || w.rule_matched.get() {\n        w.apply_pending_taints();\n    }\n    crate::units::apply_taints(&w, &mut written);\n",
      "    if " + Z + "(\"D_nodefer\") || force || w.rule_matched.get() {\n        w.apply_pending_taints();\n    }\n    crate::units::apply_taints(&w, &mut written);\n    ZZ_AFTER.with(|c| c.set(true));\n"),
 (WK, "    let mut w = Walk::new(input, options.rules);\n",
      "    let mut w = Walk::new(input, options.rules);\n    ZZ_AFTER.with(|c| c.set(false));\n"),
 (WK, "    if w.rule_matched.get() && !w.owned_state.pending_applied && !w.owned_state.pending.is_empty() {",
      "    if !" + Z + "(\"D_nofallback\") && w.rule_matched.get() && !w.owned_state.pending_applied && !w.owned_state.pending.is_empty() {"),
 (WK, "    pub(crate) fn note_key(&self, key: &Key) {\n        if self.rules.matching(key).is_some() {",
      "    pub(crate) fn note_key(&self, key: &Key) {\n        if !" + Z + "(\"D_nodepnote\") && self.rules.matching(key).is_some() {"),
 (WK, "    fn note_match(&self) {\n",
      "    fn note_match(&self) {\n        if " + Z + "(\"D_nolate\") && ZZ_AFTER.with(std::cell::Cell::get) {\n            return;\n        }\n"),
 (WK, "/// [`run_kept`], optionally with",
      "thread_local! {\n    static ZZ_AFTER: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };\n}\n\n/// [`run_kept`], optionally with"),
 (R, "pub(crate) fn unmapped(w: &mut Walk<'_>, e: DeclId, key: Key) -> Key {\n    w.note_key(&key);",
     "pub(crate) fn unmapped(w: &mut Walk<'_>, e: DeclId, key: Key) -> Key {\n    if !crate::owned::zz(\"M_unmapped_note\") {\n        w.note_key(&key);\n    }"),
 (KY, "            // the pending causes.\n            self.note_key(&key);\n",
      "            // the pending causes.\n            if !crate::owned::zz(\"M_mapkey_note\") {\n                self.note_key(&key);\n            }\n"),
 # M_pp
 (WR, "    if transform.is_some() || owned.is_some() {\n        parse.pp_record = true;",
      "    if transform.is_some() || (owned.is_some() && !zz(\"M_pp\")) {\n        parse.pp_record = true;"),
 # ---- fix round 4: one mutant per ruling ----
 (W / "slip_verify/src/run.rs", "use std::cell::OnceCell;\n", "use std::cell::OnceCell;\n\n" + zzfn("")),
 (WK, "    let ownership_pending = w.dropped_pending();",
      "    let ownership_pending = if " + Z + "(\"F4_pending_unset\") { None } else { w.dropped_pending() };"),
 (W / "slip_verify/src/run.rs", "        combine(states, self.stale_count, not_passed, ownership, self.ownership_pending.len())",
        "        combine(states, self.stale_count, not_passed, ownership, if zz(\"F4_pending_unread\") { 0 } else { self.ownership_pending.len() })"),
 (K, "    let mut unordered = directive_in_invocation_with_cond(record, sm, names, &def_map);",
     "    let mut unordered = !zz(\"F4_sfd1_off\") && directive_in_invocation_with_cond(record, sm, names, &def_map);"),
 (WK, "        assert!(\n            self.rule_matched.get() || !self.rule_decided.get(),",
      "        assert!(\n            " + Z + "(\"F4_sfd2_off\") || self.rule_matched.get() || !self.rule_decided.get(),"),
 (W / "slip_digest/src/map.rs", "        if unit.inclusions().is_none() {\n",
        "        if unit.inclusions().is_none() && !crate::owned::zz(\"F4_sfd3_empty\") {\n"),
 (K, "    slot != unknown || items.iter()",
     "    slot != unknown || !zz(\"F4_sfd5_off\") && items.iter()"),
 (W / "slip_digest/src/owned_lists.rs", "    causes.extend(w.list_causes());",
        "    if !crate::owned::zz(\"F4_m2_off\") {\n        causes.extend(w.list_causes());\n    }"),
 (W / "slip_digest/src/late_tests.rs", "    if HIDE.with(Cell::get) && !w.late_test.late.get() {",
        "    if HIDE.with(Cell::get) && (crate::owned::zz(\"F4_nd4_shared\") || !w.late_test.late.get()) {"),

 # ---- review-180e mutants ----
 (W / "slip_cli/src/verify_job.rs", "use std::path::{Path, PathBuf};\n", "use std::path::{Path, PathBuf};\n\n" + zzfn("")),
 (W / "slip_verify/src/run.rs", "        if let Some(p) = &s.ownership_pending {\n            let at = PendingAt",
        "        if let Some(p) = s.ownership_pending.as_ref().filter(|_| !zz(\"M5_unfolded\")) {\n            let at = PendingAt"),
 (W / "slip_cli/src/verify_job.rs", "        out.ownership_pending = ownership_pending;\n",
        "        out.ownership_pending = ownership_pending.filter(|_| !(zz(\"M5_only_det\") && out.verdict.as_ref().is_some_and(|v| v.kind == VerdictKind::Unverifiable)));\n"),
 (W / "slip_cli/src/verify_job.rs", "    parse_opts.pp_record |= !rules.is_empty();\n",
        "    parse_opts.pp_record |= !rules.is_empty() && !zz(\"M5_pp_post\");\n"),
 (W / "slip_cli/src/verify_job.rs", "        options.pp_record |= !rules.is_empty();\n        let (mut shard, ran)",
        "        options.pp_record |= !rules.is_empty() && !zz(\"M5_pp_overlay\");\n        let (mut shard, ran)"),
 (W / "slip_cli/src/verify_job.rs", "            !params.declared.rules().is_empty(),\n            f,\n",
        "            !params.declared.rules().is_empty() && !zz(\"M5_pp_again\"),\n            f,\n"),
 (O, "        Some(crate::OwnershipPending { causes, opener: self.owned_state.pending_opener.clone() })",
     "        if zz(\"M5_tainted_only\") {\n            causes.retain(|c| *c != SKIPPED_GROUP_IN_TAINTED);\n            if causes.is_empty() {\n                return None;\n            }\n        }\n        Some(crate::OwnershipPending { causes, opener: self.owned_state.pending_opener.clone() })"),
]
import sys as _s
bad = 0
for p, old, new in E:
    s = p.read_text(); n = s.count(old)
    if n != 1:
        bad += 1; print("NOMATCH", str(p), repr(old[:90]), n)
    elif _s.argv[1:] != ["check"]:
        p.write_text(s.replace(old, new))
print("entries", len(E), "bad", bad)
