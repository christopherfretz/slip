import os, sys, re
a, b = sys.argv[1], sys.argv[2]
def bins(d): return sorted({f.rsplit('.',1)[0] for f in os.listdir(d)})
A, B = bins(a), bins(b)
print('binaries', a, len(A), b, len(B), 'only-in-a', set(A)-set(B), 'only-in-b', set(B)-set(A))
def counts(d, n):
    l = open(f'{d}/{n}.list', errors='replace').read()
    i = open(f'{d}/{n}.ign', errors='replace').read()
    t = len(re.findall(r': test$', l, re.M)); bn = len(re.findall(r': bench$', l, re.M))
    ig = len(re.findall(r': test$', i, re.M))
    return (t, bn, ig, l.strip().splitlines()[-1] if l.strip() else '')
def env(d, n):
    e = {}
    for line in open(f'{d}/{n}.env', errors='replace'):
        line = line.rstrip('\n')
        if '=' in line:
            k, v = line.split('=', 1); e.setdefault(k, v)
    return e
diffcount = 0; envdiff = {}
rows = []
for n in sorted(set(A) & set(B)):
    ca, cb = counts(a, n), counts(b, n)
    rows.append((n, ca, cb))
    if ca[:3] != cb[:3]:
        diffcount += 1; print('COUNT DIFF', n, ca, cb)
    ea, eb = env(a, n), env(b, n)
    for k in set(ea) | set(eb):
        if ea.get(k) != eb.get(k):
            envdiff.setdefault(k, []).append((n, ea.get(k), eb.get(k)))
print('count diffs:', diffcount)
for k, v in sorted(envdiff.items()):
    print(f'ENV {k}: differs in {len(v)} binaries; e.g. {v[0]}')
tot = [sum(r[1][0] for r in rows), sum(r[1][2] for r in rows)]
print('totals (a): tests', tot[0], 'ignored', tot[1])
with open(sys.argv[3], 'w') as f:
    for n, ca, cb in rows:
        f.write(f'{n}\t{ca[0]}\t{ca[2]}\t{cb[0]}\t{cb[2]}\n')
