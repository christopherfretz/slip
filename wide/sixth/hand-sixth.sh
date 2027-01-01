#!/usr/bin/env bash
# hand-sixth.sh ROOT
#
# The three new hand edits of the sixth pass, each one commit of the stand-in's repository, each only where its
# text is found as often as written here. After tree.sh.
set -euo pipefail
cd "$(realpath "$1")/src/clang"
python3 -I - <<'PY'
import re


def edit(path, pairs):
    t = open(path).read()
    for old, new, n in pairs:
        assert t.count(old) == n, (path, old, t.count(old))
        t = t.replace(old, new)
    open(path, 'w').write(t)


# (a) a `\` and a newline after `::`: the whole name goes on one line, the break before it or after it
p = 'include/clang/ASTMatchers/ASTMatchersMacros.h'
bar = lambda s: (s.ljust(79) if len(s) < 79 else s + ' ') + '\\\n'  # noqa: E731
t = open(p).read()
split = r'::[ \t]*\\\n'
assert len(re.findall(split, t)) == 6, len(re.findall(split, t))
pairs = []
for a, b, one in (
    ('  extern const ::clang::ast_matchers::internal::', '      TypeTraversePolymorphicMatcher<',
     ('  extern const', '      ::clang::ast_matchers::internal::TypeTraversePolymorphicMatcher<')),
    ('          ::clang::ast_matchers::internal::', '              TypeLocMatcher##MatcherName##Getter,',
     ('          ::clang::ast_matchers::internal::TypeLocMatcher##MatcherName##Getter,',)),
    ('  bool internal::', '      matcher_##DefineMatcher##OverloadId##Matcher<NodeType, ParamT>::matches(',
     ('  bool', '      internal::matcher_##DefineMatcher##OverloadId##Matcher<NodeType, ParamT>::matches(')),
    ('      NodeType, ParamT1, ParamT2>::', '      matches(const NodeType &Node,',
     ('      NodeType, ParamT1, ParamT2>::matches(const NodeType &Node,',))):
    old = bar(a) + bar(b)
    pairs.append((old, ''.join(map(bar, one)), t.count(old)))
assert [n for _, _, n in pairs] == [2, 1, 2, 1], [n for _, _, n in pairs]
edit(p, pairs)
t = open(p).read()
assert not re.findall(split, t) and not re.findall(r'\\\n[ \t]*::(?=\w+\()', t)
# (b)
edit('lib/Sema/SemaLookup.cpp', [('unsigned MinED = abs((int)', 'unsigned MinED = ::abs((int)', 1)])
# (c) every plain `Diagnostic` of the unit that names the class
q = 'unittests/Tooling/DiagnosticsYamlTest.cpp'
t = open(q).read()
new, n = re.subn(r'(?m)(?<![\w:"/.])Diagnostic(?=::| makeDiagnostic|\(DiagnosticName,| D\d = )', 'clang::tooling::Diagnostic', t)
assert n == 10, n
open(q, 'w').write(new)
PY
c() { git add "$1"; git commit -qm "$2"; }
c include/clang/ASTMatchers/ASTMatchersMacros.h 'The names of the matcher macros are each on one line'
c lib/Sema/SemaLookup.cpp 'The edit distance of a name lookup calls the global abs'
c unittests/Tooling/DiagnosticsYamlTest.cpp 'The diagnostic of the tooling library is named with its namespace'
git log --oneline -3
git show --format= HEAD HEAD~1 HEAD~2
