"""compare.py <replay.jsonl> <head.tsv>: rebuild each sampled row independently and compare to the TSV."""
import json, sys
tsv = {}
for l in open(sys.argv[2]):
    if l.startswith('#') or l.startswith('shape\t'): continue
    f = l.rstrip('\n').split('\t'); tsv[f[0]] = f
names = ('clang', 'kiln22', 'kiln19')
bad = 0; n = 0; wa = 0
for l in open(sys.argv[1]):
    r = json.loads(l); k = r['key']
    if 'replay_error' in r: print('ERR', k, r['replay_error'][:200]); bad += 1; continue
    s = r['slip']
    letter = 'P' if s['verdict'] == 'declare_failed' else {('verified',0):'V',('not_verified',1):'N',('incomplete',4):'I'}[(s['verdict'], s['code'])]
    cols = [k, *(r[c]['pre'] + r[c]['post'] for c in names), letter, *(r[c]['error'] or '-' for c in names)]
    pe = '; '.join(f"{c}: {r[c]['pre_error']}" for c in names if r[c]['pre_error']) or '-'
    cols.append(pe)
    diff = {c: [r[c]['removed'], r[c]['added']] for c in names if r[c]['removed'] or r[c]['added']}
    sym = json.dumps(diff, separators=(',', ':')) if diff else '-'
    t = tsv[k]; n += 1
    mine = cols + [sym]
    theirs = t[:9] + [t[10]]
    if mine != theirs:
        bad += 1; print('DIFF', k, [(i, a, b) for i, (a, b) in enumerate(zip(mine, theirs)) if a != b])
    is_wa = r['clang']['pre'] == 'S' and r['clang']['post'] in 'RCD' and letter == 'V'
    wa += is_wa
    if is_wa != (t[9] != '-'):
        bad += 1; print('OWNER', k, is_wa, t[9])
print(f'{n} rows compared, {wa} wrong answers, {bad} mismatches')
