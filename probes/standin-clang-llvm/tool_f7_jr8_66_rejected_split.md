# Tool F7 Judgment 8 (`vr=9223372036854775815`, `mr=3`) — 66 Rejected Readers Split

- **Positive verify-shard split (104 readers):** `5` `verified` + `33` `verified_by_outcome` (`causes.not_waived=[]`) = **`38` accepted**; **`66` rejected** (`causes.not_waived` non-empty); **`0` `not_parsed`**.

## 1. `derived_changed` Grouped by `file:line` across the 66 Rejected Readers

| File:Line | Node | Readers | Rows | Distinct Keys |
|---|---|---:|---:|---:|
| `SRC/src/llvm/include/llvm/ADT/Hashing.h:366` | `DeclStmt` | 63 | 122 | 2 |
| `/usr/include/c++/14/type_traits:2711` | `substitution` | 2 | 2 | 2 |
| `SRC/src/llvm/include/llvm/Support/raw_ostream.h:426` | `substitution` | 2 | 2 | 1 |
| `SRC/src/llvm/include/llvm/ADT/BitmaskEnum.h:151` | `substitution` | 1 | 1 | 1 |
| `SRC/src/llvm/include/llvm/ADT/BitmaskEnum.h:102` | `substitution` | 1 | 1 | 1 |

## 2. Counterfactual: If `llvm/ADT/Hashing.h:366` Rows Alone Were Gone

- **`causes.not_waived` becomes EMPTY:** **`55` / 66 readers** (bringing positive accepted from `38/104` to **`93/104`**).
  - Note: `35` of those `55` readers ALSO carry `added`/`removed` findings in their shard (`using namespace clang;`) which are ALREADY waived by F6/F7's kept-directive rule in `causes.not_waived` (so `causes.not_waived` only listed `r1/derived_changed`, though `blame` still emitted `Added`/`Removed` finding rows on them because `causes.not_waived` was non-empty).
- **Remaining readers still with non-empty `causes.not_waived`:** **`11` / 66 readers**:
  - `4` readers: `r4/unaccounted substitution/unaccounted/deduction`
  - `2` readers: `r4/unaccounted substitution/unaccounted/partial_match`
  - `2` readers: `other_dc:type_traits:2711, r4/unaccounted substitution/unaccounted/deduction`
  - `2` readers: `other_dc:raw_ostream.h:426, r4/unaccounted substitution/unaccounted/deduction, r4/unaccounted substitution/unaccounted/partial_match`
  - `1` readers: `other_dc:BitmaskEnum.h:102,BitmaskEnum.h:151`

## 3. `added` / `removed` Across the 66 Rejected Readers

- **Not waived in `causes.not_waived`:** **`0` / 66** (all `added`/`removed` rows are waived in `causes.not_waived` by the kept-directive rule; they appear in `blame` only on the `43` readers that are already rejected by `causes.not_waived`, while 2 other readers with `added`/`removed` and empty `causes.not_waived` passed as `verified_by_outcome`).
- **Present in shard `verdict.findings` (waived in `causes.not_waived`):** `43` / 66 readers (all `43` also emitted in `blame`).
- **Source lines of all `Removed` rows (1 per reader, paired 1:1 with `Added` in the same file):**
  - `43` readers: `using namespace clang;`

## 4. `causes.not_waived` Combinations Across the 66 Rejected Readers

- `56` readers: `(('r1', 'derived_changed', 'derived_changed'),)`
- `6` readers: `(('r1', 'derived_changed', 'derived_changed'), ('r4', 'unaccounted substitution/unaccounted', 'deduction'))`
- `2` readers: `(('r4', 'unaccounted substitution/unaccounted', 'partial_match'),)`
- `2` readers: `(('r1', 'derived_changed', 'derived_changed'), ('r4', 'unaccounted substitution/unaccounted', 'deduction'), ('r4', 'unaccounted substitution/unaccounted', 'partial_match'))`

## 5. Per-Reader Table (all 66 rejected readers)

