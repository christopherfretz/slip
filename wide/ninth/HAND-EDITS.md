# The hand edits of the ninth pass

Nineteen, each one commit on the stand-in's tree, made before the run by `tree.sh`, and each a patch in `hand/`. 1 to 18 are the
eighth pass's, unchanged (1 to 7 are described in `../fifth/HAND-EDITS.md`, 8 to 18 below in the eighth pass's words). 19 is the
one that the eighth pass asked for (`../eighth/hand/next/`), unchanged: this is the first full run with it. Nobody has reviewed
them. "Missing ability" is the edit that Slip would have to make itself.

`0018` and `0019` are plain diffs without the mail header that `git am` needs, so `tree.sh` applies them with `git apply --index`.

After the nineteen, the edited generator was built in the stand-in and writes byte for byte the edited `Opcodes.inc`, and the 869
units that read one of the 24 edited files were parsed (`parse-edited.sh`).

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

## 16. `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`: `Value` is the one of `dataflow`

`hand/0016`, one line: `using dataflow::Value;` after the file's directives.

- Why: the moved directive finds `llvm::Value` as well as `llvm::dataflow::Value` (1 image of the seventh pass, 40 items).
- Missing ability: as 10; no number of judgments helps, the search has no spelling for such a place.

## 17. `clang/unittests/AST/Interp/toAPValue.cpp`: `APSInt` is `llvm::APSInt`

`hand/0017`, four places.

- Why: the moved directive finds the class `llvm::APSInt` beside its alias in `clang::interp`, so the name is bound to another
  entity (1 refused reader of the seventh pass, 187 items).
- Missing ability: to take an alias and the class it names as one meaning. A second judgment may write the name by itself.

## 18. `CallGraph` and `CallGraphNode` of clang are `CallGraph_clang` and `CallGraphNode_clang`

`hand/0018`, made with `slip rename`: 93 edits in 4 files.

- Why: LLVM has a class of each name. The first clash is seen by one unit (1 item of the seventh pass); the second by none, and
  the moved program would not link.
- Missing ability: to compare with what the program is linked with, and not only with what the units read.

## 19. `Opcodes.inc` and `clang/utils/TableGen/ClangOpcodesEmitter.cpp`: a section for each macro

`hand/0019`. The 247 sections `#if defined(GET_EVAL_PROTO) || defined(GET_LINK_PROTO)` of the generated
file become two sections each, `#ifdef GET_EVAL_PROTO` and `#ifdef GET_LINK_PROTO`, with the same lines. The generator writes
them that way.

- Why: two headers include the file inside a class, and two units read both. So they read each line twice, no answer comes for
  the 2,173 names there, and the image is refused as a whole (`small/section-twice-in-a-unit`).
- Checked: it applies after the 18; what each of the four macros leaves of the file is the same as before; the edited
  generator, compiled and linked, writes exactly the edited file.
- Missing ability: to answer for a place that one unit reads twice.

# After the move

Not in the run. The patch that the run published was applied first. `hand/after/`; 14 lines in 6 files, 1 of them needed for the build here.

## A1. `clang/utils/TableGen/RISCVVEmitter.cpp`, line 31: needed

`hand/after/0001`, first part: `using namespace clang::RISCV;` is `using namespace llvm::RISCV;`.

- Why: the file is part of `clang-tblgen`. The run's database has no command for it, and it reads a header that moved
  (`clang/Support/RISCVVIntrinsicUtils.h`). Without the edit: `error: 'clang' has not been declared`.

## A2. Texts that the generators write: needed when a generated file is written again

`hand/after/0001`, the rest: `ClangAttrEmitter.cpp` (3 lines) and `ClangOpenCLBuiltinEmitter.cpp` (1 line). `hand/after/0002`:
`PropertiesBase.td` (1), `riscv_vector.td` (2), `OpenCLBuiltins.td` (6).

- Why: the run moves the names in the five generated files that it read, and not the texts they are written from. The next run
  of the generators would write `clang::` again. The build here keeps the moved files, so it does not need these.
- Checked: with the 14 lines `make` ran 88 generator commands by itself, the generated files came out as the move left them but
  for one comment (`// end namespace clang` in `AttrTemplateInstantiate.inc`, now `llvm`), and all of clang built.
- Missing ability: to move a name inside a string or a `.td` file, or to say that a changed file is a generated one.

## A3. Older than the move: `AbstractTypeReader.inc`, `AbstractTypeWriter.inc`

The twenty renames changed these two generated files and not their generator (`Type` against `Type_clang` and the like, 130 and
124 lines). That is so in the unmoved tree too. They were kept as they are, in every build here.
