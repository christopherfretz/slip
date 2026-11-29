import sys, json, os
sys.path.insert(0, '/build/slip-helper/zz-206b/probes')
from zz_fake import WS, wr
res = []
def show(tag, rc, out, err, ws, expect):
    lines = [l for l in out.splitlines() if l.startswith(('error', 'test: ', 'kiln: ', 'ci: ', '  ', 'failed test')) or 'running' in l]
    lo = ws.leftovers()
    verdict = 'PASS' if rc == 0 else 'FAIL'
    flag = '' if verdict == expect else '   <<<<< UNEXPECTED'
    print(f'[{tag}] rc={rc} {verdict} (expect {expect}){flag} ran={ws.ran()} leftovers={lo}')
    for l in lines: print('    ' + l[:300])
    if err.strip(): print('    stderr: ' + err.strip().replace('\n', ' | ')[:400])
def case(tag, build, step='test', expect='FAIL', extra=None, mutate=None, default=('fake_default',)):
    ws = WS(tag); build(ws); ws.finish(default=default, mutate=mutate)
    rc, out, err = ws.run(step, extra)
    show(tag, rc, out, err, ws, expect)
    return ws, out
def base(ws): ws.target('fake_default', 'alpha'); ws.target('fake_default', 'beta')
# ---- Q1 wrong-answer probes
case('W1-exit0-after-FAILED', lambda w: (w.target('fake_default', 'liar', "echo 'test x ... FAILED'; echo 'test result: FAILED. 0 passed; 1 failed'; exit 0")), expect='PASS')
case('W2-prints-nothing', lambda w: w.target('fake_default', 'silent', 'exit 0'), expect='PASS')
case('W3-killed-after-last-test', lambda w: w.target('fake_default', 'dies', "echo 'test result: ok. 1 passed; 0 failed'; kill -KILL $$"))
case('W3b-killed-after-last-test-under-capped-run', lambda w: w.target('fake_default', 'dies', "echo 'test result: ok. 1 passed'; kill -KILL $$"),
     extra={'CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_RUNNER': '/Volumes/AgentWork/slip-helper/scripts/capped-run.sh', 'SLIP_TEST_RSS_CAP_KB': '6291456'})
case('W3c-segv-under-capped-run', lambda w: w.target('fake_default', 'segv', "kill -SEGV $$"),
     extra={'CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_RUNNER': '/Volumes/AgentWork/slip-helper/scripts/capped-run.sh', 'SLIP_TEST_RSS_CAP_KB': '6291456'})
case('W4a-test-false-target-not-built', lambda w: (base(w), w.target('fake_default', 'nottest', kind='bin', test=False, built=False)), expect='PASS')
case('W4b-test-false-target-built-as-test', lambda w: (base(w), w.target('fake_default', 'nottest', kind='bin', test=False, built=True)))
def dup(w):
    w.target('fake_default', 'common', 'echo A'); w.target('pkg_b', 'common', 'echo B')
case('W5-duplicate-name-two-crates', dup, expect='PASS', default=('fake_default', 'pkg_b'))
def dup_exe(w):
    w.target('fake_default', 'one', 'echo X', exe_name='shared'); w.target('fake_default', 'two', None, exe_name='shared')
case('W5b-two-targets-same-executable', dup_exe, expect='PASS')
def doconly(w):
    base(w); w.target('pkg_doc', 'pkg_doc', kind='lib', test=False, built=False)
case('W6-doctest-only-crate-alongside', doconly, expect='PASS', default=('fake_default', 'pkg_doc'))
case('W6b-doctest-only-crate-alone', lambda w: w.target('pkg_doc', 'pkg_doc', kind='lib', test=False, built=False), expect='FAIL', default=('pkg_doc',))
def feat(w):
    base(w); w.target('fake_default', 'needs_feature', built=False)
def addreq(w):
    for p in w.meta['packages']:
        for t in p['targets']:
            if t['name'] == 'needs_feature': t['required-features'] = ['extra']
case('W7-required-features-target-not-built', feat, expect='FAIL?', mutate=addreq)
case('W8-invalid-utf8-output', lambda w: w.target('fake_default', 'bytes', r"printf '\377\376 bad utf8 \200\n'; printf '\377 err\n' >&2"), expect='PASS')
# ---- MF3 malformed inputs
def m_lines(f):
    def m(w): w.lines['test'] = f(w.lines['test'])
    return m
