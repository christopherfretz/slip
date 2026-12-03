# WP-247 mutants: apply one to the worktree, run the named tests, restore. Usage: mutants.py [names...]
import subprocess, sys, shutil
WT = "/Volumes/AgentWork/slip-helper/slip/.worktrees/review-247c"
MW = WT + "/crates/slip_digest/src/macro_walk.rs"
INC = WT + "/crates/slip_kiln/src/inclusions.rs"
OW = WT + "/crates/slip_digest/src/owned.rs"
RO = "ro"
LET = "        let at_nonro = inc.at.is_some_and(|f| (classes.file_nonro)(f));\n        let ro = inc.ctx == PpCtx::Unknown || ro_ctx(classes, inc.ctx, at_nonro);\n"
M = {
 "RoGate": (MW, [("        if let PpIncOutcome::SkippedGuard(g) = inc.outcome\n", LET + "        if !ro {\n            continue;\n        }\n        if let PpIncOutcome::SkippedGuard(g) = inc.outcome\n")]),
 "RoGateOnce": (MW, [("        if let PpIncOutcome::SkippedGuard(g) = inc.outcome\n", LET + "        if let PpIncOutcome::SkippedGuard(g) = inc.outcome\n"), ("        if inc.outcome == PpIncOutcome::SkippedOnce\n", "        if inc.outcome == PpIncOutcome::SkippedOnce\n            && ro\n")]),
 "RoGateGuard": (MW, [("        if let PpIncOutcome::SkippedGuard(g) = inc.outcome\n", LET + "        if let PpIncOutcome::SkippedGuard(g) = inc.outcome\n            && ro\n")]),
 "NoOnceMark": (MW, [("                if here\n                    && let Some(f) = ev.file\n                    && !file_nonro\n                {\n                    entered_infl.insert(f);", "                if false\n                    && let Some(f) = ev.file\n                    && !file_nonro\n                {\n                    entered_infl.insert(f);")]),
 "OnceMarkAlways": (MW, [("                if here\n                    && let Some(f) = ev.file\n                    && !file_nonro\n                {\n                    entered_infl.insert(f);", "                if let Some(f) = ev.file\n                    && !file_nonro\n                {\n                    entered_infl.insert(f);")]),
 "IgnoreCmdlineProv": (INC, [("cmdline: inc.provenance.contains(Provenance::CMDLINE),", "cmdline: false && inc.provenance.contains(Provenance::CMDLINE),")]),
 "CountOwnedSkips": (OW, [("                && x.file.is_some_and(|f| self.file_class(f) == Class::ReadOnly)\n", "")]),
 "CountOpener": (OW, [("                && refused != Some(row.hash)\n", "")]),
 "OnceOrdered": (INC, [("matches!(i, Item::Stack(_) | Item::Undef(_) | Item::Once)", "matches!(i, Item::Stack(_) | Item::Undef(_))")]),
}
M["IgnoreCmdlineProvCli"] = M["IgnoreCmdlineProv"]
M["CountOnlyRoCtx"] = (OW, [("                && x.file.is_some_and(|f| self.file_class(f) == Class::ReadOnly)\n", "                && x.file.is_some_and(|f| self.file_class(f) == Class::ReadOnly)\n                && x.at.is_some_and(|f| self.file_class(f) == Class::ReadOnly)\n")])
M["CountAnyProv"] = (INC, [("cmdline: inc.provenance.contains(Provenance::CMDLINE),", "cmdline: !inc.provenance.is_empty(),")])
M["CountOnlyOnce"] = (OW, [("                && x.outcome.is_skip()\n", "                && x.outcome == slip_kiln::inclusions::PpIncOutcome::SkippedOnce\n")])
M["NoFoldVerify"] = ("/Volumes/AgentWork/slip-helper/slip/.worktrees/review-247c/crates/slip_verify/src/run.rs", [("            self.cmdline_once_guard_skips = self.cmdline_once_guard_skips.saturating_add(n);\n", "")])
M["NoFoldVerifyCli"] = M["NoFoldVerify"]
M["CountOnlyRoCtxZz"] = M["CountOnlyRoCtx"]
def run(name):
    path, edits = M[name]
    orig = open(path).read()
    s = orig
    for o, n in edits:
        assert s.count(o) == 1, (name, o[:60], s.count(o))
        s = s.replace(o, n)
    import hashlib
    h0 = hashlib.sha256(orig.encode()).hexdigest()
    open(path, "w").write(s)
    print(f"{name}: {path.split('/')[-1]} sha256 before {h0[:16]} mutated {hashlib.sha256(s.encode()).hexdigest()[:16]}", flush=True)
    try:
        if name.endswith("Cli"):
            cmd = "cargo test -p slip_cli --test ownership_observers"
        elif name == "CountOnlyRoCtxZz":
            cmd = "cargo test -p slip_digest --test zz_review-247c -- zz_review247c_owned_ctx_counted"
        elif name == "NoFoldVerify":
            cmd = "cargo test -p slip_verify --lib"
        elif path == INC and name not in ("IgnoreCmdlineProv", "CountAnyProv"):
            cmd = "cargo test -p slip_kiln --lib -- fr4_tests"
        else:
            cmd = "cargo test -p slip_digest --test rules"
        full = f"cd {WT} && source /Volumes/AgentWork/slip-helper/scripts/env.sh && SLIP_TEST_ROOT=/build/slip-helper/zz-review-247c {cmd} 2>&1"
        out = subprocess.run(["bash", "-c", full], capture_output=True, text=True).stdout
        failed = [l.split()[1] for l in out.splitlines() if l.startswith("test ") and l.endswith("FAILED")]
        res = [l for l in out.splitlines() if l.startswith("test result")]
        print(f"{name}: FAILED {failed} | {res}", flush=True)
        if "error[" in out or "error:" in out and not failed:
            print("\n".join(l for l in out.splitlines() if "error" in l)[:2000])
    finally:
        open(path, "w").write(orig)
        print(f"{name}: restored sha256 {hashlib.sha256(open(path).read().encode()).hexdigest()[:16]} (== before: {hashlib.sha256(open(path).read().encode()).hexdigest() == h0})", flush=True)
for n in (sys.argv[1:] or M):
    run(n)
