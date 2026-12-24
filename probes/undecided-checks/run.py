#!/usr/bin/env python3
"""SLIP=<slip binary> [GCC=<libstdc++ installation>] python3 run.py <output directory> [program...]

One directory per program: before.cpp and after.cpp (the right image, by hand), wrong-before.cpp and wrong-after.cpp (the same
move where the undecided part changes its meaning). For each program and standard: what `slip verify` says of the image, which rows it does
not decide, and whether the two sides of each such row are equal. For the wrong twin also the exit code of both images with both compilers."""
import json, os, re, shutil, subprocess, sys
here = os.path.dirname(os.path.abspath(__file__)); out = os.path.abspath(sys.argv[1]); slip = os.environ['SLIP']
gcc = os.environ.get('GCC', '/usr/lib/gcc/x86_64-linux-gnu/13')
env = {k: v for k, v in os.environ.items() if k not in ('MAKEFLAGS', 'CARGO_MAKEFLAGS', 'TM_JOBSERVER_FIFO', 'SLIP_JOBSERVER_FIFO')}
env['SLIP_HARNESS'] = '1'

def sh(line, cwd, log):
    log.write('$ ' + ' '.join(line) + '\n')
    p = subprocess.run(line, cwd=cwd, env=env, capture_output=True, text=True, errors='replace')
    log.write(p.stdout + p.stderr + 'exit %d\n' % p.returncode); return p

def verify(w, before, after, std, log):
    os.makedirs(w + '/src'); os.makedirs(w + '/post')
    shutil.copy(before, w + '/src/m.cpp'); shutil.copy(after, w + '/post/m.cpp')
    arguments = ['g++-13', '-std=' + std, '--gcc-install-dir=' + gcc, '-c', w + '/src/m.cpp']
    json.dump([dict(directory=w + '/src', file=w + '/src/m.cpp', arguments=arguments)], open(w + '/db.json', 'w'))
    open(w + '/rule.txt', 'w').write('relocate legacy => :: acme\nenumerate\n')
    store = ['--store', w + '/store', '--owned', w + '/src']
    p = sh([slip, 'parse', '-j', '1', '--db', w + '/db.json', *store], w, log); plan = re.search(r'^plan (\S+)', p.stdout, re.M)
    if not plan: return 'parse failed', []
    sides = ['--root', w + '/src', '--post', w + '/post']
    sh([slip, 'declare', '-j', '1', '--plan', plan[1], '--from', w + '/rule.txt', '--out', w + '/rules.out', *store, *sides], w, log)
    sh([slip, 'verify', '-j', '1', '--plan', plan[1], '--declared', w + '/rules.out', *sides, '--store', w + '/store', '--report', w + '/report.json'], w, log)
    if not os.path.exists(w + '/report.json'): return 'no report, see commands.log', []
    r = json.load(open(w + '/report.json')); left = [c['cause'] for n in r.get('not_verified') or [] for c in n.get('not_waived') or []]
    rows = []; changed = []
    for g in r['findings']['groups']:
        if g['kind'].endswith('indeterminate') or g.get('cause') in left:
            pre = (g.get('where') or {}).get('pre') or {}
            rows.append('%s | %s | line %s | %s' % (g.get('cause'), g.get('name') or '(no name)', pre.get('line') or '-',
                                                       'the two sides are equal' if g.get('pre') == g.get('post') else 'the two sides differ'))
        else: changed.append('changed | %s' % (g.get('name') or '(no name)'))
    return r['verdict'], rows + sorted(set(changed))

def records(f, std):
    if 'KILN' not in os.environ: return []
    line = [os.environ['KILN'], '-std=' + std, '-fclang-compat=22', '-w', '-fsyntax-only', '-fkiln-written-ref-keys', '-fkiln-dump-written-refs', f]
    p = subprocess.run(line, capture_output=True, text=True, errors='replace'); out = []
    for l in (p.stdout + p.stderr).splitlines():
        l = l.replace(f, os.path.basename(f)); m = re.match(r'keys  key=(sat:.*?) rows=\d+ (unaccounted=\S+).* (cert=\d)', l)
        if m: out.append('%s | %s %s' % m.groups())
        elif '(unresolved) key=sat:' in l: out.append(re.sub(r' key=sat:.*?>(?= |$)', '', l))
    return out

def value(cc, std, f, w):
    line = [cc, '-std=' + std, '-w', f, '-o', w + '/a.out']
    if subprocess.run(line, capture_output=True).returncode: return 'does not compile'
    return str(subprocess.run([w + '/a.out']).returncode)

shutil.rmtree(out, ignore_errors=True) if os.path.exists(out + '/.of-run.py') else None
os.makedirs(out, exist_ok=True); open(out + '/.of-run.py', 'w').close()
for name in sys.argv[2:] or sorted(d for d in os.listdir(here) if os.path.exists(here + '/' + d + '/before.cpp')):
    d = here + '/' + name; print(name)
    first = open(d + '/before.cpp').readline(); stds = re.findall(r'gnu\+\+\d\d', first) or ['gnu++20', 'gnu++23']
    for std in stds:
        for twin, kind in (('', 'right image'), ('wrong-', 'wrong twin ')):
            if not os.path.exists(d + '/' + twin + 'before.cpp'): continue
            w = '%s/%s.%s%s' % (out, name, twin, std); os.makedirs(w)
            pre, post = d + '/' + twin + 'before.cpp', d + '/' + twin + 'after.cpp'
            with open(w + '/commands.log', 'w') as log: verdict, rows = verify(w, pre, post, std, log)
            print('  %s | %s | verify: %s | %s' % (std, kind, verdict, ', '.join('%s %s -> %s' % (cc, value(cc, std, pre, w), value(cc, std, post, w)) for cc in ('g++-13', 'clang++-19'))))
            for r in rows: print('      ' + r)
            for side, f in (('before', pre), ('after', post)):
                for r in records(f, std): print('        record %s | %s' % (side, r))
