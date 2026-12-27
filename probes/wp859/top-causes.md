# The five causes that hold or refuse the most

x86_64, clang++ 19.1.7, C++17, level 19, libstdc++ 14.2.0-19, closed world, engine, destination full; Slip `1da25103cf07` with `SLIP_TRIAL_REACH_HOLDS=1` and `SLIP_TRIAL_FRIEND_LINES=1`, front end `67e0dfad13bc`. 802 of 861 owned movers are held; the other 59 are not published.

How to read the counts. 733 of the 802 are held in one step, after judgment 20, because 83 files were not accepted and the errors gave nothing smaller to hold. The tool keeps the union and one cause for each file, not which file held which entity. So a cause has the number of its **files** and the most entities that **one** of them holds; the causes overlap, and `holds-by-cause.tsv` gives the whole 733 to each. "Readers" are those with the error among all that the tool kept, not only as the first one.

The order in time: `isDigit` (see the end) starts it, cause 3 follows from it, cause 1 from cause 3, and cause 2 is what is left when all is held.

| | cause | files (hold lines) | most by one file | known before |
|---|---|---|---|---|
| 1 | friend line of a class that stays names a class that is not declared | 73 | 450 | **new** |
| 2 | the paired using-directive | 7 readers, no hold | ends the run: 59 | the cost named by pull request 522 |
| 3 | class and friend are parted, and the friend loses its access | 10, and up to 15 entities named | 80 | **new** |
| 4 | operators of `clang` join lookups in LLVM's templates | 9 | 186 | yes, no fix in this tool |
| 5 | an enumeration in an unnamed namespace | 3 entities named | 1 | in part: other side of pull request 520 |

## 1. `no class named 'ASTReader' in namespace 'llvm'`: 73 files, one of them holds 450 entities

- 41 hold lines with `ASTReader` and 32 with `ASTWriter`. 73 readers have both errors at each of the judgments 5 to 20, eight plans long.
- Example: `src/clang/include/clang/Basic/SourceLocation.h:89`, `friend class ASTReader;` in `SourceLocation`, which stays. The image has `friend class ::llvm::ASTReader;`. The same in `OpenCLOptions.h:184` with `ASTWriter`.
- Source: in these headers only friend lines name the two classes. Their one declaration at namespace scope is in `SourceManager.h:64`, which includes `SourceLocation.h` first. `FileID`, a few lines above, moves with `friend class ASTReader;`, but a friend line does not make a name visible for `llvm::ASTReader`.
- Named under WHY? The friend lines are, as cured by the switch. This is what the switch opens: with it off, class and friend stay together. `docs/wp/WP-827.md` lists it as a limit ("`A`'s line comes first and moves, `B` with the second line stays"). There the run ends with all held; so it does here, but for 733 entities.
- The tool names no entity for the error, eight plans in a row. At plans 5 to 11 it holds other things that the same images refuse. Why it names none: not known from the rows.

## 2. `using namespace clang; namespace llvm { } using namespace ::llvm;`: the last 7 readers

- The only cause left at judgments 21 and 22. It holds nothing and refuses everything: 0 of 861 instead of the 59 of the plan.
- Example: `src/clang/unittests/Basic/SourceManagerTest.cpp:57:19`, `reference to 'TargetOptions' is ambiguous`. The error is there from judgment 2 to 22. Without any error: `src/clang/lib/Lex/PPDirectives.cpp:1445`, `isDigit(DigitTokBegin[i])` now calls the function of `llvm`.
- Source: `TargetOptions`, `isDigit` and `isHexDigit` exist in both namespaces; the dependent operators of `Lexer.cpp:287`, `Module.cpp:224`, `Diagnostic.cpp:576` and `SourceManager.cpp:1219` find the operators of `llvm` too.
- Named under WHY? The opposite was: "every using-directive kept". That is cured, 0 kept in the first plan. This is the cost of the cure as `docs/wp/WP-805.md` states it: a reader that cannot take the pair, and a mover it does not read. Details and the eight movers are in `figures.md`, "The last judgment".

