# Tool F7 Stand-In Run Summary (`clang` -> `llvm`, `BasicTests` 104 units, Destination FULL)

## 1. Run Configuration & Clean Stop

- **Label:** trial build, real tree; destination FULL (`llvm`); x86_64; C++17; clang compat level 19; libstdc++ 14; closed world; `--judged-control --judge-rounds 40 --max-rounds 12 --placement-assumptions`; fresh store (digest scheme 9).
- **Tool binary:** `wip/tool-f7` @ `c7809f2ed458072a8df87ca1b966c46f91b3aa44`, `kiln` @ `b82272cbc0c883bdeb69e37b3937969998e92814` (`slip 0.0.0 (kiln 1.4.0+b82272cbc)`).
- **Policy (1 line):** `moves clang::PreprocessedEntity`.
- **Closure:** 104 clang units, 318 owned files, **772** owned top-level migration units.
- **Stop:** stopped cleanly via `SIGTERM` during `jr=15` (`mr=6`, after `jr=14` completed); `killed 53 child process(es), returned 52 jobserver token(s)`; 0 orphans; job pool clean (`over=0, lost=0`).
- **Resources:** wall `31:21.85` (`21:28:04` -> `21:59:26` ET), coordinator peak RSS `1,301,896 KB` (`1.24 GiB`), published: `nothing`.

## 2. Per-Plan Table (Plans 1–7)

| Plan (`mr`) | Declared hash | Movers of 772 | Kept | Pins total | Pins by reason | Other stays (followers) | `unverifiable` / `inputs` |
|---:|---|---:|---:|---:|---|---:|---|
| 1 | `80873b708ad2` | 772 (100.0%) | 0 | 0 | none | 0 | 0 / 0 |
| 2 | `abbacb53de84` | 770 (99.7%) | 2 | 2 | `diagnostic`: 2 | 0 | 0 / 0 |
| 3 | `c2e39f892d72` | 768 (99.5%) | 4 | 4 | `binding`: 2, `diagnostic`: 2 | 0 | 0 / 0 |
| 4 | `44e13c933934` | 686 (88.9%) | 86 | 48 | `binding`: 2, `diagnostic`: 2, `file`: 44 | 38 | 0 / 0 |
| 5 | `e46681f092f0` | 685 (88.7%) | 87 | 49 | `binding`: 2, `diagnostic`: 3, `file`: 44 | 38 | 0 / 0 |
| 6 | `ef17e1dfd8c7` | 680 (88.1%) | 92 | 54 | `binding`: 2, `diagnostic`: 3, `file`: 44, `refused_name`: 5 | 38 | 0 / 0 |
| 7 | `7b994e53a4e1` | 679 (88.0%) | 93 | *(stopped during `jr=15`)* | *(stopped before `site-ladders` written)* | — | — |

- **Plan 1 (`mr=1`):** `clang::DiagnosticsEngine` is NOT on any stay list (`0` stays); `SRC/src/clang/include/clang/Basic/Diagnostic.h` line 45 (`namespace clang {`, bytes `1274..1279`) is **written** (`clang` -> `llvm`) across all 14 judgments; `TokenKinds.def` had **0** edited spans across all 14 judgments.

## 3. Per-Judgment Positive Verdict Table (`jr=1..14`, all 104 verify shards)

Positive `accepted` = `verified` (`verdict.kind=verified`) + `verified_by_outcome` (`verdict.kind=mismatch` with `causes.not_waived=[]`); `rejected` = `outcome=ok` with non-empty `causes.not_waived`; `not_parsed` = `outcome != ok`.

| `jr` | `mr` | Overlay | Accepted (`ver`+`vbo`) | Rejected | `not_parsed` | Pins | `unw_open` | `withheld` | `rem` | `TokenKinds.def` spans | `Diagnostic.h:1274` written |
|---:|---:|---|---:|---:|---:|---:|---:|---:|---:|---:|---|
| 1 | 1 | `9239d65ef0f9` | 10/104 (1+9) | 2 | 92 | 0 | 0 | 0 | 0 | 0 | yes |
| 2 | 1 | `92fb957b0a9c` | 37/104 (5+32) | 24 | 43 | 0 | 0 | 0 | 0 | 0 | yes |
| 3 | 2 | `90ab2534b988` | 12/104 (1+11) | 20 | 72 | 2 | 0 | 0 | 0 | 0 | yes |
| 4 | 2 | `6a333aa9a30d` | 37/104 (5+32) | 67 | 0 | 2 | 0 | 0 | 0 | 0 | yes |
| 5 | 2 | `2cb3d7c64864` | 37/104 (5+32) | 67 | 0 | 2 | 0 | 0 | 0 | 0 | yes |
| 6 | 2 | `a2526be6c9a6` | 37/104 (5+32) | 64 | 3 | 2 | 0 | 0 | 10 | 0 | yes |
| 7 | 3 | `544c0e046aeb` | 13/104 (1+12) | 19 | 72 | 4 | 0 | 0 | 10 | 0 | yes |
| 8 | 3 | `06159977534f` | 38/104 (5+33) | 66 | 0 | 4 | 0 | 0 | 10 | 0 | yes |
| 9 | 4 | `1b5c8e7b8f54` | 21/104 (1+20) | 3 | 80 | 48 | 0 | 0 | 10 | 0 | yes |
| 10 | 4 | `a0762a2ad69c` | 31/104 (5+26) | 4 | 69 | 48 | 0 | 0 | 10 | 0 | yes |
| 11 | 5 | `fcbb822367e1` | 21/104 (1+20) | 3 | 80 | 49 | 0 | 0 | 10 | 0 | yes |
| 12 | 5 | `756cd97f5a5b` | 31/104 (5+26) | 4 | 69 | 49 | 0 | 0 | 10 | 0 | yes |
| 13 | 6 | `f113e6992202` | 22/104 (1+21) | 3 | 79 | 54 | 0 | 0 | 10 | 0 | yes |
| 14 | 6 | `63a6deb9bd89` | 32/104 (5+27) | 4 | 68 | 54 | 0 | 0 | 10 | 0 | yes |

