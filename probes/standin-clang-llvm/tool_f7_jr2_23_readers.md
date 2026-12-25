# Tool F7 Judgment 2 (`vr=9223372036854775809`, `mr=1`) — 23 Readers Accepted by F6 and Refused by F7

- **Tool F6 (`9fdc3f7c56bf`):** `60/104` accepted at `jr=2`.
- **Tool F7 (`c7809f2ed458`):** `37/104` accepted at `jr=2` (`23` accepted by F6 and refused by F7; `0` accepted by F7 and refused by F6).

| # | Reader | F7 `jr=2` refusal summary (kind / file:line / count) |
|---:|---|---|
| 1 | `SRC/src/clang/lib/Basic/CodeGenOptions.cpp` | `DerivedChanged` Hashing.h:366 (2) |
| 2 | `SRC/src/clang/lib/Basic/IdentifierTable.cpp` | `DerivedChanged` Hashing.h:366 (2); `DerivedChanged` BitmaskEnum.h:151 (1); `DerivedChanged` BitmaskEnum.h:102 (1) |
| 3 | `SRC/src/clang/lib/Basic/LangOptions.cpp` | `DerivedChanged` Hashing.h:366 (2) |
| 4 | `SRC/src/clang/lib/Basic/NoSanitizeList.cpp` | `DerivedChanged` Hashing.h:366 (1) |
| 5 | `SRC/src/clang/lib/Basic/OpenMPKinds.cpp` | `DerivedChanged` Hashing.h:366 (2) |
| 6 | `SRC/src/clang/lib/Basic/ProfileList.cpp` | `DerivedChanged` Hashing.h:366 (2) |
| 7 | `SRC/src/clang/lib/Basic/SanitizerSpecialCaseList.cpp` | `DerivedChanged` Hashing.h:366 (1) |
| 8 | `SRC/src/clang/lib/Basic/Sanitizers.cpp` | `DerivedChanged` Hashing.h:366 (1) |
| 9 | `SRC/src/clang/lib/Lex/DependencyDirectivesScanner.cpp` | `DerivedChanged` Hashing.h:366 (2) |
| 10 | `SRC/src/clang/lib/Lex/HeaderSearch.cpp` | `DerivedChanged` Hashing.h:366 (2) |
| 11 | `SRC/src/clang/lib/Lex/InitHeaderSearch.cpp` | `DerivedChanged` Hashing.h:366 (2) |
| 12 | `SRC/src/clang/lib/Lex/MacroArgs.cpp` | `DerivedChanged` Hashing.h:366 (2) |
| 13 | `SRC/src/clang/lib/Lex/MacroInfo.cpp` | `DerivedChanged` Hashing.h:366 (2) |
| 14 | `SRC/src/clang/lib/Lex/PPCaching.cpp` | `DerivedChanged` Hashing.h:366 (2) |
| 15 | `SRC/src/clang/lib/Lex/PPLexerChange.cpp` | `DerivedChanged` Hashing.h:366 (2) |
| 16 | `SRC/src/clang/lib/Lex/Pragma.cpp` | `DerivedChanged` Hashing.h:366 (2) |
| 17 | `SRC/src/clang/lib/Lex/PreprocessorLexer.cpp` | `DerivedChanged` Hashing.h:366 (2) |
| 18 | `SRC/src/clang/lib/Lex/TokenConcatenation.cpp` | `DerivedChanged` Hashing.h:366 (2) |
| 19 | `SRC/src/clang/lib/Lex/TokenLexer.cpp` | `DerivedChanged` Hashing.h:366 (2) |
| 20 | `SRC/src/clang/unittests/Basic/FileEntryTest.cpp` | `DerivedIndeterminate` gtest-printers.h:325 (1) |
| 21 | `SRC/src/clang/unittests/Basic/FileManagerTest.cpp` | `DerivedIndeterminate` gtest-printers.h:325 (2) |
| 22 | `SRC/src/clang/unittests/Basic/SanitizersTest.cpp` | `DerivedChanged` Hashing.h:366 (1) |
| 23 | `SRC/src/clang/unittests/Basic/SarifTest.cpp` | `DerivedChanged` Hashing.h:366 (2) |
