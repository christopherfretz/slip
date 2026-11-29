import sys, os, time, signal, random, subprocess
sys.path.insert(0, '/build/slip-helper/zz-206b/probes')
from zz_fake import WS, mkfifo, fifo_count, alive, wr
SLEEPER = '''trap '' {traps}
echo $$ > "{w}/pids/{name}.pid"
sleep 30 &
echo $! > "{w}/pids/{name}.g1"
{extra}
sleep 30
'''
def setup(tag, n=4, body=None, traps='', extra=''):
    ws = WS(tag); os.makedirs(ws.w + '/pids')
    for i in range(n):
        b = body(ws, i) if body else SLEEPER.format(w=ws.w, name=f's{i}', traps=traps or 'USR2', extra=extra)
        ws.target('fake_default', f's{i}', b)
    ws.finish()
    return ws
def wait_for(pred, t=15):
    end = time.time() + t
    while time.time() < end:
        if pred(): return True
        time.sleep(0.02)
    return False
def pids(ws):
    out = []
    for f in os.listdir(ws.w + '/pids'):
        try: out.append((f, int(open(ws.w + '/pids/' + f).read().strip())))
        except Exception: pass
    for f in ('build.pid', 'doc.pid'):
        p = ws.w + '/' + f
        if os.path.exists(p): out.append((f, int(open(p).read().strip())))
    return out
def report(tag, ws, p, fd, tokens, t0, sig_line_extra=''):
    try: p.wait(timeout=40)
    except subprocess.TimeoutExpired:
        print(f'[{tag}] xtask did not exit within 40s'); p.kill(); p.wait()
    dt = time.time() - t0
    err = p.stderr.read().decode(errors='replace'); out = p.stdout.read().decode(errors='replace')
    time.sleep(0.5)
    surv = [(n, pid) for n, pid in pids(ws) if alive(pid)]
    left = fifo_count(fd) if fd is not None else None
    rc = p.returncode
    rcs = f'signal {signal.Signals(-rc).name}' if rc < 0 else f'exit {rc}'
    sl = [l for l in err.splitlines() if l.startswith('slip:')]
    print(f'[{tag}] xtask {rcs} after {dt:.2f}s; tokens {left}/{tokens}; survivors {surv}; scratch left {ws.leftovers()}\n    {sl} {sig_line_extra}')
    # clean survivors by explicit pid
    for n, pid in surv:
        try: os.kill(pid, signal.SIGKILL)
        except ProcessLookupError: pass
    return surv, left
def start(ws, tokens, extra=None):
    fifo = ws.w + '/js.fifo'; fd = mkfifo(fifo, tokens)
    e = {'MAKEFLAGS': f'-j --jobserver-auth=fifo:{fifo}'}
    if extra: e.update(extra)
    return ws.popen('test', e), fd
def count_started(ws): return len([f for f in os.listdir(ws.w + '/pids') if f.endswith('.pid')])
def case_midrun(tag, sig, tokens=4, n=4, want=4, traps='', extra_env=None, extra=''):
    ws = setup(tag, n, traps=traps, extra=extra); p, fd = start(ws, tokens, extra_env)
    ok = wait_for(lambda: count_started(ws) >= want)
    time.sleep(0.3)
    held = tokens - fifo_count(fd)
    t0 = time.time(); os.kill(p.pid, sig)
    return report(tag, ws, p, fd, tokens, t0, f'(started={count_started(ws)}, tokens held at signal={held})')
