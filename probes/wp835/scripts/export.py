"""export.py OUT RESULT [--losses J] : per-judgment tables; first-losses of judgment J."""
import bisect, collections, glob, json, os, subprocess, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import SLIP, cell, scrub
from shards import state
out, res = sys.argv[1:3]
want = int(sys.argv[sys.argv.index('--losses') + 1]) if '--losses' in sys.argv else None
FIRST = 1 << 63
class Image:
    """The text of files in the image of one judgment, or before it."""
    def __init__(self, oid):
        t = subprocess.check_output([SLIP, 'dump', f'{out}/store/overlays/{oid}.ovly'], env=dict(os.environ, SLIP_HARNESS='1'))
        o = json.loads(t)['sections']['overlay']
        self.post = {f['path']: f['post']['content'] for f in o['files']}
        self.edits = sum(len(f['spans']) for f in o['files']); self.files = len(o['files'])
        self.kept = {}
    def lines(self, path, after):
        k = (path, after and path in self.post)
        if k not in self.kept:
            p = f'{out}/store/blobs/{self.post[path]}' if k[1] else path
            try: b = open(p, 'rb').read()
            except OSError: b = b''
            starts = [0] + [i + 1 for i, c in enumerate(b) if c == 10]
            self.kept[k] = (b, starts)
        return self.kept[k]
    def at(self, path, off, after=True):
        b, st = self.lines(path, after); l = bisect.bisect_right(st, off)
        return l, off - st[l - 1] + 1
    def text(self, path, line, after):
        b, st = self.lines(path, after)
        if not 0 < line <= len(st) or not b: return ''
        return b[st[line - 1]:(st[line] - 1 if line < len(st) else len(b))].decode('utf8', 'replace').strip()[:300]
def write(path, rows):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, 'w') as f:
        for r in rows: f.write((r if isinstance(r, str) else '\t'.join(cell(c) for c in r)) + '\n')
trial = collections.defaultdict(dict); asked = {}
for l in open(f'{out}/trial-rows.txt'):
    o = json.loads(l)
    if 'round' not in o: continue
    r = o['round'] - FIRST + 1
    if 'asked' in o: asked[r] = (o['asked'], o['ms'])
    elif 'held' in o: trial[r][scrub(o['reader'])] = ('held', o['held'])
    elif 'not_asked' in o: trial[r][scrub(o['reader'])] = ('not asked', o['not_asked'])
    elif 'emitted' in o: trial[r][scrub(o['reader'])] = ('released', f"{len(o['rows'])} rows")
