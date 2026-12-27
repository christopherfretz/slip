#!/usr/bin/env python3
"""python3 selftest.py <slip> <gcc install dir> [compiler ...]: every wrong image of programs.py must read `differs`, every right one `equal`."""
import json, os, shutil, subprocess, sys, tempfile
import compare
import pair
import walk
from programs import P

slip, gcc, ccs = os.path.abspath(sys.argv[1]), '--gcc-install-dir=' + sys.argv[2], sys.argv[3:] or ['g++-13']
env = {**{k: v for k, v in os.environ.items() if k not in ('MAKEFLAGS', 'CARGO_MAKEFLAGS')}, 'SLIP_HARNESS': '1'}
bad = 0

# symbols that no demangler reads: renamed only where every name in them can be placed
for sym, stay, want in (('_Z1fILDmtyN6legacy1TEEEiv', (), '_Z1fILDmtyN4acme1TEEEiv'),  # legacy::T, moves
                        ('_Z1fILDmtyN6legacy1TEEEiv', ('legacy::T',), '_Z1fILDmtyN6legacy1TEEEiv'),  # stays
                        ('_Z1fILDmtyN5other6legacy1TEEEiv', (), None),  # another namespace of that name
                        ('_Z1fILDmta6legacy1A_3OutEEiv', ('legacy::A',), '_Z1fILDmta6legacy1A_3OutEEiv'),  # an alias that stays
                        ('_Z1fILDmta6legacy1A_3OutEEiv', (), '_Z1fILDmta4acme1A_3OutEEiv')):  # an alias that moves
    unknown = set()
    got = pair.All('legacy', 'acme', stay).rename(sym, unknown)
    got = None if unknown else got
    if got != want:
        bad += 1
        print('symbol', sym, 'staying', stay, 'gives', got, 'not', want, '  <-- WRONG')

# the alignment of data is compared; a file that emits nothing of what moved says so
A = 'namespace legacy { template <class T> struct V { alignas(8) static char c[8]; }; template <class T> alignas(8) char V<T>::c[8]; void *p() { return V<int>::c; } }\n'
for cc in ccs:
    d = tempfile.mkdtemp()
    for text, image, want, some in ((A, A.replace('legacy', 'acme'), 'equal', True), (A, A.replace('legacy', 'acme').replace('alignas(8)', 'alignas(64)'), 'differs', True),
                                    ('#include <vector>\nnamespace legacy { struct S { int a; }; }\n', '#include <vector>\nnamespace acme { struct S { int a; }; }\n', 'equal', False)):
        open(d + '/a.cpp', 'w').write(text)
        open(d + '/b.cpp', 'w').write(image)
        v, i = pair.pair(d + '/a.cpp', d + '/b.cpp', pair.All('legacy', 'acme'), cc, ['-std=c++20', *[gcc][:'clang' in cc]])
        ok = v == want and bool(i.get('naming_moved')) == some
        bad += not ok
        print(cc, 'pair', want, 'naming a moved entity:', i.get('naming_moved'), '' if ok else f'  <-- WRONG: {v} {i}')
    shutil.rmtree(d)

bad += walk.run(ccs)

for std in ('c++17', 'c++20', 'c++23'):
    for name, (dep, src, wrong, right, lib, *least) in P.items():
        if least and int(std[-2:]) < least[0]:
            continue
        W = tempfile.mkdtemp()
        for k, t in (('src', src), ('wrong', wrong or ''), ('right', right or '')):
            os.makedirs(f'{W}/{k}/own')
            os.makedirs(f'{W}/{k}/dep')
            open(f'{W}/{k}/dep/d.h', 'w').write('#pragma once\n' + dep)
            open(f'{W}/{k}/own/a.cpp', 'w').write('#include "d.h"\n' + t)
        open(f'{W}/lib.cpp', 'w').write(lib)
        e = {'directory': f'{W}/src', 'file': f'{W}/src/own/a.cpp', 'arguments': ['clang++-19', gcc, f'-std={std}', f'-I{W}/src/dep', '-c', f'{W}/src/own/a.cpp']}
        json.dump([e], open(f'{W}/c.json', 'w'))
        r = subprocess.run([slip, 'migrate', 'run', '--db', 'c.json', '--from', 'legacy', '--to', 'acme', '--owned', f'{W}/src/own', '--readonly', f'{W}/src/dep', '--closed-world',
                            '--store', 'st', '-j', '1', '--summary', 's.json', '--patch', 'p'], cwd=W, env=env, capture_output=True, text=True)
        if not os.path.exists(f'{W}/s.json'):
            print('no summary', name, r.stderr[-300:])
            bad += 1
            continue
        s = json.load(open(f'{W}/s.json'))
        def units(plan, store):
            r = subprocess.run([slip, 'units', '--plan', plan, '--store', store, '--fields'], cwd=W, env=env, capture_output=True, text=True)
            assert r.returncode == 0, r.stderr
            return r.stdout
        text = units(s['plan'], 'st')
        open(f'{W}/units.txt', 'w').write(text)
        # the images here move everything owned: the units of the program without those of its read-only header alone. Where slip
        # holds one of them back, that is said in the line, and the comparison still gets the move the image makes.
        open(f'{W}/src/dep/only.cpp', 'w').write('#include "d.h"\n')
        json.dump([{**e, 'file': f'{W}/src/dep/only.cpp', 'arguments': [*e['arguments'][:-1], f'{W}/src/dep/only.cpp']}], open(f'{W}/d.json', 'w'))
        plan = subprocess.run([slip, 'plan', '--db', 'd.json', '--store', 'st2'], cwd=W, env=env, capture_output=True, text=True).stdout.split()[1]
        ids = lambda t: {f[0] for f in (l.split('\t') for l in t.splitlines()) if f[2] in compare.ENT and f[5].startswith('legacy::')}
        own = ids(text) - ids(units(plan, 'st2'))
        forced = '' if own == set(s['sides']['movers']) else ' [slip holds something back here]'
        s['sides'] = {'movers': sorted(own), 'stayers': []}
        json.dump(s, open(f'{W}/s.json', 'w'))
        m = compare.MOVED = compare.Moved(f'{W}/s.json', f'{W}/units.txt')
        for cc in ccs:
            for opt in ('-O0', '-O2'):
                out = []
                for k, want in (('wrong', 'differs'), ('right', 'equal')):
                    if (right if k == 'right' else wrong) is None:
                        continue
                    v = compare.unit((e, cc, [(f'{W}/src', f'{W}/{k}')], [opt, *[gcc][:'clang' in cc]]))
                    val = []
                    for t in ('src', k):
                        x = subprocess.run([cc, *[gcc][:'clang' in cc], f'-std={std}', '-w', opt, f'-I{W}/{t}/dep', f'{W}/{t}/own/a.cpp', f'{W}/lib.cpp', '-o', f'{W}/x'], capture_output=True)
                        val.append(subprocess.run([f'{W}/x']).returncode if x.returncode == 0 else 'does not build')
                    ok = v[1] == want and (val[0] != val[1]) == (k == 'wrong')
                    bad += not ok
                    out.append(f"{k} image: value {val[0]} -> {val[1]}, {v[1]}" + (f" ({v[2].get('first') or v[2].get('error')})" if v[1] != 'equal' else '') + ('' if ok else '   <-- WRONG'))
                print(f'{std} {cc} {opt} {name}{forced}: ' + '; '.join(out), flush=True)
        shutil.rmtree(W)
print('all as expected' if not bad else f'{bad} not as expected')
sys.exit(bool(bad))
