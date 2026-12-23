#!/usr/bin/env python3
"""Moves legacy to acme in every program beside this file and builds it before and after.
`after/` holds the published images and is not run.

    SLIP=<slip binary> MODES="old ladders judged" python3 run.py [program...]

`judged` needs a binary that has --judged-control. CXX is a comma list of compiler commands
(default clang++-19,g++-13,g++-14); STD a list of standards (default "20 23"). One line per run:
the result before -> after, per compiler. `CE` = does not build or link.
"""
import json, os, shlex, shutil, subprocess, sys, tempfile
HERE = os.path.dirname(os.path.abspath(__file__))
SLIP = os.environ['SLIP']
CXX = os.environ.get('CXX', 'clang++-19,g++-13,g++-14').split(',')
MODES = {'old': [], 'ladders': ['--site-ladders', '--judge-rounds', '10'], 'judged': ['--judged-control']}

def value(cxx, std, root):
    exe = os.path.join(root, 'x')
    if subprocess.run([*shlex.split(cxx), '-w', '-std=c++' + std, 'm.cpp', '-o', exe], cwd=root, capture_output=True).returncode:
        return 'CE'
    return str(subprocess.run([exe]).returncode)

def run(name, std, mode):
    with tempfile.TemporaryDirectory() as w:
        src, after = os.path.join(w, 'src'), os.path.join(w, 'after')
        shutil.copytree(os.path.join(HERE, name), src)
        db = [{'directory': src, 'file': 'm.cpp', 'arguments': ['clang++-19', '-std=c++' + std, '-c', 'm.cpp']}]
        json.dump(db, open(os.path.join(w, 'db.json'), 'w'))
        env = {k: v for k, v in os.environ.items() if k not in ('MAKEFLAGS', 'CARGO_MAKEFLAGS', 'SLIP_JOBSERVER_FIFO', 'TM_JOBSERVER_FIFO')}
        r = subprocess.run([SLIP, 'migrate', 'run', '-j', '1', '--from', 'legacy', '--to', 'acme', '--db', 'db.json', '--owned', 'src',
                            '--readonly', 'src/dep', '--store', 'store', *MODES[mode], '--relative-to', 'src', '--patch', 'p.patch',
                            '--summary', 's.json'], cwd=w, env={**env, 'SLIP_HARNESS': '1'}, capture_output=True, text=True)
        patch = os.path.join(w, 'p.patch')
        published = os.path.exists(patch) and os.path.getsize(patch) > 0
        shutil.copytree(src, after)
        if published:
            subprocess.run(['patch', '-s', '-p0', '-i', patch], cwd=after, check=True)
        values = ', '.join(f'{c.split()[0].split("/")[-1]} {value(c, std, src)} -> {value(c, std, after)}' for c in CXX)
        print(f'{name} C++{std} {mode}: rc {r.returncode}, {"published" if published else "nothing published"}: {values}', flush=True)

names = sys.argv[1:] or sorted(d for d in os.listdir(HERE) if d != "after" and os.path.isdir(os.path.join(HERE, d)))
for n in names:
    for s in os.environ.get('STD', '20 23').split():
        for m in os.environ.get('MODES', 'old ladders').split():
            run(n, s, m)