mains = json.load(open(f'{out}/mains.json')) if os.path.exists(f'{out}/mains.json') else {}
summary, worst = [], 0
for f in sorted(glob.glob(f'{out}/dump/verify.*.jsonl')):
    j = int(f.split('.')[-2]) - FIRST + 1
    lad = f'{out}/rounds/site-ladders-{j - 1 + FIRST}.json'
    done = f'{res}/judgments/J{j:02}.tsv'
    small = f'{out}/dump/J{j:02}.small.json'
    if not os.path.exists(small):
        if not os.path.exists(lad): continue
        d = json.load(open(lad)); b = d['site_ladders']['blame'][-1]
        assert b['verify_round'] == j - 1 + FIRST, (b['verify_round'], j)
        json.dump({'plan': d['map_round'], 'pins': d['site_ladders']['pins'], **b}, open(small + '.tmp', 'w')); os.replace(small + '.tmp', small)
    b = json.load(open(small)); c = b['accepted_readers']
    summary.append((j, b['plan'], c['accepted'], c['refused'], c['not_parsed'], c['no_answer'], c['passed_by_the_engine'], asked.get(j, ('-',))[0],
                    sum(1 for v in trial[j].values() if v[0] == 'held'), len(b['refutations']), len(b['pins']), ' '.join(f'{k}:{v}' for k, v in collections.Counter(p['reason'] for p in b['pins']).most_common()) or '-', b['overlay'][:16]))
    if os.path.exists(done) and j != want: continue
    img = Image(b['overlay']); S = [json.loads(l) for l in open(f)]
    S = {s['header']['observer']: s for s in S}
    def main_of(i): return scrub(mains[i])
    order = sorted(S, key=main_of); num = {i: n for n, i in enumerate(order, 1)}; num[None] = 0
    def place(site):
        l, col = img.at(site['path'], site['lo']); return l, col
    # check our positions against the tool's own first message
    for i, s in S.items():
        if s['outcome']['status'] != 'ok':
            e = [r['evidence'] for r in b['refutations'] if r['reader'] == i and r['reason'] == 'diagnostic' and r['evidence'].get('first')]
            if e and e[0]['sites']:
                caret = next((x for x in e[0]['sites'] if x['kind'] == 'Caret'), e[0]['sites'][0]); l, col = place(caret)
                if not s['outcome']['message'].startswith(f"{caret['path']}:{l}:{col}: "): worst += 1; print('position differs', j, main_of(i), l, col, s['outcome']['message'][:200])
    rows, group = {}, {}
    for r in b['refutations']:
        e = r['evidence'] if isinstance(r['evidence'], dict) else {'message': '(no evidence kept)'}; tg = r['target'] if isinstance(r['target'], dict) else None
        if r['reason'] == 'diagnostic':
            caret = next((x for x in e['sites'] if x['kind'] == 'Caret'), (e['sites'] or [None])[0])
            if caret:
                l, col = place(caret); at = f"{caret['path']}:{l}:{col}"; t = img.text(caret['path'], l, True)
            else: at, t = '-', ''
            notes = '; '.join(f"{x['kind']} {scrub(x['path'])}:{place(x)[0]}" for x in e['sites'] if x is not caret)
            row = ('diagnostic', e['message'], '-', '-', '-', at, t, notes)
        elif 'made' in e:
            def side(k):
                m = e[k]; return f"{m['file']}:{m['line']}:{m['column']}", img.text(m['file'], m['line'], True)
            row = (r['reason'], e['kind'] + ': first place is the moved one, second the one that was there', str(e['key'])[:16], *side('made'), *side('fixed'), '')
        else:
            def side(k):
                m = e.get(k); w = isinstance(m, dict) and (m.get('path') or m.get('file'))
                if not w: return '-', ''
                return f"{w}:{m.get('line')}:{m.get('column')} {m.get('node', '')}", m.get('what', '') + ' | ' + img.text(w, m.get('line') or 0, k == 'post')
            p, q = side('pre'), side('post')
            if tg and p[0] == '-':
                l, col = img.at(tg['path'], tg['lo'], False); p = (f"{tg['path']}:{l}:{col}", img.text(tg['path'], l, False))
            if q[0] == '-' and e.get('file') and e.get('lo') is not None:
                l, col = img.at(e['file'], e['lo']); q = (f"{e['file']}:{l}:{col}", img.text(e['file'], l, True))
            row = (r['reason'], e.get('kind') or e.get('why') or e.get('message', ''), str(e.get('key'))[:16], *p, *q, '')
        rows.setdefault(r['reader'], []).append(row)
        g = group.setdefault(row, set()); g.add(num[r['reader']])
    head = [f'# judgment {j}, plan {b["plan"]}: accepted {c["accepted"]}, refused {c["refused"]}, not parsed {c["not_parsed"]}, no answer {c["no_answer"]}; the engine passes {c["passed_by_the_engine"]}; image: {img.files} files, {img.edits} edits']
    out_rows = head + ['number\treader\tverify\terrors\tfirst error\tsecond judge (clang)\tits word']
    for i in order:
        s = S[i]; t = trial[j].get(main_of(i), ('-', ''))
        out_rows.append((num[i], main_of(i), state(s), s['outcome']['errors'], s['outcome']['message'], *t))
    out_rows += ['', '# every row of every rejected reader, the same row of several readers once', 'readers\treason\tkind or message\tkey\tbefore: place\tbefore: text\tafter: place\tafter: text\tother places\treader numbers (0: the whole run)']
    for row, who in sorted(group.items(), key=lambda x: (-len(x[1]), x[0])): out_rows.append((len(who), *row, ' '.join(map(str, sorted(who)))))
    write(done, out_rows)
    if j == want:
        for i in order:
            s, m = S[i], main_of(i); st, t = state(s), trial[j].get(m, ('-', ''))
            if st in ('verified', 'by_outcome') and t[0] != 'held': continue
            h = [f'# judgment {j}, plan {b["plan"]}, {m}', f'# verify: {st}, {s["outcome"]["errors"]} error(s)', f'# second judge: {t[0]}: {cell(t[1])}']
            body = [f'# {len(rows.get(i, []))} row(s) of the engine\'s own list', 'reason\tkind or message\tkey\tbefore: place\tbefore: field and line\tafter: place\tafter: field and line\tother places', *rows.get(i, [])]
            v = s.get('verdict') or {}; ca = s.get('causes') or {}; nw = {(n['cause'], n['kind']) for n in ca.get('not_waived', [])}
            why = {x['finding']: ca['names'][x['cause']] for x in ca.get('findings', [])}
            fs = [(why.get(n, x['kind']), x) for n, x in enumerate(v.get('findings', []))]
            deep = {n['cause'] for n in ca.get('not_waived', []) if n['rule'] in ('r2', 'r3', 'inputs')}
            keep = [(w + (' [in one image only]' if (x['pre'] is None) != (x['post'] is None) else ''), x) for w, x in fs
                    if x['kind'] != 'derived_indeterminate' or x['pre'] != x['post'] or w in deep] if nw else []
            said = sum(n['keys'] for n in ca.get('not_waived', []))
            body += ['', f'# verify\'s findings: {v.get("total", len(fs))} in all, {said} not waived by the tool\'s own count, {len(keep)} listed below (a row in one image only can be a failed attempt that the tool waives); the tool\'s count by (rule, cause, kind): ' + '; '.join(f"{n['rule']} {n['cause']} {n['kind']} x{n['keys']}" for n in ca.get('not_waived', []))]
            if keep: body.append('cause\tkind\tkey\tentity\tbefore: place\tbefore: field and line\tafter: place\tafter: field and line')
            for w, x in keep:
                def side(k):
                    a = (x.get('where') or {}).get(k)
                    if not a or not a['file']: return '-', ''
                    return f"{a['file']}:{a['line']}:{a['column']} {a['node']}", a['what'] + ' | ' + img.text(a['file'], a['line'], k == 'post')
                body.append((w, x['kind'], str(x.get('key'))[:16], x['name'], *side('pre'), *side('post')))
            write(f'{res}/first-losses/{m.replace("src/clang/", "").replace("/", "_")}.tsv', h + body)
write(f'{res}/judgments.tsv', ['judgment\tplan\taccepted (of 104)\trefused\tnot parsed\tno answer\tpassed by the engine\tclang asked about\theld by the second judge\trejection rows\tentities held when it was judged\theld by reason\timage'] + summary)
print('position check: differing', worst); print('\n'.join('\t'.join(map(str, r)) for r in summary[-6:]))