## 4. Key Causal Note (Judgment 8 -> Plan 4 -> Judgment 10)

- At `jr=8` (`mr=3`, `4` pins = `TargetOptions`, `isASCII`, `isDigit`, `isHexDigit`, `0` other stays), **`not_parsed = 0/104`** (all 3 of F6's non-parsing readers parsed cleanly: `IdentifierTable.cpp`, `PPMacroExpansion.cpp`, `DiagnosticTest.cpp`), with `38/104` positive accepted (`5 verified + 33 vbo`) and `66/104` rejected (`63` by `llvm/ADT/Hashing.h:366` `derived_changed`; removing `Hashing.h:366` alone clears `55/66` -> `93/104` accepted; `0/66` unwaived `added`/`removed`).
- **The 44 `file` pins added entering Plan 4 (`mr=4`, `vr=9223372036854775815`) came from those 66 rejected readers (NOT from any non-parsing reader).** Those 44 `file` pins (+ 38 planner follower stays = 86 stays total) split `clang` between `SourceLocation` / `OpenCLOptions` helpers (stayed) and their operators / callers (moved), which then broke parsing in **80 readers at `jr=9` and 69 readers at `jr=10`**.

## 5. Judgment 10 (`mr=4`) First-Diagnostic Table (69 `not_parsed` Readers)

| Readers | First diagnostic |
|---:|---|
| 33 | `invalid operands to binary expression ('::clang::SourceLocation' and '::clang::SourceLocation')` |
| 29 | `use of undeclared identifier 'isOpenCLVersionContainedInMask'` |
| 4 | `call to function 'getDarwinDefines' that is neither visible in the template definition nor found by argument-dependent lookup` |
| 1 | `use of undeclared identifier 'OCL_C_11P'` |
| 1 | `use of undeclared identifier 'SanitizerKind'` |
| 1 | `invalid operands to binary expression ('const clang::SourceLocation' and 'const clang::SourceLocation')` |

### Three Concrete `jr=10` Examples

1. `SRC/src/clang/lib/Basic/Attributes.cpp` -> `SRC/src/clang/include/clang/Basic/OpenCLOptions.h` (byte `4061`): `use of undeclared identifier 'isOpenCLVersionContainedInMask'`
2. `SRC/src/clang/lib/Basic/Builtins.cpp` -> `SRC/src/clang/include/clang/Basic/OpenCLOptions.h` (byte `4061`): `use of undeclared identifier 'isOpenCLVersionContainedInMask'`
3. `SRC/src/clang/lib/Basic/Diagnostic.cpp` -> `SRC/src/clang/include/clang/Basic/SourceManager.h` (byte `47618`): `invalid operands to binary expression ('::clang::SourceLocation' and '::clang::SourceLocation')`

## 6. F6 Store Verify-Shard Audit (Correcting Earlier No-Rejection Counts)

Earlier F6 `jr=2` (`60/104`) and `jr=7` (`101/104`) counts measured absence of a blame refutation, not positive verify-shard acceptance:
- **F6 `jr=2` (`mr=1`):** `5 verified + 32 vbo` = **`37/104` positive accepted**; `23 unverified` (`verdict.kind=mismatch`, non-empty `causes.not_waived`: `21` `r1/derived_changed`, `2` `r4/partial_match`); `44 not_parsed`.
- **F6 `jr=7` (`mr=3`):** `5 verified + 33 vbo` = **`38/104` positive accepted**; `63 unverified` (`55` `r1/derived_changed`, `5` `r1+r4/deduction`, `2` `r4/partial_match`, `1` all three; including `LangOptions.cpp`, `CodeGenOptions.cpp`, `HeaderSearch.cpp`); `3 not_parsed`.
- Positive verified totals in F6 (`37/104` at `jr=2`, `38/104` at `jr=7`) match F7 (`37/104` at `jr=2`, `38/104` at `jr=8`) identically.
