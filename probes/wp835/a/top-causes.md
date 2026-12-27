# The five causes that hold the most entities

Counted on the final plan (`holds-by-cause.tsv`; the entities one by one: `holds-entities.tsv`). 603 of the 861 entities are held; 30 more stay for a tie (16 `primary_to_dependent`, 14 `dependent_to_primary`). A judgment number is a line of `judgments.tsv`; its rows are in `judgments/`. "After" places are of that judgment's image.

`TargetInfo.h:255` / `FloatModeKind` is in none of them, and in no line of the log or of the second judge.

## 1. 371 entities: `invalid operands to binary expression ('::clang::SourceLocation' and 'SourceLocation')`

- Reader `src/clang/lib/Lex/TokenLexer.cpp`; held after judgment 16 (`inputs`: everything it reads).
- After, `src/clang/lib/Lex/TokenLexer.cpp:1030:30` and `:61`: `return T.getLocation() >= BeginLoc && T.getLocation() <= Limit`
- Source: `clang/Basic/SourceLocation.h` declares the class and, as free functions, `==`, `!=`, `<`, `>`, `<=`, `>=`. After judgment 10 the plan held `==`, `!=` and `<` (`lookup_apart`). In the image of judgment 16 the class and these three are in `clang` and `>`, `<=`, `>=` are in `llvm`, so the lookup by argument type does not find them.

## 2. 203 entities: `what the compiler emits cannot be compared: the entity map does not tell whether it moved`

- Reader `src/clang/lib/Basic/Targets.cpp`, held by the second judge alone (verify accepts it by outcome): 4 entities after judgment 26 (`file`), then 199 after judgment 28 (`inputs`).
- First symbol: `_ZN5clang7targets17addCygMingDefinesERKNS_11LangOptionsERNS_12MacroBuilderE.CCs`
- Source, `src/clang/lib/Basic/Targets.cpp:97`, the same text before and after: `const char *CCs[] = {"cdecl", "stdcall", "fastcall", "thiscall", "pascal"};`. It is a local array of `clang::targets::addCygMingDefines`; the symbol is that function's name with `.CCs`. In the image of judgment 26 the function is in `llvm::targets`; in that of judgment 28 it is back in `clang::targets`, but its parameter type `MacroBuilder` is in `llvm`. Why the entity map has no answer for this symbol: not known from the rows.
- In the run of record this reader was held for the `FloatModeKind` error, so this cause could not be seen there.

## 3. 13 entities: `no member named 'NUM_BUILTIN_DRIVER_DIAGNOSTICS' in namespace 'clang::diag'`

- Reader `src/clang/lib/Basic/DiagnosticIDs.cpp`; held after judgment 24 (`inputs`).
- After, `src/clang/lib/Basic/DiagnosticIDs.cpp:168:1`: `VALIDATE_DIAG_SIZE(DRIVER)`
- Source: the macro at `DiagnosticIDs.cpp:158` makes the name by pasting, `diag::NUM_BUILTIN_##NAME##_DIAGNOSTICS`. The enum with that name (`DiagnosticDriver.h`) is in `llvm::diag` in the image, and `diag` in the macro still means `clang::diag`.

## 4. 5 entities named by an error of a reader (`diagnostic`), no cause text in the result

`TargetOptions`, `isASCII(char)` (judgment 2), `encodeOpenCLVersion` (14), `targets::DarwinTargetInfo` (18), `arch_names` (32). Example, judgment 2, 41 readers:

- After, `src/clang/include/clang/Basic/TargetOptions.h:26:7`: `class TargetOptions {`; error `redefinition of 'TargetOptions'`, the other declaration is in `src/llvm/include/llvm/Target/TargetOptions.h`.
- Source: the destination already has a class `llvm::TargetOptions`, and also an `llvm::isASCII(char)` (`llvm/ADT/StringExtras.h:124`). The other three are not such a clash. `arch_names` follows an earlier hold: its type `OffloadArchToStringMap` was held one plan before (`Cuda.cpp:85:14`, `unknown type name 'OffloadArchToStringMap'`).

## 5. Two reasons with 4 entities each, no cause text in the result

**`lookup_apart`**: `operator==`, `operator<`, `operator!=` on `SourceLocation` (judgment 10), `targets::getDarwinDefines` (20). Example, judgment 10, 33 readers:

- After, `src/clang/include/clang/Basic/SourceManager.h:1232:28`: `if (Expansion.getEnd() == Range.getEnd())`; error `invalid operands to binary expression ('::clang::SourceLocation' and '::clang::SourceLocation')`.
- Source: the operator is found only by the type of its operands, and class and operator were in different namespaces. This hold is the start of cause 1: it keeps three of the six operators and leaves the other three to move.

**`refused_name`**: `OpenCLVersionID`, `isOpenCLVersionContainedInMask` (judgment 12), `targets::OSTargetInfo` (22), `OffloadArchToStringMap` (30). Example, judgment 12, 41 readers:

- After, `src/clang/include/clang/Basic/OpenCLOptions.h:123:35`: `return isAvailableIn(LO) && isOpenCLVersionContainedInMask(LO, Core);`; error `use of undeclared identifier 'isOpenCLVersionContainedInMask'`.
- Source: the function is in an unnamed namespace inside `clang`. Why the use was not given a new spelling: not known from the rows.
