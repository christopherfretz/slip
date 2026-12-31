#!/usr/bin/env python3
"""Every step of a run in order, beside the first section's, from the run's own log.

    steps.py OUT [SECTION_STEPS SECTION_TIMES]

Reads OUT/rounds/run.log (each step's start and end with the time of day, each
job with its CPU seconds and peak) and OUT/samples.tsv (every 10 s), so a run
that was stopped has its last step in the table too, marked `cut`.
SECTION_STEPS is wide/section/analysis/steps.md: its first table gives the same
step's wall seconds and CPU seconds a unit; SECTION_TIMES is run-times.txt
beside it, for the steps the top process does alone (summed there, so the
mean of one). `x4` is the wall time over four times the section's.
Prints: the table of steps, the steps without workers summed by kind, the
memory of each step from the samples, and the largest jumps of the top process.
"""
import collections
import datetime
import re
import sys

out = sys.argv[1]
section, alone = collections.defaultdict(list), {}
if len(sys.argv) > 3:
    for line in open(sys.argv[2]):
        c = [x.strip() for x in line.split('|')[1:-1]]
        if line.startswith('| # | Step | Cores'):
            break
        if len(c) == 11 and c[0].isdigit():
            section[c[1]].append((float(c[3]), float(c[6]), int(c[4])))
    t = collections.defaultdict(dict)
    for line in open(sys.argv[3]):
        m = re.match(r'step (\w+) (times|wall_ms) +(\d+)$', line)
        if m:
            t[m[1]][m[2]] = int(m[3])
    alone = {k: v['wall_ms'] / 1000 / v['times'] for k, v in t.items() if v.get('times')}

begin = datetime.datetime.strptime(
    re.search(r'started (\d{4}-\d\d-\d\d \d\d:\d\d:\d\d) UTC', open(out + '/rounds/run.log', errors='replace').readline())[1],
    '%Y-%m-%d %H:%M:%S').replace(tzinfo=datetime.timezone.utc)
t0, day, last = begin.timestamp(), 0, None
steps, by_name = [], {}
line_re = re.compile(r'^(\d\d):(\d\d):(\d\d) slip: \[(.*?)\] (.*)')
job_re = re.compile(r'(?:map|verify|\w+) (\S+): ([\d.]+) s, cpu ([\d.]+) s, peak (\d+) MiB, (\w+)')
for line in open(out + '/rounds/run.log', errors='replace'):
    m = line_re.match(line)
    if not m:
        continue
    t = int(m[1]) * 3600 + int(m[2]) * 60 + int(m[3]) + day
    if last is not None and t < last - 43200:
        day, t = day + 86400, t + 86400
    last = t
    at = t - (begin.hour * 3600 + begin.minute * 60 + begin.second)
    name, text = m[4], m[5]
    if text.startswith('start'):
        n = re.match(r'start: (\d+) (\w+)', text)
        s = dict(name=name, start=at, end=None, wall=None, n=int(n[1]) if n else None, jobs=[], top=None, notes=[], seen=at)
        steps.append(s)
        by_name[name] = s
        continue
    s = by_name.get(name)
    if s is None:
        continue
    s['seen'] = at
    j = job_re.match(text)
    if j:
        s['jobs'].append((re.sub(r'.*?/(?:src|build)/', '', j[1]), float(j[2]), float(j[3]), int(j[4]), j[5]))
    elif text.startswith(('done:', 'failed:')):
        w = re.search(r'([\d.]+) s, top process (\d+) MiB', text)
        s.update(end=at, wall=float(w[1]) if w else at - s['start'], top=int(w[2]) if w else None, ended=text.split(':')[0])
    elif 'top process' in text:
        s['top'] = int(re.search(r'top process (\d+) MiB', text)[1])
    elif text.startswith('waited '):
        w = re.match(r'waited ([\d.]+) s for the memory budget, (\d+) running', text)
        if w:
            s.setdefault('waits', []).append((float(w[1]), int(w[2])))
    elif 'still running' not in text:
        s['notes'].append(text)
total = max(s['seen'] for s in steps)
for s in steps:
    if s['wall'] is None:
        s.update(wall=s['seen'] - s['start'], ended='cut')

rows = []
offset = None
for line in open(out + '/samples.tsv'):
    if line[:1].isdigit():
        rows.append([int(x) for x in line.split('\t')])
result = open(out + '/result.txt').read()
m = re.search(r'^start .*, (\d+)$', result, re.M)
offset = int(m[1]) - t0 if m else 0  # the watcher's second 0, in seconds of the run


def within(s):
    a, b = s['start'], s['end'] if s['end'] is not None else s['seen'] + 30
    return [r for r in rows if a <= r[0] + offset <= b]


nth = collections.Counter()
print('| Step | From minute | Wall, s | Units or items | CPU s a unit | Slowest / mean | Workers at once | '
      'Top process at its end, MiB | First section: wall, s; CPU s a unit | Wall / 4 x section |')
