#!/usr/bin/env python3
"""Samples the memory of one `slip migrate run` by phase, and can profile it.

    watch.py SLIP STORE SAMPLES.tsv PERF_DIR|- [SECONDS]

A phase is told by the arguments of its workers (each pool run starts its
workers with the same ones). Every SECONDS (default 5) one line: the resident
memory and high-water mark of the coordinating process, the number of workers,
the largest worker, the sum. With PERF_DIR, `perf record` is attached to one
worker of each phase at a time, one after the other for as long as the phase
runs (a worker reads one unit): PERF_DIR/<n>.<phase>.<pid>.data. It never
stops or signals the run. It ends when the run has ended.
"""
import os
import subprocess
import sys
import time

FREQUENCY, STACK = '25', '65528'


def table(slip):
    found = {}
    for p in os.listdir('/proc'):
        if not p.isdigit():
            continue
        try:
            if os.path.realpath('/proc/%s/exe' % p) != slip:
                continue
            st = dict(x.split(':', 1) for x in open('/proc/%s/status' % p) if ':' in x)
            args = open('/proc/%s/cmdline' % p).read().split('\0')
            found[int(p)] = (int(st['PPid']), int(st['VmRSS'].split()[0]) // 1024,
                             int(st['VmHWM'].split()[0]) // 1024, args)
        except (OSError, KeyError, ValueError):
            continue
    return found


def phase(args):
    """The phase of a worker, from its arguments."""
    def after(flag):
        return os.path.basename(args[args.index(flag) + 1]) if flag in args[:-1] else ''
    if any(a.startswith('--verify') for a in args):
        return 'verify'
    where = after('--migrate-sites-dir')
    if '--migrate-basis' in args:
        return 'plan' + ('-' + where if where.startswith('placement') else '')
    if '--survey-cover-records' in args:
        return 'survey0'
    if where:
        return 'facts-' + where
    return 'plain'


def main():
    slip, store, out, perf = sys.argv[1:5]
    every = float(sys.argv[5]) if len(sys.argv) > 5 else 5
    slip, t0, seen, last, n = os.path.realpath(slip), time.time(), False, 0, 0
    recorder = None
    f = open(out, 'w', buffering=1)
    f.write('second\tphase\tcoordinator_rss_mib\tcoordinator_hwm_mib\tworkers\t'
            'largest_worker_rss_mib\tlargest_worker_hwm_mib\tall_slip_rss_mib\n')
    while True:
        t = table(slip)
        top = [p for p, v in t.items() if store in v[3] and 'migrate' in v[3] and v[0] not in t]
        if not top:
            if seen or time.time() - t0 > 600:
                break
            time.sleep(0.5)
            continue
        seen, c = True, top[0]
        workers = {p: v for p, v in t.items() if v[0] == c}
        name = phase(next(iter(workers.values()))[3]) if workers else 'coordinator'
        if perf != '-' and workers and (recorder is None or recorder.poll() is not None):
            pid = min(workers)
            n += 1
            recorder = subprocess.Popen(
                ['perf', 'record', '-q', '-F', FREQUENCY, '--call-graph', 'dwarf,' + STACK, '-p', str(pid),
                 '-o', '%s/%03d.%s.%d.data' % (perf, n, phase(workers[pid][3]), pid)],
                stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        if time.time() - last >= every:
            last = time.time()
            w = list(workers.values())
            f.write('%d\t%s\t%d\t%d\t%d\t%d\t%d\t%d\n' % (
                last - t0, name, t[c][1], t[c][2], len(w), max([x[1] for x in w] or [0]),
                max([x[2] for x in w] or [0]), t[c][1] + sum(x[1] for x in w)))
        time.sleep(1)
    if recorder:
        recorder.wait()


main()