## 3. `'CurDiagID' is a private member of 'DiagnosticsEngine'`: 9 files, and up to 15 entities named one by one

- 50 readers have the error at judgments 3 to 9, 7 at judgment 10. After judgment 4, 9 hold lines give this error (they and 6 lines of cause 4 hold 35 entities together), `OpenCLOptions` among them. Then the tool names 16 entities at plans 5 to 9, a few in each: `SourceLocation`, `DiagnosticsEngine`, `DiagnosticBuilder`, `Selector`, `SelectorTable`, `Preprocessor` and others. All but `DarwinTargetInfo` are joined by friend lines or use each other, but the store does not say which error named which entity, so 15 is an upper bound.
- Example: `src/clang/include/clang/Basic/Diagnostic.h:1581:44`, `return DiagObj->CurDiagID;` in `Diagnostic`.
- Source: `Diagnostic` stays, `DiagnosticsEngine` moves with `friend class Diagnostic;` (`:994`). Unqualified, that line now befriends a new `llvm::Diagnostic`, and `clang::Diagnostic` has no access. In the first image of the plan `Diagnostic` is defined as `class llvm::Diagnostic {`, also an error.
- The same in one file: `FileEntryTest.cpp:31:26`, `calling a private constructor of class 'DirectoryEntry'`. `FileEntryTestHelper` stays, `DirectoryEntry` moves; one hold line, 80 entities.
- Named under WHY? No; new with the switch. In main's run `DiagnosticsEngine` stayed with `Diagnostic` by the tie. No header of `Basic` or `Lex` declares `Diagnostic` at namespace scope before that line.

## 4. Operators of `clang` join the lookups of LLVM's templates: 9 files, one of them holds 186 entities

- 9 hold lines `finding: Changed` of "all that it reads" and 6 of single files. At judgment 2 one place, `raw_ostream.h:427`, is in 64 of the 82 rejected readers.
- Example: `src/llvm/include/llvm/ADT/ArrayRef.h:117`. At judgment 20 seven functions joined there, all of `clang`, among them `operator==(const CustomizableOptional<FileEntryRef> &, const FileEntry *)`.
- Source: operators on dependent operands in namespace `llvm`; the compiler stores what ordinary lookup finds at the definition. Whether one of them is ever chosen in an instantiation was not looked at.
- Named under WHY? Yes (62 of 82 there). None of the three pull requests is about it, and it is as large as before.

## 5. `use of undeclared identifier 'OCL_C_20'`: 3 entities named

- The call named under WHY is **cured here**: the image has `llvm::isOpenCLVersionContainedInMask(LO, Core)`, and it is no reader's error.
- What is different: `OpenCLVersionID`, an enumeration in the same unnamed namespace (`OpenCLOptions.h:29`). `OpenCLOptions.cpp` uses its enumerators through a macro in `OpenCLExtensions.def:71`; after `OpenCLOptions` stays they have no new spelling: 1 reader, judgments 5 to 16.
- For that the tool holds the enumeration (reason `unnamed_view`, plan 10). Then 41 readers fail with `unknown type name 'OpenCLVersionID'` in the two functions that still move (judgments 17 and 18), and those are held at plan 11. Two plans and four judgments.

## What WHY names and this run does not show

- `==` of `SourceLocation`: cured. All six operators are held at plan 5, no reader has `invalid operands to binary expression`.
- `SanitizerKind`: no such error, and `Sanitizers.cpp` is accepted at all 22 judgments. But `SanitizerMask` was not held before plan 12 here, so the case did not arise. This does not show a cure.

## Smaller, but first

- `Diagnostic` and `NumericLiteralParser`, named after judgment 2 (`finding`): `isDigit(char)` and `isHexDigit(char)` of `llvm` are the better match. As in main's run, and it starts causes 1 and 3.
- `TargetOptions` and `isASCII(char)` (`diagnostic`), `StringSizerHelper` (`finding`), named after judgment 1.
- `reference to 'diag' is ambiguous`, `DiagnosticIDs.cpp`, 1 reader, judgments 5 to 20: `clang::diag` and `llvm::diag` both exist, and the file has the paired directive.
