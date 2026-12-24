# Stand-in evidence: `clang -> llvm` on `BasicTests` (Tool C, jr=1..4)

Configuration: x86_64, C++17, clang level 19, libstdc++ 14, closed world, Release, 104 clang units (`43 clang/lib/Basic`, `28 clang/lib/Basic/Targets`, `23 clang/lib/Lex`, `1 clang/lib/Support`, `9 clang/unittests/Basic`), 318 owned files (`283` under `src/clang/`, `35` generated under `build/tools/clang/`).
Tool: `f68faad24d40` (`ca66409262a2` + PR #466 `bf5772a6d6e4`, Kiln `a6a2e9248ab0`).

## Judge round progression (jr=1..4)
- `jr=1` (`mr=2`): `pins=0`, `readers_refused=97/104`, `refs=13,206` (`edited=1741`, `unattributed=10797`, `unedited=612`, `unit=56`), `TokenKinds.def` post=`63652d3fd743` (`57` spans)
- `jr=2` (`mr=2`): `pins=0`, `readers_refused=86/104`, `refs=13,300` (`edited=1741`, `unattributed=11013`, `unedited=482`, `unit=64`), `TokenKinds.def` post=`63652d3fd743` (`57` spans) -> added 4 unit pins, replanned to `mr=3`
- `jr=3` (`mr=3`): `pins=4`, `readers_refused=95/104`, `refs=11,215` (`edited=1741`, `unattributed=8863`, `unedited=611`, `unit=0`), `TokenKinds.def` post=`63652d3fd743` (`57` spans)
- `jr=4` (`mr=3`): `pins=4`, `readers_refused=85/104`, `refs=11,302` (`edited=1741`, `unattributed=9079`, `unedited=482`, `unit=0`), `TokenKinds.def` post=`63652d3fd743` (`57` spans)

## 1. `TokenKinds.def` (`1,596` `edited/diagnostic`: `expected identifier`)
- `tokenkinds_h.diff`: `enum TokenKind : unsigned short` stayed in `::clang::tok` (wrapped in `}} namespace clang { namespace tok { ... }; }} namespace llvm { namespace tok {`).
- `tokenkinds_def.diff`: all 57 `PUNCTUATOR(name, spelling)` macro arguments in `src/clang/include/clang/Basic/TokenKinds.def` were rewritten to `PUNCTUATOR(::clang::tok::name, spelling)` (the 57 enumerator entities of `clang::tok::TokenKind`: `l_square`, `r_square`, `l_paren`, `r_paren`, ...). When `TokenKinds.h` `#include "clang/Basic/TokenKinds.def"` inside `enum TokenKind` (`#define TOK(X) X,`), `PUNCTUATOR(::clang::tok::l_square, "[")` expands inside the enum definition to `::clang::tok::l_square,` -> `expected identifier`.
- `first_tk_diag.json`: full first diagnostic (`reader` = `src/clang/lib/Basic/ParsedAttrInfo.cpp`, caret at `TokenKinds.def:5347`, expansion at `5336..5385`, included from `src/clang/include/clang/Basic/TokenKinds.h:25`).
- **Engine defect:** The exact same 57-span `TokenKinds.def` edit (`post=63652d3fd743`) was proposed again unchanged in `jr=2`, `jr=3`, and `jr=4` after being refuted with `blame=edited` in `jr=1` — never withdrawn.

## 2. `Changed` findings (`1,916` in `jr=3`)
- `changed_top10.txt`: top 10 places (17 readers each, all in `llvm/ADT/PointerIntPair.h` and `llvm/ADT/PointerUnion.h`).
- `changed_top3_diffs.txt` & `changed_top3_raw.json`: full `slip units --fields --diff` pre/post rows in reader `src/clang/unittests/Basic/FileEntryTest.cpp` for the top 3 places:
  1. `llvm/ADT/PointerIntPair.h:239:69` (`DenseMapInfo<PointerIntPair<...>>::isEqual`, primary template definition, `return LHS == RHS;`): `DeclRefExpr` **found set** grew from `count 2` to `count 7` (+5 newly moved `clang::operator==` overloads now in `namespace llvm`; both original `pre` candidates remain present).
  2. `llvm/ADT/PointerIntPair.h:156:68` (`PointerIntPair::operator<`, primary template definition, `return Value < RHS.Value;`): `DeclRefExpr` **found set** grew from `count 1` to `count 6` (+5 newly moved `clang::operator<` overloads now in `namespace llvm`; original `pre` candidate remains present).
  3. `llvm/ADT/PointerIntPair.h:159:21` (`PointerIntPair::operator>`, primary template definition, `return Value > RHS.Value;`): `DeclRefExpr` **found set** grew from `count 1` to `count 6` (+5 newly moved `clang::operator>` overloads now in `namespace llvm`; original `pre` candidate remains present).
- All three are uninstantiated primary template definitions in read-only `llvm/ADT/` headers; the changed thing is the **found set** (`DeclRefExpr` candidate list), not a resolved callee or type.

## 3. Unit pins, `stay-explain.3`, and full `jr=3` cause table
- Four unit pins (`vr=9223372036854775809`, `unit=true`):
  - `11add06555dfc7...` `clang::StringSizerHelper` (`finding`)
  - `493aa4291c68a1...` `clang::TargetOptions` (`diagnostic` — collides with `llvm::TargetOptions`)
  - `56371ac027f32d...` `clang::isASCII(char)` (`diagnostic` — collides with `llvm::isASCII(char)`)
  - `e6265d880a2996...` `clang::CustomizableOptional` (`finding`)
- `stay_explain_3.tsv`: all 128 rows of `stay-explain.3`.
- `stay_explain_3_s6_s7.tsv`: the 63 `S6` and `S7` rows of `stay-explain.3`.
- `jr3_cause_table.tsv`: all 7,115 distinct `(blame, reason, file, message)` rows of `jr=3`.

## 4. Other top unedited diagnostics
- **`Sanitizers.cpp` (`86`, `'SanitizerKind'`):** `sanitizers_cpp.diff`, line 23 of image:
  `#define SANITIZER(NAME, ID) constexpr ::llvm::SanitizerMask SanitizerKind::ID;`
  `SanitizerMask` was rewritten to `::llvm::SanitizerMask`, while `SanitizerKind` (in a macro body) was left unqualified; `clang::SanitizerKind` (declared in `src/clang/include/clang/Basic/Sanitizers.h`) moved to `llvm::SanitizerKind` while `Sanitizers.cpp` retains `using namespace clang;`.
- **`OpenCLOptions.h` (`82`, `'isOpenCLVersionContainedInMask'`):** `opencl_options_h.diff`, line 123 of image:
  `return isAvailableIn(LO) && isOpenCLVersionContainedInMask(LO, Core);`
  `static inline bool isOpenCLVersionContainedInMask(...)` (line 57 of `OpenCLOptions.h`) moved into `namespace llvm {`, while `class OpenCLOptions` (line 67) stayed in `} namespace clang { class OpenCLOptions { ... }; } namespace llvm {`, leaving the unqualified call in `clang::OpenCLOptions::isCoreIn` unable to find `llvm::isOpenCLVersionContainedInMask`.
- **`expected namespace name` (`43`):** `lanai_cpp.diff`, line 18 of image (`src/clang/lib/Basic/Targets/Lanai.cpp` and sibling `Targets/*.cpp`):
  `using namespace clang::targets;`
  Every declaration in `namespace clang::targets` moved to `namespace llvm::targets`, so `clang::targets` is no longer declared as a namespace.

## Addendum: S6 Pin Attribution & jr=4 Changed Classification

- `s6_pins_29.tsv`: exact cause and place for all 29 `S6` pins in `stay-explain.3`:
  - **25 of 29** were pinned BEFORE `jr=1` (at `map_round=1`, `unwritten_openings`, `stay_not_honoured (whole_opening)`) on 10 `namespace clang {` openings (`Diagnostic.h:45`, `HeaderSearch.h:42`, `TargetInfo.h:50`, `DiagnosticOptions.h:24`, `DiagnosticIDs.h:23`, `SourceLocation.h:32`, `LiteralSupport.h:26`, `SourceMgrAdapter.h:23`, `ModuleMap.h:37`, `OpenCLOptions.h:20`, `IdentifierTable.h:39`), NOT by `Changed` findings in `llvm/ADT`.
  - **4 of 29** were unit-pinned at `jr=2`:
    - `clang::TargetOptions`: `diagnostic` (`redefinition of 'TargetOptions'`, `TargetOptions.h:26` vs `llvm/Target/TargetOptions.h`)
    - `clang::isASCII(char)`: `diagnostic` (`redefinition of 'isASCII'`, `llvm/ADT/StringExtras.h` vs `clang/Basic/CharInfo.h`; also `ownership_merge`)
    - `clang::StringSizerHelper`: `finding` (`Changed`, `AllDiagnostics.h:31`, `declarations`)
    - `clang::CustomizableOptional`: `finding` (`Changed`, `CustomizableOptional.h:76`, `CXXThisExpr`)
- `stay_explain_1.tsv`: initial pre-judgment stay closure (`stay-explain.1`: 1 `S2` seed `clang::PreprocessedEntity` via `operator new`/`operator delete` -> 27 `S7` friend-chain classes + 6 `adl_reach_lost`), which populated those 10 openings before `map_round=1` `unwritten_openings` pinned the 25 co-occupant movers as `S6`.
- `jr4_changed_classification.tsv`: wire-byte classification of all 2,122 `Changed` findings (157 unique keys) in `jr=4`:
  - `found_set_grew_only`: **2,076 rows (153 keys)** — all old candidates preserved, zero other byte differences.
  - `found_set_lost_candidate`: **26 rows (2 keys)** — `Diagnostic.h:1347` and `Diagnostic.h:1359` (`DB << V` / `DB << std::move(V)` in staying `clang::DiagnosticBuilder::operator<<`; `count` 2 -> 1, lost one moved `operator<<`, tail byte-identical).
  - `enclosing_template_decls_rollup`: **20 rows (2 keys)** — `llvm/ADT/PointerIntPair.h:167` (`PointerIntPairInfo`, 19 rows, 2/7 member hashes changed) and `clang/Basic/AllDiagnostics.h:31` (`StringSizerHelper`, 1 row, 1/2 decl hashes changed); secondary rollup of body found-set growth.
  - Resolved callee or type changed: **0 rows (0 keys)**.
