# Tool F6 Run Log — `clang -> llvm` on `BasicTests` (Destination Full)

- **Label:** trial build, real tree not run before; destination FULL (`llvm`); x86_64; C++17; clang compat level 19; libstdc++ 14; closed world; `--judged-control --judge-rounds 40 --max-rounds 12 --placement-assumptions`; fresh store.
- **Closure:** 104 clang units (`Basic` 43, `Basic/Targets` 28, `Lex` 23, `unittests/Basic` 9, `Support` 1), 318 owned files (`283 src/clang/*` + `35 build/tools/clang/*`); reference `BasicTests` = 84 listed / 81 passed / 0 failed / 3 skipped.
- **Tool binary:** `9fdc3f7c56bf2ecd9d5dd65320409116eb67ec95` (`slip 0.0.0 (kiln 1.4.0+a6a2e9248)`), built by cherry-picking `efc8fced32f739bb369d585879ac4f63fada8716` (`wip/tool-f4`, cleared directive pair) onto `e37e7f03d4fbc59cb89401ddf9843d8fa5846e56` (= F3 `b6a7da9c3b87` + `fb631c86a929` `wip/tool-f-static-assert` + `54e91f472a79` `wip/tool-f-using-from-macro`, on `ca66409262a2` + `#466` `bf5772a6d6e4`).
- **Policy (1 line):**
  ```text
  moves clang::PreprocessedEntity
  ```
- **`stay-explain.1`:** 0 lines (`{}`).

## Per-Judgment Log

### jr=1 (`mr=1`, `vr=9223372036854775808`)
- **Readers:** `12/104` accepted, `92/104` refused (`92/104` not parsed, `0` parsed readers refused).
- **Refutations:** `total=2536`; by blame/reason: `unattributed/diagnostic=1935`, `unedited/diagnostic=554`, `unit/diagnostic=46`, `edited/diagnostic=1`.
- **Findings:** `0` (`Changed=0`, `Removed=0`, `Added=0`).
- **First diagnostic per non-parsing reader (92):** `expected namespace name` (89), `no member named 'DarwinTargetVariantSDKVersion' in 'TargetOptions'` (2), `use of undeclared identifier 'clang'` (1).
- **Pins / openings / `TokenKinds.def`:** `pins=0`, `unwritten_openings=0`, `TokenKinds.def_changed=0`.

### jr=2 (`mr=1`, `vr=9223372036854775809`)
- **Readers:** `60/104` accepted, `44/104` refused (`44/104` not parsed, `0` parsed readers refused).
- **Refutations:** `total=1984`; by blame/reason: `unattributed/diagnostic=1935`, `unit/diagnostic=46`, `unit/ownership_merge=1`, `edited/diagnostic=1`, `unedited/diagnostic=1`.
- **Findings:** `0` (`Changed=0`, `Removed=0`, `Added=0`).
- **First diagnostic per non-parsing reader (44):** `no member named 'DarwinTargetVariantSDKVersion' in 'TargetOptions'` (35), `no member named 'CodeModel' in 'TargetOptions'` (3), `redefinition of 'isASCII'` (2), `no member named 'CPU' in 'TargetOptions'` (1), `no member named 'ABI' in 'element_type' (aka 'llvm::TargetOptions')` (1), `no type named 'DiagnosticsTestHelper' in namespace 'llvm'` (1), `no member named 'AllowAMDGPUUnsafeFPAtomics' in 'TargetOptions'` (1).
- **Pins / openings / `TokenKinds.def`:** `pins=0` in `jr=2`; `unwritten_openings=0`; `TokenKinds.def_changed=0`.
- **`stay-explain.2` (2 lines, all `S6`, 0 `S7`, 0 `adl_reach_lost`):**
  - `clang::TargetOptions` (`493aa4291c68a1c42de1564cba5c2ab2fd3c2647c691f09351c8ab01e83cd95c`)
  - `clang::isASCII(char)` (`56371ac027f32d3c06f1b157361fd6f1c383ff1ddafea415e68417dcd0511eb6`)

