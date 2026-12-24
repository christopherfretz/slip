#!/usr/bin/env python3
"""python3 try.py <slip> <directory> [--std c++17,c++20,c++23] [--cc clang++-19] [--modes engine,ladders,ordinary] [--open] [--with g++-13,g++-14]

One small program through Slip. <directory> holds own/ (what moves; every own/*.cpp is a unit) and, if wanted, dep/ (read-only). Moves `legacy` to
`acme` in each mode and standard and prints: stop reason, `published` (a patch that is not empty) or `nothing`, and the exit value of the
program before -> after with --cc and each compiler of --with. Without <directory>: the built-in example, which has to publish 7 -> 7."""
import argparse, glob, json, os, shutil, subprocess as sp, sys, tempfile
a = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter); add = a.add_argument
add('slip'); add('dir', nargs='?'); add('--std', default='c++17,c++23'); add('--cc', default='clang++-19'); add('--modes', default='engine,ladders,ordinary')
add('--open', action='store_true'); add('--with', dest='more', default=''); a = a.parse_args()
MODES = {'engine': ['--judged-control', '--judge-rounds', '40'], 'ladders': ['--site-ladders', '--judge-rounds', '20'], 'ordinary': []}
EXAMPLE = {'dep/d.h': '#pragma once\nnamespace acme { template <class T> T twice(T t) { return t + t; } }\n',
           'own/l.h': '#pragma once\n#include "../dep/d.h"\nnamespace legacy { struct S { int n = 3; }; inline int f(S s) { return acme::twice(s.n) + 1; } }\n',
           'own/a.cpp': '#include "l.h"\nint main() { return legacy::f(legacy::S{}); }\n'}
env = {k: v for k, v in os.environ.items() if 'MAKEFLAGS' not in k and 'JOBSERVER' not in k}; env['SLIP_HARNESS'] = '1'   # no shared job tokens
slip = os.path.abspath(a.slip); bad = 0
def value(d, cc, std):
    r = sp.run([cc, '-std=' + std, *sorted(glob.glob(d + '/own/*.cpp')), '-o', d + '/x'], capture_output=True, text=True)
    return sp.run([d + '/x'], timeout=20).returncode if r.returncode == 0 else 'does not compile: ' + (r.stderr.split('error:') + [''])[1].split('\n')[0].strip()
for std in a.std.split(','):
    for mode in a.modes.split(','):
        with tempfile.TemporaryDirectory() as d:
            if a.dir: shutil.copytree(a.dir, d, dirs_exist_ok=True)
            else:
                for p, t in EXAMPLE.items(): os.makedirs(os.path.dirname(f'{d}/{p}'), exist_ok=True); open(f'{d}/{p}', 'w').write(t)
            db = [dict(directory=d, file=f, arguments=[a.cc, '-std=' + std, '-c', f]) for f in sorted(glob.glob(d + '/own/*.cpp'))]
            json.dump(db, open(d + '/cdb.json', 'w')); ccs = [a.cc, *filter(None, a.more.split(','))]; before = [value(d, c, std) for c in ccs]
            r = sp.run([slip, 'migrate', 'run', '--db', 'cdb.json', '--from', 'legacy', '--to', 'acme', '--owned', 'own', *(['--readonly', 'dep'] if os.path.isdir(d + '/dep') else []),
                        '--store', 'st', '-j', '2', '--patch', 'p', '--summary', 'q.json', '--relative-to', d, *([] if a.open else ['--closed-world']), *MODES[mode]], cwd=d, env=env, capture_output=True, text=True)
            try: stop = json.load(open(d + '/q.json')).get('stop_reason')
            except OSError: stop = 'no summary: ' + (r.stderr.strip().split('\n') or [''])[-1][:200]
            published = os.path.exists(d + '/p') and os.path.getsize(d + '/p') > 0; after = before
            if published: sp.run(['patch', '-p0', '-s', '-i', 'p'], cwd=d, check=True); after = [value(d, c, std) for c in ccs]
            wrong = published and before != after; bad += wrong
            print(std, mode, stop, 'published' if published else 'nothing', ', '.join(f'{c} {x} -> {y}' if published else f'{c} {x}' for c, x, y in zip(ccs, before, after)), 'WRONG' if wrong else '', flush=True)
sys.exit(bool(bad))
