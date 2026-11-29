#!/usr/bin/env python3
# zz mutant runner (review of WP-172 Stage 2 follow-ups). One exact-string mutant at a time;
# runs candidate killer tests in order; reverts with `git checkout -- <file>`.
import subprocess, sys, os
WT = "/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-172s2"
LOG = "/Volumes/AgentWork/slip-helper/.build/review-172/s2fu/mut"
os.makedirs(LOG, exist_ok=True)
EX = "crates/slip_reduce/src/existing.rs"
DC = "crates/slip_cli/src/declare.rs"
RT = "crates/slip_digest/tests/rules.rs"
T_RED = ["-p", "slip_reduce", "--test", "existing"]
T_ENUM = ["-p", "slip_cli", "--test", "enumerate"]
T_DECL = ["-p", "slip_cli", "--test", "declare"]
T_R9 = ["-p", "slip_digest", "--test", "rules", "wp172_item9"]
T_RULES = ["-p", "slip_digest", "--test", "rules"]
SP_OLD = """            let scope_produced = if produced.contains(&sid) {
                true
            } else if matched[&sid] {
                false
            } else {
                parent_produced_scope
            };"""
M = [
 # neon's 7
 ("N-reason", RT, "    if !ITEM9_ALLOWED_DIFFERS_CODES.contains(&code) {", "    if false && !ITEM9_ALLOWED_DIFFERS_CODES.contains(&code) {", [T_R9]),
 ("N-chained-space", EX, SP_OLD, "            let _ = (&produced, parent_produced_scope);\n            let scope_produced = false;", [T_RED, T_ENUM, T_RULES]),
 ("N-chained-expand", EX, SP_OLD, """            let scope_produced = if produced.contains(&sid) {
                true
            } else {
                parent_produced_scope
            };""", [T_RED, T_ENUM, T_RULES]),
 ("N-amend-whole-cli", DC, "    finish_amendments(&existing, &pre, &unlisted_entries, &members_entries, &mut first_err);", "    let _ = (&unlisted_entries, &members_entries); let _ = finish_amendments;", [T_DECL, T_ENUM]),
 ("N-amend-whole-reduce", EX, "            if unlisted_set.contains(&sid) && (given_set.contains(&sid) || parent_covered) {", "            if false && unlisted_set.contains(&sid) && (given_set.contains(&sid) || parent_covered) {", [T_RED, T_ENUM, T_DECL]),
 ("N-amend-member", DC, "                if pre.keys.get(&pid).is_some_and(|pk| pk.kind != KeyKind::Namespace) {\n                    return Err(error(\n                        n,\n                        ErrorKind::Refused,\n                        format!(\n                            \"`{}` is not a direct member of a namespace (it follows its enclosing entity's key): `unlisted`", "                if false && pre.keys.get(&pid).is_some_and(|pk| pk.kind != KeyKind::Namespace) {\n                    return Err(error(\n                        n,\n                        ErrorKind::Refused,\n                        format!(\n                            \"`{}` is not a direct member of a namespace (it follows its enclosing entity's key): `unlisted`", [T_DECL, T_ENUM]),
 ("R-M2", EX, "let scope_unlisted = parent_unlisted_scope || unlisted_set.contains(&sid);", "let _ = parent_unlisted_scope; let scope_unlisted = unlisted_set.contains(&sid) || matches!(info.key.parent, Parent::Unit(p) if unlisted_set.contains(&p));", [T_RED, T_ENUM, T_R9]),
 # mine
 ("O1-produced-not-inherited", EX, SP_OLD, """            let scope_produced = if produced.contains(&sid) {
                true
            } else if matched[&sid] {
                false
            } else {
                let _ = parent_produced_scope; false
            };""", [T_RED, T_ENUM, T_RULES]),
 ("O2-reset-by-moved", EX, SP_OLD, """            let scope_produced = if produced.contains(&sid) {
                true
            } else if moved[&sid] {
                false
            } else {
                parent_produced_scope
            };""", [T_RED, T_ENUM, T_RULES]),
 ("O3-cli-f3f4-depth1", DC, "    for _ in 0..4096 {", "    for _ in 0..1 {", [T_DECL, T_ENUM]),
 ("O4-decide-f4-depth1", EX, "            if unlisted_set.contains(&sid) && (given_set.contains(&sid) || parent_covered) {", "            if unlisted_set.contains(&sid) && (given_set.contains(&sid) || matches!(parent_state, Some(State::Whole))) {", [T_RED, T_ENUM, T_DECL]),
 ("O5-cli-direct-conflict", DC, "        if existing.keys.contains(id) || existing.local_keys.contains(id) {", "        if false && (existing.keys.contains(id) || existing.local_keys.contains(id)) {", [T_DECL, T_ENUM]),
 ("O6-cli-members-check", DC, "    for (n, text, id, k) in members_entries {", "    for (n, text, id, k) in members_entries.iter().take(0) {", [T_DECL, T_ENUM]),
]
only = sys.argv[1:]
def sh(cmd, log):
    full = f"cd {WT} && source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1 && export SLIP_TEST_ROOT=/build/slip-helper/zz-172s2fu/troot && timeout 1800 cargo test {' '.join(cmd)} > {log} 2>&1"
    return subprocess.run(["bash", "-c", full]).returncode
for m in M:
    mid, f, old, new, tests = m
    if only and mid not in only:
        continue
    p = os.path.join(WT, f)
    src = open(p).read()
    if src.count(old) != 1:
        print(f"{mid}: PATTERN COUNT {src.count(old)} -- skipped", flush=True); continue
    open(p, "w").write(src.replace(old, new))
    killed = None
    for i, t in enumerate(tests):
        log = os.path.join(LOG, f"{mid}.{i}.log")
        rc = sh(t, log)
        txt = open(log).read()
        if "error[E" in txt or "could not compile" in txt:
            killed = f"COMPILE ERROR ({' '.join(t)})"; break
        if rc != 0:
            fails = [l for l in txt.splitlines() if l.startswith("test ") and l.endswith("FAILED")]
            killed = f"KILLED by {' '.join(t)}: " + "; ".join(x[5:-8] for x in fails[:6]); break
    subprocess.run(["git", "-C", WT, "checkout", "--", f])
    print(f"{mid}: {killed or 'SURVIVED'}", flush=True)
st = subprocess.run(["git", "-C", WT, "status", "--short"], capture_output=True, text=True).stdout
print("STATUS:", st.strip() or "clean", flush=True)
