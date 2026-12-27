"""aliases.py TREE CLOSURE_META OUTDIR : step 0, a plain text search for namespace aliases.
TREE holds src/ and build/. aliases.tsv: the owned files, target `clang`.
aliases-by-directory.tsv: every file of src/clang and src/llvm, target `clang` and target `llvm`.
Only aliases written on one line; comments and strings are not told apart from code."""
import collections, json, os, re, sys
tree, meta, out = sys.argv[1:4]
def rx(t): return re.compile(rb'\bnamespace\s+\w+\s*=\s*(?:::\s*)?' + t + rb'\s*(?:::[^;=]*)?;')
RX = {t: rx(t.encode()) for t in ('clang', 'llvm')}
m = json.load(open(meta)); owned = m['owned_src_clang'] + m['owned_build_clang']
rows, missing = [], []
for rel in owned:
    p = os.path.join(tree, rel)
    if not os.path.isfile(p): missing.append(rel); continue
    for n, l in enumerate(open(p, 'rb'), 1):
        if RX['clang'].search(l): rows.append((rel, n, l.decode('utf8', 'replace').strip().replace('\t', ' ')))
with open(out + '/aliases.tsv', 'w') as f:
    f.write(f'# namespace aliases whose target names `clang`, in the {len(owned)} owned files; total {len(rows)} in {len({r[0] for r in rows})} files\n')
    f.write('file\tline\ttext\n'); f.writelines('\t'.join(map(str, r)) + '\n' for r in rows)
c = collections.defaultdict(lambda: [0, set(), 0, set()])
for top in ('clang', 'llvm'):
    for d, _, fs in os.walk(f'{tree}/src/{top}'):
        for x in fs:
            p = os.path.join(d, x)
            if os.path.islink(p): continue
            b = open(p, 'rb').read()
            if b'namespace' not in b: continue
            rel = os.path.relpath(p, tree + '/src').split('/'); key = '/'.join(rel[:2]) if len(rel) > 2 else rel[0] + '/(files)'
            for l in b.splitlines():
                for i, t in enumerate(RX):
                    if RX[t].search(l): c[key][2 * i] += 1; c[key][2 * i + 1].add(p)
tot = [sum(v[0] for v in c.values()), sum(len(v[1]) for v in c.values()), sum(v[2] for v in c.values()), sum(len(v[3]) for v in c.values())]
with open(out + '/aliases-by-directory.tsv', 'w') as f:
    f.write('directory\ttarget clang: aliases\ttarget clang: files\ttarget llvm: aliases\ttarget llvm: files\n')
    for k, v in sorted(c.items()): f.write(f'{k}\t{v[0]}\t{len(v[1])}\t{v[2]}\t{len(v[3])}\n')
    f.write('total\t' + '\t'.join(map(str, tot)) + '\n')
print('owned aliases', len(rows), 'files missing', len(missing), 'tree totals', tot)
