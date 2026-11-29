# WP-206 FR2 re-check: required-features (SF-B) and the schedule's inputs (SF-C, SF-D) on the real xtask binary.
import sys, os, re
sys.path.insert(0, '/build/slip-helper/zz-206c/probes')
from zz_fake import WS
def show(tag, ws, extra=None):
    rc, out, err = ws.run('test', extra)
    hdr = [l for l in out.splitlines() if 'N=' in l or 'note' in l or l.startswith('error') or l.startswith('test:')]
    print(f'[{tag}] rc={rc} ran={ws.ran()}'); [print('    ' + l) for l in hdr]
def mk(tag, feats, targets):
    ws = WS(tag)
    ws.target('fake_default', 'always')
    for (name, rf, built) in targets: ws.target('fake_default', name, rf=rf, built=built)
    if feats is not None: ws.features['fake_default'] = feats
    ws.finish(); return ws
show('RF1 rf off, not built', mk('RF1', {'gpu': []}, [('gpu_only', ['gpu'], False)]))
show('RF2 rf on by default, built', mk('RF2', {'default': ['gpu'], 'gpu': []}, [('gpu_only', ['gpu'], True)]))
show('RF3 rf on by default, NOT built', mk('RF3', {'default': ['gpu'], 'gpu': []}, [('gpu_only', ['gpu'], False)]))
show('RF4 rf off but built (unification)', mk('RF4', {'gpu': []}, [('gpu_only', ['gpu'], True)]))
show('RF5 rf dep/feat form, built', mk('RF5', {}, [('dep_only', ['serde/derive'], True)]))
show('RF6 transitive default->a->b, built', mk('RF6', {'default': ['a'], 'a': ['b', 'dep:x'], 'b': []}, [('needs_b', ['b'], True)]))
show('RF7 no features key, rf set, not built', mk('RF7', None, [('gpu_only', ['gpu'], False)]))
show('RF8 rf off, not built, it is the only target', (lambda ws: ws)(mk('RF8', {'gpu': []}, [])))
ws = WS('RF9'); ws.target('fake_default', 'only', rf=['gpu'], built=False); ws.features['fake_default'] = {'gpu': []}; ws.finish()
show('RF9 the only test target is skipped', ws)
ws = mk('N', None, [])
for extra in [{}, {'SLIP_TEST_RSS_CAP_KB': '6291456'}, {'SLIP_TEST_RSS_CAP_KB': '0'}, {'SLIP_TEST_RSS_CAP_KB': '1'},
              {'SLIP_CI_EST_RSS_KB': '6291456'}, {'SLIP_CI_EST_RSS_KB': '0', 'SLIP_CI_JOBS': '9'}, {'SLIP_CI_EST_RSS_KB': 'nope'},
              {'SLIP_TEST_RSS_CAP_KB': 'nope'}, {'SLIP_CI_EST_RSS_KB': ' 4194304 '}, {'SLIP_CI_EST_RSS_KB': '-1'}, {'SLIP_CI_EST_RSS_KB': '99999999999999999999'}]:
    show(f'N {extra}', ws, extra)
print('RFDONE')
