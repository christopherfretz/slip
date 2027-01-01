# Hand edits that the sixth pass asks for

They come after `../0010`. They were NOT in the run. Made from its first errors, each a commit on the stand-in's tree, and
unreviewed. 54 units read an edited file or failed beside one; with the edits all 54 parse, both in the source (`slip parse`)
and in a copy of the judged image (`../../write-image.py`, `../../next-edits.py`).

| Patch | Edit | Images it is for | Missing ability of the tool |
|---|---|---|---|
| `0011` | `lib/AST/ExprConstShared.h`: no `using namespace clang;`, the two names of its declarations are qualified | 5 | to retarget a directive whose list of finds is not exact (a second judgment may do it) |
| `0012` | `SolverTest.h`, `WatchedLiteralsSolverTest.cpp`: the fixture is in `dataflow_solver_test`, outside `clang` | 10 | to move a typed, parameterized googletest suite (`../../small/typed-fixture`), and to keep a directive only where its namespace is still declared (`../../small/nested-stayer`) |
| `0013` | `lib/Driver/SanitizerArgs.cpp`: `toString` is `::toString`, seven calls | 1 | to root a call of a global function that the new namespace hides |
| `0014` | `ClangScanDeps.cpp`, `CXExtractAPI.cpp`: `Value` is `llvm::json::Value`, three places | 2 | to qualify a plain name that the move makes ambiguous |
| `0015` | `StencilTest.cpp`: `deref` is `transformer::deref`, four calls | 1 | the same |
