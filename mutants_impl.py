#!/usr/bin/env python3
"""WP-197 mutants: each applied alone to the committed tree, its killing
tests run, then reverted with `git checkout -- <file>`."""
import subprocess, sys, os

WT = "/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-197"
LOG = "/Volumes/AgentWork/slip-helper/.build/review-197/mutants"
os.makedirs(LOG, exist_ok=True)
W = "crates/slip_reduce/src/declare_writer.rs"
F = "crates/slip_reduce/src/fold.rs"
E = "crates/slip_refactor/src/relocate/existing.rs"
I = "crates/slip_refactor/src/relocate/inclusion.rs"

RED = ("slip_reduce", "declare_writer")
CLI = ("slip_cli", "declared_writer")
RF = ("slip_refactor", "relocate_fold")

M = [
 ("m1-kept-entry-for-mover", W, [(
   "    // Residents: program-wide by key, local by key and file.\n",
   "    for k in &movers { kept_names.insert(*k, names.entities[k].clone()); }\n"
   "    // Residents: program-wide by key, local by key and file.\n", 1)],
  [(RED, "kept_s4"), (CLI, "kept_s2")]),
 ("m2-s1-owned-in-one-observer-left-out", F, [(
   "self.ever_dependency && !self.ever_owned && !self.ever_only_by_inclusion",
   "self.ever_dependency && !self.ever_only_by_inclusion", 1)],
  [(CLI, "kept_dependency_in_other_observer")]),
 ("m3-local-resident-program-wide", W, [(
   ".and_then(|d| d.with_existing(basis.residents.existing.clone(), existing_local))",
   ".and_then(|d| d.with_existing({ let mut v = basis.residents.existing.clone(); "
   "v.extend(existing_local.iter().map(|e| e.key)); v.sort(); v.dedup(); v }, vec![]))", 1)],
  [(CLI, "existing_local_by_file"), (RED, "residents_local_by_file_program_wide_by_key")]),
 ("m4-dependency-everywhere-in-kept", F, [(
   "            if let Some((raw_key, file)) = local_pair {\n"
   "                local_kept_set.insert(LocalResident { key: *raw_key, file: file.clone() });\n"
   "            } else {\n"
   "                kept_vec.push(*key);\n"
   "            }\n"
   "        }\n",
   "        }\n"
   "            if let Some((raw_key, file)) = local_pair {\n"
   "                local_kept_set.insert(LocalResident { key: *raw_key, file: file.clone() });\n"
   "            } else {\n"
   "                kept_vec.push(*key);\n"
   "            }\n", 1)],
  [(CLI, "kept_not_listed_when_dependency_everywhere")]),
 ("m5-resident-and-colliding-mover-accepted", W, [(
   "if listed && !stays(&c.mover) {", "if listed && !stays(&c.mover) && false {", 1)],
  [(RED, "resident_and_colliding_mover_refused")]),
 ("m6-kind7-or-dropped", F, [(
   "info.ever_only_by_inclusion = true;", "info.ever_only_by_inclusion = false;", 2)],
  [(RF, "kept_only_by_inclusion"), (CLI, "kept_only_by_inclusion_verifies")]),
 ("d0-kind7-fact-not-written", I, [(
   "if wanted.contains(&id) {", "if false && wanted.contains(&id) {", 1)],
  [(RF, "kept_only_by_inclusion")]),
 ("d1-two-names-accepted", W, [(
   "Some(cur) if *cur != name => Err(", "Some(cur) if *cur != name && false => Err(", 1)],
  [(RED, "names_two_names_for_one_key_fail_closed")]),
 ("d1-undoing-rule-direction-swapped", W, [(
   "        name: Name::Identifier(to_leaf.clone()),\n        disc: None,\n"
   "        to_parent: namespace_parent(from_prefix),\n        to_name: Name::Identifier(from_leaf.clone()),\n",
   "        name: Name::Identifier(from_leaf.clone()),\n        disc: None,\n"
   "        to_parent: namespace_parent(from_prefix),\n        to_name: Name::Identifier(to_leaf.clone()),\n", 1)],
  [(CLI, "declared_lines_round_trip")]),
 ("d2-kept-beside-mover-accepted", W, [
   ("if let Some(mf) = mover_of_raw.get(k) {", "if let Some(mf) = mover_of_raw.get(k).filter(|_| false) {", 1),
   ("if let Some(mf) = mover_of_raw.get(&lr.key) {", "if let Some(mf) = mover_of_raw.get(&lr.key).filter(|_| false) {", 1)],
  [(RF, "writer_refuses_local_kept_beside_mover_case5"), (RED, "local_kept_beside_local_mover_refused")]),
 ("d3-residents-not-namespace-members", E, [(
   "if !keyed_in_namespace(ast, keys, e, &key) {", "if false && !keyed_in_namespace(ast, keys, e, &key) {", 1)],
  [(CLI, "existing_program_wide")]),
 ("d4-declared-as-wrong-line", W, [(
   "line: i as u64 + 1,", "line: i as u64,", 1)],
  [(CLI, "declared_lines_round_trip")]),
 ("d5-existing-dropped", W, [(
   ".and_then(|d| d.with_existing(basis.residents.existing.clone(), existing_local))",
   ".and_then(|d| d.with_existing(vec![], existing_local))", 1)],
  [(CLI, "probe_abort_indeterminate")]),
]

only = sys.argv[1:]
ENV = "source /Volumes/AgentWork/slip-helper/scripts/env.sh && export SLIP_TEST_ROOT=/build/slip-helper/zz-197r && "
summary = []
for name, path, reps, tests in M:
    if only and name not in only:
        continue
    full = os.path.join(WT, path)
    src = open(full).read()
    for old, new, n in reps:
        c = src.count(old)
        if c != n:
            print(f"{name}: expected {n} of {old!r}, found {c}", flush=True)
            sys.exit(2)
        src = src.replace(old, new)
    open(full, "w").write(src)
    res = []
    try:
        for (crate, tf), t in tests:
            cmd = ENV + f"cargo test -p {crate} --test {tf} {t} -- --exact --test-threads 1"
            log = os.path.join(LOG, f"{name}--{t}.log")
            with open(log, "w") as fh:
                r = subprocess.run(["bash", "-c", cmd], cwd=WT, stdout=fh, stderr=subprocess.STDOUT)
            txt = open(log).read()
            if "error[E" in txt or "could not compile" in txt:
                verdict = "COMPILE-ERROR"
            elif "1 failed" in txt:
                verdict = "killed"
            elif "1 passed" in txt:
                verdict = "SURVIVED"
            else:
                verdict = f"UNKNOWN(rc={r.returncode})"
            res.append(f"{t}: {verdict}")
    finally:
        subprocess.run(["git", "checkout", "--", path], cwd=WT, check=True)
    line = f"{name}: " + "; ".join(res)
    print(line, flush=True)
    summary.append(line)
st = subprocess.run(["git", "status", "--porcelain"], cwd=WT, capture_output=True, text=True).stdout
print("STATUS-CLEAN" if not st.strip() else "STATUS-DIRTY\n" + st, flush=True)
print("MUTANTS-DONE", flush=True)
