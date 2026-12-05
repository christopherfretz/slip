"""surrogate.py make <tsv> <export> <out> | check <tsv> <replay.jsonl>: the 256 classification pins
with a compiling surrogate attribute at the same placement (annotate("x") for pragma placement,
deprecated otherwise), and their groups against changed_groups()."""
import sys, os, json, shutil
PRAGMA = {"pragma", "pmacro", "rmember", "mmember", "rvar", "mvar", "rrecord", "mrecord", "renum", "menum"}
def keys(tsv):
    for l in open(tsv):
        f = l.rstrip('\n').split('\t')
        if len(f) > 9 and f[9] in ('WP-4308+ERROR', 'WP-4306+AVAILABILITY'): yield f[0]
def expected(key):
    fam, sp, ent, pos, _ = key.split('-')
    if ent in ('ctmem', 'ctsm') and pos in ('first', 'def'): return [["changed", "legacy::X::a()"], ["derived_changed", "legacy::X<int>::a()"]]
    if ent == 'fntmpl' and pos in ('first', 'def'): return [["changed", "template <class> int legacy::a()"], ["derived_changed", "legacy::a<int>()"]]
    if ent == 'fn': return [["changed", "legacy::a()"]]
    if ent in ('mplain', 'mstatic') and pos == 'def': return [["changed", "legacy::X::a()"]]
    if ent == 'var': return [["changed", "legacy::v"]]
    raise SystemExit('no expectation ' + key)
if sys.argv[1] == 'make':
    tsv, exp, out = sys.argv[2:5]
    n = 0
    for k in keys(tsv):
        sp = k.split('-')[1]
        d = os.path.join(out, k); shutil.copytree(os.path.join(exp, k), d)
        t = open(os.path.join(d, 'post/m.cpp')).read()
        for a in ('error("boom")', 'error(\\"boom\\")', 'availability(android, introduced=31)'):
            if sp == 'cxxclang': t = t.replace('[[clang::%s]]' % a, '[[deprecated]]')
            t = t.replace(a, ('annotate(\\"x\\")' if sp == 'pmacro' or sp in ('mmember', 'mvar', 'mrecord', 'menum') else 'annotate("x")') if sp in PRAGMA else 'deprecated')
        assert 'boom' not in t and 'introduced' not in t, k
        open(os.path.join(d, 'post/m.cpp'), 'w').write(t); n += 1
    print(n, 'made')
else:
    tsv, rep = sys.argv[2:4]
    want = set(keys(tsv)); seen = 0; bad = 0
    for l in open(rep):
        r = json.loads(l); k = r['key']
        if k not in want: continue
        seen += 1
        ok = 'replay_error' not in r and r['clang']['pre'] + r['clang']['post'] == 'SS' and r['slip']['verdict'] == 'not_verified' and r['slip']['code'] == 1 and r['slip']['groups'] == expected(k)
        if not ok: bad += 1; print('MISMATCH', k, r.get('clang', {}).get('post'), r.get('slip'))
    print(seen, 'checked', bad, 'mismatches')