### jr=3 (`mr=2`, `vr=9223372036854775810`)
- **Readers:** `27/104` accepted, `77/104` refused (`74/104` not parsed, ONLY `3` parsed readers refused: `LiteralSupport.cpp`, `PPDirectives.cpp`, `Diagnostic.cpp`).
- **Refutations:** `total=531`; by blame/reason: `unedited/diagnostic=507`, `unattributed/finding=6`, `unedited/binding=5`, `edited/spelling=5`, `edited/finding=4`, `unit/finding=3`, `edited/diagnostic=1`.
- **Findings:** `Changed=7`, `Removed=3`, `Added=3` (0 `BitmaskEnum`, 0 `PointerIntPair` static_assert, 0 `found_set_grew_only`, 0 `found_set_lost_candidate`).
  - All 7 `Changed` rows (`7` unique keys) are the `ImplicitCastExpr:type` silent-capture rows for `clang::isDigit`/`clang::isHexDigit` (matched by the 5 `unedited/binding` + 5 `edited/spelling` refutations).
  - All 3 `Removed`/`Added` pairs are `using_directive` (`10eb60728849` / `c869ae37aaa8`) ONLY in the same 3 readers (`LiteralSupport.cpp:38`, `PPDirectives.cpp:58`, `Diagnostic.cpp:42`) that are already refused by `isDigit`/`isHexDigit`.
- **First diagnostic per non-parsing reader (74):** `expected namespace name` (72, directive repair after re-plan), `use of undeclared identifier 'tok'` (2).
- **Pins / openings / `TokenKinds.def`:** `pins=2` (`clang::TargetOptions`, `clang::isASCII(char)`), `unwritten_openings=0`, `TokenKinds.def_changed=0`.

### jr=4 (`mr=2`, `vr=9223372036854775811`)
- **Readers:** `98/104` accepted, `6/104` refused (`3/104` not parsed, `3` parsed readers refused).
- **Refutations:** `total=370`; by blame/reason: `unedited/diagnostic=346`, `edited/finding=7`, `unattributed/finding=6`, `edited/binding=5`, `edited/spelling=5`, `edited/diagnostic=1`.
- **Findings:** `Changed=7` (all 7 `isDigit`/`isHexDigit` `ImplicitCastExpr:type` silent captures), `Removed=3`, `Added=3` (only the `using_directive` pair in those same 3 readers).
- **First diagnostic per non-parsing reader (3):** `use of undeclared identifier 'tok'` (2), `no type named 'DiagnosticsTestHelper' in namespace 'llvm'` (1).
- **Pins / openings / `TokenKinds.def`:** `pins=2`, `unwritten_openings=0`, `TokenKinds.def_changed=0`.

### jr=5 (`mr=2`, `vr=9223372036854775812`)
- **Readers:** `98/104` accepted, `6/104` refused (`3/104` not parsed, `3` parsed readers refused) — exact same counts as `jr=4` while `isDigit`/`isHexDigit` sites exhausted `::llvm::` ladders.
- **All 6 refused readers (exclusive):**
  1. `src/clang/lib/Basic/Diagnostic.cpp` — `2 Changed` (`isDigit`/`isHexDigit`) + `1 Removed/Added` (`using_directive`).
  2. `src/clang/lib/Lex/LiteralSupport.cpp` — `4 Changed` (`isDigit`/`isHexDigit`) + `1 Removed/Added` (`using_directive`).
  3. `src/clang/lib/Lex/PPDirectives.cpp` — `1 Changed` (`isDigit`/`isHexDigit`) + `1 Removed/Added` (`using_directive`).
  4. `src/clang/lib/Basic/IdentifierTable.cpp` — not parsed: `use of undeclared identifier 'tok'` (330 `unedited/diagnostic`, via `build/tools/clang/include/clang/Basic/RegularKeywordAttrInfo.inc`).
  5. `src/clang/lib/Lex/PPMacroExpansion.cpp` — not parsed: `use of undeclared identifier 'tok'` (15 `unedited/diagnostic`, via `src/clang/include/clang/Basic/TokenKinds.def`).
  6. `src/clang/unittests/Basic/DiagnosticTest.cpp` — not parsed: `no type named 'DiagnosticsTestHelper' in namespace 'llvm'` (1 `edited/diagnostic`, 1 `unedited/diagnostic`).
