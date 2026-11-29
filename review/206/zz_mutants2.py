import subprocess, sys, pathlib
W = pathlib.Path('/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-206')
RG = 'crates/slip_kiln/tests/ranges.rs'; IS = 'crates/slip_script/tests/isolation.rs'
DR = 'crates/slip_script/src/driver.rs'
RCMD = 'cargo test -p slip_kiln --test ranges shards_cover_all'
ICMD = 'cargo test -p slip_script --test isolation cover_all'
SCMD = 'cargo test -p slip_script --lib a_tripped_guard_is_seen_before_a_run_and_retires && cargo test -p slip_script --test stack'
M = {
 'M3': (RG, '    s5_4_test4_property_over_digest_pair_tests_shard_15 => 15,\n', '', RCMD),
 'D1': (RG, 's5_4_test4_property_over_digest_pair_tests_shard_15 => 15,', 's5_4_test4_property_over_digest_pair_tests_shard_15 => 14,', RCMD),
 'D2': (RG, '(stable_hash(rel.as_bytes()) as usize) % PAIR_SHARDS', '(stable_hash(rel.as_bytes()) as usize) % (PAIR_SHARDS - 1)', RCMD),
 'D3': (RG, 'const PAIR_SHARDS: usize = 16;', 'const PAIR_SHARDS: usize = 17;', RCMD),
 'D4': (IS, '    s2_4_rule3_s2_7_runs_are_isolated_and_deterministic_shard_07 => 7,\n', '', ICMD),
 'D5': (IS, 's2_4_rule3_s2_7_runs_are_isolated_and_deterministic_shard_07 => 7,', 's2_4_rule3_s2_7_runs_are_isolated_and_deterministic_shard_07 => 6,', ICMD),
 'S2': (DR, '        Err(CompileError::StackExhausted { rendered }) => {\n            return Err(LoadError::Host {', '        Err(CompileError::StackExhausted { rendered }) => {\n            return Err(LoadError::Compile { rendered }); return Err(LoadError::Host {', SCMD),
 'S1': (DR, '    if stack_exhausted {\n        let (message, place) = cause("stack exhausted");', '    if false && stack_exhausted {\n        let (message, place) = cause("stack exhausted");', SCMD),
}
for name in sys.argv[1:]:
    f, old, new, cmd = M[name]
    p = W / f; t = p.read_text()
    assert t.count(old) == 1, (name, t.count(old))
    p.write_text(t.replace(old, new))
    try:
        r = subprocess.run(['bash', '-c', 'source /Volumes/AgentWork/slip-helper/scripts/env.sh && ' + cmd + ' 2>&1'],
                           cwd=W, capture_output=True, text=True, timeout=2400)
        out = r.stdout
        fails = [l.strip() for l in out.splitlines() if l.strip().startswith('test ') and l.rstrip().endswith('FAILED')]
        panics = [l.strip()[:200] for l in out.splitlines() if 'panicked at' in l or l.strip().startswith(('left:', 'right:')) or 'assertion' in l]
        print(f'{name}: exit={r.returncode} failed_tests={fails} msgs={panics[:6]}', flush=True)
        open(f'/Volumes/AgentWork/slip-helper/.build/review-206/zz_mut_{name}.log', 'w').write(out)
    finally:
        subprocess.run(['git', 'checkout', '--', f], cwd=W, check=True)
print('MUTANTS2 DONE', flush=True)
