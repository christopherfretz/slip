#!/usr/bin/env python3
# zz mutant runner (review of WP-172 Stage 2, Q7). Applies one exact-string mutant at a time,
# runs candidate killer tests in order, reverts with `git checkout -- <file>`.
import subprocess, sys, os
WT = "/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-172s2"
LOG = "/Volumes/AgentWork/slip-helper/.build/review-172/s2/mut"
os.makedirs(LOG, exist_ok=True)
EX = "crates/slip_reduce/src/existing.rs"
EN = "crates/slip_cli/src/enumerate.rs"
OL = "crates/slip_digest/src/owned_lists.rs"
WK = "crates/slip_cli/src/worker.rs"
VC = "crates/slip_cli/src/verify_cmd.rs"
DC = "crates/slip_cli/src/declare.rs"
T_RED = ["-p", "slip_reduce", "--test", "existing"]
T_ENUM = ["-p", "slip_cli", "--test", "enumerate"]
T_OL = ["-p", "slip_digest", "--lib", "owned_lists"]
T_WK = ["-p", "slip_cli", "--lib", "wp172"]
T_R9 = ["-p", "slip_digest", "--test", "rules", "wp172_item9"]
M = [
 ("S2-M1", EX, "let probe = Key { parent: mapped_parent, ..info.key.clone() };", "let _ = mapped_parent; let probe = info.key.clone();", [T_RED, T_ENUM, T_R9]),
 ("S2-M2", EX, "let parent_covered = matches!(parent_state, Some(State::Whole | State::Covered));", "let parent_covered = matches!(parent_state, Some(State::Whole));", [T_RED, T_ENUM, T_R9]),
 ("S2-M3", EX, "let w2 = !matched[&sid];", "let w2 = true;", [T_RED, T_ENUM, T_R9]),
 ("S2-M4", EX, "let w3 = !self.spaces.contains_key(&m_id[&sid]);", "let w3 = true;", [T_RED, T_ENUM, T_R9]),
 ("S2-M5", EX, "let w4 = !subtree_w4_hit[&sid];", "let w4 = true;", [T_RED, T_ENUM, T_R9]),
 ("S2-M6", EX, "                State::Whole | State::Covered => {\n                    let w = self.whole_ancestor[&sid];", "                State::Whole => {\n                    let w = self.whole_ancestor[&sid];", [T_RED, T_ENUM, T_R9], ("                State::Members => {\n                    for e in &sp.wide {", "                State::Members | State::Covered => {\n                    for e in &sp.wide {")),
 ("S2-M7", EX, "        let produced: HashSet<Digest> = rules", "        let produced: HashSet<Digest> = HashSet::new();\n        let _produced: HashSet<Digest> = rules", [T_RED, T_ENUM, T_R9]),
 ("S2-M8", EX, "                    existing.opened |= sp.opened;\n                    if *id < existing.list_id {", "                    if *id < existing.list_id {", [T_RED, T_ENUM, T_R9]),
 ("S2-M9", EX, "let scope_unlisted = parent_unlisted_scope || unlisted_set.contains(&sid);", "let _ = parent_unlisted_scope; let scope_unlisted = unlisted_set.contains(&sid);", [T_RED, T_ENUM, T_R9]),
 ("S2-M10", EN, "    let Some(ol) = shard.owned_lists else {\n        return ShardRead::Err(", "    let Some(ol) = shard.owned_lists else {\n        return ShardRead::Ok(Vec::new());\n        #[allow(unreachable_code)]\n        return ShardRead::Err(", [T_ENUM]),
 ("S2-M11", EN, "        Ok(None) => {\n            return Err(format!(\n                \"owned list {list_id} (named by {}) is missing from the store\",", "        Ok(None) => {\n            return Ok(OwnedList { scheme: slip_model::digests::SCHEME, file: Vec::new(), spaces: Vec::new() });\n            #[allow(unreachable_code)]\n            return Err(format!(\n                \"owned list {list_id} (named by {}) is missing from the store\",", [T_ENUM]),
 ("S2-M12", EN, "    if ol.files != *files_id {", "    if false && ol.files != *files_id {", [T_ENUM]),
 ("S2-M13", DC, "            &run.store,\n            &run.plan,\n            &run.plan_id,", "            &run.store,\n            &slip_model::Plan { observers: run.observers.clone(), ..run.plan.clone() },\n            &run.plan_id,", [T_ENUM]),
 ("S2-M14", VC, "    if rec.map_run != *map_run_id {", "    if false && rec.map_run != *map_run_id {", [T_ENUM]),
 ("S2-M15a", EX, "        review.sort_by(ReviewLine::cmp_review);", "        review.reverse();", [T_RED, T_ENUM]),
 ("S2-M15b", EX, "        let existing: Vec<Digest> = existing.into_iter().collect();", "        let existing: Vec<Digest> = existing.into_iter().rev().collect();", [T_RED, T_ENUM]),
 ("S2-M16", OL, "    for (_, cause) in w.taints.drain(taints_before..) {\n        causes.push(cause);\n    }", "    w.taints.truncate(taints_before);", [T_OL]),
 ("S2-M17", EN, "    if incomplete || unkeyed > 0 || !causes.is_empty() {", "    if false && (incomplete || unkeyed > 0 || !causes.is_empty()) {", [T_ENUM]),
 ("S2-M18", WK, "    if unkeyed > 0 || !owned_causes.is_empty() {\n        let mut by_name", "    if false && (unkeyed > 0 || !owned_causes.is_empty()) {\n        let mut by_name", [T_WK, T_ENUM]),
 # The reviewer's own.
 ("R-M1 normal form keeps hand key seen under whole", EX, "            if merged.covered_given.contains(&k) {\n                continue;\n            }", "", [T_RED, T_ENUM, T_R9]),
 ("R-M2 unlisted climbs one level only", EX, "let scope_unlisted = parent_unlisted_scope || unlisted_set.contains(&sid);", "let _ = parent_unlisted_scope; let scope_unlisted = unlisted_set.contains(&sid) || matches!(info.key.parent, Parent::Unit(p) if unlisted_set.contains(&p));", [T_RED, T_ENUM, T_R9]),
 ("R-M3 undecodable staleness record ignored", VC, "    let rec = ExistingRecord::from_bytes(&bytes).map_err(|e| {", "    let Ok(_r) = ExistingRecord::from_bytes(&bytes) else { return Ok(()) };\n    let rec = ExistingRecord::from_bytes(&bytes).map_err(|e| {", [T_ENUM]),
 ("R-M4 abort delta not drained", OL, "    if w.aborts > aborts_before {", "    if false && w.aborts > aborts_before {", [T_OL]),
 ("R-M5 cycle delta not drained", OL, "    if w.owned_state.cycles > cycles_before {", "    if false && w.owned_state.cycles > cycles_before {", [T_OL]),
 ("R-M6 nested unlisted/members does not block whole parent", EX, "                    desc_amend |= descendant_amended[c]\n                        || members_set.contains(c)\n                        || unlisted_set.contains(c);", "                    desc_amend |= descendant_amended[c] || members_set.contains(c);", [T_RED, T_ENUM, T_R9]),
 ("R-M7 unlisted entity's parent not added to members", DC, "        effective_members.extend(&meta.unlisted_parents);", "        let _ = &meta.unlisted_parents;", [T_ENUM, T_R9]),
 ("R-M8 W4 checks n only, not m(n)", EX, "let mut w4_hit = rule_parents.contains(&sid) || rule_parents.contains(&m_id[&sid]);", "let mut w4_hit = rule_parents.contains(&sid);", [T_RED, T_ENUM, T_R9]),
]
only = sys.argv[1:]
def sh(cmd, log):
    full = f"cd {WT} && source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1 && export SLIP_TEST_ROOT=/build/slip-helper/zz-172s2 && timeout 1800 cargo test {' '.join(cmd)} > {log} 2>&1"
    return subprocess.run(["bash", "-c", full]).returncode
