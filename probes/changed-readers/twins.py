"""python3 twins.py <work directory> [program...]

The values of each program before the change and in a hand-written image in which everything owned is in acme, at C++17, 20 and
23 with clang 19 and g++ 13. It needs no slip. A value is printed once for all runs that give it, else by compiler and standard."""
import os, re, runpy, subprocess, sys

WORK = os.path.abspath(sys.argv[1])
P = runpy.run_path(os.path.dirname(os.path.abspath(__file__)) + '/programs.py')['P']


def image(p):
    out = {}
    for k, t in p.items():
        if isinstance(t, str):
            if not k.startswith('dep/'):
                t = t.replace('namespace legacy', 'namespace acme').replace('legacy::run', 'acme::run').replace('legacy::use', 'acme::use')
                for w in p['after']:
                    t = re.sub(r'(?<![\w:<"/])%s(?=[ <(]|\b(?!\.h))' % w, '::legacy::' + w, t)
            out[k] = t
    return out


def values(files, d, compilers):
    for k, t in files.items():
        os.makedirs(os.path.dirname(f'{d}/{k}'), exist_ok=True)
        open(f'{d}/{k}', 'w').write(t)
    units = [f'{d}/{k}' for k in files if k.endswith('.cpp')]
    out = {}
    for cc in compilers:
        for std in ('c++17', 'c++20', 'c++23'):
            r = subprocess.run([cc, '-std=' + std, '-w', '-I', d, '-o', d + '/prog', *units], capture_output=True)
            out[cc, std] = 'does not compile' if r.returncode else subprocess.run([d + '/prog']).returncode
    return out


for name in sys.argv[2:] or [n for n in P if P[n]['after'] is not None]:
    p = P[name]
    if p['after'] is None:
        print(name, 'has no hand-written image')
        continue
    b = values({k: t for k, t in p.items() if isinstance(t, str)}, f'{WORK}/{name}/before', p['cc'])
    a = values(image(p), f'{WORK}/{name}/after', p['cc'])
    say = lambda v: v[next(iter(v))] if len({str(x) for x in v.values()}) == 1 else ' '.join(f'{cc} {s}: {x};' for (cc, s), x in v.items())
    print(f'{name}: before {say(b)} | after {say(a)}')
