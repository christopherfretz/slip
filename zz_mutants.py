#!/usr/bin/env python3
# zz mutant runner (review of WP-172 S2 follow-ups round 2). One mutant at a time (one or more
# exact-string edits); runs candidate killer tests in order; reverts with `git checkout -- <files>`.
import subprocess, sys, os
WT = "/Volumes/AgentWork/slip-helper/slip/.worktrees/review-172s2fu2"
LOG = "/Volumes/AgentWork/slip-helper/.build/review-172/s2fu2/mut"
EX = "crates/slip_reduce/src/existing.rs"
DC = "crates/slip_cli/src/declare.rs"
RT = "crates/slip_digest/tests/rules.rs"
FX = "crates/slip_digest/tests/rules/existing/chained-existing-left/"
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
F3D = "            if unlisted_parent_set.contains(&sid) && (given_set.contains(&sid) || parent_covered) {"
M = [
 ("M-R2-1", [(RT, "    match item9_table_code(rel) {\n        Some(want) if want == code => {}", "    match Some(code) {\n        Some(want) if want == code => {}")], [T_R9]),
 ("M-R2-2", [(RT, '        "produced-space-member-stays" => all(', '        "produced-space-member-stays" => Ok(()),\n        "zz-unused" => all(')], [T_R9]),
 ("M-R2-3", [(EX, "            } else if scope_produced && !members_set.contains(&sid) {", "            } else if scope_produced {")], [T_RED, T_ENUM]),
 ("M-R2-4", [(EX, "            } else if scope_produced && !members_set.contains(&sid) {", "            } else if scope_produced && !not_whole_set.contains(&sid) {")], [T_RED, T_ENUM]),
 ("M-R2-5", [(EX, "            in_produced_scope.insert(sid, scope_produced);", "            in_produced_scope.insert(sid, scope_produced && !members_set.contains(&sid));")], [T_RED, T_ENUM]),
 ("M-R2-6", [(EX, "                produced_members.insert(sid);", "                let _ = &mut produced_members;")], [T_RED, T_ENUM]),
 ("M-R2-7", [(EX, "            self.produced_members_hit.entry(sid).or_default().extend(set);", "            let _ = (sid, set);")], [T_RED, T_ENUM]),
 ("M-R2-8", [(DC, "        for line in erun.produced_members_lines() {", "        for line in erun.produced_members_lines().into_iter().take(0) {")], [T_ENUM, T_DECL]),
 ("M-R2-9", [(EX, F3D, F3D.replace("if unlisted", "if false && unlisted"))], [T_RED, T_ENUM, T_DECL]),
 ("O1", [(EX, SP_OLD, SP_OLD.replace("                parent_produced_scope\n", "                { let _ = parent_produced_scope; false }\n"))], [T_RED, T_ENUM, T_RULES]),
 ("O2", [(EX, SP_OLD, SP_OLD.replace("matched[&sid]", "moved[&sid]"))], [T_RED, T_ENUM, T_RULES]),
 ("N-chained-expand", [(EX, SP_OLD, SP_OLD.replace("            } else if matched[&sid] {\n                false\n", ""))], [T_RED, T_ENUM, T_RULES]),
 ("R-M2", [(EX, "let scope_unlisted = parent_unlisted_scope || unlisted_set.contains(&sid);", "let _ = parent_unlisted_scope; let scope_unlisted = unlisted_set.contains(&sid) || matches!(info.key.parent, Parent::Unit(p) if unlisted_set.contains(&p));")], [T_RED, T_ENUM, T_R9]),
 # reviewer's, Q1
 ("Q1a-overridden-lists-produced-key", [(EX, "        for e in &sp.wide {\n            if self.produced.contains(&e.key) {", "        for e in &sp.wide {\n            if !overridden && self.produced.contains(&e.key) {")], [T_RED, T_ENUM]),
 ("Q1b-decide-f3-depth1", [(EX, F3D, F3D.replace("|| parent_covered)", "|| matches!(parent_state, Some(State::Whole)))"))], [T_RED, T_ENUM, T_DECL]),
 ("Q1c-reset-before-produced", [(EX, SP_OLD, """            let scope_produced = if matched[&sid] {
                false
            } else if produced.contains(&sid) {
                true
            } else {
                parent_produced_scope
            };""")], [T_RED, T_ENUM, T_RULES]),
 ("Q1d-local-count-by-key", [(EX, "                    .insert(local_entry_hash(&e.key, file));", "                    .insert(e.key);")], [T_RED, T_ENUM]),
 ("Q1e-override-on-moved-only", [(EX, "            if scope_produced && members_set.contains(&sid) {\n                produced_members.insert(sid);", "            if scope_produced && members_set.contains(&sid) && moved[&sid] {\n                produced_members.insert(sid);")], [T_RED, T_ENUM]),
 # Q2
 ("Q2a-test-oracle-no-reset", [(RT, "        if matched {\n            return Some(false);\n        }\n", "        let _ = matched;\n")], [T_R9]),
 ("Q2b-psms-any-kind", [(RT, '                if !matches!(kind(d).as_str(), "-wide" | "-local") {', '                if false && !matches!(kind(d).as_str(), "-wide" | "-local") {')], [T_R9]),
 ("Q2c-unmoved-accepts-moved", [(RT, '            Some(false) => Ok(()),\n            Some(true) => Err("is in a space n with m(n) != n".to_owned()),', '            Some(_) => Ok(()),')], [T_R9]),
 ("Q2d-fixture-lists-moving-z", [(FX + "existing.txt", "acme::y()", "acme::z()"), (FX + "enumerate.txt", "-wide acme::y()", "-wide acme::z()")], [T_R9, T_RULES]),
 ("Q2e-fixture-psms-to-dummy", [(FX + "enumerate.txt", "differs: produced-space-member-stays", "differs: dummy-entry"), (RT, '    ("chained-existing-left", "produced-space-member-stays"),', '    ("chained-existing-left", "dummy-entry"),')], [T_R9]),
]
only = sys.argv[1:]
def sh(cmd, log):
    full = f"cd {WT} && source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1 && export SLIP_TEST_ROOT=/build/slip-helper/zz-review172s2fu2/troot && timeout 2400 cargo test {' '.join(cmd)} > {log} 2>&1"
    return subprocess.run(["bash", "-c", full]).returncode
for mid, edits, tests in M:
    if only and mid not in only:
        continue
    files = sorted({f for f, _, _ in edits})
    ok = True
    for f, old, new in edits:
        p = os.path.join(WT, f)
        src = open(p).read()
        if src.count(old) != 1:
            print(f"{mid}: PATTERN COUNT {src.count(old)} in {f} -- skipped", flush=True); ok = False; break
        open(p, "w").write(src.replace(old, new))
    killed = None
    if ok:
        for i, t in enumerate(tests):
            log = os.path.join(LOG, f"{mid}.{i}.log")
            rc = sh(t, log)
            txt = open(log).read()
            if "error[E" in txt or "could not compile" in txt:
                killed = f"COMPILE ERROR ({' '.join(t)})"; break
            if rc != 0:
                fails = [l for l in txt.splitlines() if l.startswith("test ") and l.endswith("FAILED")]
                killed = f"KILLED by {' '.join(t)}: " + "; ".join(x[5:-8] for x in fails[:6]); break
    subprocess.run(["git", "-C", WT, "checkout", "--"] + files)
    if ok:
        print(f"{mid}: {killed or 'SURVIVED'}", flush=True)
st = subprocess.run(["git", "-C", WT, "status", "--short"], capture_output=True, text=True).stdout
print("status after:", st.strip() or "clean", flush=True)
