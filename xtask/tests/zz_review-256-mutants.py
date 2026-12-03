import sys
W="/Volumes/AgentWork/slip-helper/slip/.worktrees/review-256/"
M={
 "M1":("xtask/src/transform.rs","    slip_from_cargo_messages(&stream)\n}","    slip_from_cargo_messages(&stream)?;\n    Ok(target_dir(root).join(\"debug\").join(\"slip\"))\n}"),
 "M3":("xtask/src/ci.rs","    if let Some(s) = xtask.and_then(Path::to_str)\n        && !s.is_empty()","    if let Some(s) = xtask.and_then(Path::to_str).filter(|_| false)\n        && !s.is_empty()"),
 "M5":("xtask/src/ci.rs","    if !bytes.ends_with(&[0]) {\n        return Err(\"malformed ci-env output (missing trailing NUL terminator)\".into());\n    }\n",""),
 "M7":("xtask/src/ci_env_exec.rs","    cmd.args(rest);","    cmd.args(rest.iter().filter(|a| !a.to_string_lossy().contains('=')));"),
 "MA":("xtask/src/test_runner.rs","        && target_kind.iter().any(|k| k == \"bin\")\n","        && target_kind.iter().any(|k| k == \"bin\" || k == \"example\")\n"),
 "MB":("xtask/src/ci.rs","        && !s.chars().any(char::is_whitespace)\n",""),
}
f,a,b=M[sys.argv[1]]
p=W+f; t=open(p).read()
assert t.count(a)==1,(sys.argv[1],t.count(a))
open(p,"w").write(t.replace(a,b))
print(f)
