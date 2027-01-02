#!/usr/bin/env python3
"""The symbol after-check: which symbols do your objects AND the libraries you link both define?

    same-names.py --ours PATH [--ours PATH]... --theirs PATH [--theirs PATH]...
                  [--save FILE] [--before FILE] [--new-root NAME] [--all] [--nm nm] [--filt c++filt]

PATH is an object file, a static library, or a directory that is searched for both (.o .obj .a).

--ours         what the build makes from the code that moves
--theirs       the static libraries and objects that the program links and that the run did not own
--save FILE    write the result of this build to FILE (do it on the unmoved build)
--before FILE  the saved result of the unmoved build: print only what the move added
--new-root NAME  print and count only symbols of this namespace. The number of the others is printed
--all          print every symbol of an entity, not the first three

Both definitions of a symbol are
  strong   the link fails, or takes the one that it finds first
  weak     merged silently: wrong when the two definitions differ
  mixed    one is strong and one weak: the strong one is taken silently, for both
An inline function or a template of a header that both sides read is weak on both sides, and that is right.
So the symbols are grouped by the entity they belong to. Ask for each: is it one entity from one header, or
two entities with one name? An entity's template arguments are left out. A group can be a namespace, for
functions and variables of a namespace.

Only symbols that the compiler emitted are seen. Shared libraries are not read.
Exit status: 0, the move added nothing (or no --before was given); 1, it added symbols; 2, an error.
The output holds names: keep it on the machine.
"""
import argparse
import collections
import json
import os
import re
import subprocess
import sys

STRONG, WEAK = 'TDBRSGCAi', 'VWu'  # the letters of `nm` for symbols that other objects can see
FORMAT = 'same-names 1'


class Problem(Exception):
    pass


def files(paths):
    found = set()
    for path in paths:
        if os.path.isdir(path):
            for d, _, names in os.walk(path):
                found.update(os.path.realpath(os.path.join(d, n)) for n in names if n.endswith(('.o', '.obj', '.a')))
        elif os.path.exists(path):
            found.add(os.path.realpath(path))
        else:
            raise Problem('no such file: ' + path)
    return found


def run(words, text=None):
    r = subprocess.run(words, input=text, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                       universal_newlines=True, errors='surrogateescape')
    if r.returncode:
        raise Problem('%s: exit %d: %s' % (' '.join(words)[:200], r.returncode, r.stderr.strip()[:300]))
    return r.stdout


def symbols(nm, side, paths):
    """{symbol: (is one definition strong, {where})}"""
    table, empty = {}, 0
    for path in sorted(paths):
        where, any_here = os.path.basename(path), False
        for line in run([nm, '-P', '--defined-only', path]).splitlines():
            f = line.split()
            if line.endswith(':'):  # a member of a library: `lib.a[member.o]:`
                where = os.path.basename(path) + line[line.rfind('['):-1] if '[' in line else where
            elif len(f) >= 2 and len(f[1]) == 1:
                any_here = True
                if f[1] in STRONG + WEAK:
                    strong, places = table.get(f[0], (False, set()))
                    places.add(f[1] + ' ' + where)
                    table[f[0]] = (strong or f[1] in STRONG, places)
        empty += not any_here
    print('%s: %d files, %d without a symbol; %d symbols defined' % (side, len(paths), empty, len(table)))
    if not table:
        raise Problem('%s: nm found no symbol (no object file there, or link-time-optimization objects that '
                      'this nm cannot read: see --nm)' % side)
    return table


def parts(name):
    """The `::` parts of a demangled name without its parameters; an operator is one part."""
    out, start, depth, k = [], 0, 0, 0
    while k < len(name):
        if depth == 0 and k == start and re.match(r'operator\b', name[k:]):
            break
        if name[k] in '<([{':
            depth += 1
        elif name[k] in '>)]}' and name[k - 1:k + 1] != '->':
            depth -= 1
        elif depth == 0 and name.startswith('::', k):
            out.append(name[start:k])
            k += 2
            start = k
            continue
        k += 1
    return out + [name[start:]]


