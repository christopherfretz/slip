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
