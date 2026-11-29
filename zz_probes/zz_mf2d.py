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
for sig in (signal.SIGHUP, signal.SIGKILL, signal.SIGTERM, signal.SIGINT):
    for scope in ('group', 'pid'):
        tag = f'G-{sig.name}-to-{scope}-capped-run'
        ws = setup(tag, 4)
        p, fd = launch(ws, 4, CR, session=True)
        if not wait_for(lambda: count_started(ws) >= 2):
            print(tag, 'binaries did not start:', open(ws.w + '/xtask.out').read()[-300:]); continue
        time.sleep(0.3)
        t0 = time.time()
        if scope == 'group': os.killpg(p.pid, sig)
        else: os.kill(p.pid, sig)
        time.sleep(1.5)
        rep_nb(tag, ws, p, fd, 4, t0, '(N=2; survivors measured 1.5 s after the signal)')
