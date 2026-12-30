#!/usr/bin/env python3
"""The coordinating process of one run, step by step, from what run.sh left.

    steps.py SLIP OUT [--tree DEPTH] [--percent P] [--top N] [--gap K]

From wide/top/steps.py of probes/wide-top; added: a phase that was cut off has no
record in the store, it is taken from the worker count of coordinator.tsv and
named `cut`; --gap alone; the stacks are decoded in eight parts at the same time.

1. Every worker phase the store records and every stretch between two of them
   (the process then works alone): wall, the process's own CPU, share of one
   core, most threads, MiB read and written through system calls, resident
   memory at its end, samples.
2. For the whole run, for the piece number K, or (--gap alone) for all the
   stretches in which the process works alone together: self and inclusive time of the
   functions, and with --tree the call tree with every node of P percent or more.
The stacks are decoded once and kept in OUT/stacks.json.
"""
import bisect
import collections
import glob
import json
import multiprocessing
import os
import re
import subprocess
import sys

args = sys.argv[1:]
slip, out = args[:2]
opt = {'--tree': 0, '--percent': 2.0, '--top': 25, '--gap': None}
for k, v in zip(args[2::2], args[3::2]):
    opt[k] = type(opt[k])(v) if opt[k] is not None else v
tree, percent, top, only = opt['--tree'], opt['--percent'], opt['--top'], opt['--gap']


def clean(s):
    s = re.sub(r'\.llvm\.\d+.*$', '', s)
    s = re.sub(r'\+0x[0-9a-f]+$', '', s)
    return re.sub(r'::h[0-9a-f]{16}$', '', s)


PARTS = 8


def decode(a, b, shift):
    """The samples of one slice of the recording."""
    names, index, rows, head, stack = [], {}, [], None, []
    p = subprocess.Popen(['perf', 'script', '--no-inline', '-F', 'tid,time,ip,sym', '--time', '%.6f,%.6f' % (a, b),
                          '-i', out + '/perf.data'],
                         stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True, errors='replace')
    for line in p.stdout:
        words = line.split(None, 1)
        if not words:
            if head:
                rows.append(head + [stack[::-1]])
            head, stack = None, []
        elif head is None:
            head = [float(words[1].strip().rstrip(':')) + shift, int(words[0])]
        else:
            f = clean(words[1].strip()) if len(words) > 1 else '[unknown]'
            if f == '[unknown]' and int(words[0], 16) >> 63:
                f = '[kernel]'
            if f not in index:
                index[f] = len(names)
                names.append(f)
            if not (f == '[kernel]' and stack and stack[-1] == index[f]):
                stack.append(index[f])
    if head:
        rows.append(head + [stack[::-1]])
    return rows, names


def stacks():
    """[[time of day, thread, [function index, outermost first]]], names."""
    kept = out + '/stacks.json'
    if os.path.exists(kept):
        return json.load(open(kept))
    shift = json.load(open(out + '/clock.json'))['realtime_minus_monotonic']
    first, end = times[0] - shift - 5, times[-1] - shift + 5
    step = (end - first) / PARTS
    names, index, rows = [], {}, []
    with multiprocessing.Pool(PARTS) as pool:
        for part, own in pool.starmap(decode, [(first + k * step, first + (k + 1) * step - 1e-6, shift)
                                               for k in range(PARTS)]):
            for f in own:
                if f not in index:
                    index[f] = len(names)
                    names.append(f)
            rows += [[t, tid, [index[own[i]] for i in stack]] for t, tid, stack in part]
    json.dump([rows, names], open(kept, 'w'))
    return rows, names


phases = []
for f in glob.glob(out + '/store/runs/*/*.run'):
    phase, r, started = os.path.basename(f).split('.')[:3]
    d = json.loads(subprocess.run([slip, 'dump', f], check=True, capture_output=True).stdout)
    start = int(started) / 1e9
    jobs = d['sections'].get('jobs', [])
    phases.append((start, start + int(d['sections']['run']['wall_ns']) / 1e9, '%s.%s' % (phase, r), len(jobs)))
