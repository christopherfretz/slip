#!/usr/bin/env python3
"""Samples the memory of one `slip rename` (wide/watch.py with another command word).

    watch.py SLIP STORE SAMPLES.tsv PID_FILE STOP_AFTER_MINUTES [SECONDS]

The coordinating process is the `slip` process that names STORE and has no
`slip` parent; the workers are the `slip` processes below it. Resident memory
is VmRSS; `hwm` is each process's own high-water mark (VmHWM), so a peak
between two samples is seen while the process lives. STOP_AFTER_MINUTES 0
means never; else SIGTERM goes to the coordinating process at that time.
The program ends when the run has ended.
"""
import os
import signal
import sys
import time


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
            found[int(p)] = (int(st['PPid']), int(st['VmRSS'].split()[0]), int(st['VmHWM'].split()[0]), args)
        except (OSError, KeyError, ValueError):
            continue
    return found


def container():
    try:
        now = int(open('/sys/fs/cgroup/memory.current').read())
        stat = dict(x.split() for x in open('/sys/fs/cgroup/memory.stat'))
        return (now - int(stat['inactive_file'])) // 1048576
    except (OSError, KeyError, ValueError):
        return -1


def main():
    slip, store, out, pid_file, stop_after = sys.argv[1:6]
    every = float(sys.argv[6]) if len(sys.argv) > 6 else 60
    slip, t0, seen, told = os.path.realpath(slip), time.time(), 0, False
    f = open(out, 'w', buffering=1)
    f.write('second\tcoordinator_rss_mib\tcoordinator_hwm_mib\tworkers\tlargest_worker_rss_mib\t'
            'largest_worker_hwm_mib\tall_slip_rss_mib\tcontainer_less_inactive_file_mib\n')
    while True:
        t = table(slip)
        top = [p for p, (pp, _, _, a) in t.items() if store in a and 'rename' in a and pp not in t]
        if top:
            seen += 1
            c = top[0]
            if seen == 1:
                open(pid_file, 'w').write('%d\n' % c)
            under, grew = {c}, True
            while grew:
                more = {p for p, v in t.items() if v[0] in under} - under
                under |= more
                grew = bool(more)
            w = [t[p] for p in under - {c}]
            f.write('%d\t%d\t%d\t%d\t%d\t%d\t%d\t%d\n' % (
                time.time() - t0, t[c][1] // 1024, t[c][2] // 1024, len(w), max([x[1] for x in w] or [0]) // 1024,
                max([x[2] for x in w] or [0]) // 1024, sum(t[p][1] for p in under) // 1024, container()))
            if float(stop_after) and time.time() - t0 > 60 * float(stop_after) and not told:
                told = True
                os.kill(c, signal.SIGTERM)
                f.write('# SIGTERM sent at %d s\n' % (time.time() - t0))
        elif seen or time.time() - t0 > 600:
            return
        time.sleep(every if seen else 1)


main()
