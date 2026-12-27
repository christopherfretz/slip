#!/usr/bin/env python3
"""Lists the using-directives of owned files that two readers resolve differently.

usage: shared_directives.py [-v] <store>...

Reads only the front end's records in a kept store (round 0 of its plan): fact kind 21 (one entry per directive
and view: scope, nominee, members of the nominee before and after it) and the plan's stay
set (stay-explain.1). A view is one distinct record of a file; readers with the same record
share it. A directive counts for
  ?  when a reader of the file has no record of it (it nominates a namespace that does not
     move, the text is skipped there, or the reader has no facts): to be read by hand
  b  when two views nominate different namespaces
  a  when two views agree on the nominee but not on its parts before the directive: one has
     a part that stays (or has no key) and the other has none, or the same for a moving part
SLIP names the binary whose `dump` prints a shard (several: separated by colons).
"""
import collections, json, os, subprocess, sys

SLIP = os.environ.get('SLIP', 'slip').split(':')

def dump(p):
    for exe in SLIP:
        r = subprocess.run([exe, 'dump', p], capture_output=True)
        if r.returncode == 0: return json.loads(r.stdout)
    raise SystemExit(f'{p}: no binary reads it: {r.stderr.decode()[:200]}')

class D:
    def __init__(s, b): s.b, s.i = b, 0
    def uv(s):
        v = k = 0
        while True:
            c = s.b[s.i]; s.i += 1
            v |= (c & 127) << k; k += 7
            if c < 128: return v
    def raw(s, n):
        r = s.b[s.i:s.i+n]; assert len(r) == n; s.i += n
        return r
    def bytes(s): return s.raw(s.uv())
    def flag(s):
        c = s.raw(1)[0]; assert c < 2
        return c == 1
    def digests(s): return frozenset(s.raw(32) for _ in range(s.uv()))
    def path(s): return '::'.join(s.bytes().decode() for _ in range(s.uv()))

def rows(b):
    d = D(b); fmt = d.uv(); f = d.bytes(); out = {}
    for _ in range(d.uv()):
        k = d.uv(); out[k] = d.bytes()
    assert d.i == len(b)
    return f.decode(), out

def directives(b):
    d = D(b); es = []
    for _ in range(d.uv()):
        e = {'off': d.uv(), 'pos': d.uv()}
        t = d.uv()
        e['scope'] = ('ns', d.path()) if t == 1 else ('block', d.uv() and '')
        e['nom'] = d.path(); e['reached'] = d.digests(); e['before'] = d.digests()
        e['more'] = d.flag(); e['r_unkeyed'] = d.flag(); e['b_unkeyed'] = d.flag()
        es.append(e)
    for e in es: e['nested'] = d.digests(); e['n_more'] = d.flag(); e['n_unkeyed'] = d.flag()
    for e in es:
        if d.uv() == 1:
            d.digests(); [d.path() for _ in range(d.uv())]; d.flag()
        else: [d.uv() for _ in range(d.uv())]
    for e in es: e['after'] = d.digests(); e['a_more'] = d.flag(); e['a_unkeyed'] = d.flag()
    assert d.i == len(b)
    return es

def store(path, verbose):
    seen = collections.defaultdict(list); views = collections.defaultdict(set); read = collections.Counter()
    blobs = os.path.join(path, 'blobs'); ids = collections.Counter(); shards = 0
    for plan in sorted(os.listdir(os.path.join(path, 'shards'))):
        d = os.path.join(path, 'shards', plan, 'map.0')
        for n in sorted(os.listdir(d)) if os.path.isdir(d) else ():
            j = dump(os.path.join(d, n))
            shards += 1
            facts = j['sections'].get('facts') or {}
            for i in facts.get('blobs', []): ids[i] += 1
            for f in {x['path'] for x in j['sections'].get('inputs') or []}: read[f] += 1
    for i, readers in ids.items():
        with open(os.path.join(blobs, i), 'rb') as f: b = f.read()
        f, r = rows(b)
        if not f: continue
        views[f].add(i)
        if 21 in r:
            for e in directives(r[21]): e['readers'] = readers; e['blob'] = i; seen[(f, e['off'])].append(e)
    stay = set()
    p = os.path.join(path, 'stay-explain.1')
    if os.path.exists(p):
        for l in open(p, errors='replace'):
            if l.startswith('-'): continue
            for w in l.split('\t'):
                if len(w) == 64:
                    try: stay.add(bytes.fromhex(w))
                    except ValueError: pass
    header = lambda f: not f.endswith(('.cpp', '.cc', '.cxx', '.c', '.C'))
    count = collections.Counter(readers=shards, blobs=len(ids))
    hits = []
    for (f, off), es in sorted(seen.items()):
        count['directives'] += 1
        if not header(f): continue
        count['in headers'] += 1
        if read[f] < 2: continue
        count['in headers of 2+ readers'] += 1
        def parts(e):
            keys = e['before'] | e['nested']
            return (bool(keys & stay) or e['b_unkeyed'] or e['n_unkeyed'], bool(keys - stay))
        noms = {e['nom'] for e in es}
        kinds = {parts(e) for e in es}
        # readers that read the file and have no record of this directive
        without = read[f] - sum(e['readers'] for e in es)
        forms = ''.join(['b'] * (len(noms) > 1) + ['?'] * (without > 0) + ['a'] * (len(kinds) > 1))
        for x in forms: count['form ' + x] += 1
        if forms or verbose:
            hits.append((forms or '-', f, off, read[f], without, len(es), sorted(noms), sorted(kinds), sorted({e['scope'][0] for e in es})))
    return count, hits

def main():
    a = sys.argv[1:]; v = '-v' in a
    for p in [x for x in a if x != '-v']:
        c, hits = store(p, v)
        print(p, dict(c))
        for h in hits: print('   form %s %s:%d readers %d without record %d views %d nominee %s (stays, moves) before %s scope %s' % h)
main()
