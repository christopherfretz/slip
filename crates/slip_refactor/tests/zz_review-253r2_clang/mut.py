import hashlib, subprocess, sys, pathlib
WT = pathlib.Path("/Volumes/AgentWork/slip-helper/slip/.worktrees/review-253r2")
R = WT / "crates/slip_refactor/src/relocate/requalify/rows.rs"
LOG = pathlib.Path("/Volumes/AgentWork/slip-helper/.build/review-253/r2/mut")
CB_OLD = "                    .map(|rt| (rt.found, ast.qual_steps(rt).to_vec()))\n"
MUT = {
  "M2a": (CB_OLD, "                    .map(|rt| (rt.found, if ast.qual_steps(rt).iter().any(|&s| matches!(s, QualStep::Udir(d) if is_unnamed_namespace_directive(ast, d))) { Vec::new() } else { ast.qual_steps(rt).to_vec() }))\n"),
  "M4c": ("        Ok(Walk::Unseen(cause)) => Err(cause),", "        Ok(Walk::Unseen(_)) => Err(Cause::AliasDead),"),
  "N1": ("                } else if !path.starts_with(&self.rule.from) {\n                    route.push(Event::Enter(Side::Out));\n                }",
         "                } else if !path.starts_with(&self.rule.from) {\n                }"),
  "P1": ("        if placement_agrees(side, under) {\n            Event::Need(side)",
         "        if true || placement_agrees(side, under) {\n            Event::Need(side)"),
  # mine: an anchor reads every route, not only the selected ones
  "R2": ("            let read = if selected.is_empty() { set.iter().collect() } else { selected };",
         "            let _ = selected;\n            let read: Vec<&Route> = set.iter().collect();"),
  # mine: Shift also for a directive at M whose nominee is outside the root
  "R4": ("                    if unqualified && side == Side::M && t == Side::S {",
         "                    if unqualified && side == Side::M && t != Side::M {"),
   "FIXE": ("        if !cx.ns_cache.path_with_anon(ast, target).starts_with(&self.rule.from) {\n            return Ok(Side::Out);\n        }\n        self.denotes(d, cx)",
            "        self.denotes(d, cx)"),
}
def sha(): return hashlib.sha256(R.read_bytes()).hexdigest()
names = sys.argv[1:]
orig = R.read_text()
before = sha()
out = open(LOG / "results.txt", "a")
out.write(f"before rows.rs {before}\n")
for n in names:
    old, new = MUT[n]
    assert orig.count(old) == 1, n
    R.write_text(orig.replace(old, new))
    msha = sha()
    cmd = ("cd %s && source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1 && "
           "SLIP_TEST_ROOT=/build/slip-helper/zz-review-253r2 cargo test -p slip_refactor --lib --test relocate_requalify --test zz_review-253r2 --no-fail-fast 2>&1" % WT)
    p = subprocess.run(["bash", "-c", cmd], capture_output=True, text=True)
    (LOG / f"{n}.log").write_text(p.stdout)
    failed = [l.split()[1] for l in p.stdout.splitlines() if l.startswith("test ") and l.endswith("FAILED")]
    errs = "error[" in p.stdout or "could not compile" in p.stdout
    out.write(f"{n}: mutant {msha} compile_error={errs} failed={failed}\n"); out.flush()
    R.write_text(orig)
after = sha()
out.write(f"after rows.rs {after} {'SHA OK' if after == before else 'SHA MISMATCH'}\n")
