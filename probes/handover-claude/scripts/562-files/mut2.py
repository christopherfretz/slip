import subprocess,sys,re
W="$BUILD/wt/562"; M=W+"/xtask/src/corpus/migrate.rs"; T=W+"/xtask/src/corpus/targets.rs"; P=W+"/xtask/src/corpus/migrate_plot.rs"
retain='''let judged: BTreeSet<_> = judged_units.iter().map(|u| u.observer.as_str()).collect();
            verify_verdicts.retain(|id, verdict| judged.contains(id.as_str()) || verdict.is_residue());
'''
T2=W+"/xtask/src/corpus/target_tests.rs"
MU=[
("rejected-ignored",T2,'["verify_rejected", "indeterminate"].iter()','["indeterminate"].iter()'),
("indeterminate-ignored",T2,'["verify_rejected", "indeterminate"].iter()','["verify_rejected"].iter()'),
("ownership-counts",T2,'["verify_rejected", "indeterminate"].iter()','["verify_rejected", "indeterminate", "unchanged_ownership"].iter()'),
("met-ignores",T2,"        && tests_clean\n        && no_verify_failure\n","        && tests_clean\n        && (no_verify_failure || true)\n"),
("slice-met",T2,"            verify_ok,\n            judge_wall","            true,\n            judge_wall"),
("slice-exit",T2,"migrated.passed && verify_ok &&","migrated.passed &&"),
("tests-met",T2,"        no_verify_failure(&a.migrated.point),\n","        true,\n"),
("tests-exit",T2,"Ok(migrated.passed && passed && no_verify_failure(&migrated.point))","Ok(migrated.passed && passed)"),
("no-tests-exit",T,"Ok(migrated.passed && target_tests::no_verify_failure(&migrated.point))","Ok(migrated.passed)"),
("unedited-rejected",M,"        return (UnitOutcome::VerifyRejected, Some(cause.clone()));\n","        return (UnitOutcome::Unchanged, Some(cause.clone()));\n"),
("unedited-refusal-first",M,"    if let Some(VerifyVerdict::Rejected { cause }) = verify {\n        return (UnitOutcome::VerifyRejected","    if let (true, Some(VerifyVerdict::Rejected { cause })) = (ev.refusal_reasons.is_empty(), verify) {\n        return (UnitOutcome::VerifyRejected"),
("added-totals",T,'"unverified", "unchanged_ownership", "unchanged_not_checked"];','"unverified", "x", "y"];'),
]
if __name__=="__main__":
  only=sys.argv[1:]
  for m in MU:
    if only and m[0] not in only: continue
    name,f,a,b=m[:4]; which=m[4] if len(m)>4 else None
    src=open(f).read(); n=src.count(a)
    if which: 
        i=-1
        for _ in range(which): i=src.index(a,i+1)
        new=src[:i]+b+src[i+len(a):]
    else:
        if n!=1: print(name,"PATTERN",n,flush=True); continue
        new=src.replace(a,b)
    if len(m)>5:
        assert new.count(m[5][0])==1; new=new.replace(*m[5])
    open(f,"w").write(new)
    try:
        def run(args):
            return subprocess.run("env -u KILN_LLVM_DIR bash $BUILD/heavy.sh cargo test -p xtask --no-fail-fast "+args,shell=True,cwd=W,capture_output=True,text=True)
        r=run("--test corpus_migrate -- unedited::"); o=r.stdout+r.stderr
        if "error[" in o or "could not compile" in o: res="NOCOMPILE "+re.findall(r"error.*",o)[0]
        elif r.returncode: res="killed "+",".join(re.findall(r"test (\S+) \.\.\. FAILED",o))
        else:
            r=run("--lib --test corpus_migrate --test corpus_stop"); o=r.stdout+r.stderr
            res=("killed-by-full " if r.returncode else "SURVIVED ")+",".join(re.findall(r"test (\S+) \.\.\. FAILED",o))
    finally: open(f,"w").write(src)
    print(name,res,flush=True)
  print("DONE",flush=True)
