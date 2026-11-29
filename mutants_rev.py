#!/usr/bin/env python3
"""Reviewer mutants for WP-197: each applied alone, whole test files run, reverted."""
import subprocess, sys, os, re
WT = "/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-197"
LOG = "/Volumes/AgentWork/slip-helper/.build/review-197/mutants"
W = "crates/slip_reduce/src/declare_writer.rs"
F = "crates/slip_reduce/src/fold.rs"
E = "crates/slip_refactor/src/relocate/existing.rs"
I = "crates/slip_refactor/src/relocate/inclusion.rs"
RED = ("slip_reduce", "declare_writer"); FOLD = ("slip_reduce", "fold")
CLI = ("slip_cli", "declared_writer"); RF = ("slip_refactor", "relocate_fold")
M = [
 ("r1-kind7-never-for-local", I, [(
   "local: pick(&fact.local) };", "local: Vec::new() };", 1)], [RF, CLI]),
 ("r2-ever-owned-first-observer-only", F, [(
   "                                cur.ever_owned |= !ent.dependency;\n",
   "", 2)], [CLI, RF, FOLD]),
 ("r3-resident-class-first-seen", F, [(
   "                    for ent in fact.program_wide {\n                        residents\n",
   "                    for ent in fact.program_wide {\n                        if local_residents.keys().any(|(k, _): &(Digest, Vec<u8>)| *k == ent.key) { continue; }\n                        residents\n", 1),
   ("                    for ent in fact.local {\n                        local_residents\n",
   "                    for ent in fact.local {\n                        if residents.contains_key(&ent.key) { continue; }\n                        local_residents\n", 1)],
  [FOLD, RED, CLI, RF]),
 ("r4-names-kind-only", W, [(
   "Some(cur) if *cur != name => Err(", "Some(cur) if cur.kind != name.kind => Err(", 1)], [RED, CLI]),
 ("r5-keyed-in-ns-drops-inline", E, [(
   "    if ast.decls.get(p).kind() != DeclKind::Namespace {\n        return false;\n    }\n",
   "    if ast.decls.get(p).kind() != DeclKind::Namespace {\n        return false;\n    }\n    if ast.decls.namespace(p).is_some_and(slip_kiln::kiln::ast::decl::NamespaceData::is_inline) {\n        return false;\n    }\n", 1)],
  [CLI, RF]),
 ("r6-beside-mover-ignores-local-movers", W, [(
   "        mover_of_raw.entry(*k).or_insert_with(|| Some(f.clone()));\n",
   "        let _ = (k, f);\n", 1)], [RED, RF, CLI]),
 ("r7-two-classes-unchecked", W, [(
   "if existing_names.contains_key(&lr.key) {", "if false && existing_names.contains_key(&lr.key) {", 1)], [RED, CLI]),
 ("r8-collision-ignores-local-residents", W, [(
   "                let listed = existing_names.contains_key(&c.resident)\n                    || local_existing_names.contains_key(&c.resident);\n",
   "                let listed = existing_names.contains_key(&c.resident);\n", 1)], [RED, CLI]),
]
ENV = "source /Volumes/AgentWork/slip-helper/scripts/env.sh && export SLIP_TEST_ROOT=/build/slip-helper/zz-197r && "
only = sys.argv[1:]
for name, path, reps, tests in M:
    if only and name not in only:
        continue
    full = os.path.join(WT, path)
    src = open(full).read()
    for old, new, n in reps:
        c = src.count(old)
        if c != n:
            print(f"{name}: expected {n} of {old!r}, found {c}", flush=True); sys.exit(2)
        src = src.replace(old, new)
    open(full, "w").write(src)
    res = []
    try:
        for crate, tf in tests:
            log = os.path.join(LOG, f"{name}--{crate}-{tf}.log")
            cmd = ENV + f"cargo test -p {crate} --test {tf} -- --test-threads 4"
            with open(log, "w") as fh:
                subprocess.run(["bash", "-c", cmd], cwd=WT, stdout=fh, stderr=subprocess.STDOUT)
            txt = open(log).read()
            if "error[E" in txt or "could not compile" in txt:
                res.append(f"{tf}: COMPILE-ERROR"); continue
            failed = re.findall(r"^    (\S+)$", txt.split("failures:")[-1], re.M) if " failed;" in txt and "0 failed;" not in txt else []
            m = re.search(r"test result: \w+\. (\d+) passed; (\d+) failed", txt)
            res.append(f"{tf}: {m.group(2) if m else '?'} failed {failed}")
    finally:
        subprocess.run(["git", "checkout", "--", path], cwd=WT, check=True)
    print(f"{name}: " + "; ".join(res), flush=True)
print("MUTANTS-DONE", flush=True)
