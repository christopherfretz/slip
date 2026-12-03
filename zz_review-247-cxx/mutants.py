# WP-247 mutants: apply one to the worktree, run the named tests, restore. Usage: mutants.py [names...]
import subprocess, sys, shutil
WT = "/Volumes/AgentWork/slip-helper/slip/.worktrees/review-247"
MW = WT + "/crates/slip_digest/src/macro_walk.rs"
INC = WT + "/crates/slip_kiln/src/inclusions.rs"
RO = "ro"
LET = "        let at_nonro = inc.at.is_some_and(|f| (classes.file_nonro)(f));\n        let ro = inc.ctx == PpCtx::Unknown || ro_ctx(classes, inc.ctx, at_nonro);\n"
M = {
 "RoGate": (MW, [("        if let PpIncOutcome::SkippedGuard(g) = inc.outcome\n", LET + "        if !ro {\n            continue;\n        }\n        if let PpIncOutcome::SkippedGuard(g) = inc.outcome\n")]),
 "RoGateOnce": (MW, [("        if let PpIncOutcome::SkippedGuard(g) = inc.outcome\n", LET + "        if let PpIncOutcome::SkippedGuard(g) = inc.outcome\n"), ("        if inc.outcome == PpIncOutcome::SkippedOnce\n", "        if inc.outcome == PpIncOutcome::SkippedOnce\n            && ro\n")]),
 "RoGateGuard": (MW, [("        if let PpIncOutcome::SkippedGuard(g) = inc.outcome\n", LET + "        if let PpIncOutcome::SkippedGuard(g) = inc.outcome\n            && ro\n")]),
 "NoOnceMark": (MW, [("                if here\n                    && let Some(f) = ev.file\n                    && !file_nonro\n                {\n                    entered_infl.insert(f);", "                if false\n                    && let Some(f) = ev.file\n                    && !file_nonro\n                {\n                    entered_infl.insert(f);")]),
 "OnceMarkAlways": (MW, [("                if here\n                    && let Some(f) = ev.file\n                    && !file_nonro\n                {\n                    entered_infl.insert(f);", "                if let Some(f) = ev.file\n                    && !file_nonro\n                {\n                    entered_infl.insert(f);")]),
 "OnceOrdered": (INC, [("matches!(i, Item::Stack(_) | Item::Undef(_) | Item::Once)", "matches!(i, Item::Stack(_) | Item::Undef(_))")]),
 # review-247's own mutants
 "G3Ungated": (MW, [("            if inc.ctx == PpCtx::Unknown || ro_ctx(classes, inc.ctx, at_nonro) {\n                computed = Some(i as u32);", "            if true {\n                computed = Some(i as u32);")]),
 "GuardOwnedTarget": (MW, [("            && guard.is_none()\n            && !inc.file.is_some_and(|f| (classes.file_nonro)(f))\n", "            && guard.is_none()\n")]),
}
def run(name):
    path, edits = M[name]
    orig = open(path).read()
    s = orig
    for o, n in edits:
        assert s.count(o) == 1, (name, o[:60], s.count(o))
        s = s.replace(o, n)
    open(path, "w").write(s)
    try:
        if path == INC:
            cmd = "cargo test -p slip_kiln --lib -- fr4_tests"
        else:
            cmd = "cargo test -p slip_digest --test rules"
        full = f"cd {WT} && source /Volumes/AgentWork/slip-helper/scripts/env.sh && SLIP_TEST_ROOT=/build/slip-helper/zz-review-247 {cmd} 2>&1"
        out = subprocess.run(["bash", "-c", full], capture_output=True, text=True).stdout
        failed = [l.split()[1] for l in out.splitlines() if l.startswith("test ") and l.endswith("FAILED")]
        res = [l for l in out.splitlines() if l.startswith("test result")]
        print(f"{name}: FAILED {failed} | {res}", flush=True)
        if "error[" in out or "error:" in out and not failed:
            print("\n".join(l for l in out.splitlines() if "error" in l)[:2000])
    finally:
        open(path, "w").write(orig)
for n in (sys.argv[1:] or M):
    run(n)
