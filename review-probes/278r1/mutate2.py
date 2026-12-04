import sys,hashlib
MUTANTS={
 "M-JUDGE1":("xtask/src/corpus/rename.rs","    for &judge in judges {\n","    for &judge in judges.iter().take(1) {\n"),
 "M-JUDGE-LAST":("xtask/src/corpus/rename.rs","    for &judge in judges {\n","    for &judge in judges.iter().rev().take(1) {\n"),
 "M-JUDGE-SKIP1":("xtask/src/corpus/rename.rs","    for &judge in judges {\n","    for &judge in judges.iter().skip(1) {\n"),
 "M-JUDGE-EMPTY":("xtask/src/corpus/rename.rs","        if !judges.is_empty() {\n            verify_judge_identity(","        if false {\n            verify_judge_identity("),
 "M-QPATH":("xtask/src/ci.rs","    if let Some(path) = path_env {\n        cmd.env(\"PATH\", path);\n    }\n","    let _ = path_env;\n"),
 "M-QCWD":("xtask/src/ci.rs","    cmd.args([\"toolchain\", \"--json\"]).stdin(Stdio::null());\n","    cmd.args([\"toolchain\", \"--json\"]).stdin(Stdio::null()).current_dir(\"/\");\n"),
 "M-MIG1":("xtask/src/corpus/migrate.rs","    for compiler in compilers {\n","    for compiler in compilers.into_iter().take(1) {\n"),
 "M-MIG-LAST":("xtask/src/corpus/migrate.rs","    for compiler in compilers {\n","    for compiler in compilers.into_iter().rev().take(1) {\n"),
 "M-MIG-NONE":("xtask/src/corpus/migrate.rs","        verify_judge_clang_identity(slip, &jobs_list)?;\n","        let _ = verify_judge_clang_identity;\n"),
 "M-MIG-NOCLANGXX":("xtask/src/corpus/migrate.rs","    let Some(kiln_clangxx) = tc.clangxx.as_deref() else {\n","    let Some(kiln_clangxx) = tc.clangxx.as_deref().or(Some(Path::new(\"/usr/bin/clang++-19\"))) else {\n"),
}
name,mode=sys.argv[1],sys.argv[2]
f,a,b=MUTANTS[name]
s=open(f).read()
sha=lambda t: hashlib.sha256(t.encode()).hexdigest()
if mode=="apply":
    assert s.count(a)==1,(name,s.count(a))
    t=s.replace(a,b); open(f,'w').write(t); print(name,"before",sha(s),"mutated",sha(t))
else:
    assert s.count(b)==1,(name,s.count(b))
    t=s.replace(b,a); open(f,'w').write(t); print(name,"restored",sha(t))
