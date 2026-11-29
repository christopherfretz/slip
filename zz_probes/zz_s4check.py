import sys, os, time, signal, subprocess
sys.path.insert(0, '/build/slip-helper/zz-206b/probes')
from zz_mf2lib import *
ws = setup('S4-check', 2, body=lambda w, i: 'exit 0'); wr(ws.w + '/build.sleep', '20')
p, fd = start(ws, 4)
wait_for(lambda: os.path.exists(ws.w + '/build.pid'))
bp = int(open(ws.w + '/build.pid').read())
print('xtask', p.pid, 'fake cargo', bp, 'alive', alive(bp))
os.kill(p.pid, signal.SIGTERM); p.wait()
for t in (0.1, 1, 3):
    time.sleep(t); print(f'after +{t}s fake cargo alive={alive(bp)}', subprocess.run(['ps', '-o', 'pid,ppid,pgid,stat,cmd', '-p', str(bp)], capture_output=True, text=True).stdout.strip().splitlines()[-1])
