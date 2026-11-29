import sys, os, time, signal, subprocess
sys.path.insert(0, '/build/slip-helper/zz-206b/probes')
from zz_mf2lib import *
ws = setup('S4-dbg', 2, body=lambda w, i: 'exit 0'); wr(ws.w + '/build.sleep', '6')
fifo = ws.w + '/js.fifo'; fd = mkfifo(fifo, 4)
p = subprocess.Popen(['/build/slip-helper/target-rev-206/debug/xtask', 'ci', '--step', 'test'], cwd=ws.w, env=ws.env({'MAKEFLAGS': f'-j --jobserver-auth=fifo:{fifo}'}),
                     stdout=open(ws.w + '/xtask.out', 'w'), stderr=open(ws.w + '/xtask.err', 'w'))
wait_for(lambda: os.path.exists(ws.w + '/build.pid'))
t0 = time.time(); os.kill(p.pid, signal.SIGTERM)
while p.poll() is None:
    try:
        st = [l.strip() for l in open(f'/proc/{p.pid}/status') if l.startswith(('State', 'Threads'))]
        tasks = []
        for t in os.listdir(f'/proc/{p.pid}/task'):
            try:
                tasks.append(open(f'/proc/{p.pid}/task/{t}/comm').read().strip() + ':' + open(f'/proc/{p.pid}/task/{t}/stat').read().rsplit(')',1)[1].split()[0] + ':' + open(f'/proc/{p.pid}/task/{t}/wchan').read().strip())
            except Exception: pass
        print(f'{time.time()-t0:5.2f}', st, tasks)
    except FileNotFoundError: pass
    time.sleep(0.5)
print('rc', p.returncode, 'after', round(time.time()-t0, 2)); print(open(ws.w + '/xtask.err').read()); print(open(ws.w+'/xtask.out').read())
