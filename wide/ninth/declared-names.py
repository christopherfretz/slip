#!/usr/bin/env python3
"""declared-names.py DATABASE RUN_DATABASE OUT JOBS: every name that each unit of an UNMOVED build declares in `clang` or `llvm`.

clang 19 reads each unit of DATABASE and lists its declarations (-ast-list). A unit is one of the RUN's when its source is in
RUN_DATABASE (compared by the path behind `/src/`). OUT gets, as JSON, for each name how many of the run's units and how
many others declare it, with up to three of them. Names in unnamed namespaces are left out. Headers of LLVM that no unit
includes are read as units of their own, where clang can.
"""
import collections, concurrent.futures, json, os, shlex, subprocess, sys
db, run, out, jobs = sys.argv[1], sys.argv[2], sys.argv[3], int(sys.argv[4])
rel = lambda p: p.split('/src/', 1)[1] if '/src/' in p else p
entries = json.load(open(db)); mine = {rel(os.path.join(e['directory'], e['file'])) for e in json.load(open(run))}
drop = {'-c', '-MD', '-fno-lifetime-dse'}

def read(job):
    name, cwd, args = job
    p = subprocess.Popen(['clang++-19', '--gcc-install-dir=/usr/lib/gcc/x86_64-linux-gnu/13', '-w', '-fsyntax-only', '-Xclang', '-ast-list', '-H'] + args,
                         cwd=cwd, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
    import threading
    heads = set(); bad = []
    def err():
        for l in p.stderr:
            if l.startswith('.'): heads.add(os.path.realpath(os.path.join(cwd, l.split(' ', 1)[1].strip())))
            elif 'error:' in l and len(bad) < 1: bad.append(l.strip()[-200:])
    t = threading.Thread(target=err); t.start()
    names = {l.rstrip('\n') for l in p.stdout if l.startswith(('clang::', 'llvm::')) and '(anonymous' not in l}
    t.join(); return name, p.wait(), names, heads, bad

def args_of(e):
    a = shlex.split(e['command'])[1:]; o = []; i = 0
    while i < len(a):
        if a[i] == '-o': i += 2; continue
        if a[i] not in drop: o.append(a[i])
        i += 1
    return o

def work(batch):
    with concurrent.futures.ThreadPoolExecutor(jobs) as p:
        for f in concurrent.futures.as_completed([p.submit(read, j) for j in batch]):
            name, rc, names, heads, bad = f.result(); seen.update(heads)
            k = 0 if name in mine else 1
            count[k] += 1
            if rc: failed.append([name, k, bad])
            for n in names:
                r = table[n]; r[k] += 1
                if len(r[2 + k]) < 3: r[2 + k].append(name)

seen, count, failed = set(), [0, 0], []
table = collections.defaultdict(lambda: [0, 0, [], []])
cpp = [e for e in entries if not e['file'].endswith(('.c', '.S'))]
work([(rel(e['file']), e['directory'], args_of(e)) for e in cpp])
units = list(count)
root = next(e['file'] for e in entries if '/src/llvm/lib/' in e['file']).split('/llvm/lib/')[0]
e = next(e for e in cpp if e['file'].endswith('/lib/CodeGen/LiveVariables.cpp') and '/clang/' not in e['file'])
flags = args_of(e)[:-1]
alone = [os.path.join(d, f) for top in ('/llvm/include', '/llvm/lib') for d, _, fs in os.walk(root + top) for f in fs if f.endswith('.h')]
alone = [h for h in alone if os.path.realpath(h) not in seen]
before = len(failed)
work([(rel(h), e['directory'], flags + ['-I' + os.path.dirname(h), '-x', 'c++', h]) for h in alone])
json.dump({'units': units, 'headers alone': len(alone), 'failed units': failed[:before], 'failed headers': failed[before:], 'names': table}, open(out, 'w'))
print('units of the run', units[0], 'others', units[1], 'failed', before, '; headers read alone', len(alone), 'failed', len(failed) - before, '; names', len(table))
