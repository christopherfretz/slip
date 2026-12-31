#!/usr/bin/env python3
"""Copy a compilation database for Slip. The original stays as it is.

    mkdb.py IN.json OUT.json /path/to/g++ [PARSE_ERR] [--drop=-fOPTION]... [--add=-DNAME=1]...
               [--std=gnu++17]

Keeps the C++ entries, puts `--gcc-install-dir=<that g++'s folder>` as the
first word after the compiler (so that the front end reads the same libstdc++
as the compiler), and, when PARSE_ERR (the standard error of `slip parse`) is
given, leaves out the files it names. A launcher such as `ccache` is left out.

--drop=WORD   leaves this word out of every command; give it once for each word
--add=WORD    puts this word into every command, before the command's own words;
              give it once for each word; a word that a command has already is not repeated
--std=WORD    puts -std=WORD in the place of each -std= word
"""
import argparse
import json
import os
import re
import shlex
import subprocess
import sys

LAUNCHERS = ('ccache', 'sccache', 'distcc', 'icecc', 'gomacc')


def named_in(path):
    """The files that the lines `slip: <status>: <file>: <message>` name."""
    found = set()
    with open(path, encoding='utf-8', errors='surrogateescape') as f:
        for line in f:
            m = re.match(r'slip: (?:diagnosed|rejected|failed): (.*)', line)
            # A path can hold `: ` too, so each of its places can be the end.
            for end in re.finditer(': ', m.group(1)) if m else ():
                found.add(m.group(1)[:end.start()])
    return found


def main():
    p = argparse.ArgumentParser(usage=__doc__, allow_abbrev=False)
    p.add_argument('src')
    p.add_argument('dst')
    p.add_argument('gxx')
    p.add_argument('parse_err', nargs='?')
    p.add_argument('--drop', action='append', default=[])
    p.add_argument('--add', action='append', default=[])
    p.add_argument('--std')
    o = p.parse_args()
    if os.path.exists(o.dst) and os.path.samefile(o.src, o.dst):
        sys.exit('mkdb.py: OUT.json is IN.json; name another file')
    refused = named_in(o.parse_err) if o.parse_err else set()
    libgcc = subprocess.check_output([o.gxx, '-print-libgcc-file-name']).decode().strip()
    folder = os.path.realpath(os.path.dirname(libgcc))
    cxx = re.compile(r'(.*-)?[gc]\+\+(-[0-9.]+)?$')
    out, not_cxx, dropped, words = [], 0, 0, 0
    with open(o.src, encoding='utf-8', errors='surrogateescape') as f:
        db = json.load(f)
    for e in db:
        a = e.get('arguments') or shlex.split(e['command'])
        while len(a) > 1 and os.path.basename(a[0]) in LAUNCHERS:
            a = a[1:]
        if not cxx.match(os.path.basename(a[0])):
            not_cxx += 1
            continue
        # `slip parse` prints real paths.
        if os.path.realpath(os.path.join(e.get('directory', ''), e['file'])) in refused:
            dropped += 1
            continue
        # A copy made by this script has the option already: it is not repeated.
        rest = [w for w in a[1:] if w not in o.drop and not w.startswith('--gcc-install-dir=')]
        words += sum(1 for w in a[1:] if w in o.drop)
        if o.std:
            rest = ['-std=' + o.std if w.startswith('-std=') else w for w in rest]
        e = dict(e)
        e.pop('command', None)
        added = [w for w in o.add if w not in rest]
        e['arguments'] = [a[0], '--gcc-install-dir=' + folder] + added + rest
        out.append(e)
    with open(o.dst, 'w', encoding='utf-8', errors='surrogateescape') as f:
        json.dump(out, f, indent=1, ensure_ascii=False)
    print('%d entries; %d not C++; %d named in the error file; %d kept; %d words left out; '
          'GCC folder ends in %s' % (len(db), not_cxx, dropped, len(out), words,
                                     '/'.join(folder.split('/')[-2:])))


if __name__ == '__main__':
    main()
