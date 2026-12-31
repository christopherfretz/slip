#!/usr/bin/env python3
"""The figures of one run of rename.sh, as one line and as JSON (OUT/figures.json).

    figures.py OUT [--readers FILE]     FILE gets the main files of the readers that were not `unchanged`
"""
import json
import os
import re
import sys

out = sys.argv[1]
text = open(out + '/rename.out', errors='replace').read()
err = open(out + '/rename.err', errors='replace').read()
timing = open(out + '/rename.time').read()


def num(pattern, s=text, default=None):
    m = re.search(pattern, s, re.M)
    return default if not m else float(m.group(1)) if '.' in m.group(1) else int(m.group(1))


f = {'exit': int(open(out + '/exit.txt').read().split()[1]),
     'state': (re.search(r'^state (\w+)$', text.split('\nresult ')[-1], re.M) or [0, 'none'])[1]}
h = re.search(r'Elapsed.*: (?:(\d+):)?(\d+):([\d.]+)$', timing, re.M)
f['wall_s'] = round(int(h[1] or 0) * 3600 + int(h[2]) * 60 + float(h[3]))
f['cpu_s'] = round(num(r'User time.*: ([\d.]+)', timing) + num(r'System time.*: ([\d.]+)', timing))
f['map_s'] = num(r'\[map\] done:.*?, ([\d.]+) s', err)
f['verify_s'] = num(r'\[judgment\] done:.*?, ([\d.]+) s', err)
rows = [list(map(int, x.split('\t'))) for x in open(out + '/samples.tsv') if x[0].isdigit()]
f['top_peak_mib'] = max(r[2] for r in rows)
f['worker_peak_mib'] = max(r[5] for r in rows)
f['all_peak_mib'] = max(r[6] for r in rows)
f['places'], f['files'] = num(r'^edit (\d+) in '), num(r'^edit \d+ in (\d+) file')
each = re.findall(r'^(?:line (\d+): )?renamed (\d+) places?; (\d+) written unjudged; (\d+) left', text, re.M)
whole = [e for e in each if not e[0]] or each  # a run of several renames has a line for each, and one for all
f['written_unjudged'], f['left'] = sum(int(e[2]) for e in whole), sum(int(e[3]) for e in whole)
each = [e for e in each if e[0]]
if each:
    f['names'] = [{'line': int(e[0]), 'places': int(e[1]), 'written_unjudged': int(e[2]), 'left': int(e[3])} for e in each]
    f['per_name'] = re.findall(r'^rename \d+ (.*: accepted in \d+ readers, refused in \d+)', text, re.M)
f['spellings_passed'], f['spellings_failed'] = num(r'^spellings: passed (\d+)'), num(r'^spellings: .*failed (\d+)')
readers = []
if os.path.exists(out + '/report.json'):
    r = json.load(open(out + '/report.json'))
    o = r['observers']
    by = {}
    for x in r.get('verified_by_outcome') or []:
        k = x.get('decided_by') or 'outcome'
        by[k] = by.get(k, 0) + 1
    ok = {x['observer'] for x in r.get('verified_by_outcome') or []}
    held = [x for x in r['not_verified'] if x['observer'] not in ok]
    f['readers'], f['unchanged'], f['verified'] = o['selected'], o['unchanged'], o['verified']
    f['decided'], f['not_accepted'] = by, len(held)
    readers = sorted({x['main'] for x in r['not_verified']} | {x['main'] for x in r.get('verified_by_outcome') or []})
json.dump(f, open(out + '/figures.json', 'w'), indent=1)
if '--readers' in sys.argv:
    open(sys.argv[sys.argv.index('--readers') + 1], 'w').write(''.join(x + '\n' for x in readers))
print('exit %(exit)s, state `%(state)s`; %(places)s places in %(files)s files; wall %(wall_s)s s, CPU %(cpu_s)s s '
      '(map %(map_s)s, verify %(verify_s)s); peak of the top process %(top_peak_mib)s MiB, of a worker '
      '%(worker_peak_mib)s, of all %(all_peak_mib)s' % f + '; readers: unchanged %s, by keys %s, decided %s, NOT accepted %s; '
      'written unjudged %s, left %s' % tuple(f.get(k) for k in (
          'unchanged', 'verified', 'decided', 'not_accepted', 'written_unjudged', 'left')))
