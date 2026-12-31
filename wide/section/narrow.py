#!/usr/bin/env python3
"""The stretches in which a step was down to one worker.

    narrow.py OUT [SECONDS]     shortest stretch to print (default 60)

From OUT/rounds/run.log alone: every job writes a line at its end with its own
seconds, so its start is known to about a second, and the number of jobs
running at any time follows. Prints for each step the seconds with one worker,
and each stretch of SECONDS or more with the units that ran in it. Jobs that
were running when the run was stopped have no line and are not seen.
"""
import collections
import datetime
import re
import sys

out = sys.argv[1]
least = float(sys.argv[2]) if len(sys.argv) > 2 else 60
job = re.compile(r'^(\d\d:\d\d:\d\d) slip: \[(.*?)\] (?:map|verify|\w+) (\S+): ([\d.]+) s, cpu ([\d.]+) s, peak (\d+) MiB, (\w+)')
begin, day, last = None, 0, None
steps, order = collections.defaultdict(list), []
for line in open(out + '/rounds/run.log', errors='replace'):
    m = re.match(r'(\d\d):(\d\d):(\d\d) ', line)
    if not m:
        continue
    t = int(m[1]) * 3600 + int(m[2]) * 60 + int(m[3]) + day
    if last is not None and t < last - 43200:
        day += 86400
        t += 86400
    last = t
    begin = t if begin is None else begin
    j = job.match(line)
    if j:
        name = re.sub(r'.*?/(?:src|build)/', '', j[3])
        if j[2] not in steps:
            order.append(j[2])
        steps[j[2]].append((t - float(j[4]) - begin, t - begin, name, int(j[6]), j[7]))
clock = lambda s: str(datetime.timedelta(seconds=round(s)))  # noqa: E731
for step in order:
    edges = sorted([(a, 1, n) for a, _, n, _, _ in steps[step]] + [(b, -1, n) for _, b, n, _, _ in steps[step]],
                   key=lambda e: (e[0], e[1]))
    n, since, alone, long_ones, names = 0, None, 0.0, [], set()
    running = collections.Counter()
    for t, d, name in edges:
        if n == 1 and since is not None:
            alone += t - since
            names |= {x for x, k in running.items() if k > 0}
        running[name] += d
        n += d
        if n == 1:
            since = t if since is None else since
            stretch = stretch if since != t else t  # noqa: F821
        # A gap under 2 s between two jobs is the rounding of the log's clock.
        if n > 1 or (n == 0 and not any(0 <= e[0] - t < 2 and e[1] == 1 for e in edges)):
            if since is not None and t - stretch >= least:
                long_ones.append((stretch, t, sorted(names)))
            since, names = None, set()
        elif n == 1:
            since = t
    print('%s: %d jobs, %.0f s with one worker' % (step, len(steps[step]), alone))
    for a, b, who in long_ones:
        print('   from %s for %.0f s: %s' % (clock(a), b - a, ', '.join(who)))
