#!/usr/bin/env python3
# zz mutant runner (review of PR #70). One mutant at a time (exact-string edits);
# runs candidate killer tests in order (stops at first kill); restores files.
import subprocess, sys, os
WT = "/Volumes/AgentWork/slip-helper/slip/.worktrees/review-172s2fu4"
LOG = "/Volumes/AgentWork/slip-helper/.build/review-172/s2fu4/mut"
os.makedirs(LOG, exist_ok=True)
EX = "crates/slip_reduce/src/existing.rs"
RT = "crates/slip_digest/tests/rules.rs"
T_RED = ["-p", "slip_reduce", "--test", "existing"]
T_ENUM = ["-p", "slip_cli", "--test", "enumerate"]
T_DECL = ["-p", "slip_cli", "--test", "declare"]
T_R9 = ["-p", "slip_digest", "--test", "rules", "wp172_item9"]
T_RULES = ["-p", "slip_digest", "--test", "rules"]
M = [
 ("R1", [(RT, "        self.post_keys.contains(&key) && !self.post_moved_from.contains(&key)", "        self.post_keys.contains(&key)")], [T_R9]),
 ("M-SF1-extra-local", [(RT, '"-extra-local" => {', '"zz-extra-local" => {')], [T_R9]),
 ("M-SF1-whole", [(RT, '"-whole" => {', '"zz-whole" => {')], [T_R9]),
 ("M-SF1-Q2b-unpaired", [(RT, "                    if !diffs\n                        .iter()\n                        .any(|o| kind(o) == \"-local\"", "                    if false && !diffs\n                        .iter()\n                        .any(|o| kind(o) == \"-local\"")], [T_R9]),
 ("M-SF1-local-wide-key", [(RT, 'if kind(d) == "-local" && !sp.local_cand_files.contains_key(&(n, d.key)) {', 'if false && kind(d) == "-local" && !sp.local_cand_files.contains_key(&(n, d.key)) {')], [T_R9]),
 ("M-SF1-extra-local-file", [(RT, "if !d.text.rsplit_once(\" @ \").is_some_and(|(_, f)| files.contains(f.as_bytes()))", "if false && !d.text.rsplit_once(\" @ \").is_some_and(|(_, f)| files.contains(f.as_bytes()))")], [T_R9]),
 ("M-SF1-extra-local-space", [(RT, "&& o.space == Some(n))", ")")], [T_R9]),
 ("M-SF1-whole-stays", [(RT, "if !cands.iter().all(|&(_, c)| sp.member_stays(c)) {", "if false && !cands.iter().all(|&(_, c)| sp.member_stays(c)) {")], [T_R9]),
 ("M-SF1-whole-anon", [(RT, "&& k.name != Name::Anonymous)", ")")], [T_R9]),
 # reviewer's
 ("R5-whole-subtree-scope-off", [(RT, "if !cands.iter().all(|&(sid, _)| sp.produced_scope(sid) == Some(true)) {", "if false && !cands.iter().all(|&(sid, _)| sp.produced_scope(sid) == Some(true)) {")], [T_R9]),
 ("R6-whole-empty-off", [(RT, "if cands.is_empty() {", "if false && cands.is_empty() {")], [T_R9]),
 ("R7-n2-count-all-wide", [(EX, "        for e in &sp.wide {\n            if self.produced.contains(&e.key) {\n", "        for e in &sp.wide {\n            if overridden { out.produced_members_hit.entry(sid).or_default().insert(e.key); }\n            if self.produced.contains(&e.key) {\n")], [T_RED, T_ENUM]),
 ("R8-members-overrides-children", [(EX, "} else if scope_produced && !members_set.contains(&sid) {", "} else if scope_produced && !members_set.contains(&sid) && !matches!(info.key.parent, Parent::Unit(p) if members_set.contains(&p)) {")], [T_RED, T_ENUM, T_DECL]),
]
only = sys.argv[1:]
def sh(cmd, log):
    full = f"cd {WT} && source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1 && export SLIP_TEST_ROOT=/build/slip-helper/zz-review172s2fu4/troot && timeout 2400 cargo test {' '.join(cmd)} > {log} 2>&1"
    return subprocess.run(["bash", "-c", full]).returncode
rt_path = os.path.join(WT, RT)
rt_saved = open(rt_path).read()
MODLINE = '\n#[path = "zz_172s2fu4/probes.rs"]\nmod zz_172s2fu4_probes;\n'
assert rt_saved.count(MODLINE) == 1
rt_clean = rt_saved.replace(MODLINE, "")
for mid, edits, tests in M:
    if only and mid not in only:
        continue
    open(rt_path, "w").write(rt_clean)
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
    files = sorted({f for f, _, _ in edits} - {RT})
    if files:
        subprocess.run(["git", "-C", WT, "checkout", "--"] + files)
    open(rt_path, "w").write(rt_saved)
    if ok:
        print(f"{mid}: {killed or 'SURVIVED'}", flush=True)
st = subprocess.run(["git", "-C", WT, "status", "--short"], capture_output=True, text=True).stdout
print("status after:", st.strip() or "clean", flush=True)
