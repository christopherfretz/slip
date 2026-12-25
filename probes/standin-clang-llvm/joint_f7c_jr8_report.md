# Joint Stand-In Judged Image 8 (`wip/joint-f7c-state` @ `a95ad0a5f85d`, `kiln` `98e0a8b98a8b`)

- **Label (verbatim):** "the joint tool's judged image 8, NOT published by the tool; what the rule for could-find rows accepts, proven by hand (the proof is F7b's, on identical bytes)"
- **Run label (verbatim):** "F7 + the front end's 98e0a8b98a8b + blame commit + WP-702 part B (304478507449) + kept-name cure (unreviewed); refuses changed derived rows; accepts equal undecided rows without the code comparison, known to let wrong images through when the destination has code; `SLIP_MUT_ADL=none`"
- **Target:** `clang` -> `llvm`, `BasicTests` closure (`104` units), destination FULL, x86_64, C++17, clang level 19, libstdc++ 14, `--closed-world --placement-assumptions --judged-control --judge-rounds 40 --max-rounds 12`, policy `moves clang::PreprocessedEntity`.

## 1. Per-Judgment Progression to Image 8 (Positive Verdict Counts & Could-Find Rule Conditions)

Conditions under the rule for could-find rows: (c1) all 104 readers parse (`not_parsed = 0`), (c2) no site refuted or unobserved (`refuted = 0`, `unobserved = 0`, `blinded = 0`), (c3) every rejected reader has ONLY `(i) changed DERIVED rows` and/or `(ii) UNDECIDED rows that differ or stand on one side` among its refusing rows.

| Judgment | Plan | Movers / 772 | Accepted (pos.) | Rejected | Not parsed | `Hashing.h:366` rej | Sites (`confirmed / reader / blinded / refuted / unobserved`) | Non-owner rej (c3) |
|---|---|---:|---:|---:|---:|---:|---|---:|
| `jr=1` | `mr=1` (0 pins) | 772 | 11 | 1 | 92 | 0 | `1,012 / 19,949 / 25,171 / 0 / 0` | 0 |
| `jr=2` | `mr=1` (0 pins) | 772 | 57 | 4 | 43 | 0 | `8,102 / 19,949 / 18,081 / 0 / 0` | 0 |
| `jr=3` | `mr=2` (2 pins) | 770 | 23 | 9 | 72 | 0 | `9,126 / 20,241 / 16,713 / 5 / 0` | 3 (`r1/changed`) |
| `jr=4` | `mr=2` (2 pins) | 770 | 91 | 13 | 0 | 0 | `25,839 / 20,241 / 0 / 5 / 0` | 3 (`r1/changed`) |
| `jr=5` | `mr=2` (2 pins) | 770 | 91 | 13 | 0 | 0 | `25,839 / 20,241 / 0 / 5 / 0` | 3 (`r1/changed`) |
| `jr=6` | `mr=2` (2 pins) | 770 | 91 | 10 | 3 | 0 | `18,959 / 20,236 / 6,890 / 0 / 0` | 0 |
| `jr=7` | `mr=3` (4 pins) | 768 | 25 | 7 | 72 | 0 | `9,127 / 20,251 / 16,713 / 0 / 0` | 0 |
| **`jr=8`** | **`mr=3` (4 pins)** | **768 (99.5%)** | **93** | **11** | **0** | **0** | **`25,840 / 20,251 / 0 / 0 / 0`** | **0 (ALL 3 MET)** |

