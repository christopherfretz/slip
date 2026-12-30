#!/usr/bin/env python3
"""The report of one section run, from its output directory.

    report.py OUT        prints the figures and writes OUT/report.md

`counts.py` of the kit prints numbers only. This adds the first error of each
unit that did not parse, the words of each plan gap and one example of each
kind of item. Paths are printed below ROOT, so the text may be published for
public code.
"""
import collections
import glob
import json
import os
import re
import sys

out = sys.argv[1]


def text(name):
    try:
        return open(os.path.join(out, name), errors='replace').read()
    except OSError:
        return ''


def load(name):
    try:
        return json.loads(text(name))
    except ValueError:
        return {}


def timed(name):
    t = text(name)
    cpu = sum(float(m) for m in re.findall(r'(?:User|System) time \(seconds\): ([\d.]+)', t))
    m = re.search(r'Elapsed .*: ([\d:.]+)\n', t)
    wall = 0.0
    for part in (m.group(1).split(':') if m else []):
        wall = wall * 60 + float(part)
    return wall, cpu


owned = text('owned.txt').split('\n')[0]
root = owned.split('/src/')[0] + '/' if '/src/' in owned else '/nowhere/'


def short(s):
    return str(s).replace(root, '').replace(out + '/', 'OUT/')


def shape(message):
    m = re.sub(r"'[^']*'", "'…'", message)
    m = re.sub(r'\S*/\S+', '<path>', m)
    return re.sub(r'\d+', 'N', m)[:160]


lines = []
say = lines.append

# The units that did not parse.
refused = []
for line in text('parse.err').splitlines():
    m = re.match(r'slip: (diagnosed|rejected|failed): (.*?): (.*)', line)
    if m:
        refused.append((m.group(1), short(m.group(2)), short(m.group(3))))
groups = collections.defaultdict(list)
for status, unit, message in refused:
    groups[(status, shape(message))].append((unit, message))

# The memory.
# A watcher started again during the run writes samples-2.tsv and so on.
rows = [x.split('\t') for f in sorted(glob.glob(os.path.join(out, 'samples*.tsv')))
        for x in text(os.path.basename(f)).splitlines()[1:] if not x.startswith('#')]
peak = lambda i: max([int(r[i]) for r in rows] or [0]) / 1024  # noqa: E731

s, c = load('summary.json'), load('rounds/conflicts.json')
items = c.get('items') or []
readers = c.get('readers') or {}
if readers:
    readers = '%s accepted / %s refused / %s not parsed / %s without a verdict, of %s' % tuple(
        readers.get(k) for k in ('accepted', 'refused', 'not_parsed', 'no_verdict', 'total'))
elif s.get('emitted_readers'):
    e = s['emitted_readers']
    readers = '%s accepted / %s refused, of %s' % (
        e.get('decided_by_records', 0) + e.get('accepted_undecided', 0), e.get('refused'), e.get('readers'))
else:
    readers = 'none judged'
survey, pass_ = timed('parse.time'), timed('migrate.time')
result = text('result.txt')
status = re.search(r'pass: exit (\d+)', result)
classes = collections.Counter(i.get('class') for i in items)
gaps = [i for i in items if i.get('class') == 'plan']

head = ('section run %s, %s units: ended %s, %s, survey %.1f min, whole pass %.1f min, CPU %.1f h, '
        'coordinating process peak %.2f GiB, largest worker %.2f GiB; units that did not parse: %d; plan gaps: %s; '
        'readers: %s; list items by class: %s' % (
            re.search(r'section (\S+):', result).group(1) if 'section ' in result else '?',
            (re.search(r': (\d+) units', result) or [0, '?'])[1],
            'exit ' + status.group(1) if status else 'no exit', s.get('stop_reason', 'no summary'),
            survey[0] / 60, pass_[0] / 60, (survey[1] + pass_[1]) / 3600, peak(2), peak(5), len(refused),
            s.get('plan_gaps', len(gaps) if c or s else 'not known'), readers,
            dict(classes) or ('none' if c or s else 'not known')))
say(head)
say('CPU: survey %.0f s, pass %.0f s; largest sum of all slip processes %.2f GiB (sampled)' % (
    survey[1], pass_[1], peak(6)))

say('\n## Units that did not parse: %d\n' % len(refused))
for (st, sh), us in sorted(groups.items(), key=lambda x: -len(x[1])):
    say('- %d × %s: `%s`' % (len(us), st, sh))
    say('  - for example `%s`: `%s`' % (us[0][0], us[0][1][:400]))

say('\n## Plan gaps: %d\n' % len(gaps))
for i in gaps:
    say('- `%s` at `%s`' % (short(i.get('message', ''))[:600], short(json.dumps(i.get('place')))))

say('\n## Items by class, kind and label (items / readers summed over items), one example each\n')
kinds = collections.defaultdict(list)
for i in items:
    kinds[(i.get('class'), i.get('kind'), i.get('label'), i.get('order'))].append(i)


def blocks(i):
    return (i.get('readers') or {}).get('count') or 0


for k, v in sorted(kinds.items(), key=lambda x: -sum(map(blocks, x[1]))):
    top = max(v, key=blocks)
    say('- %s: %d / %d' % (' '.join(map(str, k)), len(v), sum(map(blocks, v))))
    names = [e.get('name') or '?' for e in top.get('entities') or [] if isinstance(e, dict)][:3]
    say('  - `%s` at `%s`; %s' % (short(top.get('message', ''))[:400], short(json.dumps(top.get('place')))[:300],
                                  ', '.join('`%s`' % n for n in names)))

with open(os.path.join(out, 'report.md'), 'w') as f:
    f.write('\n'.join(lines) + '\n')
print(head)
