import sys,hashlib
MUTANTS={
 "R-TRIM":("xtask/src/ci.rs","        let rest = line.strip_prefix(' ')?;\n","        let rest = line.trim().trim_end_matches(\" (framework directory)\");\n"),
 "M-FU1-XF":("xtask/src/ci.rs","            Ok(_) => {\n                if !verify_step_oracle_identity(\"transform\", host_info, out) {\n                    return StepOutcome::failed();\n                }\n","            Ok(_) => {\n"),
 "M-LIST":("xtask/src/ci.rs","    check_preflight_search_lists(host_info, tc, &clang_desc, &mut list_failures);\n","    let _: &mut Vec<String> = &mut list_failures;\n    let _ = (&clang_desc, tc);\n"),
 "M-DONE":("xtask/src/ci.rs","            State::Done => {\n                if matches!(line, QUOTE | ANGLED | END) {\n                    return None;\n                }\n            }\n","            State::Done => {}\n"),
 "M-FU2a":("xtask/src/corpus/rename.rs","    let cmd = crate::transform::oracles::clang_command(&u.clang, &args, dir, tmp, None);\n","    let mut cmd = Command::new(&u.clang);\n    cmd.args(&args).arg(\"-fsyntax-only\").arg(\"-fno-crash-diagnostics\").current_dir(dir).env(\"TMPDIR\", tmp);\n"),
 "M-JUDGE1":("xtask/src/corpus/rename.rs","    for &judge in judges {\n","    for &judge in judges.iter().take(1) {\n"),
 "M-SF1-LATER":("xtask/src/ci.rs","            oracle.probe_error =\n                Some(format!(\"{} failed ({}){detail}\", probe_name(flags), out.status));\n            return oracle;\n","            if idx == 0 {\n                oracle.probe_error =\n                    Some(format!(\"{} failed ({}){detail}\", probe_name(flags), out.status));\n            }\n            return oracle;\n"),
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