case('F1-truncated-last-line', base, mutate=m_lines(lambda L: L[:-1] + [L[-1][:-5]]))
case('F2-stream-cut-at-line-boundary-no-build-finished', base, mutate=m_lines(lambda L: L[:1]))
case('F2b-no-build-finished-all-artifacts', base, expect='PASS?', mutate=m_lines(lambda L: L[:-1]))
case('F3-non-json-line', base, mutate=m_lines(lambda L: ['   Compiling foo v0.1.0'] + L))
case('F4-json-array-line', base, mutate=m_lines(lambda L: ['[1,2]'] + L))
case('F4b-json-string-line', base, mutate=m_lines(lambda L: ['"hi"'] + L))
case('F4c-object-no-reason', base, mutate=m_lines(lambda L: ['{"x":1}'] + L))
case('F4d-reason-not-string', base, mutate=m_lines(lambda L: ['{"reason":3}'] + L))
def drop_profile(L):
    d = json.loads(L[0]); del d['profile']; return [json.dumps(d)] + L[1:]
case('F5-artifact-missing-profile', base, mutate=m_lines(drop_profile))
def null_exe(L):
    d = json.loads(L[0]); d['executable'] = None; return [json.dumps(d)] + L[1:]
case('F6-test-artifact-null-executable', base, mutate=m_lines(null_exe))
case('F7-build-finished-false', base, mutate=m_lines(lambda L: L[:-1] + ['{"reason":"build-finished","success":false}']))
case('F7b-build-finished-success-missing', base, expect='PASS?', mutate=m_lines(lambda L: L[:-1] + ['{"reason":"build-finished"}']))
case('F7c-build-finished-success-string', base, expect='PASS?', mutate=m_lines(lambda L: L[:-1] + ['{"reason":"build-finished","success":"false"}']))
case('F7d-two-build-finished-second-false', base, mutate=m_lines(lambda L: L + ['{"reason":"build-finished","success":false}']))
def meta_trunc(w): w.meta = json.dumps(w.meta)[:-10]
case('F8a-metadata-truncated', base, mutate=meta_trunc)
def meta_nopk(w): del w.meta['packages']
case('F8b-metadata-no-packages', base, mutate=meta_nopk)
def meta_notest(w): del w.meta['packages'][0]['targets'][0]['test']
case('F8c-metadata-target-missing-test-field', base, mutate=meta_notest)
def meta_fail(w): wr(w.w + '/meta.fail', '')
case('F8d-metadata-exits-nonzero', base, mutate=meta_fail)
def meta_nodef(w): del w.meta['workspace_default_members']
case('F9-metadata-no-default-members', base, mutate=meta_nodef)
def meta_emptydef(w): w.meta['workspace_default_members'] = []
case('F9b-metadata-empty-default-members', base, mutate=meta_emptydef)
def meta_test_str(w): w.meta['packages'][0]['targets'][0]['test'] = 'true'
case('F9c-metadata-test-as-string', base, mutate=meta_test_str)
def missing_bin(w):
    base(w)
def rm_bin(w):
    d = json.loads(w.lines['test'][0]); d['executable'] = w.w + '/bins/fake_default/does-not-exist'; w.lines['test'][0] = json.dumps(d)
case('F10-binary-missing-on-disk', missing_bin, mutate=rm_bin)
def extra_art(w):
    d = json.loads(w.lines['test'][0]); d['target']['name'] = 'ghost'; d['target']['src_path'] = w.w + '/crates/fake_default/tests/ghost.rs'
    w.lines['test'].insert(0, json.dumps(d))
case('F11-extra-binary-not-in-metadata', base, mutate=extra_art)
case('F12-duplicate-artifact-line', base, mutate=m_lines(lambda L: [L[0]] + L))
case('F13-empty-stream', base, mutate=m_lines(lambda L: []))
def build_rc(w): wr(w.w + '/build.rc', '101')
case('F14-cargo-build-nonzero-valid-stream', base, mutate=build_rc)
def bad_utf8(w): w.lines['test'] = '\n'.join(w.lines['test']) + '\n'; 
case('F15-invalid-utf8-in-stream', base, mutate=None)
