# Tool F6 Plateau & Stop Report — `clang -> llvm` on `BasicTests` (Destination Full)

## 1. Run Configuration & Reproduction

- **Label:** trial build, real tree not run before; destination FULL (`llvm`); x86_64; C++17; clang compat level 19; libstdc++ 14; closed world; `--judged-control --judge-rounds 40 --max-rounds 12 --placement-assumptions`; fresh store.
- **Tool binary:** `wip/tool-f6` @ `9fdc3f7c56bf2ecd9d5dd65320409116eb67ec95` (`slip 0.0.0 (kiln 1.4.0+a6a2e9248)`), stacked on `ca66409262a2` (includes refused-unit stay) + `#466` `bf5772a6d6e4` + `wip/tool-f` + `wip/tool-f-range-for` + `wip/tool-f-stay-full` + `wip/tool-f-static-assert` + `wip/tool-f-using-from-macro` + `wip/tool-f4` `efc8fced32f7`.
- **Closure:** 104 clang units (`Basic` 43, `Basic/Targets` 28, `Lex` 23, `unittests/Basic` 9, `Support` 1), 318 owned files (`283 src/clang/*` + `35 build/tools/clang/*`), **772 owned top-level migration units** (from `slip migrate survey` on the run's `map.0` shards: `769 + 3`). Reference `BasicTests`: 84 listed / 81 passed / 0 failed / 3 skipped.
- **Policy (1 line):**
```text
moves clang::PreprocessedEntity
```
- **Command:**
```bash
slip migrate run --db compile_commands.json --from clang --to llvm \
  --closed-world --placement-assumptions --judged-control --judge-rounds 40 --max-rounds 12 \
  --policy moves-preprocessed-entity.policy --owned <318 owned clang files> \
  --readonly src/llvm --readonly src/third-party --readonly build \
  --store <fresh> --patch final.patch --vfs vfs.json --declared declared --rounds-dir rounds --summary summary.json
```

## 2. Headline Outcome

- **Published:** `nothing` (stopped cleanly during `mr=11` after `jr=25` completed; no `summary.json` / `final.patch` published; `BasicTests` not built from a patch because nothing published).
- **Reason run did not converge:** Plan 3 (`mr=3`, `jr=7`) reached **`101/104` accepted (`101/101` parsed, `0` findings, `4` pins, `768/772` = `99.5%` movers proposed, `TokenKinds.def_changed=0`)**, leaving only 3 non-parsing readers (`IdentifierTable.cpp`, `PPMacroExpansion.cpp` [`tok` undeclared], `DiagnosticTest.cpp` [`DiagnosticsTestHelper`]). Plan 4 (`mr=4`) pinned `clang::DiagnosticsTestHelper(clang::DiagnosticsEngine &)` (pulling in 27 `S7` friend-chain classes + 15 `adl_reach_lost` = 48 stays) and `clang::tok::TokenKind`, triggering `stay_not_honoured` -> `mr=5` (`stay-explain.5` = 96 lines, `declared.kept=117`), which immediately triggered the known `TokenKinds.def` 57-span corruption (`TokenKinds.def_changed=1` in overlays 8–26, `expected identifier` in 28 readers on every plan `mr=5..10`, `unwritten_openings=1`). Even in `jr=25` (`mr=10`), all `70/70` parsed readers were accepted with **`0` findings**, while `34/104` non-parsing readers prevented publication.
- **Timing:** Total wall time before stop: ~120 min (`18:13` -> `20:13`, 25 judgments across 10 verified map rounds + `mr=11` in progress). Peak (`jr=7`, `101/104` accepted) was reached in ~51 min (`18:13` -> `19:04`).

## 3. Complete Per-Judgment Trajectory (`jr=1..25`)

| jr | mr | accepted | refused | not_parsed | findings | pins | unw_open | top diagnostics |
|---:|---:|---:|---:|---:|---|---:|---:|---|
| 1 | 1 | 12/104 | 92 | 92 | 0 | 0 | 0 | `expected namespace name` (89), `no member named 'DarwinTargetVariantSDKVersion' in 'TargetOptions'` (2), `use of undeclared identifier 'clang'` (1) |
| 2 | 1 | 60/104 | 44 | 44 | 0 | 0 | 0 | `no member named 'DarwinTargetVariantSDKVersion' in 'TargetOptions'` (35), `no member named 'CodeModel' in 'TargetOptions'` (3), `redefinition of 'isASCII'` (2) |
| 3 | 2 | 27/104 | 77 | 74 | Added=3, Changed=7, Removed=3 | 2 | 0 | `expected namespace name` (72), `use of undeclared identifier 'tok'` (2) |
| 4 | 2 | 98/104 | 6 | 3 | Added=3, Changed=7, Removed=3 | 2 | 0 | `use of undeclared identifier 'tok'` (2), `no type named 'DiagnosticsTestHelper' in namespace 'llvm'` (1) |
| 5 | 2 | 98/104 | 6 | 3 | Added=3, Changed=7, Removed=3 | 2 | 0 | `use of undeclared identifier 'tok'` (2), `no type named 'DiagnosticsTestHelper' in namespace 'llvm'` (1) |
| 6 | 3 | 30/104 | 74 | 74 | 0 | 4 | 0 | `expected namespace name` (72), `use of undeclared identifier 'tok'` (2) |
| 7 | 3 | 101/104 | 3 | 3 | 0 | 4 | 0 | `use of undeclared identifier 'tok'` (2), `no type named 'DiagnosticsTestHelper' in namespace 'llvm'` (1) |
| 8 | 5 | 29/104 | 75 | 75 | 0 | 6 | 1 | `expected namespace name` (41), `expected identifier` (27), `use of undeclared identifier 'isOpenCLVersionContainedInMask'` (2) |
| 9 | 5 | 42/104 | 62 | 62 | 0 | 6 | 1 | `expected identifier` (28), `use of undeclared identifier 'isOpenCLVersionContainedInMask'` (24), `use of undeclared identifier 'TargetInfo'` (6) |
| 10 | 5 | 42/104 | 62 | 62 | 0 | 6 | 1 | `expected identifier` (28), `use of undeclared identifier 'isOpenCLVersionContainedInMask'` (24), `use of undeclared identifier 'TargetInfo'` (6) |
| 11 | 6 | 29/104 | 75 | 75 | 0 | 8 | 1 | `expected namespace name` (35), `expected identifier` (27), `no template named 'OSTargetInfo'` (7) |
| 12 | 6 | 42/104 | 62 | 62 | 0 | 8 | 1 | `expected identifier` (28), `use of undeclared identifier 'isOpenCLVersionContainedInMask'` (24), `no template named 'OSTargetInfo'` (7) |
| 13 | 6 | 42/104 | 62 | 62 | 0 | 8 | 1 | `expected identifier` (28), `use of undeclared identifier 'isOpenCLVersionContainedInMask'` (24), `no template named 'OSTargetInfo'` (7) |
| 14 | 7 | 29/104 | 75 | 75 | 0 | 12 | 1 | `expected namespace name` (35), `expected identifier` (27), `no template named 'OSTargetInfo'` (7) |
| 15 | 7 | 42/104 | 62 | 62 | 0 | 12 | 1 | `expected identifier` (28), `use of undeclared identifier 'isOpenCLVersionContainedInMask'` (24), `no template named 'OSTargetInfo'` (7) |
| 16 | 7 | 42/104 | 62 | 62 | 0 | 12 | 1 | `expected identifier` (28), `use of undeclared identifier 'isOpenCLVersionContainedInMask'` (24), `no template named 'OSTargetInfo'` (7) |
| 17 | 8 | 29/104 | 75 | 75 | 0 | 13 | 1 | `expected identifier` (27), `expected namespace name` (25), `use of undeclared identifier 'isOpenCLVersionContainedInMask'` (12) |
| 18 | 8 | 42/104 | 62 | 62 | 0 | 13 | 1 | `expected identifier` (28), `use of undeclared identifier 'isOpenCLVersionContainedInMask'` (24), `no template named 'OSTargetInfo'` (7) |
| 19 | 8 | 42/104 | 62 | 62 | 0 | 13 | 1 | `expected identifier` (28), `use of undeclared identifier 'isOpenCLVersionContainedInMask'` (24), `no template named 'OSTargetInfo'` (7) |
| 20 | 9 | 29/104 | 75 | 75 | 0 | 16 | 1 | `expected identifier` (27), `expected namespace name` (25), `unknown type name 'OpenCLVersionID'` (20) |
| 21 | 9 | 42/104 | 62 | 62 | 0 | 16 | 1 | `unknown type name 'OpenCLVersionID'` (32), `expected identifier` (28), `reference to 'diag' is ambiguous` (1) |
| 22 | 9 | 42/104 | 62 | 62 | 0 | 16 | 1 | `unknown type name 'OpenCLVersionID'` (32), `expected identifier` (28), `reference to 'diag' is ambiguous` (1) |
| 23 | 10 | 45/104 | 59 | 59 | 0 | 17 | 1 | `expected identifier` (27), `expected namespace name` (25), `use of undeclared identifier 'getDarwinDefines'` (4) |
| 24 | 10 | 70/104 | 34 | 34 | 0 | 17 | 1 | `expected identifier` (28), `use of undeclared identifier 'getDarwinDefines'` (4), `reference to 'diag' is ambiguous` (1) |
| 25 | 10 | 70/104 | 34 | 34 | 0 | 17 | 1 | `expected identifier` (28), `use of undeclared identifier 'getDarwinDefines'` (4), `reference to 'diag' is ambiguous` (1) |

## 4. `stay-explain.*` & `declared.kept` Growth Across Map Rounds

| mr | stay-explain lines | breakdown | estimated movers of 772 |
|---:|---:|---|---|
| 1 | 0 | empty | 772/772 (100.0%) |
| 2 | 2 | S6=2 | 770/772 (99.7%) |
| 3 | 4 | S6=4 | 768/772 (99.5%) |
| 4 | 48 | S6=6, S7=27, adl_reach_lost=15 | 724/772 (93.8%) |
| 5 | 96 | PhysicalFriend=2, S6=30, S7=33, adl_reach_lost=31 | 676/772 (87.6%) |
| 6 | 98 | PhysicalFriend=2, S6=32, S7=33, adl_reach_lost=31 | 674/772 (87.3%) |
| 7 | 102 | PhysicalFriend=2, S6=36, S7=33, adl_reach_lost=31 | 670/772 (86.8%) |
| 8 | 103 | PhysicalFriend=2, S6=37, S7=33, adl_reach_lost=31 | 669/772 (86.7%) |
| 9 | 106 | PhysicalFriend=2, S6=40, S7=33, adl_reach_lost=31 | 666/772 (86.3%) |
| 10 | 107 | PhysicalFriend=2, S6=41, S7=33, adl_reach_lost=31 | 665/772 (86.1%) |
| 11 | 123 | PhysicalFriend=2, S6=63, S7=33, adl_reach_lost=25 | 649/772 (84.1%) |

## 5. Full `stay-explain.4` By Name (48 stays -> 724/772 = 93.8% movers before `stay_not_honoured` expansion)

### `S6` Pins (6)
- `clang::DiagnosticsTestHelper(clang::DiagnosticsEngine &)`
- `clang::TargetOptions`
- `clang::isASCII(char)`
- `clang::isDigit(unsigned char)`
- `clang::isHexDigit(unsigned char)`
- `clang::tok::TokenKind`

### `S7` Friend-Chain Classes (27)
- `clang::DiagnosticsEngine` (`dependent_to_primary`)
- `clang::FileID` (`dependent_to_primary`)
- `clang::Lexer` (`dependent_to_primary`)
- `clang::MacroInfo` (`dependent_to_primary`)
- `clang::ModuleMacro` (`dependent_to_primary`)
- `clang::OpenCLOptions` (`dependent_to_primary`)
- `clang::PreprocessedEntity` (`dependent_to_primary`)
- `clang::PreprocessingRecord` (`dependent_to_primary`)
- `clang::Preprocessor` (`dependent_to_primary`)
- `clang::PreprocessorLexer` (`dependent_to_primary`)
- `clang::Selector` (`dependent_to_primary`)
- `clang::SourceLocation` (`dependent_to_primary`)
- `clang::SourceManager` (`dependent_to_primary`)
- `clang::TokenLexer` (`dependent_to_primary`)
- `clang::ASTReader` (`primary_to_dependent`)
- `clang::ASTWriter` (`primary_to_dependent`)
- `clang::DeclarationName` (`primary_to_dependent`)
- `clang::Diagnostic` (`primary_to_dependent`)
- `clang::DiagnosticBuilder` (`primary_to_dependent`)
- `clang::DiagnosticErrorTrap` (`primary_to_dependent`)
- `clang::DiagnosticIDs` (`primary_to_dependent`)
- `clang::MacroArgs` (`primary_to_dependent`)
- `clang::PartialDiagnostic` (`primary_to_dependent`)
- `clang::SelectorTable` (`primary_to_dependent`)
- `clang::SourceManagerTestHelper` (`primary_to_dependent`)
- `clang::VAOptDefinitionContext` (`primary_to_dependent`)
- `clang::VariadicMacroScopeGuard` (`primary_to_dependent`)

### `adl_reach_lost` (15)
- `clang::tok::getPunctuatorSpelling(clang::tok::TokenKind)`
- `clang::tok::getKeywordSpelling(clang::tok::TokenKind)`
- `clang::scanSourceForDependencyDirectives(llvm::StringRef, llvm::SmallVectorImpl<clang::dependency_directives_scan::Token> &, llvm::SmallVectorImpl<clang::dependency_directives_scan::Directive> &, clang::DiagnosticsEngine *, clang::SourceLocation)`
- `clang::tok::isStringLiteral(clang::tok::TokenKind)`
- `clang::tok::isAnyIdentifier(clang::tok::TokenKind)`
- `clang::tok::isLiteral(clang::tok::TokenKind)`
- `clang::operator<(const clang::SourceLocation &, const clang::SourceLocation &)`
- `clang::operator!=(const clang::SourceLocation &, const clang::SourceLocation &)`
- `clang::tok::isAnnotation(clang::tok::TokenKind)`
- `clang::operator>=(const clang::SourceLocation &, const clang::SourceLocation &)`
- `clang::operator>(const clang::SourceLocation &, const clang::SourceLocation &)`
- `clang::tok::getTokenName(clang::tok::TokenKind)`
- `clang::operator<=(const clang::SourceLocation &, const clang::SourceLocation &)`
- `clang::tok::isPragmaAnnotation(clang::tok::TokenKind)`
- `clang::tok::isRegularKeywordAttribute(clang::tok::TokenKind)`

## 6. Exclusive Breakdown of Refused Readers

### At Clean Peak (`jr=7`, `mr=3`: 101/104 accepted, 3 refused, 0 findings)
- `use of undeclared identifier 'tok'` ONLY: **2 readers** (`src/clang/lib/Basic/IdentifierTable.cpp`, `src/clang/lib/Lex/PPMacroExpansion.cpp`)
- `no type named 'DiagnosticsTestHelper' in namespace 'llvm'` ONLY: **1 reader** (`src/clang/unittests/Basic/DiagnosticTest.cpp`)

### At Stop (`jr=25`, `mr=10`: 70/104 accepted, 34 refused, ALL non-parsing, 0 findings)
- `expected identifier`: **28 readers** (`src/clang/lib/Basic/Attributes.cpp`, `src/clang/lib/Basic/Builtins.cpp`, `src/clang/lib/Basic/Diagnostic.cpp`, `src/clang/lib/Basic/IdentifierTable.cpp` (+24 more))
- `use of undeclared identifier 'getDarwinDefines'`: **4 readers** (`src/clang/lib/Basic/Targets.cpp`, `src/clang/lib/Basic/Targets/AArch64.cpp`, `src/clang/lib/Basic/Targets/ARM.cpp`, `src/clang/lib/Basic/Targets/X86.cpp`)
- `no matching function for call to 'size'`: **1 readers** (`src/clang/lib/Basic/DiagnosticIDs.cpp`)
- `reference to 'diag' is ambiguous`: **1 readers** (`src/clang/unittests/Basic/DiagnosticTest.cpp`)
