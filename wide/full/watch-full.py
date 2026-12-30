#!/usr/bin/env python3
"""Watches one `slip migrate run`: its top (coordinating) process closely, its workers roughly.

    watch-full.py SLIP OUT STOP_AT     STOP_AT: time of day in seconds, 0 for never

After wide/top/watch-top.py of probes/wide-top; the same coordinator.tsv, so its
steps.py reads it. It adds the workers, the machine and the stop.
OUT/perf.data: the top process alone, 20 samples a second of CPU time. Threads
started later are not in it (their share is what main_s leaves out).
OUT/coordinator.tsv: once a second the time of day, CPU seconds (user, system),
those of the main thread, threads, resident MiB, high-water mark, MiB read and
written through system calls, worker processes.
OUT/samples.tsv: every 5 s the phase (from the workers' arguments), the
resident MiB of the top process, workers, those of them in state R, the largest
worker, the largest high-water mark, the sum of all, the container's memory
without what the kernel can take back.
At STOP_AT the top process gets SIGINT, and SIGKILL for all of its tree 120 s later.
"""
import json
import os
import signal
import subprocess
import sys
import time

slip, out, stop_at = os.path.realpath(sys.argv[1]), sys.argv[2], float(sys.argv[3])
TICK = os.sysconf('SC_CLK_TCK')


def argv(p):
    return open('/proc/%s/cmdline' % p).read().split('\0')


def find():
    for p in os.listdir('/proc'):
        try:
            if p.isdigit() and os.path.realpath('/proc/%s/exe' % p) == slip:
                a = argv(p)
                if a[1:3] == ['migrate', 'run'] and out + '/store' in a:
                    return int(p)
        except OSError:
            pass
    return None


def phase(args):
    """The phase of a worker, from its arguments (as wide/profile/watch.py)."""
    def after(flag):
        return os.path.basename(args[args.index(flag) + 1]) if flag in args[:-1] else ''
    if any(a.startswith('--verify') for a in args):
        return 'verify'
    where = after('--migrate-sites-dir')
    if '--migrate-basis' in args:
        return 'plan' + ('-' + where if where.startswith('placement') else '')
    if '--survey-cover-records' in args:
        return 'survey0'
    return 'facts-' + where if where else 'plain'


def children(pid):
    kids = []
    for t in os.listdir('/proc/%d/task' % pid):
        try:
            kids += open('/proc/%d/task/%s/children' % (pid, t)).read().split()
        except OSError:
            pass
    return kids


def status(p):
    d = dict(x.split(':', 1) for x in open('/proc/%s/status' % p) if ':' in x)
    return int(d['VmRSS'].split()[0]) // 1024, int(d['VmHWM'].split()[0]) // 1024, d['State'].split()[0], d['Threads'].strip()


def container():
    try:
        stat = dict(x.split() for x in open('/sys/fs/cgroup/memory.stat'))
        return (int(open('/sys/fs/cgroup/memory.current').read()) - int(stat['inactive_file'])) >> 20
    except (OSError, KeyError):
        return 0


t0, pid = time.time(), None
while pid is None:
    pid = find()
    if pid is None:
        if time.time() - t0 > 600:
            sys.exit('watch-full.py: no run started')
        time.sleep(0.02)
json.dump({'pid': pid, 'realtime_minus_monotonic': time.time() - time.clock_gettime(time.CLOCK_MONOTONIC)},
          open(out + '/clock.json', 'w'))
perf = subprocess.Popen(['perf', 'record', '-q', '-e', 'cpu-clock', '-F', '20', '--no-inherit', '-k', 'CLOCK_MONOTONIC',
                         '--call-graph', 'dwarf,65528', '-p', str(pid), '-o', out + '/perf.data'],
                        stdout=subprocess.DEVNULL, stderr=open(out + '/perf.err', 'w'))
f = open(out + '/coordinator.tsv', 'w', buffering=1)
f.write('time\tuser_s\tsystem_s\tmain_s\tthreads\trss_mib\thwm_mib\tread_mib\twritten_mib\tworkers\n')
g = open(out + '/samples.tsv', 'w', buffering=1)
g.write('time\tphase\ttop_rss_mib\tworkers\trunning\tlargest_worker_rss_mib\tlargest_worker_hwm_mib\tall_slip_rss_mib\tcontainer_mib\n')
base, last, asked = '/proc/%d/' % pid, 0, 0
while True:
    now, kids = time.time(), []
    try:
        st = open(base + 'stat').read().rsplit(')', 1)[1].split()
        if st[0] == 'Z':
            break
        main = open(base + 'task/%d/stat' % pid).read().rsplit(')', 1)[1].split()
        rss, hwm, _, threads = status(pid)
        io = dict(x.split(': ') for x in open(base + 'io'))
        kids = children(pid)
        f.write('%.2f\t%.2f\t%.2f\t%.2f\t%s\t%d\t%d\t%.1f\t%.1f\t%d\n' % (
            now, int(st[11]) / TICK, int(st[12]) / TICK, (int(main[11]) + int(main[12])) / TICK, threads, rss, hwm,
            int(io['rchar']) / 2**20, int(io['wchar']) / 2**20, len(kids)))
        if now - last >= 5:
            last, rows, name = now, [], 'alone'
            for k in kids:
                try:
                    rows.append(status(k))
                    name = phase(argv(k))
                except (OSError, KeyError, ValueError):
                    pass
            g.write('%.1f\t%s\t%d\t%d\t%d\t%d\t%d\t%d\t%d\n' % (
                now, name, rss, len(rows), sum(r[2] == 'R' for r in rows), max([r[0] for r in rows] or [0]),
                max([r[1] for r in rows] or [0]), rss + sum(r[0] for r in rows), container()))
    except (OSError, KeyError, IndexError, ValueError):
        if not os.path.exists(base):
            break
    if stop_at and now >= stop_at and not asked:
        asked = now
        open(out + '/stopped', 'w').write('%.1f\n' % now)
        os.kill(pid, signal.SIGINT)
    if asked and now > asked + 120:
        for k in kids + [pid]:
            try:
                os.kill(int(k), signal.SIGKILL)
            except OSError:
                pass
    time.sleep(1)
perf.wait()
