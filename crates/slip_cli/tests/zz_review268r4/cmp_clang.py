# Compare my clang 19 classification (clang.sh log) with the evidence's clang column and first-error text.
import re, sys
log, tsv = sys.argv[1], sys.argv[2]
T = ["xa", "aa", "xl", "al"]
mine = {}
for l in open(log):
    m = re.match(r'\[(\S+)\] pre:syn=(\d+),c=(\d+) post:syn=(\d+),c=(\d+)( SYMS=(\w+))? :: ?(.*)', l.rstrip('\n'))
    if not m: print("UNPARSED", l); continue
    n, ps, pc, qs, qc, _, syms, msg = m.groups()
    if ps != '0' or pc != '0': k = 'P'
    elif qs != '0': k = 'R'
    elif qc != '0': k = 'C'
    elif syms == 'DIFF': k = 'D'
    else: k = 'S'
    mine[n] = (k, msg)
bad = 0; n = 0; cnt = {}
for line in open(tsv):
    if line.startswith('#') or line.startswith('shape\t'): continue
    c = line.rstrip('\n').split('\t'); row = c[0]
    for i, t in enumerate(T):
        key = f"{row}-{t}"; n += 1
        k, msg = mine[key]; cnt[k] = cnt.get(k, 0) + 1
        if k != c[1][i]:
            bad += 1; print("LETTER", key, "mine", k, "tsv", c[1][i], msg)
        elif k in 'RC':
            text = re.sub(r'^error: ', '', msg)
            if not text.startswith(c[5][:90]): bad += 1; print("TEXT", key, repr(text), "tsv", repr(c[5]))
print(n, "shapes", cnt, bad, "disagreements")
