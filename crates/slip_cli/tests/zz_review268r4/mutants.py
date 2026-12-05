# The handback's six mutants by their exact stated text, plus reviewer mutants R1-R3; each killed by the running
# evidence test? Restores every file and checks its hash.
import hashlib, json, subprocess, sys
W = '/Volumes/AgentWork/slip-helper/slip/.worktrees/review-268r4/'
N = 'crates/slip_cli/tests/verify/wp268_neighbours.rs'
E = 'docs/requests/evidence/wp268-fr4-neighbours.tsv'
M = [
 ('M1', N, '&["gnu", "cxxclang", "pragma"], BEFORE_USE, ANDROID', '&["gnu", "cxxclang"], BEFORE_USE, ANDROID'),
 ('M2', N, '&["fn-redb", "fn-reda"], TARGETS)', '&["fn-redb"], TARGETS)'),
 ('M3', N, 'format!("\'{name}\' attribute only applies to {subject}")',
           'format!("\'{}\' attribute only applies to {subject}", shown(shape, name))'),
 ('M4', E, "unav-gnu-fn-first\tRRSS\tVVVV", "unav-gnu-fn-first\tRRSS\tNNVV"),
 ('M5', N, 'TARGETS: &[&str] = &["xa", "aa", "xl", "al"]', 'TARGETS: &[&str] = &["xa", "aa", "xl"]'),
 ('M6', N, '"redb" => plain("int a();") + &decl + &used,', '"redb" => decl.clone() + &plain("int a();") + &used,'),
 # reviewer: an unpinned clang-rejected row whose Slip letter is N recorded as V must surface as unpinned
 ('R1', E, "err-pragma-var-first\tRRRR\tNNNN", "err-pragma-var-first\tRRRR\tVNNN"),
 # reviewer: Changed pin accepting a clang-S row (fut on a definition)
 ('R2', N, '&["fn-first", "fn-redb", "var-first", "var-redb"],', '&["fn-first", "fn-redb", "fn-def", "var-first", "var-redb"],'),
 # reviewer: drop the evidence-row count assertion's companion: Kiln19 column switched to Kiln for compat pins
 ('R3', N, '            Column::Kiln19,\n', '            Column::Kiln,\n'),
]
sha = lambda b: hashlib.sha256(b).hexdigest()
res = []
only = sys.argv[1:]
for name, f, a, b in M:
    if only and name not in only: continue
    p = W + f
    orig = open(p, 'rb').read()
    assert orig.count(a.encode()) == 1, (name, a, orig.count(a.encode()))
    mut = orig.replace(a.encode(), b.encode())
    open(p, 'wb').write(mut)
    try:
        r = subprocess.run(['bash', '-c', 'cd ' + W + ' && source /Volumes/AgentWork/slip-helper/scripts/env.sh && SLIP_TEST_ROOT=/build/slip-helper/zz-review-268r4 cargo test -p slip_cli --test verify wp268_fr4_pins_match 2>&1'], capture_output=True, text=True)
    finally:
        open(p, 'wb').write(orig)
    after = open(p, 'rb').read()
    open(W + f'crates/slip_cli/tests/zz_review268r4/logs/mut-{name}.log', 'w').write(r.stdout)
    lines = r.stdout.splitlines()
    probs = [l for l in lines if l.endswith(' problems:')]
    first = [l for l in lines if ': ' in l and ('pinned' in l or 'expects' in l or 'hash' in l or 'wrong answer' in l or 'clang ' in l)][:2]
    killed = 'test result: FAILED' in r.stdout and ' 1 failed' in r.stdout
    res.append(dict(m=name, file=f, before=sha(orig), mutated=sha(mut), after=sha(after), killed=killed, problems=probs, first=first))
    print(name, sha(orig)[:12], sha(mut), sha(after) == sha(orig), killed, probs, first, flush=True)
json.dump(res, open(W + 'crates/slip_cli/tests/zz_review268r4/logs/mutants.json', 'w'), indent=1)
