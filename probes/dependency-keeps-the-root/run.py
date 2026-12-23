#!/usr/bin/env python3
"""Runs the hand programs: values before and after, a hand image through verify, the engine and the ladders.

Usage: SLIP=<slip binary> OUT=<scratch directory> run.py [program ...]
VALUES=1 stops after the compilers. A program is programs/<name>/{own,dep}/ with own/a.cpp as its main file, `flags` (extra compile flags, one line) and
`hand/` (the changed files of an image written by hand). The plain image is own/ with `acme` for every `legacy`.
"""
import collections, json, os, re, shutil, subprocess, sys
HERE = os.path.dirname(os.path.abspath(__file__))
SLIP, OUT = os.environ['SLIP'], os.path.abspath(os.environ['OUT'])
GCC = os.environ.get('GCC', '14')
STDS = os.environ.get('STDS', 'c++17 c++23').split()
G = f'--gcc-install-dir=/usr/lib/gcc/x86_64-linux-gnu/{GCC}'
ENV = {**os.environ, 'SLIP_HARNESS': '1'}
MODES = {'engine': ['--judged-control', '--judge-rounds', '40'], 'ladders': ['--site-ladders', '--judge-rounds', '10']}

def value(d, std, flags):
    out = []
    for cc in (['g++-13'], ['g++-14'], ['clang++-19', G]):
        c = subprocess.run([*cc, '-std=' + std, '-Idep', '-Iown', *flags, 'own/a.cpp', '-o', 'x'], cwd=d, capture_output=True)
        out.append(str(subprocess.run(['./x'], cwd=d, capture_output=True).returncode) if c.returncode == 0 else 'ERR')
    return '/'.join(out)

def setup(d, prog, std, flags):
    shutil.rmtree(d, ignore_errors=True)
    os.makedirs(d)
    for part in ('own', 'dep'):
        shutil.copytree(f'{HERE}/programs/{prog}/{part}', f'{d}/{part}')
    mains = sorted(f for f in os.listdir(d + '/own') if f.endswith('.cpp'))
    json.dump([{'directory': d, 'file': 'own/' + m, 'arguments':
                ['clang++-19', G, '-std=' + std, '-Idep', '-Iown', *flags, '-c', 'own/' + m]} for m in mains],
              open(d + '/cdb.json', 'w'))

def image(d, prog, kind):
    if kind == 'hand':
        shutil.copytree(f'{HERE}/programs/{prog}/hand', d, dirs_exist_ok=True)
        return
    for root, _, files in os.walk(d):
        for f in files:
            p = root + '/' + f
            s = open(p).read()
            open(p, 'w').write(s.replace('legacy', 'acme'))

def slip(d, *a):
    r = subprocess.run([SLIP, *a], cwd=d, capture_output=True, text=True, env=ENV)
    return r.stdout + r.stderr

def verify(d, prog, std, flags, kind):
    """An image through parse, declare and verify."""
    setup(d, prog, std, flags)
    shutil.copytree(d + '/own', d + '/post')
    image(d + '/post', prog, kind)
    o = slip(d, 'parse', '-j', '1', '--db', 'cdb.json', '--owned', d + '/own', '--store', 'sv')
    plan = re.search(r'^plan (\S+)', o, re.M)
    if not plan:
        return 'PARSE ' + o[-300:]
    open(d + '/rule', 'w').write('relocate legacy => :: acme\nenumerate\n')
    p = plan[1]
    o1 = slip(d, 'declare', '--plan', p, '--from', 'rule', '--out', 'decl', '--owned', d + '/own', '--root', d + '/own',
              '--post', d + '/post', '--store', 'sv', '--existing-list', 'ex')
    o2 = slip(d, 'verify', '-j', '1', '--plan', p, '--declared', 'decl', '--root', d + '/own', '--post', d + '/post',
              '--findings', '400', '--locate', '40', '--report', 'rep', '--store', 'sv')
    open(d + '/verify.out', 'w').write(o1 + '\n=====\n' + o2)
    kinds = collections.Counter(re.findall(r'^finding (\S+)', o2, re.M))
    lines = re.findall(r'^(verdict .*|not_waived .*|refused .*|error: .*)$', o1 + o2, re.M)
    outcome = 'accepted by outcome' if re.search(r'^verified_by_outcome ', o2, re.M) else 'not accepted by outcome'
    verdict = next((l for l in lines if l.startswith('verdict')), 'no verdict: ' + (o1 + o2)[-300:])
    rest = [l for l in lines if not l.startswith('verdict')]
    return f'{"accepted" if verdict == "verdict verified" else outcome} ({verdict}) {dict(kinds)}' + ''.join('\n      ' + l for l in rest)

def migrate(d, prog, std, flags, mode):
    setup(d, prog, std, flags)
    o = slip(d, 'migrate', 'run', '--closed-world', '--db', 'cdb.json', '--from', 'legacy', '--to', 'acme', '--owned', 'own',
             '--readonly', 'dep', '--store', 'st', '-j', '1', '--patch', 'p', '--summary', 'q', '--relative-to', d, *MODES[mode])
    open(d + '/run.out', 'w').write(o)
    q = json.load(open(d + '/q')) if os.path.exists(d + '/q') else {}
    if os.path.exists(d + '/p') and os.path.getsize(d + '/p'):
        subprocess.run(['patch', '-p0', '-s', '-i', 'p'], cwd=d)
        return f'{q.get("stop_reason")} PUBLISHED value {value(d, std, flags)}'
    return f'{q.get("stop_reason") or o[-300:]} nothing published'

for prog in sys.argv[1:] or sorted(os.listdir(HERE + '/programs')):
    f = f'{HERE}/programs/{prog}/flags'
    flags = open(f).read().split() if os.path.exists(f) else []
    for std in STDS:
        base = f'{OUT}/{prog}-{std}'.replace('+', 'p')
        setup(base + '-pre', prog, std, flags)
        pre = value(base + '-pre', std, flags)
        print(f'{prog} {std}: value {pre}')
        for kind in ['plain'] + ['hand'] * os.path.isdir(f'{HERE}/programs/{prog}/hand'):
            setup(f'{base}-{kind}', prog, std, flags)
            image(f'{base}-{kind}/own', prog, kind)
            print(f'  {kind} image: value {value(f"{base}-{kind}", std, flags)}', flush=True)
            if not os.environ.get('VALUES'):
                print(f'    verify: {verify(f"{base}-v{kind}", prog, std, flags, kind)}')
        if os.environ.get('VALUES'):
            continue
        for mode in MODES:
            print(f'  {mode}: {migrate(base + "-" + mode, prog, std, flags, mode)}', flush=True)
