#!/usr/bin/env python3
"""Copy a compilation database for Slip.

    mkdb.py IN.json OUT.json /path/to/g++ [PARSE_ERR]

Keeps the C++ entries, puts `--gcc-install-dir=<that g++'s folder>` as the
first word after the compiler (so that the front end reads the same libstdc++
as the compiler), and, when PARSE_ERR (the standard error of `slip parse`) is
given, leaves out the files it names.
"""
import json
import os
import re
import shlex
import subprocess
import sys


def main():
    if len(sys.argv) not in (4, 5):
        sys.exit(__doc__)
    src, dst, gxx = sys.argv[1:4]
    drop = set()
    if len(sys.argv) == 5:
        for line in open(sys.argv[4], errors='replace'):
            m = re.match(r'slip: [^:]+: (.*?): ', line)
            if m:
                drop.add(os.path.normpath(m.group(1)))
    folder = subprocess.check_output([gxx, '-print-libgcc-file-name']).decode().strip().rsplit('/', 1)[0]
    cxx = re.compile(r'(.*-)?[gc]\+\+(-[0-9.]+)?$')
    out, not_cxx, dropped = [], 0, 0
    db = json.load(open(src))
    for e in db:
        a = e.get('arguments') or shlex.split(e['command'])
        c = 1 if os.path.basename(a[0]) == 'ccache' else 0
        if not cxx.match(os.path.basename(a[c])):
            not_cxx += 1
            continue
        f = os.path.normpath(os.path.join(e.get('directory', ''), e['file']))
        if f in drop or os.path.normpath(e['file']) in drop:
            dropped += 1
            continue
        e = dict(e)
        e.pop('command', None)
        e['arguments'] = [a[c], '--gcc-install-dir=' + folder] + a[c + 1:]
        out.append(e)
    json.dump(out, open(dst, 'w'), indent=1)
    print('%d entries; %d not C++; %d named in the error file; %d kept; GCC folder ends in %s'
          % (len(db), not_cxx, dropped, len(out), '/'.join(folder.rsplit('/', 2)[-2:])))


main()