phases.sort()
watch = [[float(x) for x in line.split('\t')] for line in open(out + '/coordinator.tsv').read().split('\n')[1:] if line]
times = [w[0] for w in watch]
last = max([p[1] for p in phases] or [0])
tail = [w[0] for w in watch if w[0] > last + 2 and w[9] > 0]
if len(tail) > 5:
    phases.append((tail[0], tail[-1], 'cut', 0))


def at(t, column):
    i = bisect.bisect(times, t)
    if i == 0 or i == len(times):
        return watch[min(i, len(times) - 1)][column]
    a, b = watch[i - 1], watch[i]
    return a[column] + (b[column] - a[column]) * (t - a[0]) / (b[0] - a[0])


pieces, end = [], times[0]
for a, b, name, jobs in phases:
    if a > end:
        pieces.append((end, a, 'alone', 0))
    pieces.append((max(a, end), max(b, end), name, jobs))
    end = max(end, b)
pieces.append((end, times[-1], 'alone', 0))
rows, names = stacks()
print('no\tphase\tunits\tstart\twall_s\tcpu_s\tmain_thread_s\tcore_%\tthreads\tread_mib\twritten_mib\trss_mib_at_end\tsamples')
total = collections.Counter()
for k, (a, b, name, jobs) in enumerate(pieces):
    cpu = at(b, 1) + at(b, 2) - at(a, 1) - at(a, 2)
    inside = [w for w in watch if a <= w[0] <= b]
    n = sum(a <= r[0] < b for r in rows)
    if name == 'alone':
        total['wall'] += b - a
        total['cpu'] += cpu
    print('%d\t%s\t%s\t%.1f\t%.1f\t%.1f\t%.1f\t%.0f\t%d\t%.0f\t%.0f\t%d\t%d' % (
        k, name, jobs or '', a - times[0], b - a, cpu, at(b, 3) - at(a, 3), 100 * cpu / max(b - a, .01),
        max([w[4] for w in inside] or [0]), at(b, 7) - at(a, 7), at(b, 8) - at(a, 8), at(b, 5), n))
quiet = sum(b[0] - a[0] for a, b in zip(watch, watch[1:]) if not a[9] and not b[9])
print('all\t\t\t\t%.1f\t%.1f\nalone\t\t\t\t%.1f\t%.1f\nno worker process\t\t\t\t%.1f\npeak MiB\t%d' % (
    times[-1] - times[0], watch[-1][1] + watch[-1][2], total['wall'], total['cpu'], quiet, max(w[6] for w in watch)))

if only is not None:
    chosen = [p[:2] for k, p in enumerate(pieces) if (p[2] == 'alone' if only == 'alone' else k == int(only))]
    rows = [r for r in rows if any(a <= r[0] < b for a, b in chosen)]
unknown = names.index('[unknown]') if '[unknown]' in names else -1
skip = re.compile(r'^(_start|__libc_start|main$|std::rt::|std::sys::backtrace|core::ops::function::FnOnce)')
incl, leaf, root, n = collections.Counter(), collections.Counter(), {}, len(rows)
for _, _, stack in rows:
    s = [names[i] for i in stack if i != unknown]
    s = [f for f in s if not skip.match(f)]
    if not s:
        continue
    leaf[s[-1]] += 1
    incl.update(set(s))
    node = root
    for f in s[:tree]:
        child = node.setdefault(f, [0, {}])
        child[0] += 1
        node = child[1]


def whose(f):
    m = re.search(r'\b(slip|kiln)_\w+::', f)
    return {'slip': 'Slip', 'kiln': 'front end'}[m[1]] if m else 'kernel' if f == '[kernel]' else \
        'allocator' if re.search(r'malloc|free|calloc|alloc', f) else 'library'


print('\n%d samples\nself:' % n)
for f, c in leaf.most_common(top):
    print('  %5.1f %%  %-9s %s' % (100 * c / n, whose(f), f[:170]))
print('inclusive:')
for f, c in incl.most_common(top * 2):
    print('  %5.1f %%  %-9s %s' % (100 * c / n, whose(f), f[:170]))


def show(node, depth):
    for f, (c, sub) in sorted(node.items(), key=lambda x: -x[1][0]):
        if 100 * c >= n * percent:
            print('%5.1f %s%s' % (100 * c / n, '  ' * depth, f[:150]))
            show(sub, depth + 1)


if tree:
    print('tree:')
    show(root, 0)
