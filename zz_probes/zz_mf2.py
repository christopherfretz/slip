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
case_midrun('S1-SIGTERM-midrun', signal.SIGTERM)
case_midrun('S2-SIGINT-midrun', signal.SIGINT)
case_midrun('S3-SIGTERM-while-waiting-for-token', signal.SIGTERM, tokens=1, n=4, want=2)
case_midrun('S6-SIGHUP-midrun', signal.SIGHUP)
case_midrun('S6b-SIGQUIT-midrun', signal.SIGQUIT)
case_midrun('S8-children-ignore-TERM-INT-HUP', signal.SIGTERM, traps='TERM INT HUP')
# S4/S5: signal before any binary runs
for tag, f in [('S4-SIGTERM-during-cargo-build', 'build.sleep'), ('S5-SIGTERM-during-metadata', 'meta.sleep'), ('S5b-SIGTERM-during-doc-tests', 'doc.sleep')]:
    ws = setup(tag, 2, body=lambda w, i: 'exit 0'); wr(ws.w + '/' + f, '20')
    p, fd = start(ws, 4)
    if f == 'meta.sleep':
        wait_for(lambda: os.path.exists(ws.w + '/cargo.log') and 'metadata' in open(ws.w + '/cargo.log').read())
        time.sleep(0.3)
    else:
        wait_for(lambda: os.path.exists(ws.w + '/' + f.replace('sleep', 'pid')))
    t0 = time.time(); os.kill(p.pid, signal.SIGTERM)
    report(tag, ws, p, fd, 4)
# S4c: the same, signal sent to the whole process group (Ctrl-C / timeout(1) style)
ws = setup('S4c-SIGTERM-to-group-during-build', 2, body=lambda w, i: 'exit 0'); wr(ws.w + '/build.sleep', '20')
fifo = ws.w + '/js.fifo'; fd = mkfifo(fifo, 4)
p = subprocess.Popen(['/build/slip-helper/target-rev-206/debug/xtask', 'ci', '--step', 'test'], cwd=ws.w, env=ws.env({'MAKEFLAGS': f'-j --jobserver-auth=fifo:{fifo}'}),
                     stdout=subprocess.PIPE, stderr=subprocess.PIPE, start_new_session=True)
wait_for(lambda: os.path.exists(ws.w + '/build.pid')); t0 = time.time(); os.killpg(p.pid, signal.SIGTERM)
report('S4c-SIGTERM-to-group-during-build', ws, p, fd, 4)
# S9: orphaned grandchild whose leader already exited
def orphan_body(ws, i):
    if i == 0:
        return f'sleep 30 &\necho $! > "{ws.w}/pids/orphan.g1"\necho $$ > "{ws.w}/pids/s0.pid"\nexit 0'
    return SLEEPER.format(w=ws.w, name=f's{i}', traps='USR2', extra='')
ws = setup('S9-orphan-grandchild-of-exited-leader', 4, body=orphan_body); p, fd = start(ws, 4)
wait_for(lambda: count_started(ws) >= 4); time.sleep(0.5)
t0 = time.time(); os.kill(p.pid, signal.SIGTERM); report('S9-orphan-grandchild-of-exited-leader', ws, p, fd, 4)
# S9b: grandchild that escapes into its own process group / session
ws = setup("S9b-grandchild-setsid", 2, body=lambda w, i: f"echo $$ > \"{w.w}/pids/s{i}.pid\"\nsetsid sleep 30 &\necho $! > \"{w.w}/pids/s{i}.esc\"\nsleep 30"); p, fd = start(ws, 4); wait_for(lambda: count_started(ws) >= 2); time.sleep(0.5); t0 = time.time(); os.kill(p.pid, signal.SIGTERM); report("S9b-grandchild-setsid", ws, p, fd, 4)
