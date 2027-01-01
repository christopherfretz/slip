# The new hand edits of the sixth pass

They come after the seven of `../fifth/HAND-EDITS.md`, which are applied unchanged. Each is one commit on the stand-in's
tree, made before the run by `hand-sixth.sh`, and a patch in `hand/`. Nobody has reviewed them. "Missing ability" is the
edit that Slip would have to make itself.

After the edits the 119 units that read one of the three files were parsed (`slip parse`): 0 with errors.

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
