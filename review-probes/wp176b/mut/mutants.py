import json, subprocess, sys, re, os
WT = "/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-176b"
OUT = "/Volumes/AgentWork/slip-helper/.build/review-176/b/mut"
A = "crates/slip_kiln/src/written_assoc.rs"
O = "crates/slip_kiln/src/written_ops.rs"
BASE_FAIL = {"zz_a1_enclosing_class_added_first_skips_its_bases", "zz_a2_base_added_first_skips_its_template_args", "zz_d1_detailed_ref_adl_from_kiln_too_small"}
M = [
 ("R1", A, "        for &child in ast.lookup.inline_children(ns) {\n            self.add_namespace(ast, child, depth + 1)?;\n        }\n", "", "inline children of an associated namespace dropped", ""),
 ("R4", A, "            let mut builder = AssocBuilder::default();\n            if let Some(p) = ast.decls.get(d).ctx()\n                && is_class_kind", "            let mut builder = AssocBuilder::default();\n            if let Some(p) = ast.decls.get(d).ctx()\n                && false && is_class_kind", "member enum's enclosing class dropped", ""),
 ("R8", A, "        TemplateName::Template(d) => {\n            if let Some(p) = ast.decls.get(d).ctx()\n                && is_class_kind", "        TemplateName::Template(d) => {\n            if let Some(p) = ast.decls.get(d).ctx()\n                && false && is_class_kind", "member template's class (template template arg) dropped", ""),
 ("R15", O, "    flags.intersects(TypeFlags::DEPENDENT | TypeFlags::UNDEDUCED)\n        || matches!(", "    false\n        && matches!(", "dependent operands not overloadable", ""),
 ("F-WA1", A, "        if let Some(b) = merged.as_mut() {\n            b.extend_from(&sub.set);\n        } else if let Some(prev) = single.as_ref() {\n            if !Rc::ptr_eq(prev, &sub) {\n                let mut b = AssocBuilder::default();\n                b.extend_from(&prev.set);\n                b.extend_from(&sub.set);",
   "        if let Some(b) = merged.as_mut() {\n            if !sub.set.classes.first().is_some_and(|c| b.seen_cls.contains(c)) { b.extend_from(&sub.set); }\n        } else if let Some(prev) = single.as_ref() {\n            if !Rc::ptr_eq(prev, &sub) {\n                let mut b = AssocBuilder::default();\n                b.extend_from(&prev.set);\n                if !sub.set.classes.first().is_some_and(|c| b.seen_cls.contains(c)) { b.extend_from(&sub.set); }", "operand whose class is already in the set is not expanded (WA1 shape)", ""),
 ("F-WA2", A, "fn is_uninstantiated_spec(ast: &Ast, c: DeclId) -> bool {\n", "fn is_uninstantiated_spec(ast: &Ast, c: DeclId) -> bool {\n    if true { return false; }\n", "is_uninstantiated_spec always false", ""),
 ("F-MF1", O, "        None => (fallback_span, OperatorCallee::Unknown(CAUSE_NO_KILN_ROW)),", "        None => (fallback_span, OperatorCallee::Builtin),", "missing Kiln row reported as a known answer", "lib"),
 ("M1", A, "    // Enclosing class if `c` is a member of a class.\n    if let Some(p) = ast.decls.get(c).ctx()\n        && is_class_kind", "    // Enclosing class if `c` is a member of a class.\n    if let Some(p) = ast.decls.get(c).ctx()\n        && false && is_class_kind", "class's enclosing class dropped", ""),
 ("M2", A, "            for p in params {", "            for p in params.into_iter().take(1) {", "function type: parameters after the first dropped", ""),
 ("M3", A, "            builder.extend_from(&cls.set);\n            builder.extend_from(&pt.set);", "            builder.extend_from(&AssocSet { namespaces: cls.set.namespaces.iter().copied().take(1).collect(), classes: cls.set.classes.iter().copied().take(1).collect(), enums: vec![] });\n            builder.extend_from(&pt.set);", "member pointer's class added without its bases", ""),
 ("M4", A, "                let sub = expand_type_cached(ast, t, depth + 1, cache, in_progress)?;\n                max_h = max_h.max(sub.height + 1);\n                builder.extend_from(&sub.set);", "                let sub = expand_type_cached(ast, t, depth + 1, cache, in_progress)?;\n                max_h = max_h.max(sub.height + 1);\n                builder.extend_from(&AssocSet { namespaces: sub.set.namespaces.iter().copied().take(1).collect(), classes: sub.set.classes.iter().copied().take(1).collect(), enums: sub.set.enums.clone() });", "template type argument: class and its namespace only (no bases/args)", ""),
 ("M5", A, "            if !Rc::ptr_eq(prev, &sub) {", "            if false && !Rc::ptr_eq(prev, &sub) {", "second distinct operand dropped", ""),
 ("M7", A, "                && is_class_kind(ast.decls.get(p).kind())\n            {\n                builder.add_class_only(ast, p)?;\n            }\n            builder.add_enum_only(ast, d);", "                && is_class_kind(ast.decls.get(p).kind())\n            {\n                builder.add_class_only(ast, p)?;\n                if let Some(pt) = ast.decls.get(p).ty() { let s = expand_type_cached(ast, pt, depth + 1, cache, in_progress)?; builder.extend_from(&s.set); }\n            }\n            builder.add_enum_only(ast, d);", "member enum: enclosing class fully expanded (over-inclusion)", ""),
 ("M8", A, "    let mut bases_walked = FxHashSet::default();\n    bases_walked.insert(ast.first(c));\n", "    let mut bases_walked = FxHashSet::default();\n    bases_walked.insert(ast.first(c));\n    if let Some(p) = ast.decls.get(c).ctx() && is_class_kind(ast.decls.get(p).kind()) { bases_walked.insert(ast.first(p)); }\n", "enclosing class marked as bases-walked (WA1 shape, class deriving from its enclosing class)", ""),
]
only = sys.argv[1:]
res = []
for (name, f, old, new, desc, extra) in M:
    if only and name not in only: continue
    p = os.path.join(WT, f)
    s = open(p).read()
    n = s.count(old)
    if n != 1:
        res.append((name, desc, f"BAD PATTERN count={n}", "")); print(name, "BAD", n, flush=True); continue
    open(p, "w").write(s.replace(old, new))
    tests = "--test written_operators --test written --test zz_review176b"
    if extra == "lib":
        tests = "--lib --test written_operators --test zz_review176b"
    cmd = f"cd {WT} && source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1 && cargo test -p slip_kiln {tests} --no-fail-fast 2>&1"
    try:
        out = subprocess.run(["bash", "-c", cmd], capture_output=True, text=True, timeout=1500).stdout
    finally:
        subprocess.run(["git", "-C", WT, "checkout", "--", f])
    open(f"{OUT}/{name}.log", "w").write(out)
    failed = [t for t in re.findall(r"^test (\S+) \.\.\. FAILED", out, re.M) if t not in BASE_FAIL]
    comp_err = "error[E" in out
    res.append((name, desc, "COMPILE ERROR" if comp_err else ("killed" if failed else "SURVIVED"), " ".join(failed)))
    print(name, res[-1][2], " ".join(failed), flush=True)
json.dump(res, open(f"{OUT}/results.json", "w"), indent=1)
print("DONE", flush=True)
