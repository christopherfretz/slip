# Tool F7b Stand-In Run & Whole-Tree Proof Report (`clang` -> `llvm`, `BasicTests` 104 units, Destination FULL)

## 1. Run Configuration & Verbatim Label

- **Tool binary:** `wip/f7b-state` @ `24e71df5af55dde96f6f923da1efe2244d996e5f`, `kiln` @ `b82272cbc0c883bdeb69e37b3937969998e92814` (`slip 0.0.0 (kiln 1.4.0+b82272cbc)`).
- **Environment:** x86_64, C++17, clang compat level 19, libstdc++ 14, destination FULL (`llvm`), closed world, `--placement-assumptions --judged-control --judge-rounds 40 --max-rounds 12`, fresh store (digest scheme 9), 1-line policy `moves clang::PreprocessedEntity`.
- **Label (verbatim):** derived rows do not refuse a reader, at both gates (rejection and acceptance); readers accepted with them are listed by place; `added` / `removed` refuse unless they are a cleared directive pair; proof = whole-tree build and the tests. Blame only: a reader verify accepts by its own word is not given stays while another rejected reader remains; what may be published is unchanged. known to publish a wrong image where a derived row is a true change, and a changed view in failed lookups, known unsound.
- **Outcome:** Finished cleanly (`rc=0`, wall `17:09.58`, coordinator peak RSS `1,479,240 KB` / `1.41 GiB`), `stop_reason = gate_rejected`, `final.patch` = `0` bytes (`run_wide.reasons = ['site_unobserved']`, `unpublished.slots = 18`).
- **Image proved:** Judgment 8 (`jr=8`, `mr=3`, overlay `81d1d8fc0c02b582458463a2048b2a78432d72a6aa7e906e3afb4bbb26932a4c`), extracted via `scripts/image_patch.py`: **`260` files**, **`4,707,215` bytes**, sha256 `fea20e573c803b777fd50f33c5bc65f0f2751bed12690019ab2294679dc40394`.
  - **Accepted:** **`104 / 104`** (`66` with derived rows set aside at `9` places, `0` refused, `0` not parsed, `0` no answer).
  - **Movers:** **`768 / 772` (`99.5%`)**; **`4` stays** = `4` pins (`diagnostic: 2` [`TargetOptions`, `isASCII`], `binding: 2` [`isDigit`, `isHexDigit`]), `0` other stays.

## 2. Per-Plan & Per-Judgment Trajectory (`jr=1..8`)

| Plan (`mr`) | Declared hash | Movers of 772 | Kept | Pins by reason | Other stays |
|---:|---|---:|---:|---|---:|
| 1 | `80873b708ad2` | 772 (100.0%) | 0 | none | 0 |
| 2 | `abbacb53de84` | 770 (99.7%) | 2 | `diagnostic`: 2 | 0 |
| 3 | `c2e39f892d72` | 768 (99.5%) | 4 | `diagnostic`: 2, `binding`: 2 | 0 |

- `jr=1` (`mr=1`): `accepted 12 of 104 (2 with derived rows set aside, at 2 places), refused 0, not parsed 92, no answer 0; the engine passes 1`
- `jr=2` (`mr=1`): `accepted 61 of 104 (24 with derived rows set aside, at 8 places), refused 0, not parsed 43, no answer 0; the engine passes 5`
- `jr=3` (`mr=2`): `accepted 29 of 104 (17 with derived rows set aside, at 9 places), refused 3, not parsed 72, no answer 0; the engine passes 1`
- `jr=4` (`mr=2`): `accepted 101 of 104 (64 with derived rows set aside, at 9 places), refused 3, not parsed 0, no answer 0; the engine passes 101`
- `jr=5` (`mr=2`): `accepted 101 of 104 (64 with derived rows set aside, at 9 places), refused 3, not parsed 0, no answer 0; the engine passes 101`
- `jr=6` (`mr=2`): `accepted 101 of 104 (64 with derived rows set aside, at 9 places), refused 0, not parsed 3, no answer 0; the engine passes 5`
- `jr=7` (`mr=3`): `accepted 32 of 104 (19 with derived rows set aside, at 9 places), refused 0, not parsed 72, no answer 0; the engine passes 1`
- `jr=8` (`mr=3`): `accepted 104 of 104 (66 with derived rows set aside, at 9 places), refused 0, not parsed 0, no answer 0; the engine passes 104`

## 3. Whole-Tree Build & `BasicTests` Proof (`jr=8` Image)

- Patch applied cleanly (`patch -p0`, `260` files, `0` rejects).
- **Compile (`clang++-19`, exact CDB commands on patched copy):** **`104 / 104` compiled cleanly (`0` failures)**.
- **Link:** `libclangBasic.a`, `libclangLex.a`, and `BasicTests` linked cleanly (`0` errors).
- **`BasicTests` execution:** **`84 tests from 11 test suites ran. [PASSED] 81 tests. [SKIPPED] 3 tests. 0 failed`** (`rc=0`) — exact match to unmoved reference (`84 listed / 81 passed / 0 failed / 3 skipped`).

## 4. Machine-Code Section Comparison (`probes/wp796-compare-sections` @ `ab9a8eb5171a`, `g++-13 -O2`, `--had had.txt`)

- **Self-check (`trait/run.sh`, `g++-13 -O2`):** `rc=1`, `.text.uses(): mov $0x5,%eax | mov $0xb,%eax`, `2 pair(s), 1 differ` (PASSED).
- **`had.txt`:** `48,614` `_Z*` symbols from unmoved `build/` `.o` / `.a` files.

