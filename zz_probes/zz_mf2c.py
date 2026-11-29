import sys, os, time, signal, subprocess
sys.path.insert(0, '/build/slip-helper/zz-206b/probes')
from zz_mf2lib import *
def rep_nb(tag, ws, p, fd, tokens, t0, note=''):
    # like report() but never blocks on inherited pipes: uses files for xtask output
    try: p.wait(timeout=40)
    except subprocess.TimeoutExpired: print(tag, 'no exit in 40s'); p.kill(); p.wait()
    dt = time.time() - t0; time.sleep(0.5)
    surv = [(n, pid) for n, pid in pids(ws) if alive(pid)]
    left = fifo_count(fd)
    rc = p.returncode; rcs = f'signal {signal.Signals(-rc).name}' if rc < 0 else f'exit {rc}'
    err = open(ws.w + '/xtask.err', errors='replace').read()
    sl = [l for l in err.splitlines() if l.startswith('slip:')]
    print(f'[{tag}] xtask {rcs} after {dt:.2f}s; tokens {left}/{tokens}; survivors {surv}; scratch left {len(ws.leftovers())} entries\n    {sl} {note}')
    for n, pid in surv:
        try: os.kill(pid, signal.SIGKILL)
        except ProcessLookupError: pass
def launch(ws, tokens, extra=None, session=False):
    fifo = ws.w + '/js.fifo'; fd = mkfifo(fifo, tokens)
    e = {'MAKEFLAGS': f'-j --jobserver-auth=fifo:{fifo}'}
    if extra: e.update(extra)
    p = subprocess.Popen(['/build/slip-helper/target-rev-206/debug/xtask', 'ci', '--step', 'test'], cwd=ws.w, env=ws.env(e),
                         stdout=open(ws.w + '/xtask.out', 'w'), stderr=open(ws.w + '/xtask.err', 'w'), start_new_session=session)
    return p, fd
CR = {'CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_RUNNER': '/Volumes/AgentWork/slip-helper/scripts/capped-run.sh', 'SLIP_TEST_RSS_CAP_KB': '6291456', 'SLIP_CI_JOBS': '4'}
for sig in (signal.SIGHUP, signal.SIGKILL, signal.SIGTERM):
    for runner in (False, True):
        for scope in ('group', 'pid'):
            tag = f'G-{sig.name}-to-{scope}-{"capped-run" if runner else "no-runner"}'
            ws = setup(tag, 4)
            p, fd = launch(ws, 4, CR if runner else None, session=True)
            if not wait_for(lambda: count_started(ws) >= 4):
                print(tag, 'binaries did not start:', open(ws.w + '/xtask.out').read()[-300:]); continue
            time.sleep(0.3)
            t0 = time.time()
            if scope == 'group': os.killpg(p.pid, sig)
            else: os.kill(p.pid, sig)
            time.sleep(1.5)
            rep_nb(tag, ws, p, fd, 4, t0, '(survivors measured 1.5 s after the signal)')
# S4 again, measuring how long the fake cargo build outlives xtask
for tag, f in [('S4-SIGTERM-during-cargo-build', 'build.sleep'), ('S5b-SIGTERM-during-doc-tests', 'doc.sleep')]:
    ws = setup(tag, 2, body=lambda w, i: 'exit 0'); wr(ws.w + '/' + f, '6')
    p, fd = launch(ws, 4)
    wait_for(lambda: os.path.exists(ws.w + '/' + f.replace('sleep', 'pid')))
    cp = int(open(ws.w + '/' + f.replace('sleep', 'pid')).read())
    t0 = time.time(); os.kill(p.pid, signal.SIGTERM); p.wait()
    t1 = time.time()
    while alive(cp) and time.time() - t1 < 10: time.sleep(0.05)
    print(f'[{tag}] xtask exited {time.time()-t0:.2f}s... cargo child outlived xtask by {time.time()-t1:.2f}s (it sleeps 6 s); tokens {fifo_count(fd)}/4')
# S7: second signal during a slow cleanup (`kill` on PATH sleeps 3 s)
for gap in (0.2, 1.0):
    tag = f'S7-second-SIGTERM-after-{gap}s-slow-cleanup'
    ws = setup(tag, 4)
    p, fd = launch(ws, 4, {'PATH': '/build/slip-helper/zz-206b/probes/slowkill:' + os.environ['PATH']})
    wait_for(lambda: count_started(ws) >= 4); time.sleep(0.3)
    t0 = time.time(); os.kill(p.pid, signal.SIGTERM); time.sleep(gap)
    try: os.kill(p.pid, signal.SIGTERM)
    except ProcessLookupError: pass
    time.sleep(1.0)
    rep_nb(tag, ws, p, fd, 4, t0, '(survivors measured ~1 s after exit; slow kill helpers may still be pending)')
    time.sleep(4)
    print('    4 s later survivors:', [(n, pid) for n, pid in pids(ws) if alive(pid)])
