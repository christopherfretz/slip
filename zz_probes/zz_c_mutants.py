# WP-206 FR2 re-check mutants: each applied alone in rev-206c, tests run under env.sh through zz_wrap.sh (capped-run),
# then reverted with `git checkout -- <file>`.
import subprocess, sys, pathlib
W = pathlib.Path('/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-206c')
R = 'xtask/src/test_runner.rs'; C = 'xtask/src/ci.rs'; S = 'crates/slip_exec/src/signals.rs'; P = 'crates/slip_exec/src/process.rs'
CR = 'CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_RUNNER=/Volumes/AgentWork/slip-helper/scripts/capped-run.sh SLIP_TEST_RSS_CAP_KB=6291456'
TRUE = 'CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_RUNNER=/bin/true SLIP_TEST_RSS_CAP_KB=6291456'
X = ['-p', 'xtask']; XE = ['-p', 'xtask', '-p', 'slip_exec']
M = {
 'BASE': ([], X, CR),
 'O1': ([(C, 'if let Err(e) = test_runner::verify_results_match_expected(&summary, &expected_targets.expected)\n    {',
             'if let Err(e) = Ok::<(), String>(()).map(|()| &expected_targets).map(|_| ())\n    {')], X, CR),
 'O5': ([(R, '        for dir in dirs {\n            let _ = std::fs::remove_dir_all(dir);\n        }\n    }));', '        drop(dirs);\n    }));')], X, CR),
 'A-envsh': ([(C, '&env.runner_env)?', '&std::env::vars_os().collect::<Vec<_>>())?')], X, CR),
 'A-true': ([(C, '&env.runner_env)?', '&std::env::vars_os().collect::<Vec<_>>())?')], X, TRUE),
 'B': ([(S, 'Signals::new([SIGINT, SIGTERM, SIGHUP, SIGQUIT])', 'Signals::new({ let _ = (SIGHUP, SIGQUIT); [SIGINT, SIGTERM] })')], XE, CR),
 'C': ([(R, 'if !missing_features.is_empty() {', 'if !target.required_features.is_empty() {')], X, CR),
 'D': ([(P, 'err.kind() == io::ErrorKind::ExecutableFileBusy', 'err.kind() == io::ErrorKind::NotFound || err.kind() == io::ErrorKind::ExecutableFileBusy')], XE, CR),
}
for name in sys.argv[1:]:
    edits, pk, row = M[name]; files = set()
    try:
        for f, old, new in edits:
            p = W / f; t = p.read_text()
            assert t.count(old) == 1, (name, old[:60], t.count(old))
            p.write_text(t.replace(old, new)); files.add(f)
        cmd = ('source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1 && export SLIP_TEST_ROOT=/build/slip-helper/zz-206c/testroot-mut && mkdir -p $SLIP_TEST_ROOT '
               '&& export CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_RUNNER=/build/slip-helper/zz-206c/probes/zz_wrap.sh && export ZZ_ROW="' + row + '" '
               '&& cargo test ' + ' '.join(pk) + ' --no-fail-fast 2>&1')
        r = subprocess.run(['bash', '-c', cmd], cwd=W, capture_output=True, text=True, timeout=1500)
        out = r.stdout
        fails = sorted({l.strip()[5:-10].strip() for l in out.splitlines() if l.strip().startswith('test ') and l.rstrip().endswith('FAILED')})
        err = [l for l in out.splitlines() if l.startswith('error[') or 'could not compile' in l]
        tot = sum(int(l.split()[3]) for l in out.splitlines() if l.startswith('test result:'))
        print(f'{name}: exit={r.returncode} {"KILLED" if fails else ("COMPILE-ERROR" if err else "SURVIVED")} passed={tot} failed={fails} {err[:2]}', flush=True)
        open(f'/build/slip-helper/zz-206c/logs/mut_{name}.log', 'w').write(out)
    finally:
        for f in files: subprocess.run(['git', 'checkout', '--', f], cwd=W, check=True)
print('MUTANTS DONE', flush=True)