def bare(part):
    """A part without its template arguments."""
    return part if part.startswith(('(', '{', "'")) else part.split('<')[0]


def belongs(name, root):
    """(the entity that the symbol `name` is of, is it in the namespace `root`)"""
    special = re.match(r'(?:[A-Za-z-]+ )+?(?:for|to) ', name)
    path = parts(name[special.end():] if special else name)
    inside = root is not None and path[:len(root)] == root and len(path) > len(root)
    of_class = special and re.match(r'(?:vtable|VTT|typeinfo|typeinfo name|construction vtable) for ', name)
    if not of_class and len(path) > 1 and path[:-1] != root:
        path = path[:-1]
    return '::'.join(bare(x) for x in path), inside


def main():
    p = argparse.ArgumentParser(usage=__doc__, allow_abbrev=False)
    p.add_argument('--ours', action='append', required=True)
    p.add_argument('--theirs', action='append', required=True)
    p.add_argument('--save')
    p.add_argument('--before')
    p.add_argument('--new-root')
    p.add_argument('--all', action='store_true')
    p.add_argument('--nm', default='nm')
    p.add_argument('--filt', default='c++filt')
    o = p.parse_args()
    before = {}
    if o.before:
        with open(o.before, encoding='utf-8', errors='surrogateescape') as f:
            saved = json.load(f)
        if not isinstance(saved, dict) or saved.get('format') != FORMAT:
            raise Problem('--before: not a file that --save wrote')
        before = saved['symbols']
    a, b = files(o.ours), files(o.theirs)
    if a & b:
        raise Problem('%d files are on both sides, such as %s' % (len(a & b), sorted(a & b)[0]))
    ours, theirs = symbols(o.nm, 'ours', a), symbols(o.nm, 'theirs', b)
    both = {}
    for s in ours.keys() & theirs.keys():
        strong = ours[s][0] + theirs[s][0]
        both[s] = ('weak', 'mixed', 'strong')[strong]
    if o.save:
        with open(o.save, 'w', encoding='utf-8', errors='surrogateescape') as f:
            json.dump({'format': FORMAT, 'symbols': both}, f, indent=0, sort_keys=True)
    # A symbol whose binding is another one now has got another definition: it counts as added.
    shown = sorted(s for s in both if before.get(s) != both[s])
    print('defined on both sides: %d' % len(both)
          + ('; before the move %d; added by the move %d' % (len(before), len(shown)) if o.before else ''))
    text = '\n'.join(shown) + '\n'
    # `-p` leaves out parameters and return types: the entity is read from that form.
    full, short = (run([o.filt] + w, text).splitlines() if shown else [] for w in ([], ['-p']))
    if len(full) != len(shown) or len(short) != len(shown):
        raise Problem('%s did not answer with one line for each symbol' % o.filt)
    root, groups, others = o.new_root.strip(':').split('::') if o.new_root else None, {}, 0
    for s, long_name, name in zip(shown, full, short):
        entity, inside = belongs(name, root)
        if root and not inside:
            others += 1
            continue
        groups.setdefault(both[s], collections.defaultdict(list))[entity].append((long_name, s))
    if root:
        print('not in %s, and not shown: %d' % (o.new_root, others))
    for binding in ('weak', 'mixed', 'strong'):
        group = groups.get(binding, {})
        print('\n%s: %d symbols of %d entities' % (binding, sum(map(len, group.values())), len(group)))
        for entity, held in sorted(group.items()):
            print('  %s: %d' % (entity, len(held)))
            for name, s in held if o.all else held[:3]:
                print('    %s' % name)
                for side, table in (('ours', ours), ('theirs', theirs)):
                    at = sorted(table[s][1])
                    print('      %s: %s%s' % (side, ', '.join(at[:3]),
                                              ' and %d more' % (len(at) - 3) if len(at) > 3 else ''))
            if len(held) > 3 and not o.all:
                print('    and %d more' % (len(held) - 3))
    return 1 if o.before and groups else 0


if __name__ == '__main__':
    try:
        sys.exit(main())
    except (Problem, OSError, ValueError) as e:
        print('same-names.py: %s' % e, file=sys.stderr)
        sys.exit(2)
