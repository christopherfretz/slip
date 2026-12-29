#!/usr/bin/env python3
"""Make a one-entry database that compiles which.cpp with a real entry's flags.

    mkwhich.py DB.json /abs/path/to/which.cpp WHICH.json

DB.json is a database written by mkdb.py (entries have `arguments`).
"""
import json
import os
import sys


def main():
    if len(sys.argv) != 4:
        sys.exit(__doc__)
    db, which, dst = sys.argv[1:4]
    which = os.path.abspath(which)
    e = dict(json.load(open(db))[0])
    d = e.get('directory', '')
    old = os.path.normpath(os.path.join(d, e['file']))
    args, hits = [], 0
    for a in e['arguments']:
        if os.path.normpath(os.path.join(d, a)) == old:
            args.append(which)
            hits += 1
        else:
            args.append(a)
    if hits != 1:
        sys.exit('mkwhich.py: the source file is named %d times in the entry, expected once' % hits)
    e['arguments'] = args
    e['file'] = which
    json.dump([e], open(dst, 'w'), indent=1)
    print('one entry written')


main()