| # | Reader | `derived_changed` places | `added`/`removed` shard rows | `causes.not_waived` |
|---:|---|---|---:|---|
| 1 | `SRC/src/clang/lib/Basic/Attributes.cpp` | Hashing.h:366 (2) | 2 | `[('r1', 'derived_changed', 'derived_changed', 2)]` |
| 2 | `SRC/src/clang/lib/Basic/Builtins.cpp` | Hashing.h:366 (2) | 2 | `[('r1', 'derived_changed', 'derived_changed', 2)]` |
| 3 | `SRC/src/clang/lib/Basic/CodeGenOptions.cpp` | Hashing.h:366 (2) | 0 | `[('r1', 'derived_changed', 'derived_changed', 2)]` |
| 4 | `SRC/src/clang/lib/Basic/IdentifierTable.cpp` | BitmaskEnum.h:102, BitmaskEnum.h:151, Hashing.h:366 (4) | 2 | `[('r1', 'derived_changed', 'derived_changed', 4)]` |
| 5 | `SRC/src/clang/lib/Basic/LangOptions.cpp` | Hashing.h:366 (2) | 0 | `[('r1', 'derived_changed', 'derived_changed', 2)]` |
| 6 | `SRC/src/clang/lib/Basic/Module.cpp` | Hashing.h:366 (2) | 2 | `[('r1', 'derived_changed', 'derived_changed', 2)]` |
| 7 | `SRC/src/clang/lib/Basic/NoSanitizeList.cpp` | Hashing.h:366 (1) | 0 | `[('r1', 'derived_changed', 'derived_changed', 1)]` |
| 8 | `SRC/src/clang/lib/Basic/OpenCLOptions.cpp` | Hashing.h:366 (2) | 0 | `[('r1', 'derived_changed', 'derived_changed', 2)]` |
| 9 | `SRC/src/clang/lib/Basic/OpenMPKinds.cpp` | Hashing.h:366 (2) | 0 | `[('r1', 'derived_changed', 'derived_changed', 2)]` |
| 10 | `SRC/src/clang/lib/Basic/ProfileList.cpp` | Hashing.h:366 (2) | 0 | `[('r1', 'derived_changed', 'derived_changed', 2)]` |
| 11 | `SRC/src/clang/lib/Basic/SanitizerSpecialCaseList.cpp` | Hashing.h:366 (1) | 0 | `[('r1', 'derived_changed', 'derived_changed', 1)]` |
| 12 | `SRC/src/clang/lib/Basic/Sanitizers.cpp` | Hashing.h:366 (1) | 0 | `[('r1', 'derived_changed', 'derived_changed', 1)]` |
| 13 | `SRC/src/clang/lib/Basic/TargetInfo.cpp` | Hashing.h:366 (2) | 2 | `[('r1', 'derived_changed', 'derived_changed', 2)]` |
| 14 | `SRC/src/clang/lib/Basic/Targets.cpp` | Hashing.h:366, type_traits:2711 (3) | 2 | `[('r1', 'derived_changed', 'derived_changed', 3), ('r4', 'unaccounted substitution/unaccounted', 'deduction', 2)]` |
| 15 | `SRC/src/clang/lib/Basic/Targets/AArch64.cpp` | Hashing.h:366 (2) | 2 | `[('r1', 'derived_changed', 'derived_changed', 2)]` |
| 16 | `SRC/src/clang/lib/Basic/Targets/AMDGPU.cpp` | Hashing.h:366 (2) | 2 | `[('r1', 'derived_changed', 'derived_changed', 2)]` |
| 17 | `SRC/src/clang/lib/Basic/Targets/ARC.cpp` | Hashing.h:366 (2) | 2 | `[('r1', 'derived_changed', 'derived_changed', 2)]` |
| 18 | `SRC/src/clang/lib/Basic/Targets/ARM.cpp` | Hashing.h:366 (2) | 2 | `[('r1', 'derived_changed', 'derived_changed', 2)]` |
| 19 | `SRC/src/clang/lib/Basic/Targets/AVR.cpp` | Hashing.h:366 (2) | 2 | `[('r1', 'derived_changed', 'derived_changed', 2)]` |
| 20 | `SRC/src/clang/lib/Basic/Targets/BPF.cpp` | Hashing.h:366 (2) | 2 | `[('r1', 'derived_changed', 'derived_changed', 2)]` |
| 21 | `SRC/src/clang/lib/Basic/Targets/CSKY.cpp` | Hashing.h:366 (2) | 2 | `[('r1', 'derived_changed', 'derived_changed', 2)]` |
| 22 | `SRC/src/clang/lib/Basic/Targets/DirectX.cpp` | Hashing.h:366 (2) | 2 | `[('r1', 'derived_changed', 'derived_changed', 2)]` |
| 23 | `SRC/src/clang/lib/Basic/Targets/Hexagon.cpp` | Hashing.h:366 (2) | 2 | `[('r1', 'derived_changed', 'derived_changed', 2)]` |
| 24 | `SRC/src/clang/lib/Basic/Targets/Lanai.cpp` | Hashing.h:366 (2) | 2 | `[('r1', 'derived_changed', 'derived_changed', 2)]` |
| 25 | `SRC/src/clang/lib/Basic/Targets/Le64.cpp` | Hashing.h:366 (2) | 2 | `[('r1', 'derived_changed', 'derived_changed', 2)]` |
| 26 | `SRC/src/clang/lib/Basic/Targets/LoongArch.cpp` | Hashing.h:366 (2) | 2 | `[('r1', 'derived_changed', 'derived_changed', 2)]` |
| 27 | `SRC/src/clang/lib/Basic/Targets/M68k.cpp` | Hashing.h:366 (2) | 0 | `[('r1', 'derived_changed', 'derived_changed', 2)]` |
| 28 | `SRC/src/clang/lib/Basic/Targets/MSP430.cpp` | Hashing.h:366 (2) | 2 | `[('r1', 'derived_changed', 'derived_changed', 2)]` |
| 29 | `SRC/src/clang/lib/Basic/Targets/Mips.cpp` | Hashing.h:366 (2) | 2 | `[('r1', 'derived_changed', 'derived_changed', 2)]` |
| 30 | `SRC/src/clang/lib/Basic/Targets/NVPTX.cpp` | Hashing.h:366 (2) | 2 | `[('r1', 'derived_changed', 'derived_changed', 2)]` |
| 31 | `SRC/src/clang/lib/Basic/Targets/OSTargets.cpp` | Hashing.h:366 (2) | 2 | `[('r1', 'derived_changed', 'derived_changed', 2)]` |
| 32 | `SRC/src/clang/lib/Basic/Targets/PNaCl.cpp` | Hashing.h:366 (2) | 2 | `[('r1', 'derived_changed', 'derived_changed', 2)]` |
| 33 | `SRC/src/clang/lib/Basic/Targets/PPC.cpp` | Hashing.h:366 (2) | 2 | `[('r1', 'derived_changed', 'derived_changed', 2), ('r4', 'unaccounted substitution/unaccounted', 'deduction', 1)]` |
| 34 | `SRC/src/clang/lib/Basic/Targets/RISCV.cpp` | Hashing.h:366 (2) | 2 | `[('r1', 'derived_changed', 'derived_changed', 2)]` |
| 35 | `SRC/src/clang/lib/Basic/Targets/SPIR.cpp` | Hashing.h:366 (2) | 2 | `[('r1', 'derived_changed', 'derived_changed', 2)]` |
| 36 | `SRC/src/clang/lib/Basic/Targets/Sparc.cpp` | Hashing.h:366 (2) | 2 | `[('r1', 'derived_changed', 'derived_changed', 2)]` |
| 37 | `SRC/src/clang/lib/Basic/Targets/SystemZ.cpp` | Hashing.h:366 (2) | 2 | `[('r1', 'derived_changed', 'derived_changed', 2)]` |
| 38 | `SRC/src/clang/lib/Basic/Targets/TCE.cpp` | Hashing.h:366 (2) | 2 | `[('r1', 'derived_changed', 'derived_changed', 2)]` |
| 39 | `SRC/src/clang/lib/Basic/Targets/VE.cpp` | Hashing.h:366 (2) | 2 | `[('r1', 'derived_changed', 'derived_changed', 2)]` |
| 40 | `SRC/src/clang/lib/Basic/Targets/WebAssembly.cpp` | Hashing.h:366 (2) | 2 | `[('r1', 'derived_changed', 'derived_changed', 2)]` |
| 41 | `SRC/src/clang/lib/Basic/Targets/X86.cpp` | Hashing.h:366 (2) | 2 | `[('r1', 'derived_changed', 'derived_changed', 2)]` |
| 42 | `SRC/src/clang/lib/Basic/Targets/XCore.cpp` | Hashing.h:366 (2) | 2 | `[('r1', 'derived_changed', 'derived_changed', 2)]` |
| 43 | `SRC/src/clang/lib/Lex/DependencyDirectivesScanner.cpp` | Hashing.h:366 (2) | 0 | `[('r1', 'derived_changed', 'derived_changed', 2)]` |
| 44 | `SRC/src/clang/lib/Lex/HeaderSearch.cpp` | Hashing.h:366 (2) | 0 | `[('r1', 'derived_changed', 'derived_changed', 2)]` |
| 45 | `SRC/src/clang/lib/Lex/InitHeaderSearch.cpp` | Hashing.h:366 (2) | 0 | `[('r1', 'derived_changed', 'derived_changed', 2)]` |
| 46 | `SRC/src/clang/lib/Lex/Lexer.cpp` | Hashing.h:366 (2) | 2 | `[('r1', 'derived_changed', 'derived_changed', 2)]` |
| 47 | `SRC/src/clang/lib/Lex/LiteralSupport.cpp` | Hashing.h:366 (2) | 2 | `[('r1', 'derived_changed', 'derived_changed', 2)]` |
| 48 | `SRC/src/clang/lib/Lex/MacroArgs.cpp` | Hashing.h:366 (2) | 0 | `[('r1', 'derived_changed', 'derived_changed', 2)]` |
| 49 | `SRC/src/clang/lib/Lex/MacroInfo.cpp` | Hashing.h:366 (2) | 0 | `[('r1', 'derived_changed', 'derived_changed', 2)]` |
| 50 | `SRC/src/clang/lib/Lex/ModuleMap.cpp` | Hashing.h:366 (2) | 2 | `[('r1', 'derived_changed', 'derived_changed', 2), ('r4', 'unaccounted substitution/unaccounted', 'deduction', 2)]` |
| 51 | `SRC/src/clang/lib/Lex/PPCaching.cpp` | Hashing.h:366 (2) | 0 | `[('r1', 'derived_changed', 'derived_changed', 2)]` |
| 52 | `SRC/src/clang/lib/Lex/PPDirectives.cpp` | Hashing.h:366 (2) | 2 | `[('r1', 'derived_changed', 'derived_changed', 2), ('r4', 'unaccounted substitution/unaccounted', 'deduction', 3)]` |
| 53 | `SRC/src/clang/lib/Lex/PPExpressions.cpp` | Hashing.h:366 (2) | 2 | `[('r1', 'derived_changed', 'derived_changed', 2)]` |
| 54 | `SRC/src/clang/lib/Lex/PPLexerChange.cpp` | Hashing.h:366 (2) | 0 | `[('r1', 'derived_changed', 'derived_changed', 2)]` |
| 55 | `SRC/src/clang/lib/Lex/PPMacroExpansion.cpp` | Hashing.h:366, type_traits:2711 (3) | 2 | `[('r1', 'derived_changed', 'derived_changed', 3), ('r4', 'unaccounted substitution/unaccounted', 'deduction', 1)]` |
| 56 | `SRC/src/clang/lib/Lex/Pragma.cpp` | Hashing.h:366 (2) | 2 | `[('r1', 'derived_changed', 'derived_changed', 2)]` |
| 57 | `SRC/src/clang/lib/Lex/Preprocessor.cpp` | Hashing.h:366 (2) | 2 | `[('r1', 'derived_changed', 'derived_changed', 2), ('r4', 'unaccounted substitution/unaccounted', 'deduction', 2)]` |
| 58 | `SRC/src/clang/lib/Lex/PreprocessorLexer.cpp` | Hashing.h:366 (2) | 0 | `[('r1', 'derived_changed', 'derived_changed', 2)]` |
| 59 | `SRC/src/clang/lib/Lex/TokenConcatenation.cpp` | Hashing.h:366 (2) | 2 | `[('r1', 'derived_changed', 'derived_changed', 2)]` |
| 60 | `SRC/src/clang/lib/Lex/TokenLexer.cpp` | Hashing.h:366 (2) | 0 | `[('r1', 'derived_changed', 'derived_changed', 2)]` |
| 61 | `SRC/src/clang/unittests/Basic/DiagnosticTest.cpp` | raw_ostream.h:426 (1) | 0 | `[('r1', 'derived_changed', 'derived_changed', 1), ('r4', 'unaccounted substitution/unaccounted', 'deduction', 1), ('r4', 'unaccounted substitution/unaccounted', 'partial_match', 6)]` |
| 62 | `SRC/src/clang/unittests/Basic/FileEntryTest.cpp` | - (0) | 0 | `[('r4', 'unaccounted substitution/unaccounted', 'partial_match', 1)]` |
| 63 | `SRC/src/clang/unittests/Basic/FileManagerTest.cpp` | - (0) | 0 | `[('r4', 'unaccounted substitution/unaccounted', 'partial_match', 2)]` |
| 64 | `SRC/src/clang/unittests/Basic/SanitizersTest.cpp` | Hashing.h:366 (1) | 0 | `[('r1', 'derived_changed', 'derived_changed', 1)]` |
| 65 | `SRC/src/clang/unittests/Basic/SarifTest.cpp` | Hashing.h:366 (2) | 0 | `[('r1', 'derived_changed', 'derived_changed', 2)]` |
| 66 | `SRC/src/clang/unittests/Basic/SourceManagerTest.cpp` | Hashing.h:366, raw_ostream.h:426 (3) | 2 | `[('r1', 'derived_changed', 'derived_changed', 3), ('r4', 'unaccounted substitution/unaccounted', 'deduction', 1), ('r4', 'unaccounted substitution/unaccounted', 'partial_match', 1)]` |
