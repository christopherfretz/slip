#!/usr/bin/env python3
"""Apply/restore exact-text mutants. usage: muts.py list | apply NAME | restore NAME"""
import hashlib, json, os, sys, shutil
ROOT = "/Volumes/AgentWork/slip-helper/slip/.worktrees/review-267r2/crates/"
BK = "/Volumes/AgentWork/slip-helper/.build/review-267/r2/mut/bk/"
S, O, SL = "slip_digest/src/subst.rs", "slip_digest/src/operands.rs", "slip_digest/src/operands/slots.rs"
M = [
 ("rows-not-written", S, "    write_rows(w, s, id, &mut evidence.rows);", "    s.count(0);"),
 ("rows-first-only", S, "    for row in kept {", "    for row in kept.into_iter().take(1) {"),
 ("rows-sorted", S, "    s.count(kept.len());\n    let mut ordinals", "    let mut kept = kept;\n    kept.sort_by_key(|row| row.entity);\n    s.count(kept.len());\n    let mut ordinals"),
 ("rows-found-dropped", S, "            s.opt(row.found.is_some());\n            if let Some(found) = row.found {\n                w.write_found_ref(s, w.entity(found));\n            }", "            s.opt(false);"),
 ("rows-expanded-skipped", S, "rows.iter().filter(|row| !row.entity.is_some_and(namespace)).collect()", "rows.iter().filter(|row| row.flags & SUBST_EXPANDED == 0 && !row.entity.is_some_and(namespace)).collect()"),
 ("rows-entry-number-dropped", S, "s.uv(ordinal).uv(role as u64).uv(flags);", "s.uv(role as u64).uv(flags);"),
 ("row-miss-ignored", S, "        s.indeterminate(ROW_MISS);", "        let _ = ROW_MISS;"),
 ("row-unresolved-read-as-dependent", S, "            s.uv(4).indeterminate(ROW_UNRESOLVED);", "            s.uv(3);"),
 ("root-bound-not-walked", O, "        Slot::Bound(ExprOperand::Expr(e)) if w.in_root => push(w, Op::Expr(BOUND, e), out, d),\n", ""),
 ("folded-ignored-in-root", S, "        s.indeterminate(FOLDED);", "        let _ = FOLDED;"),
 ("head-operand-ignored", S, "        s.indeterminate(HEAD_OPERAND);", "        let _ = HEAD_OPERAND;"),
 ("names-first-only", S, "    for d in names {\n", "    for d in names.into_iter().take(1) {\n"),
 ("unit-not-written", S, "        written.push(u);", "        drop(u);"),
 ("root-not-written", S, "                    Some(l) => roots(w, s, l, &mut evidence.names),", "                    Some(_) => { s.count(0); }"),
 ("no-key-read-as-no-unit", S, "        let u = partial_match(w, id,", "        if matches!(w.key(template), KeyRes::None(_)) { continue; }\n        let u = partial_match(w, id,"),
 ("names-not-written", S, "    for d in names {\n        w.write_ref(s, d);\n    }\n", ""),
 ("sugar-skips-typedef-qualifiers", O, "        Slot::Nns(n) => scan_nns(w, n, out, d),", "        Slot::Nns(n) if w.subst_names.is_none() => scan_nns(w, n, out, d),\n        Slot::Nns(_) => {},"),
 ("namespace-qualifier-named", SL, "            plain(f, \"Nns::Namespace.ns\", ns);", "            f(Slot::Names(\"Nns::Namespace.ns\", ns));"),
 ("keys-off-parse", "slip_kiln/src/parse.rs", "fe.written_ref_keys = fe.written_refs;", "fe.written_ref_keys = false;"),
 ("keys-off-snippet", "slip_kiln/src/snippet.rs", "popts.written_ref_keys = tables && keys;", "popts.written_ref_keys = false;"),
 ("unread-kind-treated-as-partial", S, "if kind != SubstKind::PartialMatch {", "if kind != SubstKind::PartialMatch && kind != SubstKind::Satisfaction {"),
 ("folded-slot-ignored", O, "Slot::Folded(_) => w.unit.operands.folded = true,", "Slot::Folded(_) => {},"),
 ("names-first-at-scan", O, "if let Some(names) = w.subst_names.as_mut() {", "if let Some(names) = w.subst_names.as_mut().filter(|names| names.is_empty()) {"),
 # reviewer's own
 ("R-root-profile-not-folded", O, "        Slot::Bound(ExprOperand::Profile(_)) if w.in_root => w.unit.operands.folded = true,\n", ""),
 ("R-root-push-follows-dependent", O, "Op::Expr(_, e) if !w.in_root && is_dependent(w, op) =>", "Op::Expr(_, e) if is_dependent(w, op) =>"),
 ("R-scan-clean-cache-in-root", O, "if (cached & SCAN_CLEAN) != 0 && !w.in_root {", "if (cached & SCAN_CLEAN) != 0 {"),
 ("R-fn-clean-cache-in-root", O, "if (cached & FN_CLEAN) != 0 && !w.in_root {", "if (cached & FN_CLEAN) != 0 {"),
 ("R-head-operand-folded-only", O, "    folded || ops.into_iter().any(|op| !matches!(op, Op::Alias(_)))", "    let _ = ops;\n    folded"),
 ("R-head-operand-alias-counts", O, "    folded || ops.into_iter().any(|op| !matches!(op, Op::Alias(_)))", "    folded || !ops.is_empty()"),
 ("R-namespace-rows-kept", S, "rows.iter().filter(|row| !row.entity.is_some_and(namespace)).collect()", "rows.iter().collect()"),
 ("R-rows-counted-not-hashed", S, "    write_rows(w, s, id, &mut evidence.rows);", "    { let mut junk = Stream::new(); write_rows(w, &mut junk, id, &mut evidence.rows); }"),
 ("R-found-shadow-stripped", S, "w.write_found_ref(s, w.entity(found));", "w.write_ref(s, w.entity(found));"),
]
D = {m[0]: m for m in M}
sha = lambda p: hashlib.sha256(open(p, "rb").read()).hexdigest()
cmd = sys.argv[1]
if cmd == "list":
    print(" ".join(m[0] for m in M)); sys.exit(0)
name = sys.argv[2]; _, f, old, new = D[name]; p = ROOT + f
os.makedirs(BK, exist_ok=True); b = BK + name.replace("/", "_")
if cmd == "apply":
    before = sha(p); txt = open(p).read(); n = txt.count(old)
    if n != 1: print(f"{name}: old occurs {n} times; NOT APPLIED"); sys.exit(2)
    shutil.copyfile(p, b); open(p, "w").write(txt.replace(old, new)); print(f"{name} {f} before={before} mutated={sha(p)}")
elif cmd == "restore":
    shutil.copyfile(b, p); os.remove(b); print(f"{name} {f} restored={sha(p)}")