for m in M:
    mid, f, old, new, tests = m[:5]
    extra = m[5] if len(m) > 5 else None
    if only and mid.split()[0] not in only:
        continue
    p = os.path.join(WT, f)
    src = open(p).read()
    if src.count(old) != 1 or (extra and src.count(extra[0]) != 1):
        print(f"{mid}: PATTERN NOT UNIQUE ({src.count(old)})", flush=True); continue
    src = src.replace(old, new)
    if extra: src = src.replace(extra[0], extra[1])
    open(p, "w").write(src)
    verdict = "SURVIVED"
    try:
        for i, t in enumerate(tests):
            log = os.path.join(LOG, f"{mid.split()[0]}.{i}.log")
            rc = sh(t, log)
            txt = open(log).read()
            if "error[E" in txt or "could not compile" in txt:
                verdict = f"COMPILE ERROR ({' '.join(t)})"; break
            if rc != 0:
                failed = [l.split()[1] for l in txt.splitlines() if l.startswith("test ") and l.endswith("FAILED")]
                verdict = f"killed by {' '.join(t)}: {', '.join(failed) or 'rc='+str(rc)}"; break
    finally:
        subprocess.run(["git", "-C", WT, "checkout", "--", f])
    print(f"{mid}: {verdict}", flush=True)
print("MUTANTS DONE", flush=True)
