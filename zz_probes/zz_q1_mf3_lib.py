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
