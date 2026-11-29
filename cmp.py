import sys, collections
def load(p):
    d = {}
    for l in open(p):
        f = l.rstrip('\n').split('\t')
        if len(f) < 7: continue
        fname, spec, lo, hi, kindk, callee, assoc = f[0], f[1], f[2], f[3], f[4], f[5], f[6]
        rest = f[7:]
        d[(fname, spec, lo, hi, kindk)] = (callee, assoc, rest)
    return d
old, new = load(sys.argv[1]), load(sys.argv[2])
def known_callee(c): return c in ('Function', 'Builtin')
def known_assoc(a): return a == 'Known'
print('entries old', len(old), 'new', len(new))
for nm, d in (('old', old), ('new', new)):
    c = collections.Counter()
    for k, (cal, asc, _) in d.items():
        ph = 'P2' if k[1] != '0' else 'P1'
        c[(ph, 'callee-known' if known_callee(cal) else cal.split('(')[0])] += 1
        c[(ph, 'assoc-known' if known_assoc(asc) else 'assoc-' + asc.split('(')[0])] += 1
    print(nm, sorted(c.items()))
lost = collections.Counter(); gained = collections.Counter(); ex = collections.defaultdict(list)
for k in set(old) | set(new):
    o, n = old.get(k), new.get(k)
    ph = 'P2' if k[1] != '0' else 'P1'
    if o and not n:
        lost[(ph, 'entry-gone', o[0], o[1])] += 1; ex[(ph, 'entry-gone', o[0], o[1])].append((k, o))
        continue
    if n and not o:
        gained[(ph, 'entry-new', n[0], n[1])] += 1; ex[(ph, 'entry-new', n[0], n[1])].append((k, n))
        continue
    if known_callee(o[0]) and not known_callee(n[0]):
        lost[(ph, 'callee', o[0], n[0])] += 1; ex[(ph, 'callee', o[0], n[0])].append((k, n))
    if known_assoc(o[1]) and not known_assoc(n[1]):
        lost[(ph, 'assoc', o[1], n[1])] += 1; ex[(ph, 'assoc', o[1], n[1])].append((k, n))
    if not known_callee(o[0]) and known_callee(n[0]):
        gained[(ph, 'callee', o[0], n[0])] += 1; ex[(ph, 'gcallee', o[0], n[0])].append((k, n))
    if not known_assoc(o[1]) and known_assoc(n[1]):
        gained[(ph, 'assoc', o[1], n[1])] += 1; ex[(ph, 'gassoc', o[1], n[1])].append((k, n))
print('LOST'); [print(' ', v, k) for k, v in sorted(lost.items(), key=lambda x: -x[1])]
print('GAINED'); [print(' ', v, k) for k, v in sorted(gained.items(), key=lambda x: -x[1])]
for k, v in ex.items():
    print('EX', k)
    for e in v[:6]: print('   ', e[0][0].split('|')[-1][-50:], e[0][1:], e[1][2] if len(e[1])>2 else '')
