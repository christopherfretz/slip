#!/usr/bin/env python3
"""Each judgment of a run by reader state, and what the search did between them.

    judgments.py OUT ROOT

Reads OUT/rounds/run.log (steps, folds and judgments with the minute), the
judgment files OUT/rounds/site-ladders-*.json, and OUT/summary.json when the
run wrote it. Refused and not parsed are DISTINCT readers of the refutations
(`diagnostic` = the image does not parse); a refutation without a reader is not
counted as one. Readers accepted = all readers less these.
"""
import collections
import glob
import json
import os
import re
import sys

out, root = os.path.realpath(sys.argv[1]), os.path.realpath(sys.argv[2])
short = lambda x: str(x).replace(root + '/', '').replace(out + '/', 'OUT/')  # noqa: E731
begin = None
print('| Minute | Line of the log |\n|---|---|')
for line in open(out + '/rounds/run.log', errors='replace'):
    m = re.match(r'(\d\d):(\d\d):(\d\d) slip: \[(.*?)\] (.*)', line)
    if not m:
        continue
    t = int(m[1]) * 3600 + int(m[2]) * 60 + int(m[3])
    if begin is None:
        begin = t
    if re.match(r'(judgment|fold|image|list|plan|compiled|publication|reduce)', m[4]) and re.match(r'(start|done|failed)', m[5]):
        print('| %.1f | %s: %s |' % (((t - begin) % 86400) / 60, m[4], short(m[5])[:160]))
print()
last = None
for path in sorted(glob.glob(out + '/rounds/site-ladders-*.json')):
    d = json.load(open(path))
    s = d.get('site_ladders') or d
    blame = (s.get('blame') or [{}])[-1]
    ref = blame.get('refutations') or []
    parsed = {r['reader'] for r in ref if r.get('reason') != 'diagnostic' and r.get('reader')}
    bad = {r['reader'] for r in ref if r.get('reason') == 'diagnostic'}
    pins = len(s.get('pins') or [])
    silent = set(blame.get('no_verdict') or [])
    print('%s: map round %s, verify round %s, readers not parsed %d, refused otherwise %d, cut short %d (%d of them not among the others), pins %d, openings not written %d' % (
        os.path.basename(path), d.get('map_round'), d.get('verify_round'), len(bad), len(parsed - bad),
        len(silent), len(silent - bad - parsed), pins,
        len(s.get('unwritten_openings') or [])))
    now = collections.Counter((r.get('reason'), (r.get('evidence') or {}).get('message') or (r.get('evidence') or {}).get('kind')) for r in ref)
    for (a, b), n in now.most_common(6):
        print('    %6d %s: %s' % (n, a, short(b)[:140]))
    if last is not None:
        print('    distinct readers not parsed: %+d against the judgment before' % (len(bad) - last))
    last = len(bad)
if os.path.exists(out + '/summary.json'):
    s = json.load(open(out + '/summary.json'))
    print('\nstop %s' % s.get('stop_reason'))
    for r in s.get('rounds') or []:
        l = r.get('site_ladders') or {}
        jc = l.get('judged_control') or {}
        print('round %s: judged_control %s' % (r.get('round'), json.dumps({k: v for k, v in jc.items() if not isinstance(v, (list, dict))})[:900]))