### Pass 1: 66 Readers Accepted with Derived Rows (`--only`)
- `66 / 66` compiled (`0` failures); **`62 equal`, `4 differ`** (`rc=1`).

### Pass 2: All 104 Closure Readers (no `--only`)
- `104 / 104` compiled (`0` failures); **`98 equal`, `6 differ`** (`rc=1`).

### Classification of All 6 Differing Pairs

#### A. Real `--had` Symbol Collisions (2 units; both in the 66 derived readers)
Both units have **0 diffs without `--had`** (`1 pair(s), 0 differ` each) — identical machine code, but moving `clang::Module` -> `llvm::Module` collided with `llvm::Module` already defined in `libLLVMCore.a` (present in `had.txt`, not included by the 104 `clangBasic`/`clangLex` headers):
1. `SRC/src/clang/lib/Basic/Module.cpp` (56 sections, 1,711 moved names):
   - `.text.@::Module::~Module()`: `the sources had this symbol already: _ZN5clang6ModuleD1Ev | _ZN4llvm6ModuleD1Ev`
2. `SRC/src/clang/lib/Lex/ModuleMap.cpp` (204 sections, 6,002 moved names):
   - 10 sections (`ModuleMap::~ModuleMap`, `createGlobalModuleFragmentForModuleUnit`, `createModuleUnitWithKind`, `createShadowedModule`, `findOrCreateModule`, `inferFrameworkModule`, `ModuleMapParser::parseModuleDecl`, `DenseMap<Module*, unsigned>::grow`, `DenseMapBase<...>::FindAndConstruct`): `the sources had this symbol already` on `_ZN5clang6ModuleD1Ev | _ZN4llvm6ModuleD1Ev`, `DenseMap<Module*, unsigned>::grow`, and `DenseMapBase<...>::FindAndConstruct`.

#### B. Text-Only Macro-Argument String Diffs (4 GoogleTest units; 0 machine-code or relocation differences)
- **In Pass 1 (66 derived readers) and Pass 2 (all 104):**
  3. `SRC/src/clang/unittests/Basic/DiagnosticTest.cpp`: `.rodata` GoogleTest string `!ErrDiag / SourceLocation()` -> `!ErrDiag / ::llvm::SourceLocation()`.
  4. `SRC/src/clang/unittests/Basic/SourceManagerTest.cpp`: `.rodata` GoogleTest strings (`SrcMgr::ContentCache`, `tok::`, `Lexer::getSpelling`, `SourceRange(Begin...)` -> `::llvm::...`). The 2 flagged `.text` lines (`call 4e4 <.LC270+0xdc> | <.LC270+0x2c>`, `jmp 75 <.LC156> | <.LC109+0x3>`) were verified via `readelf -x` and `readelf -rW` to have `bytes_equal=True` and identical relocations (pure `objdump` local `.LC` label-numbering drift).
- **In Pass 2 (all 104) only:**
  5. `SRC/src/clang/unittests/Basic/CharInfoTest.cpp`: `.rodata` GoogleTest strings (`isAlphanumeric('a')`, `isAsciiIdentifierStart`, `isWhitespace('a')`, `toLowercase('0')`, etc. -> `::llvm::...`); `0` `.text` diffs.
  6. `SRC/src/clang/unittests/Basic/DarwinSDKInfoTest.cpp`: `.rodata` GoogleTest strings (`DarwinSDKInfo::...`, `VersionTuple...` -> `::llvm::...`). The 1 flagged `.text` line (`call b2 <.LC37+0x13> | <.LC40+0x2>`) was verified via `readelf -x` and `readelf -rW` to have `bytes_equal=True` and identical relocations (pure `.LC` label drift).

## 5. Additional `jr=8` Derived-Row Counts

1. **`raw_ostream.h:426` overlap:**
   - `2` readers have decided `derived_changed` at `raw_ostream.h:426`: `SRC/src/clang/unittests/Basic/DiagnosticTest.cpp` and `SRC/src/clang/unittests/Basic/SourceManagerTest.cpp`.
   - **`1` of the 2 (`DiagnosticTest.cpp`)** also has `derived_indeterminate` at `raw_ostream.h:426`; `SourceManagerTest.cpp` has only the decided `derived_changed` row there (`0` `derived_indeterminate` rows at line 426). (`35` shards total have `derived_indeterminate` at line 426, of which `27` were listed in `accepted_readers.by_place`.)
2. **Breakdown across all 104 readers (`66` with derived rows set aside, `38` with none):**
   - **ONLY undecided rows set aside (`derived_indeterminate`, `0` `derived_changed`):** **`2` readers** — `SRC/src/clang/unittests/Basic/FileEntryTest.cpp`, `SRC/src/clang/unittests/Basic/FileManagerTest.cpp`.
   - **At least one decided `derived_changed` row at a place OTHER than `Hashing.h:366`:** **`5` readers**:
     1. `SRC/src/clang/lib/Basic/IdentifierTable.cpp`: `SRC/src/llvm/include/llvm/ADT/BitmaskEnum.h:102`, `:151`
     2. `SRC/src/clang/lib/Basic/Targets.cpp`: `/usr/include/c++/14/type_traits:2711`
     3. `SRC/src/clang/lib/Lex/PPMacroExpansion.cpp`: `/usr/include/c++/14/type_traits:2711`
     4. `SRC/src/clang/unittests/Basic/DiagnosticTest.cpp`: `SRC/src/llvm/include/llvm/Support/raw_ostream.h:426`
     5. `SRC/src/clang/unittests/Basic/SourceManagerTest.cpp`: `SRC/src/llvm/include/llvm/Support/raw_ostream.h:426`
