import subprocess, sys, pathlib
W = pathlib.Path('/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-206')
R = 'xtask/src/test_runner.rs'; C = 'xtask/src/ci.rs'
M = {
 'M1': (R, 'RunSummary { ok: failures.is_empty(),', 'RunSummary { ok: failures.len() < results.len(),'),
 'M2': (R, 'let max_parallel = max_parallel.max(1);', 'let max_parallel = total;'),
 'M4': (C, 'let doc_ok = cargo_ok(cargo, root, &doc_args, out);', 'let doc_ok = true;'),
 'M5': (R, 'if output.status.success() { None } else { Some(status_failure(output.status)) };',
           'if output.status.success() || output.status.code().is_none() { None } else { Some(status_failure(output.status)) };'),
 'M6': (C, 'test_runner::order_longest_first(&mut specs, &prev_times);',
           'test_runner::order_longest_first(&mut specs, &prev_times);\n    if !prev_times.is_empty() { specs.retain(|s| prev_times.contains_key(&s.timing_key)); }'),
 'M7': (R, '                if is_test {\n                    if seen_exes', '                if is_test && !target_kind.iter().any(|k| k == "lib") {\n                    if seen_exes'),
 'M8': (R, 'Err(err) => (Vec::new(), Vec::new(), Some(FailureReason::Spawn(err.to_string()))),',
           'Err(err) => (Vec::new(), err.to_string().into_bytes(), None),'),
 'M10': (C, 'test_runner::order_longest_first(&mut specs, &prev_times);',
            'test_runner::order_longest_first(&mut specs, &prev_times);\n    specs.pop();'),
 'M12': (C, 'let runner = test_runner::resolve_runner(&|name| std::env::var_os(name));',
            'let runner: Option<Vec<OsString>> = None;'),
 'M13': (R, '    for var in &spec.env_remove {\n        cmd.env_remove(var);\n    }\n', ''),
}
for name in sys.argv[1:]:
    f, old, new = M[name]
    p = W / f; t = p.read_text()
    assert t.count(old) == 1, (name, t.count(old))
    p.write_text(t.replace(old, new))
    try:
        r = subprocess.run(['bash', '-c', 'source /Volumes/AgentWork/slip-helper/scripts/env.sh && cargo test -p xtask --no-fail-fast 2>&1'],
                           cwd=W, capture_output=True, text=True, timeout=1500)
        out = r.stdout
        fails = [l.strip() for l in out.splitlines() if l.strip().startswith('test ') and l.rstrip().endswith('FAILED')]
        err = [l for l in out.splitlines() if l.startswith('error') and 'could not compile' in l]
        print(f'{name}: exit={r.returncode} failed_tests={fails} compile_errors={err}', flush=True)
        open(f'/Volumes/AgentWork/slip-helper/.build/review-206/zz_mut_{name}.log', 'w').write(out)
    finally:
        subprocess.run(['git', 'checkout', '--', f], cwd=W, check=True)
print('MUTANTS DONE', flush=True)
