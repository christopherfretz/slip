#!/usr/bin/env python3
"""next-edits.py TREE: the edits that the sixth pass asks for, in a tree that holds the judged image (write-image.py).

In the source the same edits say `clang` where these say `llvm`; there the two names of ExprConstShared.h need
`clang::` as well, which the tool has written here. Each says how often it applies; another count is an error.
"""
import sys

C = sys.argv[1] + '/src/clang/'
T = 'unittests/Analysis/FlowSensitive/'
EDITS = [('lib/AST/ExprConstShared.h', 'using namespace clang;\n', '', 1),
         ('lib/Driver/SanitizerArgs.cpp', '<< toString(', '<< ::toString(', 3),
         ('lib/Driver/SanitizerArgs.cpp', '" + toString(', '" + ::toString(', 3),
         ('lib/Driver/SanitizerArgs.cpp', ' toString(RecoverableSanitizers)', ' ::toString(RecoverableSanitizers)', 1),
         ('tools/clang-scan-deps/ClangScanDeps.cpp', ' Value(std::move(Output))', ' llvm::json::Value(std::move(Output))', 2),
         ('tools/libclang/CXExtractAPI.cpp', ' Value(std::move(Obj))', ' llvm::json::Value(std::move(Obj))', 1),
         ('unittests/Tooling/StencilTest.cpp', ' deref(Id)', ' transformer::deref(Id)', 3),
         ('unittests/Tooling/StencilTest.cpp', 'auto S = deref(', 'auto S = transformer::deref(', 1)]
# the fixture that stays, out of the moved namespace; then nothing of `clang` stays, and the nine tests' directives go
EDITS += [(T + 'SolverTest.h', 'namespace clang::dataflow::test {\n', 'namespace dataflow_solver_test {\nusing namespace llvm::dataflow;\nusing namespace llvm::dataflow::test;\n', 1),
          (T + 'SolverTest.h', '} // namespace clang::dataflow::test\n', '} // namespace dataflow_solver_test\n', 1),
          (T + 'WatchedLiteralsSolverTest.cpp', 'namespace llvm::dataflow::test {\n\n} namespace clang::dataflow::test {', 'namespace dataflow_solver_test {\nusing namespace llvm::dataflow;\nusing namespace llvm::dataflow::test;\n', 1),
          (T + 'WatchedLiteralsSolverTest.cpp', '} } namespace llvm::dataflow::test {\n', '}\n', 1)]
EDITS += [(T + f + 'Test.cpp', 'using namespace clang;', 'using namespace llvm;', 1) for f in (
    'ASTOps', 'ChromiumCheckModel', 'DataflowEnvironment', 'SignAnalysis', 'SimplifyConstraints', 'TestingSupport', 'Transfer',
    'TypeErasedDataflowAnalysis', 'UncheckedOptionalAccessModel')]
for f, a, b, n in EDITS:
    s = open(C + f).read()
    if s.count(a) != n:
        sys.exit('%s: `%s` is there %d times, not %d' % (f, a, s.count(a), n))
    open(C + f, 'w').write(s.replace(a, b))
print('%d edits in %d files' % (sum(e[3] for e in EDITS), len({e[0] for e in EDITS})))
