#!/usr/bin/env python3
"""The wide database: written from a build folder, and checked with -M.

    wide_db.py write BUILD SRC OUT.json GXX
    wide_db.py check DB.json MISSING.txt WORKERS

`write` keeps every C++ command of llvm/ and clang/ (libraries, tools, unit
tests), the tools' main files that the configuration writes included. Left out, each with its count: C and assembler, the TableGen tools'
own sources (llvm/utils/TableGen, clang/utils/TableGen), third-party code
(googletest). In each command:
  --gcc-install-dir=<GXX's folder>  becomes the first word after the compiler
  -std=c++23                        becomes -std=gnu++23
  -fno-lifetime-dse                 is left out (`slip` does not know it)

`check` runs each command with -M in place of `-c -o`, without the word that
the compiler does not know, and lists the units that miss a file.
"""
import collections
import concurrent.futures
import json
import os
import re
import shlex
import subprocess
import sys

CXX = ('.cpp', '.cc', '.cxx', '.C')
TBLGEN = ('llvm/utils/TableGen/', 'clang/utils/TableGen/')


def write(build, src, out, gxx):
    lib = subprocess.check_output([gxx, '-print-libgcc-file-name'], text=True).strip()
    gcc = '--gcc-install-dir=' + os.path.realpath(os.path.dirname(lib))
    left, kept, no_source, stds, n = collections.Counter(), [], [], collections.Counter(), collections.Counter()
    for e in json.load(open(os.path.join(build, 'compile_commands.json'))):
        path = os.path.normpath(os.path.join(e['directory'], e['file']))
        rel = os.path.relpath(path, src)
        gen = os.path.relpath(path, build)
        if not gen.startswith('../'):  # a source the configuration writes: the main file of a tool
            rel = 'clang/' + gen if gen.startswith('tools/clang/') else 'llvm/' + gen
        if not path.endswith(CXX):
            left['C or assembler'] += 1
            continue
        if rel.startswith(TBLGEN):
            left['TableGen tools'] += 1
            continue
        if not rel.startswith(('llvm/', 'clang/')):
            left['not llvm/ or clang/ (googletest)' if rel.startswith('third-party/') else 'other: ' + rel] += 1
            continue
        if not os.path.exists(path):
            no_source.append(rel)
        words = shlex.split(e['command']) if 'command' in e else list(e['arguments'])
        new = [words[0], gcc]
        for w in words[1:]:
            if w == '-fno-lifetime-dse':
                continue
            if re.match(r'-std=(c|gnu)\+\+', w):
                w = '-std=gnu++23' if w == '-std=c++23' else w
                stds[w] += 1
            new.append(w)
        kept.append({'directory': e['directory'], 'arguments': new, 'file': path, 'output': e.get('output', '')})
        n[rel.split('/')[0]] += 1
        n['generated'] += not gen.startswith('../')
    kept.sort(key=lambda e: (e['file'], e['output']))
    json.dump(kept, open(out, 'w'), indent=0)
    files = len({e['file'] for e in kept})
    print('units: %d (LLVM %d, clang %d), %d distinct files, %d of them written by the configuration' % (
        len(kept), n['llvm'], n['clang'], files, n['generated']))
    print('left out:', dict(left))
    print('standards:', dict(stds))
    print('sources that do not exist:', len(no_source), *no_source)


def one(e):
    words, skip = [], False
    for w in e['arguments']:
        if skip:
            skip = False
        elif w == '-o':
            skip = True
        elif w != '-c' and not w.startswith('--gcc-install-dir='):
            words.append(w)
    words.insert(1, '-M')  # to standard output, never to a named file
    p = subprocess.run(words, cwd=e['directory'], stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True,
                       errors='replace', env={'PATH': os.environ['PATH'], 'LC_ALL': 'C'})
    first = next((x for x in p.stderr.splitlines() if 'error' in x), '') if p.returncode else ''
    return e['file'], p.returncode, first


def check(db, out, workers):
    db = json.load(open(db))
    with concurrent.futures.ThreadPoolExecutor(int(workers)) as pool:
        bad = [(f, line) for f, rc, line in pool.map(one, db) if rc]
    with open(out, 'w') as f:
        for name, line in bad:
            f.write('%s\t%s\n' % (name, line))
    print('checked %d units with %s workers' % (len(db), workers))
    print('units that miss a header: %d' % len(bad))


if __name__ == '__main__':
    if len(sys.argv) == 6 and sys.argv[1] == 'write':
        write(*sys.argv[2:])
    elif len(sys.argv) == 5 and sys.argv[1] == 'check':
        check(*sys.argv[2:])
    else:
        sys.exit(__doc__)
