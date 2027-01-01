#!/usr/bin/env python3
"""The hand edits of the macros that make a class name with `##`, or that use one argument both in a paste and as a class.

    paste-edits.py ROOT [--write] [--log FILE]

Adds include/clang/Basic/NodeNames.h. Its macro CLANG_NODE_NAME(Name) gives the
name of the class that a node list calls Name: Name itself, or Name_clang when
the header has a line for it (apply-names.py adds them, one for each name). In the macro definitions below,
a class name written `X##Type` becomes CLANG_NODE_NAME(X##Type), and a bare
parameter that names the class becomes CLANG_NODE_NAME(X). Names that are only
made from a node's name (VisitPointerType, BinaryOperatorClass,
NKI_PointerType, Type::Pointer) and printed strings keep the old letters.
"""
import os
import re
import sys

HEADER = '''//===--- NodeNames.h - Class names of the node lists ------------*- C++ -*-===//
//
// Part of the LLVM Project, under the Apache License v2.0 with LLVM Exceptions.
// See https://llvm.org/LICENSE.txt for license information.
// SPDX-License-Identifier: Apache-2.0 WITH LLVM-exception
//
//===----------------------------------------------------------------------===//
///
/// \\file
/// CLANG_NODE_NAME(Name) is the name of the class that StmtNodes.inc and
/// TypeNodes.inc call Name. It is Name, except for the classes that have a
/// CLANG_NODE_IS_ line below.
///
//===----------------------------------------------------------------------===//

#ifndef LLVM_CLANG_BASIC_NODENAMES_H
#define LLVM_CLANG_BASIC_NODENAMES_H

#define CLANG_NODE_NAME_2(Ignored, Name, ...) Name
#define CLANG_NODE_NAME_1(...) CLANG_NODE_NAME_2(__VA_ARGS__)
#define CLANG_NODE_NAME(Name) CLANG_NODE_NAME_1(CLANG_NODE_IS_##Name, Name, ~)

#endif // LLVM_CLANG_BASIC_NODENAMES_H
'''

# Lists of types: `X##Type` in these macros is a class. Lists of statements: a bare parameter is one.
TYPES = re.compile(r'(ABSTRACT_|LEAF_|DEPENDENT_|NON_CANONICAL_|NON_CANONICAL_UNLESS_DEPENDENT_)?TYPE$|NON_CANONICAL_UNLESS_DEPENDENT$')
STMTS = re.compile(r'(ABSTRACT_)?STMT$|EXPR$')
# Helpers of the lists: the parameter that is a class.
HELPERS = {('include/clang/AST/RecursiveASTVisitor.h', 'TRAVERSE_STMT_BASE'): ['CLASS'],
           ('include/clang/AST/RecursiveASTVisitor.h', 'DEF_TRAVERSE_TYPE'): ['TYPE'],
           ('include/clang/AST/RecursiveASTVisitor.h', 'DEF_TRAVERSE_TYPELOC'): ['TYPE'],
           ('include/clang/AST/RecursiveASTVisitor.h', 'DEF_TRAVERSE_STMT'): ['STMT'],
           ('include/clang/AST/TypeVisitor.h', 'DISPATCH'): ['CLASS'],
           ('include/clang/AST/StmtVisitor.h', 'PTR'): ['CLASS'],
           ('include/clang/AST/ASTTypeTraits.h', 'KIND_TO_KIND_ID'): ['Class'],
           ('lib/Analysis/CloneDetection.cpp', 'DEF_ADD_DATA'): ['CLASS'],
           ('lib/Analysis/CloneDetection.cpp', 'SKIP'): ['CLASS'],
           ('unittests/AST/DataCollectionTest.cpp', 'DEF_ADD_DATA'): ['CLASS']}
# These helpers take the node's name and ask for the class themselves.
TAKE_NODE = re.compile(r'(?:TRAVERSE_STMT_BASE|DISPATCH|PTR|KIND_TO_KIND_ID)\([^()]*$')
INCLUDE_IN = {'include/clang/AST/ASTFwd.h': '#define LLVM_CLANG_AST_ASTFWD_H\n\n',
              'include/clang/AST/Type.h': '#include "clang/Basic/PointerAuthOptions.h"\n'}
DEFINE = re.compile(r'^[ \t]*#[ \t]*define[ \t]+(\w+)\(([^)]*)\)((?:[^\n\\]|\\\n|\\.)*)', re.M)
DEAD = re.compile(r'"(?:\\.|[^"\\])*"|/\*.*?\*/', re.S)


def edits(rel, text):
    for m in DEFINE.finditer(text):
        name, params, body, at = m[1], [x.strip() for x in m[2].split(',')], m[3], m.start(3)
        dead = [x.span() for x in DEAD.finditer(body)]
        found = []
        if (rel, name) in HELPERS:
            found = [(x, 'bare') for p in HELPERS[rel, name] for x in re.finditer(r'\b%s\b' % p, body)]
        elif TYPES.match(name) and name != 'ABSTRACT_TYPE' or rel.endswith('SemaTemplate.cpp') and name == 'ABSTRACT_TYPE':
            found = [(x, 'paste') for p in params[:1] for x in re.finditer(r'\b%s##Type\b' % p, body)]
        elif STMTS.match(name) and len(params) == 2 and rel != 'include/clang/AST/StmtVisitor.h':
            found = [(x, 'bare') for p in params for x in re.finditer(r'\b%s\b' % p, body)]
        for x, kind in found:
            before, after = body[:x.start()].rstrip(' \\\n'), body[x.end():].lstrip(' \\\n')
            if before.endswith('#') or after.startswith('##') or TAKE_NODE.search(body[:x.start()]):
                continue
            if any(a <= x.start() < b for a, b in dead):
                continue
            yield at + x.start(), at + x.end(), x[0], name, kind


def main():
    src, write = sys.argv[1] + '/src/clang/', '--write' in sys.argv
    log = open(sys.argv[sys.argv.index('--log') + 1], 'w') if '--log' in sys.argv else sys.stdout
    n = 0
    for top in ('include', 'lib', 'tools', 'unittests'):
        for base, _, names in sorted(os.walk(src + top)):
            for f in sorted(names):
                if not f.endswith(('.h', '.cpp', '.def')):
                    continue
                rel = os.path.relpath(os.path.join(base, f), src)
                text = open(src + rel, encoding='utf-8', errors='surrogateescape', newline='').read()
                new, last = [], 0
                for lo, hi, was, macro, kind in edits(rel, text):
                    new += [text[last:lo], 'CLANG_NODE_NAME(%s)' % was]
                    last = hi
                    n += 1
                    log.write('%s:%d\t%s\t%s\t%s\n' % (rel, text.count('\n', 0, lo) + 1, macro, kind, was))
                new = ''.join(new + [text[last:]])
                if rel in INCLUDE_IN:
                    key = INCLUDE_IN[rel]
                    assert new.count(key) == 1, rel
                    new = new.replace(key, key + '#include "clang/Basic/NodeNames.h"\n' + ('\n' if key.endswith('\n\n') else ''))
                if write and new != text:
                    open(src + rel, 'w', encoding='utf-8', errors='surrogateescape', newline='').write(new)
    if write:
        open(src + 'include/clang/Basic/NodeNames.h', 'w').write(HEADER)
    print('%d edits' % n, file=sys.stderr)


main()