- **Pins in `mr=3` (4 pins, 0 other stays):** `clang::TargetOptions`, `clang::isASCII(char)`, `clang::isDigit(unsigned char)`, `clang::isHexDigit(unsigned char)`.
- **Overlay identity:** `4507554acb380f46638a79ccd5740cfeedd7099fc58fc5371b80444a04ccf6a6` -> extracted patch `image-jr8.patch`: **`260` files, `4,707,215` bytes, sha256 `fea20e573c803b777fd50f33c5bc65f0f2751bed12690019ab2294679dc40394`** — **byte-for-byte identical** to F7b's judged image 8 (`tool_f7b_proof_report.md`).
- **Proof (F7b's whole-tree proof on identical bytes):**
  - Whole build with database commands (`clang++-19`): `104 / 104` compiled (`0` errors), `libclangBasic.a`, `libclangLex.a`, `BasicTests` linked cleanly.
  - `BasicTests`: `84` ran / `81` passed / `3` skipped / `0` failed (`rc=0`), matching unmoved reference (`84 / 81 / 3 / 0`).
  - Section comparison (`probes/wp796-compare-sections` @ `ab9a8eb5171a`, `g++-13 -O2`, `--had` `48,614` unmoved symbols; self-check `trait/run.sh` passed with `rc=1`, `.text.uses(): mov $0x5,%eax | mov $0xb,%eax`, `2 pair(s), 1 differ`):
    - **All 104 readers:** `98` equal, `4` explained text-only `.rodata` GoogleTest strings (`0` machine-code/reloc diffs), `2` flagged by `--had` (`clang::Module` -> `llvm::Module` against `libLLVMCore.a`; `0` diffs without `--had`).

## 2. Split: Record-Accepted vs Compiled-Comparison Readers

- **One-line split:** **93 readers accepted by the records alone** (F7b Pass 2: **90 equal, 2 explained text-only, 1 flagged by `--had`** [`Module.cpp`]), **11 readers accepted by the compiled comparison** (F7b Pass 2: **8 equal, 2 explained text-only, 1 flagged by `--had`** [`ModuleMap.cpp`]).
- **`Module.cpp` / `ModuleMap.cpp` check:** **`ModuleMap.cpp` IS among the 11** rejected readers (flagged by `--had` on `clang::Module` -> `llvm::Module`); **`Module.cpp` is among the 93** record-accepted readers (also flagged by `--had` on `_ZN5clang6ModuleD1Ev | _ZN4llvm6ModuleD1Ev`). Both are the ONLY `--had` collisions across all 104 readers (`clang::Module` -> `llvm::Module`).


## 2b. Breakdown of the 93 Accepted Readers at `jr=8` (Records Alone vs `equal_rows`)

Counted directly from all 104 `verify.9223372036854775815/*.shard` dumps (`sections.verdict.kind`, `sections.causes.not_waived`, `sections.verdict.findings`):

- **Group 1 — decided by the records alone (`verdict.kind == "verified"`, `0` findings, `0` undecided rows, `0` waived rows):** **`5` of `93` readers** (and `0` readers with `verdict.kind == "mismatch"`, `causes.not_waived == []`, and `0` undecided rows):
  - `SRC/src/clang/lib/Basic/CLWarnings.cpp` (F7b Pass 2: `equal`)
  - `SRC/src/clang/lib/Basic/ExpressionTraits.cpp` (F7b Pass 2: `equal`)
  - `SRC/src/clang/lib/Basic/OperatorPrecedence.cpp` (F7b Pass 2: `equal`)
  - `SRC/src/clang/lib/Basic/TokenKinds.cpp` (F7b Pass 2: `equal`)
  - `SRC/src/clang/lib/Basic/TypeTraits.cpp` (F7b Pass 2: `equal`)
- **Group 2 — accepted via `equal_rows` (`verdict.kind == "mismatch"`, `causes.not_waived == []`, `>=1` equal undecided row):** **`88` of `93` readers**:
  - **Total equal undecided rows across Group 2:** **`46,520`** rows (all `46,520` are `derived_indeterminate`; `0` direct `indeterminate`; `causes.names` present across readers: `unaccounted substitution/unaccounted` in `88`, `unaccounted substitution/unkeyed` in `37`, `unaccounted substitution/diverged` in `2`).
  - **Three largest places (`file:line`, kind):**
    1. `/usr/include/c++/14/type_traits:198` (`derived_indeterminate`, **`4,130`** rows)
    2. `/usr/include/c++/14/tuple:2032` (`derived_indeterminate`, **`2,569`** rows)
    3. `/usr/include/c++/14/tuple:2038` (`derived_indeterminate`, **`2,423`** rows)
  - **Group 2 in F7b Pass 2 (`g++-13 -O2 --had`):** **`85` equal**, **`2` explained text-only** (`SRC/src/clang/unittests/Basic/CharInfoTest.cpp`, `SRC/src/clang/unittests/Basic/DarwinSDKInfoTest.cpp`), **`1` flagged by `--had`** (`SRC/src/clang/lib/Basic/Module.cpp`, `clang::Module` -> `llvm::Module`).
- **Full 104-reader three-way split:** **`5`** decided by records alone (all `equal`), **`88`** accepted via `equal_rows` (`85` equal, `2` explained text-only, `1` flagged by `--had`), **`11`** refused by records and accepted by compiled comparison (`8` equal, `2` explained text-only, `1` flagged by `--had`).

## 3. The 11 Rejected Readers of `jr=8` (F7b Pass-2 Class + Refusing Rows by Class & Place)

| # | Reader | F7b Pass-2 Class (`g++-13 -O2 --had`) | `causes.not_waived` (keys) | Refusing / non-equal rows by class, sidedness, and `file:line` (`count`) |
|---|---|---|---|---|
| 1 | `SRC/src/clang/lib/Basic/IdentifierTable.cpp` | **equal** | `r1/derived_changed` x2 | `derived_changed` (post-only): `SRC/src/llvm/include/llvm/ADT/BitmaskEnum.h:102` (x1), `BitmaskEnum.h:151` (x1) |
| 2 | `SRC/src/clang/lib/Basic/Targets.cpp` | **equal** | `r1/derived_changed` x1; `r4/unaccounted(deduction)` x2 | `derived_changed` (post-only): `/usr/include/c++/14/type_traits:2711` (x1); undecided `derived_indeterminate` (post-only): `SRC/src/llvm/include/llvm/Support/raw_ostream.h:426` (x8) |
| 3 | `SRC/src/clang/lib/Basic/Targets/PPC.cpp` | **equal** | `r4/unaccounted(deduction)` x1 | undecided `derived_indeterminate` (post-only): `SRC/src/llvm/include/llvm/Support/raw_ostream.h:426` (x24) |
| 4 | `SRC/src/clang/lib/Lex/ModuleMap.cpp` | **flagged by `--had`** (`clang::Module` -> `llvm::Module`: 10 sections flagging `_ZN5clang6ModuleD1Ev \| _ZN4llvm6ModuleD1Ev`, `DenseMap<Module*, unsigned>::grow`, `DenseMapBase<...>::FindAndConstruct`; 0 diffs without `--had`) | `r4/unaccounted(deduction)` x2 | undecided `derived_indeterminate` (post-only): `SRC/src/llvm/include/llvm/Support/raw_ostream.h:426` (x19) |
| 5 | `SRC/src/clang/lib/Lex/PPDirectives.cpp` | **equal** | `r4/unaccounted(deduction)` x3 | undecided `derived_indeterminate` (post-only): `SRC/src/llvm/include/llvm/Support/raw_ostream.h:426` (x27) |
| 6 | `SRC/src/clang/lib/Lex/PPMacroExpansion.cpp` | **equal** | `r1/derived_changed` x1; `r4/unaccounted(deduction)` x1 | `derived_changed` (post-only): `/usr/include/c++/14/type_traits:2711` (x1); undecided `derived_indeterminate` (post-only): `SRC/src/llvm/include/llvm/Support/raw_ostream.h:426` (x14) |
| 7 | `SRC/src/clang/lib/Lex/Preprocessor.cpp` | **equal** | `r4/unaccounted(deduction)` x2 | undecided `derived_indeterminate` (post-only): `SRC/src/llvm/include/llvm/Support/raw_ostream.h:426` (x14) |
| 8 | `SRC/src/clang/unittests/Basic/DiagnosticTest.cpp` | **explained text only** (`.rodata` GoogleTest string `!ErrDiag / SourceLocation()` -> `!ErrDiag / ::llvm::SourceLocation()`; 0 `.text`/reloc diffs) | `r1/derived_changed` x1; `r4/unaccounted(deduction)` x1; `r4/unaccounted(partial_match)` x6 | `derived_changed` (post-only): `SRC/src/llvm/include/llvm/Support/raw_ostream.h:426` (x1); undecided `derived_indeterminate`: `SRC/src/third-party/unittest/googletest/include/gtest/internal/custom/raw-ostream.h:66` (x5 post-only, x1 both-differ), `SRC/src/llvm/include/llvm/Support/raw_ostream.h:426` (x4 post-only), `SRC/src/third-party/unittest/googletest/include/gtest/gtest-printers.h:233` (x1 both-differ) |
| 9 | `SRC/src/clang/unittests/Basic/FileEntryTest.cpp` | **equal** | `r1/derived_changed` x1; `r4/unaccounted(partial_match)` x1 | `derived_changed` (both-differ): `SRC/src/third-party/unittest/googletest/include/gtest/internal/custom/raw-ostream.h:66` (x1); undecided `derived_indeterminate` (both-differ): `SRC/src/third-party/unittest/googletest/include/gtest/gtest-printers.h:325` (x1) |
| 10 | `SRC/src/clang/unittests/Basic/FileManagerTest.cpp` | **equal** | `r4/unaccounted(partial_match)` x4 | undecided `derived_indeterminate` (both-differ): `SRC/src/third-party/unittest/googletest/include/gtest/gtest-printers.h:325` (x2), `SRC/src/third-party/unittest/googletest/include/gtest/internal/custom/raw-ostream.h:66` (x2) |
| 11 | `SRC/src/clang/unittests/Basic/SourceManagerTest.cpp` | **explained text only** (`.rodata` GoogleTest strings `SrcMgr::ContentCache`, `tok::`, `Lexer::getSpelling`, `SourceRange(...)` -> `::llvm::...`; 0 machine-code/reloc diffs, pure `.LC` label drift verified via `readelf`) | `r1/derived_changed` x1; `r4/unaccounted(deduction)` x1; `r4/unaccounted(partial_match)` x1 | `derived_changed` (post-only): `SRC/src/llvm/include/llvm/Support/raw_ostream.h:426` (x1); undecided `derived_indeterminate` (both-differ): `SRC/src/third-party/unittest/googletest/include/gtest/gtest-printers.h:233` (x1), `SRC/src/third-party/unittest/googletest/include/gtest/internal/custom/raw-ostream.h:66` (x1) |

*(Note: cleared `using namespace clang;` pairs are waived by R1 and excluded above; all 11 readers have 0 `Hashing.h:366` rows and 0 direct `changed` / `added` / `removed` refusals.)*

## 4. Released Rows Summary by Place and Class (Across the 11 Readers)

| Class | Place (`file:line`) | Non-equal rows | Readers |
|---|---|---:|---:|
| `derived_indeterminate` (undecided) | `SRC/src/llvm/include/llvm/Support/raw_ostream.h:426` | 110 | 7 (`Targets.cpp`, `PPC.cpp`, `ModuleMap.cpp`, `PPDirectives.cpp`, `PPMacroExpansion.cpp`, `Preprocessor.cpp`, `DiagnosticTest.cpp`) |
| `derived_indeterminate` (undecided) | `SRC/src/third-party/unittest/googletest/include/gtest/internal/custom/raw-ostream.h:66` | 9 | 3 (`DiagnosticTest.cpp`, `FileManagerTest.cpp`, `SourceManagerTest.cpp`) |
| `derived_indeterminate` (undecided) | `SRC/src/third-party/unittest/googletest/include/gtest/gtest-printers.h:325` | 3 | 2 (`FileEntryTest.cpp`, `FileManagerTest.cpp`) |
| `derived_indeterminate` (undecided) | `SRC/src/third-party/unittest/googletest/include/gtest/gtest-printers.h:233` | 2 | 2 (`DiagnosticTest.cpp`, `SourceManagerTest.cpp`) |
| `derived_changed` | `/usr/include/c++/14/type_traits:2711` | 2 | 2 (`Targets.cpp`, `PPMacroExpansion.cpp`) |
| `derived_changed` | `SRC/src/llvm/include/llvm/Support/raw_ostream.h:426` | 2 | 2 (`DiagnosticTest.cpp`, `SourceManagerTest.cpp`) |
| `derived_changed` | `SRC/src/llvm/include/llvm/ADT/BitmaskEnum.h:102` | 1 | 1 (`IdentifierTable.cpp`) |
| `derived_changed` | `SRC/src/llvm/include/llvm/ADT/BitmaskEnum.h:151` | 1 | 1 (`IdentifierTable.cpp`) |
| `derived_changed` | `SRC/src/third-party/unittest/googletest/include/gtest/internal/custom/raw-ostream.h:66` | 1 | 1 (`FileEntryTest.cpp`) |

*(Total: 131 non-equal rows — 7 `derived_changed` + 124 `derived_indeterminate` — corresponding to 31 `causes.not_waived` keys across 11 readers.)*