- **`stay-explain.3` (for plan 3; exact 4 `S6` pins, 0 `S7`, 0 `adl_reach_lost`, 0 `stay_not_honoured`):**
  1. `clang::TargetOptions` (`493aa4291c68a1c42de1564cba5c2ab2fd3c2647c691f09351c8ab01e83cd95c`)
  2. `clang::isASCII(char)` (`56371ac027f32d3c06f1b157361fd6f1c383ff1ddafea415e68417dcd0511eb6`)
  3. `clang::isDigit(unsigned char)` (`9b7ec43e139ca5087462ef67924e02ceecb37ae67b82dccdaac0b16e7fff76f6`)
  4. `clang::isHexDigit(unsigned char)` (`d2b3fe7391be7276d2fe34895f8d606bc437c12dc45b7d914e1509d382ccf54c`)

### jr=6 (`mr=3`, `vr=9223372036854775813`)
- **Readers:** `30/104` accepted (`30/30` parsed readers accepted — including `Diagnostic.cpp`, `LiteralSupport.cpp`, and `PPDirectives.cpp`!), `74/104` refused (`74/104` not parsed, `0` parsed readers refused).
- **Refutations:** `total=508`; all `diagnostic`: `unedited/diagnostic=507`, `edited/diagnostic=1`.
- **Findings / binding / spelling:** **`0`** (`Changed=0`, `Removed=0`, `Added=0`, `binding=0`, `spelling=0`).
- **First diagnostic per non-parsing reader (74):** `expected namespace name` (72, directive repair after re-plan), `use of undeclared identifier 'tok'` (2).
- **Pins / openings / `TokenKinds.def`:** `pins=4` (`clang::TargetOptions`, `clang::isASCII(char)`, `clang::isDigit(unsigned char)`, `clang::isHexDigit(unsigned char)`), `unwritten_openings=0`, `TokenKinds.def_changed=0`.

### jr=7 (`mr=3`, `vr=9223372036854775814`) — 101/104 ACCEPTED (101/101 PARSED, 0 FINDINGS)
- **Readers:** **`101/104` accepted (`101/101` parsed readers accepted!)**, **`3/104` refused (`3/104` not parsed, `0` parsed readers refused).**
- **Refutations:** `total=347`; all `diagnostic`: `unedited/diagnostic=346`, `edited/diagnostic=1`.
- **Findings / binding / spelling:** **`0`** (`Changed=0`, `Removed=0`, `Added=0`, `binding=0`, `spelling=0`).
- **All 3 refused readers (exclusive):**
  1. `src/clang/lib/Basic/IdentifierTable.cpp` — not parsed: `use of undeclared identifier 'tok'` (330 `unedited/diagnostic`).
  2. `src/clang/lib/Lex/PPMacroExpansion.cpp` — not parsed: `use of undeclared identifier 'tok'` (15 `unedited/diagnostic`).
  3. `src/clang/unittests/Basic/DiagnosticTest.cpp` — not parsed: `no type named 'DiagnosticsTestHelper' in namespace 'llvm'` (1 `edited/diagnostic`, 1 `unedited/diagnostic`).
- **Pins / openings / `TokenKinds.def`:** `pins=4`, `unwritten_openings=0`, `TokenKinds.def_changed=0`.
- **`stay-explain.4` (for plan 4; 48 lines: `6 S6`, `27 S7`, `15 adl_reach_lost`):**
  - 6 `S6` pins (2 new):
    1. `clang::TargetOptions`
    2. `clang::isASCII(char)`
    3. `clang::isDigit(unsigned char)`
    4. `clang::isHexDigit(unsigned char)`
    5. **NEW:** `clang::DiagnosticsTestHelper(clang::DiagnosticsEngine &)` (pulls in 27 `S7` friend-chain classes via `DiagnosticsEngine` + 15 `adl_reach_lost`)
    6. **NEW:** `clang::tok::TokenKind`
