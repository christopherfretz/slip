# The hand edits of the seventh pass

Fifteen, each one commit on the stand-in's tree, made before the run by `tree.sh`, and each a patch in `hand/`. 1 to 7 are in
`../fifth/HAND-EDITS.md`, unchanged. 8 to 10 are the sixth pass's (its text, below). 11 to 15 are the five that the sixth
pass asked for (`../sixth/hand/next/`), unchanged: this is the first run with them. Nobody has reviewed them. "Missing
ability" is the edit that Slip would have to make itself.

After the fifteen the 869 units that read one of the 17 edited files were parsed (`parse-edited.sh`): exit 0, 0 with errors.

## 8. `clang/ASTMatchers/ASTMatchersMacros.h`: no name is split by a line break

`hand/0008`. A backslash and a newline stood after a `::` in six places: source lines 299, 354, 370, 410, 413 and 553.
Each name is now on one line, and the line break is before the name or after it. Two are the places the package names
(370 and 410); four more have the same form. Two of the new lines are longer than 80 columns. A search through
`include`, `lib`, `tools` and `unittests` of clang finds the form in no other file.

- Why: an edit of such a name is refused (`comment_in_name`), and the image keeps `::clang::` (116 images of the fifth
  pass, line 410).
- Missing ability: to respell a qualified name that has a line continuation between its parts (WP-1115 has the evidence).

## 9. `clang/lib/Sema/SemaLookup.cpp:4529`: `abs` is `::abs`

`hand/0009`.

- Why: as hand edit 2 of the fifth pass: inside `llvm` the plain name finds a function `abs` of `llvm` first.
- Missing ability: to root an unqualified call of a global function that the new namespace hides.

## 10. `clang/unittests/Tooling/DiagnosticsYamlTest.cpp`: `Diagnostic` is `clang::tooling::Diagnostic`

`hand/0010`, all ten uses of the plain name in that file, line 46 first. The using-declaration
`using clang::tooling::Diagnostic;` (line 21) says which class the source means, and it stays.

- Why: the file has `using namespace llvm;`. After the move `clang::Diagnostic` is `llvm::Diagnostic`, so the plain name
  finds two classes. The package names line 46; the other nine uses would be ambiguous in the same way.
- Missing ability: to qualify a plain name that a using-directive makes ambiguous after the move.

## 11. `clang/lib/AST/ExprConstShared.h`: no directive, and the two names are qualified

`hand/0011`. `using namespace clang;` is gone; the two names of `clang` that the header's declarations use have `clang::`.

- Why: Kiln's list of what the directive finds is not exact (`DependentName`), so the directive is kept, and in the image
  there is no namespace `clang` (5 images of the sixth pass).
- Missing ability: to retarget a directive whose list of finds is not exact.

## 12. `SolverTest.h` and `WatchedLiteralsSolverTest.cpp` of `clang/unittests/Analysis/FlowSensitive`: the fixture is outside `clang`

`hand/0012`. The typed, parameterized suite and its instantiation are in `dataflow_solver_test`, with two using-directives.

- Why: the fixture was the one stayer. Nine tests kept their `using namespace clang;` for it, and its own unit did not
  parse either (10 images).
- Missing ability: to move a typed, parameterized googletest suite (`../sixth/small/typed-fixture`), and to keep a directive
  only where its namespace is still declared (`../sixth/small/nested-stayer`).

## 13. `clang/lib/Driver/SanitizerArgs.cpp`: `toString` is `::toString`

`hand/0013`, seven calls.

- Why: inside `llvm` the plain name finds `llvm::toString` of `Error.h` and not the file's own function (1 image).
- Missing ability: as 9.

## 14. `ClangScanDeps.cpp` and `CXExtractAPI.cpp` of `clang/tools`: `Value` is `llvm::json::Value`

`hand/0014`, three places.

- Why: the moved unit's directives find `llvm::Value` as well (2 images).
- Missing ability: as 10.

## 15. `clang/unittests/Tooling/StencilTest.cpp`: `deref` is `transformer::deref`

`hand/0015`, four calls.

- Why: `llvm::deref` of `STLExtras.h` is found as well (1 image).
- Missing ability: as 10.
