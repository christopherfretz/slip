#!/usr/bin/env python3
"""Watches the coordinating process of one `slip migrate run`, and only it.

    watch-top.py SLIP OUT [--stop-after-judgment]

OUT/perf.data: `perf record` on that process for the whole run, 50 samples a
second of CPU time, clock CLOCK_MONOTONIC. It does not follow children (they
would be the workers), so it does not follow threads started later either: the
column main_s says how much of the process's CPU that leaves out.
OUT/clock.json: what to add to that clock to get the time of day.
OUT/coordinator.tsv: every half second the time of day, its CPU seconds (user,
system), those of its main thread, threads, resident MiB and high-water mark, bytes it read and wrote
through system calls, and the number of its worker processes.
"""
import glob
import json
import os
import signal
import subprocess
import sys
import time

stop = '--stop-after-judgment' in sys.argv
slip, out = os.path.realpath(sys.argv[1]), sys.argv[2]
TICK = os.sysconf('SC_CLK_TCK')


def find():
    for p in os.listdir('/proc'):
        try:
            if p.isdigit() and os.path.realpath('/proc/%s/exe' % p) == slip:
                args = open('/proc/%s/cmdline' % p).read().split('\0')
                if args[1:3] == ['migrate', 'run'] and out + '/store' in args:
                    return int(p)
        except OSError:
            pass
    return None


t0, pid = time.time(), None
while pid is None:
    pid = find()
    if pid is None:
        if time.time() - t0 > 600:
            sys.exit('watch-top.py: no run started')
        time.sleep(0.02)
json.dump({'pid': pid, 'realtime_minus_monotonic': time.time() - time.clock_gettime(time.CLOCK_MONOTONIC)},
          open(out + '/clock.json', 'w'))
perf = subprocess.Popen(['perf', 'record', '-q', '-e', 'cpu-clock', '-F', '50', '--no-inherit', '-k', 'CLOCK_MONOTONIC',
                         '--call-graph', 'dwarf,65528', '-p', str(pid), '-o', out + '/perf.data'],
                        stdout=subprocess.DEVNULL, stderr=open(out + '/perf.err', 'w'))
f = open(out + '/coordinator.tsv', 'w', buffering=1)
f.write('time\tuser_s\tsystem_s\tmain_s\tthreads\trss_mib\thwm_mib\tread_mib\twritten_mib\tworkers\n')
base = '/proc/%d/' % pid
while True:
    try:
        st = open(base + 'stat').read().rsplit(')', 1)[1].split()
        if st[0] == 'Z':
            break
        main = open(base + 'task/%d/stat' % pid).read().rsplit(')', 1)[1].split()
        mem = dict(x.split(':', 1) for x in open(base + 'status') if ':' in x)
        io = dict(x.split(': ') for x in open(base + 'io'))
        kids = 0
        for t in os.listdir(base + 'task'):
            kids += len(open(base + 'task/%s/children' % t).read().split())
        f.write('%.2f\t%.2f\t%.2f\t%.2f\t%s\t%d\t%d\t%.1f\t%.1f\t%d\n' % (
            time.time(), int(st[11]) / TICK, int(st[12]) / TICK,
            (int(main[11]) + int(main[12])) / TICK, st[17], int(mem['VmRSS'].split()[0]) // 1024,
            int(mem['VmHWM'].split()[0]) // 1024, int(io['rchar']) / 2**20, int(io['wchar']) / 2**20, kids))
    except (OSError, KeyError, IndexError):
        if not os.path.exists(base):
            break
    if stop and glob.glob(out + '/store/runs/*/verify.*.run'):
        os.kill(pid, signal.SIGINT)
        stop = False
    time.sleep(0.5)
perf.wait()
