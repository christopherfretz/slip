#!/usr/bin/env python3
"""The hand edit of the two enumerations (Slip gap: `slip rename` takes no enumeration).

    rename-enums.py ROOT NAME [--write]        NAME is CallingConv or SyncScope

Writes NAME_clang for NAME in the C++ files below the owned paths of clang
(ROOT/wide/owned.txt), source and generated, wherever the token names the
enumeration `clang::NAME`. Not touched: comments, strings, #include lines,
`llvm::NAME` (a namespace), and variables and enumerators called NAME: in the
files of VARIABLES a token is the enumeration only if an identifier or `::`
follows it. The property tables (*.td) that generate C++ get the new C++ name
where they gave none. The proof is the parse of every unit afterwards.
"""
import os
import re
import sys

EXT = ('.h', '.cpp', '.inc', '.def', '.hpp', '.cc', '.c')
VARIABLES = {'lib/CodeGen/CGCall.cpp', 'lib/CodeGen/CodeGenModule.h', 'lib/CodeGen/CodeGenModule.cpp',
             'lib/CodeGen/CGVTables.cpp', 'lib/Sema/SemaDecl.cpp', 'lib/CodeGen/Targets/X86.cpp'}
SKIP = re.compile(r'//(?:\\\n|[^\n])*|/\*.*?\*/|R"([^(\s]*)\(.*?\)\1"|"(?:\\.|[^"\\\n])*"|'
                  r"(?<![0-9A-Fa-f])'(?:\\.|[^'\\\n])+'|^[ \t]*#[ \t]*include[^\n]*", re.S | re.M)


def edit(rel, text, name):
    out, places, last = [], [], 0
    token = re.compile(r'(?<![\w$])%s(?![\w$])' % name)
    dead = [m.span() for m in SKIP.finditer(text)]
    i = 0
    for m in token.finditer(text):
        while i < len(dead) and dead[i][1] <= m.start():
            i += 1
        if i < len(dead) and dead[i][0] <= m.start():
            continue
        if re.search(r'llvm\s*::\s*$', text[max(0, m.start() - 80):m.start()]):
            continue
        after = text[m.end():m.end() + 80].lstrip()
        if rel in VARIABLES and not re.match(r'::|[A-Za-z_]', after):
            continue
        out += [text[last:m.start()], name + '_clang']
        last = m.end()
        places.append(text.count('\n', 0, m.start()) + 1)
    return ''.join(out + [text[last:]]), places


def main():
    root, name, write = sys.argv[1], sys.argv[2], '--write' in sys.argv
    files = set()
    for d in open(root + '/wide/owned.txt').read().split('\n'):
        if os.path.isfile(d):
            files.add(d)
        for base, _, names in os.walk(d):
            files.update(os.path.join(base, n) for n in names if n.endswith(EXT))
    total = changed = 0
    for f in sorted(files):
        text = open(f, encoding='utf-8', errors='surrogateescape', newline='').read()
        rel = os.path.relpath(f, root + '/src/clang')
        new, places = edit(rel, text, name)
        if places:
            total += len(places)
            changed += 1
            print('%s: %s' % (os.path.relpath(f, root), ' '.join(map(str, places))))
            if write:
                open(f, 'w', encoding='utf-8', errors='surrogateescape', newline='').write(new)
    td = root + '/src/clang/include/clang/AST/PropertiesBase.td'
    text = open(td).read()
    old = 'def %s : EnumPropertyType;' % name
    if old in text:
        total += 1
        changed += 1
        print('%s: %d' % (os.path.relpath(td, root), text[:text.index(old)].count('\n') + 1))
        if write:
            open(td, 'w').write(text.replace(old, 'def %s : EnumPropertyType<"%s_clang">;' % (name, name)))
    print('%s: %d places in %d files%s' % (name, total, changed, '' if write else ' (not written)'))


main()
