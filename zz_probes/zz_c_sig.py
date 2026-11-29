# WP-206 FR2 re-check: signal cases (SF-A, N-A), stale sweep, SIGKILL of the group.
import sys, os, time, signal, subprocess
sys.path.insert(0, '/build/slip-helper/zz-206c/probes')
from zz_mf2lib import *
from zz_fake import XTASK

for name, sig in [('S1-SIGTERM', signal.SIGTERM), ('S2-SIGINT', signal.SIGINT), ('S6-SIGHUP', signal.SIGHUP), ('S6b-SIGQUIT', signal.SIGQUIT)]:
    case_midrun(name + '-midrun', sig)
case_midrun('S3-SIGHUP-while-waiting-for-token', signal.SIGHUP, tokens=1, n=4, want=2)
case_midrun('S8-SIGHUP-children-trap-TERM-INT-HUP', signal.SIGHUP, traps='TERM INT HUP')
case_midrun('S8b-SIGQUIT-children-trap-TERM-INT-HUP-QUIT', signal.SIGQUIT, traps='TERM INT HUP QUIT')

# Under capped-run, N=2 (SLIP_CI_JOBS=2), SIGHUP/SIGQUIT to the pid.
CR = {'CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_RUNNER': '/Volumes/AgentWork/slip-helper/scripts/capped-run.sh', 'SLIP_TEST_RSS_CAP_KB': '6291456', 'SLIP_CI_JOBS': '2'}
for sig in (signal.SIGHUP, signal.SIGQUIT):
    case_midrun(f'C-{sig.name}-capped-run-N2', sig, tokens=4, n=4, want=2, extra_env=CR)

# N-A: signal during the cargo build, metadata, doc tests: the cargo child must die too.
for sig in (signal.SIGTERM, signal.SIGHUP):
    for tag, f in [('build', 'build.sleep'), ('metadata', 'meta.sleep'), ('doc', 'doc.sleep')]:
        tg = f'NA-{sig.name}-during-{tag}'
        ws = setup(tg, 2, body=lambda w, i: 'exit 0'); wr(ws.w + '/' + f, '20')
        if f == 'meta.sleep':
            # record the metadata pid too
            txt = open(ws.w + '/bin/cargo').read().replace('[ -f "$W/meta.sleep" ] && sleep', '[ -f "$W/meta.sleep" ] && echo $$ > "$W/build.pid" && sleep')
            wr(ws.w + '/bin/cargo', txt, 0o755)
        p, fd = start(ws, 4)
        wait_for(lambda: os.path.exists(ws.w + '/build.pid') or os.path.exists(ws.w + '/doc.pid'))
        time.sleep(0.3)
        t0 = time.time(); os.kill(p.pid, sig)
        report(tg, ws, p, fd, 4, t0)

# SF-A sweep: a stale dir of a dead pid is removed at step start; a live pid's dir is kept.
ws = setup('SW-sweep', 2, body=lambda w, i: 'exit 0')
dead = subprocess.Popen(['true']); dead.wait()
live = subprocess.Popen(['sleep', '30'])
os.makedirs(f'{ws.w}/testroot/xtask-ci-out-{dead.pid}-0/x', exist_ok=True)
wr(f'{ws.w}/testroot/xtask-ci-out-{dead.pid}-0/x/job.stdout', 'old')
os.makedirs(f'{ws.w}/testroot/xtask-ci-out-{live.pid}-3', exist_ok=True)
os.makedirs(f'{ws.w}/testroot/xtask-ci-out-00{dead.pid}-0', exist_ok=True)
os.symlink('/nonexistent', f'{ws.w}/testroot/xtask-ci-out-{dead.pid}-9')
rc, out, err = ws.run('test')
print('[SW-sweep] rc', rc, 'left:', sorted(os.listdir(ws.w + '/testroot')), 'dead', dead.pid, 'live', live.pid)
live.kill(); live.wait()

# SIGKILL of xtask mid-run, then the next run sweeps the leftover.
ws = setup('SK-sigkill-then-sweep', 4)
p, fd = start(ws, 4)
wait_for(lambda: count_started(ws) >= 4); time.sleep(0.3)
os.kill(p.pid, signal.SIGKILL); p.wait()
time.sleep(0.3)
before = sorted(os.listdir(ws.w + '/testroot'))
surv = [(n, pid) for n, pid in pids(ws) if alive(pid)]
print('[SK] after SIGKILL: tokens', fifo_count(fd), '/4; testroot', before, '; survivors', len(surv))
for n, pid in surv:
    try: os.kill(pid, signal.SIGKILL)
    except ProcessLookupError: pass
os.unlink(ws.w + '/pids/' + 's0.pid') if False else None
# second run: binaries now exit at once
for i in range(4): wr(f'{ws.w}/bins/fake_default/s{i}', '#!/bin/sh\n[ "$1" = --probe ] && exit 0\nexit 0\n', 0o755)
rc, out, err = ws.run('test')
print('[SK] second run rc', rc, 'testroot after', sorted(os.listdir(ws.w + '/testroot')))

# SIGKILL to xtask's whole process group during a cargo step (operator tool kill):
# does the cargo child (now its own group) survive?
ws = setup('PG-SIGKILL-group-during-build', 2, body=lambda w, i: 'exit 0'); wr(ws.w + '/build.sleep', '20')
fifo = ws.w + '/js.fifo'; fd = mkfifo(fifo, 4)
p = subprocess.Popen([XTASK, 'ci', '--step', 'test'], cwd=ws.w, env=ws.env({'MAKEFLAGS': f'-j --jobserver-auth=fifo:{fifo}'}),
                     stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, start_new_session=True)
wait_for(lambda: os.path.exists(ws.w + '/build.pid')); time.sleep(0.3)
os.killpg(p.pid, signal.SIGKILL); p.wait(); time.sleep(0.5)
bp = int(open(ws.w + '/build.pid').read())
print('[PG] fake cargo build pid', bp, 'alive after SIGKILL to the group:', alive(bp))
if alive(bp): os.kill(bp, signal.SIGKILL)
print('SIGDONE')
