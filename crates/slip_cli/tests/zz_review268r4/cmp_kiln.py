# Compare Kiln main 8b81b8c0a (kiln.sh log) with the evidence's kiln / kiln19 columns and texts (recorded at 889e6a2a0).
import re, sys
log, tsv = sys.argv[1], sys.argv[2]
T = ["xa", "aa", "xl", "al"]
mine = {}
for l in open(log):
    m = re.match(r'\[(\S+)\] pre=(\d+) post=(\d+) c=(\S+) post19=(\d+) und=(.*?) :: ?(.*?) :: ?(.*)$', l.rstrip('\n'))
    if not m: print("UNPARSED", l[:200]); continue
    n, a, b, c, b19, und, e, e19 = m.groups()
    if a != '0': k = 'P'
    elif b != '0': k = 'R'
    elif c != '0' and c != '-': k = 'C'
    elif 'WEAK' in und: k = 'D'
    else: k = 'S'
    mine[n] = (k, 'R' if b19 != '0' else 'S', e, e19)
bad = 0; n = 0
for line in open(tsv):
    if line.startswith('#') or line.startswith('shape\t'): continue
    c = line.rstrip('\n').split('\t'); row = c[0]
    ce, ke, k9e = c[5], c[6], c[7]
    ke = ce if ke == '=' else ke; k9e = ce if k9e == '=' else k9e
    for i, t in enumerate(T):
        key = f"{row}-{t}"; n += 1
        k, k9, e, e19 = mine[key]
        if k != c[3][i] or k9 != c[4][i]:
            bad += 1; print("LETTER", key, "mine", k, k9, "tsv", c[3][i], c[4][i], e, '|', e19)
        if k in 'RC' and not e.startswith(ke): bad += 1; print("TEXT22", key, repr(e), repr(ke))
        if k9 == 'R' and not e19.startswith(k9e): bad += 1; print("TEXT19", key, repr(e19), repr(k9e))
print(n, "shapes", bad, "disagreements")
