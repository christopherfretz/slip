# The five causes that hold or refuse the most

x86_64, clang++ 19.1.7, C++17, level 19, libstdc++ 14.2.0-19, closed world, engine, destination full; Slip `86c209a1ad37` with `SLIP_TRIAL_REACH_HOLDS=1`, front end `3c6aabacdcc8`. 771 of the 861 owned movers are held and 35 more stay for a tie or a friend.

How to read the counts. 711 of the 771 are held in one step, after judgment 10, because 84 files were still not accepted and the errors gave the tool nothing smaller to hold ("stays all that ... reads"). The tool keeps the union and one cause for each file, not which file held which entity. So a cause has the number of its **files**, and the most entities that **one** of them holds; the causes overlap. "Readers" are those with the error in the tool's kept errors, not only as the first one.

The order in time: cause 3 starts it, causes 1 and 2 are its consequences, cause 4 is there from the first judgment on.

## 1. `invalid operands to binary expression` for two `SourceLocation`: 41 files, one of them holds 426 entities

- 45 hold lines: 41 of "all that it reads" and 4 of single files. 54 readers have the error after judgments 6, 8 and 10; it is the first error of 41 of them.
- Example: `src/clang/include/clang/Basic/SourceLocation.h:194:16`, `return !(LHS == RHS);` in the body of `operator!=(const SourceLocation &, const SourceLocation &)`.
- Source: the header declares the class and six free operators. From plan 3 on `SourceLocation` stays (cause 3), and the reach rule holds `!=`, `<`, `<=`, `>`, `>=` with it, but **not `==`** (`SourceLocation.h:189`). So `==` is in `llvm`, and neither the body of `!=` nor any other use finds it. `==` is held only at plan 6, with everything else.
- Why the rule does not take `==`, whose parameters are those of `!=`: not known from the rows. The store has no `adl_reach_lost` line for it, neither here nor in the reference.

## 2. `use of undeclared identifier 'isOpenCLVersionContainedInMask'`: 32 files, one of them holds 425 entities

- 39 hold lines: 32 and 7 of single files. 41 readers after judgments 6, 8 and 10; the first error of 32.
- Example: `src/clang/include/clang/Basic/OpenCLOptions.h:123:35`, `return isAvailableIn(LO) && isOpenCLVersionContainedInMask(LO, Core);`.
- Source: the function is in an unnamed namespace of the header (`:59`), the call is in a member of a class nested in `OpenCLOptions`. From plan 3 on `OpenCLOptions` stays (cause 3) and the function moves. The reach rule is about classes that a parameter names; whether `LangOptions` as a parameter could bring it here was not looked at: at plan 5 `LangOptions` moves.
- The tool names no entity for this error, at three judgments in a row. Why: not known from the rows.

## 3. Friend ties behind two classes: 2 entities named, 29 more stay with them at plan 3 (33 ties at the end)

- After judgment 4 the tool names `Diagnostic` and `NumericLiteralParser` (`finding`).
- Example: `src/clang/lib/Lex/LiteralSupport.cpp:1221`, `isHexDigit(*s)`, and `src/clang/lib/Basic/Diagnostic.cpp:902`, `isDigit(DiagStr[0])`; the changed row is on an `ImplicitCastExpr`.
- Source: `clang` has `isDigit(unsigned char)` and `isHexDigit(unsigned char)` (`CharInfo.h:114`, `:144`), `llvm` has `isDigit(char)` and `isHexDigit(char)` (`StringExtras.h:105`, `:108`). The argument is a `char`. In `llvm` both are found and the one for `char` is the better match, without the conversion. So this is a real change of the called function, and the refusal is right.
- What it costs, read from `stay-explain.3`: `Diagnostic` is a friend of `DiagnosticsEngine`; that has the friends `ASTReader`, `ASTWriter`, `Sema`; these are friends of `SourceLocation`, `FileID`, `SourceManager`, `OpenCLOptions`, `Preprocessor`, `PreprocessingRecord`; the last ones bring `Lexer`, `MacroInfo`, `TokenLexer`. Holding two classes for a call in one function each keeps the centre of the library back, and with it come causes 1 and 2.

## 4. Operators of `clang` join the lookups of LLVM's templates: 10 files, one of them holds 175 entities; most of the rejected readers of judgments 2 and 4

- Hold lines `finding: Changed`: 10 of "all that it reads", 3 of single files. At judgment 4 one such place alone, `raw_ostream.h:427`, is in 62 of the 82 rejected readers; at judgment 2 `ErrorOr.h:184` is in 34 of 42.
- Example: `src/llvm/include/llvm/ADT/DenseMap.h:1070`, `if (other.getNumBuckets() > InlineBuckets)`. Before, the lookup of `operator>` there finds 1 function, `operator>(StringRef, StringRef)`. After, it finds 7: the six new ones are `operator>(const SourceLocation &, const SourceLocation &)` and five templates of `CustomizableOptional.h`.
- Source: these are operators on dependent operands in namespace `llvm`; the compiler stores all that ordinary lookup finds in `llvm` at the definition. The operators of `clang` are now in `llvm` and declared before. At `raw_ostream.h:427` and `:789` it is `operator<<(raw_ostream &, const ObjCRuntime &)`.
- In all 40 places looked at (`lookups-judgment-2.tsv`, `-4.tsv`) functions only joined, and no other field differs. Whether one of them is ever chosen in an instantiation was not looked at here.
- In the 10 files held for it, every `changed` row of judgment 10 is in an LLVM header.

## 5. `Sanitizers.cpp` alone: 30 entities by `use of undeclared identifier 'SanitizerKind'`, 10 by `finding: DerivedChanged`

- Example: `src/clang/include/clang/Basic/Sanitizers.def:41:1`, `SANITIZER("address", Address)`; the use is in `src/clang/lib/Basic/Sanitizers.cpp`, whose macros write `SanitizerKind::ID`.
- Source: after judgment 6 the file's own movers are held (`file`, 10 entities, among them `SanitizerMask` with its operators, and `expandSanitizerGroups` by the reach rule); `SanitizerKind` is not among them and moves. Its name in these uses comes from the body of a macro, in a file that is included several times. That this is why it got no new spelling is not shown by the rows.
- One reader, so few entities; it is here because the hold after judgment 6 made the error of judgments 8 and 10.

## Smaller, but first

- `redefinition of 'TargetOptions'` (`TargetOptions.h:26:7`), 41 readers do not parse at judgments 1 and 2: the destination has an `llvm::TargetOptions` (`llvm/Target/TargetOptions.h`). `isASCII(char)`, 2 readers: `StringExtras.h:124` has the same function. Both are held by name and cured at plan 2.
- `StringSizerHelper` (`AllDiagnostics.h:31`), named after judgment 2. `targets::DarwinTargetInfo`, named after judgment 8.
- `Cuda.cpp:160:17`, `unknown type name 'OffloadArchToStringMap'`: 1 reader, 4 entities, the last hold before the plan that is accepted.
