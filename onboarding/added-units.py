#!/usr/bin/env python3
"""Write added units: source files that only show a run the headers of a library.

    added-units.py --headers DIR [--headers DIR]... --db DB.json --like FILE [--like DIRPREFIX=FILE]...
                   --out DIR --add-db ADD.json [--drop LIST] [--last LIST] [--each]
                   [--suffix=.h]... [--extensionless]

A run finds a clash of two names only if some unit of its database declares both. A library that the
program links, and whose headers no unit reads, is not seen: the move can then give a class of yours the
name of a class of that library, and the run publishes a wrong program. An added unit is the cure. It is a
source file that holds nothing but `#include` lines, one for each header of one directory. It is not owned
and nothing in it moves. It is never built: only Slip reads it.

--headers DIR          a directory with headers; every directory below it that has one gets a unit
--db DB.json           the compilation database that holds the files of --like
--like FILE            a source file of DB.json: the added units are parsed with its command
--like DIRPREFIX=FILE  the same for the headers below DIRPREFIX only; the longest prefix wins
--out DIR              the folder for the added source files, OUTSIDE every owned directory
--add-db ADD.json      the entries of the added units, a JSON list to append to the run's database
--drop LIST            a file with one header path on each line: these are left out
--last LIST            the same form: these come after the other headers of their directory (a header may
                       parse only then). A header that is in both lists is left out
--each                 to find the headers that do not parse: one unit for each header, alone; with --last,
                       one unit for each header of LIST, after the others of its directory. The header
                       that a unit is about is its last line
--suffix=WORD          a suffix of a header name, in place of .h .hpp .hh .hxx; once for each suffix
--extensionless        take files without a suffix too

It prints a table with paths: keep it on the machine.
"""
import argparse
import json
import os
import shlex
import sys

real = os.path.realpath


def listed(path):
    if not path:
        return set()
    with open(path, encoding='utf-8', errors='surrogateescape') as f:
        return {real(line.strip()) for line in f if line.strip()}


def find(roots, suffixes, extensionless):
    """[(unit name, directory, headers)], in an order that does not depend on the lists."""
    found, seen, names = [], set(), set()
    for k, root in enumerate(roots, 1):
        if not os.path.isdir(root):
            sys.exit('added-units.py: --headers %s is not a directory' % root)
        root = os.path.abspath(root)
        for d, below, files in os.walk(root):
            below.sort()
            heads = sorted(os.path.join(d, f) for f in files
                           if f.endswith(tuple(suffixes)) or (extensionless and '.' not in f))
            if real(d) in seen or not heads:
                continue
            seen.add(real(d))
            rel = os.path.relpath(d, root)
            name = 'see-' + ('%d-' % k if len(roots) > 1 else '')
            name += 'top' if rel == '.' else rel.replace(os.sep, '-')
            base, n = name, 1
            while name in names:  # `a/b` and `a-b`
                n += 1
                name = '%s.%d' % (base, n)
            names.add(name)
            found.append((name, d, heads))
    return found


def choose(likes, db):
    """[(prefix or '', entry, file)], the longest prefix first."""
    by_file, out = {}, []
    for e in db:
        by_file.setdefault(real(os.path.join(e.get('directory', ''), e['file'])), e)
    for text in likes:
        prefix, eq, path = text.partition('=')
        if not eq or os.path.exists(text):
            prefix, path = '', text
        if real(path) not in by_file:
            sys.exit('added-units.py: --like: the database has no entry for %s' % path)
        out.append((real(prefix) if prefix else '', by_file[real(path)], path))
    return sorted(out, key=lambda x: -len(x[0]))


def borrow(entry, source):
    """The entry for `source` with the command of `entry`."""
    words, folder = entry.get('arguments') or shlex.split(entry['command']), entry.get('directory', '')
    old, args, placed, k = real(os.path.join(folder, entry['file'])), [words[0]], False, 1
    while k < len(words):
        w = words[k]
        k += 1
        if w in ('-o', '-MF', '-MT', '-MQ'):  # what the command writes
            k += 1
        elif w in ('-MD', '-MMD', '-MP') or w.startswith(('-o', '-MF', '-MT', '-MQ')):
            pass
        elif not w.startswith('-') and real(os.path.join(folder, w)) == old:
            args.append(source)
            placed = True
        else:
            args.append(w)
    if not placed:
        sys.exit('added-units.py: the command of %s does not name the file' % entry['file'])
    args[1:1] = ['-o', source + '.o']
    return {'directory': folder, 'file': source, 'arguments': args, 'output': source + '.o'}


def main():
    p = argparse.ArgumentParser(usage=__doc__, allow_abbrev=False)
    p.add_argument('--headers', action='append', required=True)
    p.add_argument('--db', required=True)
    p.add_argument('--like', action='append', required=True)
    p.add_argument('--out', required=True)
    p.add_argument('--add-db', required=True)
    p.add_argument('--drop')
    p.add_argument('--last')
    p.add_argument('--each', action='store_true')
    p.add_argument('--suffix', action='append')
    p.add_argument('--extensionless', action='store_true')
    o = p.parse_args()
    if os.path.exists(o.add_db) and os.path.samefile(o.add_db, o.db):
        sys.exit('added-units.py: ADD.json is DB.json; name another file')
    with open(o.db, encoding='utf-8', errors='surrogateescape') as f:
        likes = choose(o.like, json.load(f))
    drop, last = listed(o.drop), listed(o.last)
    groups = find(o.headers, o.suffix or ['.h', '.hpp', '.hh', '.hxx'], o.extensionless)
    os.makedirs(o.out, exist_ok=True)
    out, entries, rows, known = real(o.out), [], [], set()
    for name, d, heads in groups:
        known.update(real(h) for h in heads)
        first = [h for h in heads if real(h) not in drop and real(h) not in last]
        late = [h for h in heads if real(h) not in drop and real(h) in last]
        if o.each:
            units = [('%s.%d' % (name, k), (first if o.last else []) + [h])
                     for k, h in enumerate(late if o.last else first, 1)]
        else:
            units = [(name, first + late)] if first + late else []
        like = next((x for x in likes if not x[0] or (real(d) + os.sep).startswith(x[0].rstrip(os.sep) + os.sep)),
                    None)
        if units and not like:
            sys.exit('added-units.py: no --like covers %s' % d)
        for unit, held in units:
            source = os.path.join(out, unit + '.cpp')
            with open(source, 'w', encoding='utf-8', errors='surrogateescape') as f:
                f.write(''.join('#include "%s"\n' % h for h in held))
            entries.append(borrow(like[1], source))
        rows.append((name, len(units), len(first + late), len(heads) - len(first + late), d,
                     like[2] if units else '-'))
    with open(o.add_db, 'w', encoding='utf-8', errors='surrogateescape') as f:
        json.dump(entries, f, indent=1, ensure_ascii=False)
    print('units  headers  dropped  name, directory, command of')
    for name, units, held, gone, d, like in rows:
        print('%5d  %7d  %7d  %s, %s, %s' % (units, held, gone, name, d, like))
    print('%d units; %d headers in; %d dropped; %d lines of the lists name no header found'
          % (len(entries), sum(r[2] for r in rows), sum(r[3] for r in rows), len((drop | last) - known)))


if __name__ == '__main__':
    main()
