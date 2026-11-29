import subprocess, sys, pathlib, re
W = pathlib.Path('/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-206')
R = 'xtask/src/test_runner.rs'; C = 'xtask/src/ci.rs'
ORDER = 'test_runner::order_longest_first(&mut specs, &prev_times);\n'
M = {
 'M1': [(R, 'RunSummary { ok: failures.is_empty(), binaries_run', 'RunSummary { ok: failures.len() < results.len(), binaries_run')],
 'M2': [(R, 'let max_parallel = opts.max_parallel.max(1);', 'let max_parallel = total;')],
 'M4': [(C, 'let doc_ok = cargo_ok(cargo, root, &doc_args, out);', 'let doc_ok = { let _ = cargo_ok(cargo, root, &doc_args, out); true };')],
 'M5': [(R, 'if status.success() { None } else { Some(status_failure(status, has_runner)) };',
            'if status.success() || status.code().is_none() { None } else { Some(status_failure(status, has_runner)) };')],
 'M6': [(C, ORDER, ORDER + '    if !prev_times.is_empty() { specs.retain(|s| prev_times.contains_key(&s.timing_key)); }\n')],
 'M7': [(R, '    if is_test {\n        let Some(exe) = exe else {', '    if is_test && !target_kind.iter().any(|k| k == "lib") {\n        let Some(exe) = exe else {')],
 'M8': [(R, 'return (Vec::new(), Vec::new(), Some(FailureReason::Spawn(err.to_string())));', 'return (Vec::new(), err.to_string().into_bytes(), None);')],
 'M10': [(C, ORDER, ORDER + '    specs.pop();\n')],
 'M12': [(C, 'let runner = test_runner::resolve_runner(root, cargo_home.as_deref(), &env_vars)?;',
             'let runner: Option<Vec<OsString>> = { let _ = test_runner::resolve_runner(root, cargo_home.as_deref(), &env_vars)?; None };')],
 'M13': [(R, '    for var in &spec.env_remove {\n        cmd.env_remove(var);\n    }\n', '')],
 'O1': [(C, 'if let Err(e) = test_runner::verify_results_match_expected(&summary, &expected) {', 'if let Err(e) = Ok::<(), String>(()).map(|()| &expected).map(|_| ()) {')],
 'O2': [(R, '                        let Some(spec) = pending.pop_front() else {',
            '                        if pending.len() == 1 && total > 1 { pending.clear(); drop(tok); continue; }\n                        let Some(spec) = pending.pop_front() else {')],
 'O3': [(R, 'if status.success() { None } else { Some(status_failure(status, has_runner)) };',
            'if status.success() || (has_runner && status.code().is_some_and(|c| c > 128)) { None } else { Some(status_failure(status, has_runner)) };')],
 'O4': [(R, '    out: &mut dyn Write,\n) -> RunSummary {\n    install_signal_handlers();\n', '    out: &mut dyn Write,\n) -> RunSummary {\n')],
 'O5': [(R, '        for dir in dirs {\n            let _ = std::fs::remove_dir_all(dir);\n        }\n', '        drop(dirs);\n')],
 'O6': [(R, '    if !missing.is_empty() {', '    if false && !missing.is_empty() {')],
}
M['O1+O2'] = M['O1'] + M['O2']
M['BASE'] = []
for name in sys.argv[1:]:
    files = set()
    try:
        for f, old, new in M[name]:
            p = W / f; t = p.read_text()
            assert t.count(old) == 1, (name, old[:60], t.count(old))
            p.write_text(t.replace(old, new)); files.add(f)
        r = subprocess.run(['bash', '-c', 'source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1 && export SLIP_TEST_ROOT=/build/slip-helper/zz-206b/testroot-mut && mkdir -p $SLIP_TEST_ROOT && export CARGO_TARGET_DIR=/build/slip-helper/zz-206b/target-mut && unset CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_RUNNER && cargo test -p xtask --no-fail-fast 2>&1'],
                           cwd=W, capture_output=True, text=True, timeout=1800)
        out = r.stdout
        fails = sorted({l.strip()[5:-10].strip() for l in out.splitlines() if l.strip().startswith('test ') and l.rstrip().endswith('FAILED')})
        err = [l for l in out.splitlines() if l.startswith('error[') or 'could not compile' in l]
        print(f'{name}: exit={r.returncode} {"KILLED" if fails else ("COMPILE-ERROR" if err else "SURVIVED")} failed={fails} {err[:2]}', flush=True)
        open(f'/build/slip-helper/zz-206b/logs/mut_{name}.log', 'w').write(out)
    finally:
        for f in files: subprocess.run(['git', 'checkout', '--', f], cwd=W, check=True)
print('MUTANTS DONE', flush=True)
