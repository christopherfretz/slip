# The hand edits of the fifth pass

Each is one commit on the stand-in's tree, made before the run (`hand-first.sh`, `hand-alias.sh`, `hand-class.sh`),
and each is a patch in `hand/`. After the edits 115 units that read the edited files or stand near them were parsed
(`slip parse`, 0 with errors). Nobody has reviewed them. "Missing ability" is the edit that Slip would have to make itself.

## 1. `clang/AST/CharUnits.h:225`: `operator*` moves into `namespace clang`

`hand/0001`. The global `operator*(CharUnits::QuantityType, const CharUnits &)` is now declared in `namespace clang`,
in the form of a definition inside the namespace: the closing brace of the namespace is now below it, and its types
have lost their `clang::`.

- Why: after the move an `operator*` of `llvm` hides the global one, and the namespace of the argument no longer leads
  to it (78 images of the fourth pass, `lib/CodeGen/CGBuilder.h:251`).
- Missing ability: to move a global function into the namespace of its argument.

## 2. `clang/lib/AST/CommentSema.cpp:1018`: `abs` is `::abs`

`hand/0002`.

- Why: inside `llvm` the plain name finds a function `abs` of `llvm` first.
- Missing ability: to root an unqualified call of a global function that the new namespace hides.

## 3. `clang/lib/ExtractAPI/API.cpp:148`: the definition names its namespace

`hand/0003`: `void clang::extractapi::MacroDefinitionRecord::anchor() {}`.

- Why: the image calls the plain name ambiguous (1 image of the fourth pass). *Reading:* `clang` and
  `clang::extractapi` each have a class of that name, and the directives make both visible.
- Missing ability: to qualify the class in a member's definition out of line.

## 4. The alias `clang::DomTreeNode` is `clang::DomTreeNode_clang`

`hand/0004`, 13 lines of `Analysis/Analyses/Dominators.h`, one of them a comment. No other file names it.

- Why: `llvm` has an alias of that name (the second conflict of the fourth pass).
- `slip rename clang::DomTreeNode` was tried first, with `--write`: it ended after 384 s with `refused` and wrote
  nothing: `subject_unsupported` once and `site_refused unsupported_role` at 11 places, all in that header.
- Missing ability: to rename an alias.

## 5. The declared class `clang::SourceMgr` is `clang::SourceMgr_clang`

`hand/0005`, the one line `class SourceMgr;` of `AST/CommentSema.h:26`. Nothing in clang uses the declaration; every
other `SourceMgr` is a variable or the class of `llvm`. It is renamed and not deleted, because the steps file has a
`rename` line for it and that line needs the new name to be declared.

- Why: `llvm` has a class of that name (the first conflict of the fourth pass).
- `slip rename clang::SourceMgr --kind class` was tried first, with `--write`: it accepted the same edit (1 edit in 1
  file) after its second round, and was stopped at 15 minutes in its judgment, with at least 377 of 1,242 readers
  done. It wrote nothing.
- Missing ability: none for the edit. What is missing is time: the judgment of one edit in one header asks all 1,242
  readers, and the map counted at most 4 observers of the edit.

## 6. `clang/lib/Frontend/CompilerInvocation.cpp`: the two modes are named through their enumerations

`hand/0006`, four macros: `case AnalysisPurgeMode::NAME:`, `.Case(CMDFLAG, AnalysisPurgeMode::NAME)` and the same two
for `AnalysisInliningMode`. Made after the trial.

- Why: one list, `StaticAnalyzer/Core/Analyses.def`, gives the same argument to a macro that declares an enumerator
  (`AnalyzerOptions.h:52` and `:59`) and to these macros, which name it. The tool puts the qualifier these need into the
  list (`::llvm::PurgeStmt`), and the declaration is then no longer one. In the trial 5 of 34 images had such an error
  at `Analyses.def:70` to `:87`, behind their first error. With the enumeration in the macro's own body the argument
  can stay a plain name.
- Missing ability: to see the declaration as a second reading of the place, and then to put the qualifier into the
  body of the macro that names it.

## 7. `clang/lib/StaticAnalyzer/Frontend/AnalysisConsumer.cpp`: the consumers are called as `ento::CREATEFN`

`hand/0007`, one macro. Made after the trial.

- Why: as 6, for the functions that `PathDiagnosticConsumers.h:35` declares from the same list (`Analyses.def:29`, 3
  images by first error and 167 readers of the root in the fourth pass). The trial did not fail at this line, but it
  did not clear it either: its images stop earlier, and its text of line 29 was not edited.
- Missing ability: as 6.
