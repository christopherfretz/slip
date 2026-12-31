#!/usr/bin/env python3
"""Joins the four clang sections of the wide stand-in into one, and checks that it is closed.

    join.py ROOT OUT [PARSE_ERR]     writes OUT/section.json (the database) and OUT/owned.txt
    join.py --closed ROOT OUT WORKERS

The database is the four sections' own databases one after the other; the
ownership is the union of the four sections' owned paths. With PARSE_ERR, the
standard error of `slip parse` over that database, the units it names as
refused are left out: one of them would end the run at its first fold. --closed runs every
command of the wide database that is NOT in it with -M under the real compiler
and lists those that read a file below an owned path (OUT/not-closed.txt), and
says which files of clang the units in it read that no owned path holds.
"""
import collections
import concurrent.futures
import json
import os
import re
import subprocess
import sys

SECTIONS = ('clang-ast-sema', 'clang-analysis', 'clang-codegen-driver', 'clang-tooling')


def join(root, out, parse_err=None):
    s = {x['name']: x for x in json.load(open(root + '/wide/sections/sections.json'))}
    assert all((s[n]['from'], s[n]['to']) == ('clang', 'llvm') for n in SECTIONS)
    db = [e for n in SECTIONS for e in json.load(open(root + '/wide/sections/' + s[n]['database']))]
    owned = [d for n in SECTIONS for d in s[n]['owned']]
    assert len(set(owned)) == len(owned) and len({(e['file'], e['output']) for e in db}) == len(db)
    if parse_err:
        text = [x for x in open(parse_err, errors='replace') if re.match('slip: (diagnosed|rejected|failed): ', x)]
        refused = {e['file'] for e in db if any(': ' + os.path.realpath(e['file']) + ': ' in x for x in text)}
        db = [e for e in db if e['file'] not in refused]
        print('left out, the front end refuses them: %d' % len(refused))
        for x in sorted(refused):
            print('  ' + os.path.relpath(x, root))
    json.dump(db, open(out + '/section.json', 'w'), indent=0)
    open(out + '/owned.txt', 'w').writelines('%s/%s\n' % (root, d) for d in owned)
    print('joined: %d units, %d owned paths' % (len(db), len(owned)))


def inputs(e):
    words, skip = [], False
    for w in e['arguments']:
        if skip:
            skip = False
        elif w == '-o':
            skip = True
        elif w != '-c' and not w.startswith('--gcc-install-dir='):
            words.append(w)
    words.insert(1, '-M')
    p = subprocess.run(words, cwd=e['directory'], capture_output=True, text=True, errors='replace')
    names = p.stdout.replace('\\\n', ' ').split(': ', 1)[-1].split()
    return e['file'], p.returncode, {os.path.normpath(os.path.join(e['directory'], n)) for n in names}


def closed(root, out, workers):
    whole = json.load(open(root + '/wide/compile_commands.json'))
    inside = {(e['file'], e['output']) for e in json.load(open(out + '/section.json'))}
    owned = {x for x in open(out + '/owned.txt').read().split('\n') if x}

    def is_owned(f):
        while len(f) > len(root):
            if f in owned:
                return True
            f = os.path.dirname(f)
        return False
    count, bad, free = collections.Counter(), [], collections.Counter()
    with concurrent.futures.ThreadPoolExecutor(int(workers)) as pool:
        for e, (f, rc, files) in zip(whole, pool.map(inputs, whole)):
            here = (e['file'], e['output']) in inside
            count['inside' if here else 'outside'] += 1
            count['failed'] += rc != 0
            if here:
                free.update(x for x in files if os.path.relpath(x, root).startswith(('src/clang/', 'build/tools/clang/'))
                            and not is_owned(x))
            else:
                hit = sorted(filter(is_owned, files))
                if hit:
                    bad.append('%s\t%d\t%s\n' % (f, len(hit), hit[0]))
    open(out + '/not-closed.txt', 'w').writelines(bad)
    print('units inside %(inside)d, outside %(outside)d, -M failed %(failed)d' % count)
    print('units outside that read an owned file: %d' % len(bad))
    print('files of clang that units inside read and nobody owns: %d' % len(free))
    for x, n in free.most_common(40):
        print('  %5d %s' % (n, os.path.relpath(x, root)))


if __name__ == '__main__':
    if len(sys.argv) == 5 and sys.argv[1] == '--closed':
        closed(os.path.realpath(sys.argv[2]), *sys.argv[3:])
    elif len(sys.argv) in (3, 4):
        join(os.path.realpath(sys.argv[1]), *sys.argv[2:])
    else:
        sys.exit(__doc__)