print('|' + '---|' * 10)
kinds = collections.OrderedDict()
for s in steps:
    base = re.sub(r' \d+(?=$|, )', '', s['name'])
    cpu = collections.Counter()
    for u, _, c, _, _ in s['jobs']:
        cpu[u] += c
    s['cpu'] = cpu
    old = section.get(s['name']) or []
    k = nth[s['name']]
    nth[s['name']] += 1
    old = old[min(k, len(old) - 1)] if old else None
    if not s['jobs']:
        key = re.sub(r'_+', '_', re.sub(r'\W', '_', base).strip('_')).replace('definition_sets_re_read', 'definition_sets_reread')
        old_wall = alone.get(key)
        kinds.setdefault(base, []).append((s['wall'], s['top'], old_wall))
        if s['wall'] < 1 and s['ended'] == 'done':
            continue
        text, ratio = ('%.1f; -' % old_wall if old_wall is not None else '-'), (s['wall'] / 4 / old_wall if old_wall else None)
    else:
        text, ratio = ('%.0f; %.1f' % old[:2] if old else '-'), (s['wall'] / 4 / old[0] if old and old[0] else None)
        if old and old[2] < 300:
            ratio = None  # rediscover: a few units each time
    mean = sum(cpu.values()) / len(cpu) if cpu else 0
    w = max([r[3] for r in within(s)] or [0])
    print('| %s%s | %.1f | %.0f | %s | %s | %s | %s | %s | %s | %s |' % (
        s['name'], '' if s['ended'] == 'done' else ' (**%s**, %d finished)' % (s['ended'], len(cpu)), s['start'] / 60, s['wall'],
        '{:,}'.format(s['n']) if s['n'] is not None else '-', '%.1f' % mean if cpu else '-',
        '%.1f' % (max(cpu.values()) / mean) if cpu and mean else '-', w or '-', s['top'], text,
        '%.2f' % ratio if ratio is not None else '-'))
print('\nlast line of the log at minute %.1f' % (total / 60))

print('\nThe steps the top process does without a unit of its own in the log, summed:\n')
print('| Step | Times | Wall, s | Largest, s | First section, mean of one, s |')
print('|---|---|---|---|---|')
whole = 0
for k, v in sorted(kinds.items(), key=lambda x: -sum(y[0] for y in x[1])):
    whole += sum(y[0] for y in v)
    print('| %s | %d | %.1f | %.1f | %s |' % (k, len(v), sum(y[0] for y in v), max(y[0] for y in v),
                                           '%.1f' % v[0][2] if v[0][2] is not None else '-'))
print('| all | | %.0f | | |' % whole)

print('\nMemory of each step from the samples (every 10 s), GiB:\n')
print('| Step | From minute | Samples | Workers, largest sum | Workers and top process | Container less file cache | '
      'Largest worker | Five largest by the log | Units not completed at a start |')
print('|---|---|---|---|---|---|---|---|---|')
for s in steps:
    r = within(s)
    if s['wall'] < 5 and not s['jobs']:
        continue
    peak = lambda f: '%.1f' % (max(map(f, r)) / 1024) if r else '-'  # noqa: E731
    ends = collections.Counter(j[4] for j in s['jobs'] if j[4] not in ('ok', 'diagnosed'))
    print('| %s | %.1f | %d | %s | %s | %s | %s | %s | %s |' % (
        s['name'], s['start'] / 60, len(r), peak(lambda x: x[6] - x[1]), peak(lambda x: x[6]), peak(lambda x: x[7]),
        peak(lambda x: x[5]), ', '.join('%.1f' % (p / 1024) for p in sorted((j[3] for j in s['jobs']), reverse=True)[:5]) or '-',
        dict(ends) or 0))

print('\nThe largest jumps of the top process between two samples:\n')
jumps = sorted(((b[1] - a[1], a[0] + offset, b[0] + offset, a[1], b[1]) for a, b in zip(rows, rows[1:])), reverse=True)[:8]
for d, a, b, x, y in jumps:
    during = [s['name'] for s in steps if s['start'] <= b and (s['end'] if s['end'] is not None else s['seen'] + 30) >= a]
    print('- +%d MiB (%d -> %d) at minute %.1f to %.1f, during: %s' % (d, x, y, a / 60, b / 60, ', '.join(during)))
print('\nFolds and images:\n')
for s in steps:
    for n in s['notes']:
        if not re.match(r'\d+ of \d+', n):
            print('- minute %.1f, %s: %s' % (s['start'] / 60, s['name'], n[:200]))
print('\nStarts that waited for the memory budget:\n')
print('| Step | From minute | Starts that waited | Waited, s in all | Workers then running |\n|---|---|---|---|---|')
for s in steps:
    w = s.get('waits')
    if w:
        print('| %s | %.1f | %d | %.0f | %d to %d |' % (s['name'], s['start'] / 60, len(w), sum(x[0] for x in w), min(x[1] for x in w), max(x[1] for x in w)))
