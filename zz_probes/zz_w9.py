import sys, os, shutil
sys.path.insert(0, '/build/slip-helper/zz-206b/probes')
from zz_fake import WS
shared = '/build/slip-helper/zz-206b/fake/shared-testroot'
if os.path.exists(shared): shutil.rmtree(shared)
os.makedirs(shared)
procs = []
for tag in ('W9-A', 'W9-B'):
    ws = WS(tag)
    for i in range(6):
        ws.target('fake_default', f't{i}', f'for k in 1 2 3 4 5; do echo "{tag}-t{i}-line$k"; echo "{tag}-t{i}-err$k" >&2; sleep 0.1; done')
    ws.finish()
    procs.append((tag, ws, ws.popen('test', {'SLIP_TEST_ROOT': shared})))
seen_dirs = set()
import time
while any(p.poll() is None for _, _, p in procs):
    for d in os.listdir(shared): seen_dirs.add(d)
    time.sleep(0.05)
for tag, ws, p in procs:
    out = p.stdout.read().decode(); err = p.stderr.read().decode()
    other = 'W9-B' if tag == 'W9-A' else 'W9-A'
    mine = sum(1 for l in out.splitlines() if l.startswith(tag + '-'))
    foreign = sum(1 for l in out.splitlines() if l.startswith(other + '-'))
    # each binary's block: lines after its Running header must be its own
    blocks_ok = True; cur = None
    for l in out.splitlines():
        if l.startswith('Running '): cur = l.split('tests/')[1].split('.rs')[0]; continue
        if l.startswith(tag + '-'):
            if l.split('-')[2] != cur: blocks_ok = False
    print(tag, 'rc', p.returncode, 'own lines', mine, '(expect 60)', 'foreign lines', foreign, 'attributed to right block', blocks_ok, out.splitlines()[-1])
print('scratch dirs seen under shared root:', sorted(seen_dirs))
print('left under shared root:', os.listdir(shared))
