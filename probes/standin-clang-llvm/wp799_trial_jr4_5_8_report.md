# Trial Run (`wip/799-trial` @ `7a2cca40419d`, `kiln` `98e0a8b98a8b`) — Judgments 4, 5, and 8

- **Label (verbatim):** "joint tool a95ad0a5f8 + WP-798's rule + WP-794 + WP-799's rule (unreviewed trial); undecided and changed derived rows are accepted only when the second judge finds the reader's compiled code equal, a text explained by the rename is accepted and listed; `SLIP_MUT_ADL=none`; first run without `SLIP_TRIAL_PATTERNS`: a reader with an unconfirmed site in a file that is NOT owned is asked, different code refuses it, equal code is still held by name. Its gate on small programs is not complete (the wrong-twin fixtures were still running when the run started). known: one hand program where its text rule lets a changed value through (code that acts on stringized text)."
- **Run status:** stopped cleanly at `jr=16` (`mr=8`) after `jr=8` did not publish (wall `42:37.37`, peak RSS `2,622,400 KB` / `2.50 GiB`).

## 1. Plan Line of Judgment 8 (`mr=3`)

- **Movers / stays:** **`768` of `772` movers (`99.5%`)**, **`4` stays (`0` non-pin stays)**.
- **Pins by name (`4`):**
  - `clang::TargetOptions` (`S6:pin`, key `493aa4291c68a1c42de1564cba5c2ab2fd3c2647c691f09351c8ab01e83cd95c`)
  - `clang::isASCII(char)` (`S6:pin`, key `56371ac027f32d3c06f1b157361fd6f1c383ff1ddafea415e68417dcd0511eb6`)
  - `clang::isDigit(unsigned char)` (`S6:pin`, key `9b7ec43e139ca5087462ef67924e02ceecb37ae67b82dccdaac0b16e7fff76f6`)
  - `clang::isHexDigit(unsigned char)` (`S6:pin`, key `d2b3fe7391be7276d2fe34895f8d606bc437c12dc45b7d914e1509d382ccf54c`)

## 2. Candidate Image Byte-Identity Check at Judgment 8

- Overlay `d01111940c43a8cafba1a8124ecb937c9d5d12917938cdb2608397eead262e6e` extracted from the store:
  - **`260` files, `4,707,215` bytes, sha256 `fea20e573c803b777fd50f33c5bc65f0f2751bed12690019ab2294679dc40394`** — **byte-for-byte identical** to F7b's proven `jr=8` image (`tool_f7b_proof_report.md`).

## 3. The Four Text-Change Readers at Judgment 8

| Reader | Verify (`jr=8`) | Trial bucket (`jr=8`) | Second-judge outcome & exact line |
|---|---|---|---|
| `SRC/src/clang/unittests/Basic/DiagnosticTest.cpp` | refused (`r1/derived_changed x1, r4/deduction x1, r4/partial_match x6`) | refused (`2`) | **held** (`definite: true`, `rows_held: 698`): `what is emitted is the same only on trust: the text "diag::err_cannot_open_file" became "::llvm::diag::err_cannot_open_file"` |
| `SRC/src/clang/unittests/Basic/SourceManagerTest.cpp` | refused (`r1/derived_changed x1, r4/deduction x1, r4/partial_match x1`) | refused (`2`) | **held** (`definite: true`, `rows_held: 1855`): `what is emitted is the same only on trust: the text "StringRef(SrcMgr::ContentCache::getInvalidBOM( \"\\xFE\\xFF#include <iostream>\"))" became "::llvm::StringRef(::llvm::SrcMgr::ContentCache::getInvalidBOM( \"\\xFE\\xFF#include <iostream>\"))"` |
| `SRC/src/clang/unittests/Basic/CharInfoTest.cpp` | accepted via `equal_rows` (`nw=[]`, `361` findings) | `records_with_undecided` (`88`) | **accepted** (asked in `104/104`, neither `held` nor `not_asked`; under the ordinary second-judge path an explained text passes without triggering `Covered::of`; no per-reader text line is emitted to `trial-rows.txt` or `migrate.log` because the run did not reach `summary.json`) |
| `SRC/src/clang/unittests/Basic/DarwinSDKInfoTest.cpp` | accepted via `equal_rows` (`nw=[]`, `797` findings) | `records_with_undecided` (`88`) | **accepted** (asked in `104/104`, neither `held` nor `not_asked`; same as `CharInfoTest.cpp`: ordinary second-judge path accepts explained text, not emitted to `trial-rows.txt` before `summary.json`) |

## 4. `trial:` and `round` Lines (Judgments 4, 5, and 8)

```text
trial: image 59cf5863ffe9ae244ddc998c9a9687347232f3ca89814529acd87f281dd80b7a round 9223372036854775811: 104 readers: 5 by the records alone, 8 by the comparison, 86 by the records with an undecided row, 5 refused
round 9223372036854775811: accepted 91 of 104, refused 13, not parsed 0, no answer 0; the engine passes 99
released by the comparison, round 9223372036854775811: SRC/src/clang/unittests/Basic/FileEntryTest.cpp: released (rows) x555
released by the comparison, round 9223372036854775811: SRC/src/clang/lib/Lex/PPMacroExpansion.cpp: released (rows) x1515
released by the comparison, round 9223372036854775811: SRC/src/clang/lib/Basic/Targets/PPC.cpp: released (rows) x439
released by the comparison, round 9223372036854775811: SRC/src/clang/lib/Basic/Targets.cpp: released (rows) x6984
released by the comparison, round 9223372036854775811: SRC/src/clang/unittests/Basic/FileManagerTest.cpp: released (rows) x986
released by the comparison, round 9223372036854775811: SRC/src/clang/lib/Lex/ModuleMap.cpp: released (rows) x1229
released by the comparison, round 9223372036854775811: SRC/src/clang/lib/Lex/Preprocessor.cpp: released (rows) x1548
released by the comparison, round 9223372036854775811: SRC/src/clang/lib/Basic/IdentifierTable.cpp: released (rows) x230
trial: image 603163efad513c3c03c99de1d7ba7902381e5d4b32c58bf770d7632e3b2b2880 round 9223372036854775812: 104 readers: 5 by the records alone, 8 by the comparison, 86 by the records with an undecided row, 5 refused
round 9223372036854775812: accepted 91 of 104, refused 13, not parsed 0, no answer 0; the engine passes 99
released by the comparison, round 9223372036854775812: SRC/src/clang/unittests/Basic/FileEntryTest.cpp: released (rows) x555
released by the comparison, round 9223372036854775812: SRC/src/clang/lib/Lex/PPMacroExpansion.cpp: released (rows) x1515
released by the comparison, round 9223372036854775812: SRC/src/clang/lib/Basic/Targets/PPC.cpp: released (rows) x439
released by the comparison, round 9223372036854775812: SRC/src/clang/lib/Basic/Targets.cpp: released (rows) x6984
released by the comparison, round 9223372036854775812: SRC/src/clang/unittests/Basic/FileManagerTest.cpp: released (rows) x986
released by the comparison, round 9223372036854775812: SRC/src/clang/lib/Lex/ModuleMap.cpp: released (rows) x1229
released by the comparison, round 9223372036854775812: SRC/src/clang/lib/Lex/Preprocessor.cpp: released (rows) x1548
released by the comparison, round 9223372036854775812: SRC/src/clang/lib/Basic/IdentifierTable.cpp: released (rows) x230
trial: image d01111940c43a8cafba1a8124ecb937c9d5d12917938cdb2608397eead262e6e round 9223372036854775815: 104 readers: 5 by the records alone, 9 by the comparison, 88 by the records with an undecided row, 2 refused
round 9223372036854775815: accepted 93 of 104, refused 11, not parsed 0, no answer 0; the engine passes 102
released by the comparison, round 9223372036854775815: SRC/src/clang/unittests/Basic/FileEntryTest.cpp: released (rows) x555
released by the comparison, round 9223372036854775815: SRC/src/clang/lib/Lex/PPMacroExpansion.cpp: released (rows) x1515
released by the comparison, round 9223372036854775815: SRC/src/clang/lib/Basic/Targets/PPC.cpp: released (rows) x439
released by the comparison, round 9223372036854775815: SRC/src/clang/lib/Basic/Targets.cpp: released (rows) x6984
released by the comparison, round 9223372036854775815: SRC/src/clang/lib/Lex/PPDirectives.cpp: released (rows) x1593
released by the comparison, round 9223372036854775815: SRC/src/clang/unittests/Basic/FileManagerTest.cpp: released (rows) x986
released by the comparison, round 9223372036854775815: SRC/src/clang/lib/Lex/ModuleMap.cpp: released (rows) x1229
released by the comparison, round 9223372036854775815: SRC/src/clang/lib/Lex/Preprocessor.cpp: released (rows) x1548
released by the comparison, round 9223372036854775815: SRC/src/clang/lib/Basic/IdentifierTable.cpp: released (rows) x230
```

## 5. Second Judge `asked / answers / ms`, Every `held` Line, and Every `not_asked` Line (Judgments 4, 5, and 8)

### Judgment 4

```json
{"image": "59cf5863ffe9ae244ddc998c9a9687347232f3ca89814529acd87f281dd80b7a", "round": 9223372036854775811, "asked": 101, "answers": 101, "ms": 23339}
{"image": "59cf5863ffe9ae244ddc998c9a9687347232f3ca89814529acd87f281dd80b7a", "round": 9223372036854775811, "reader": "SRC/src/clang/lib/Lex/LiteralSupport.cpp", "not_asked": "{\"mismatch\", \"pattern_residue\", \"site_refuted\", \"spelling\"}"}
{"image": "59cf5863ffe9ae244ddc998c9a9687347232f3ca89814529acd87f281dd80b7a", "round": 9223372036854775811, "reader": "SRC/src/clang/lib/Lex/PPDirectives.cpp", "not_asked": "{\"mismatch\", \"pattern_residue\", \"spelling\"}"}
{"image": "59cf5863ffe9ae244ddc998c9a9687347232f3ca89814529acd87f281dd80b7a", "round": 9223372036854775811, "reader": "SRC/src/clang/lib/Basic/Diagnostic.cpp", "not_asked": "{\"mismatch\", \"pattern_residue\", \"site_refuted\", \"spelling\"}"}
{"image": "59cf5863ffe9ae244ddc998c9a9687347232f3ca89814529acd87f281dd80b7a", "round": 9223372036854775811, "reader": "SRC/src/clang/unittests/Basic/SourceManagerTest.cpp", "held": "what is emitted is the same only on trust: the text \"StringRef(SrcMgr::ContentCache::getInvalidBOM( \\\"\\\\xFE\\\\xFF#include <iostream>\\\"))\" became \"::llvm::StringRef(::llvm::SrcMgr::ContentCache::getInvalidBOM( \\\"\\\\xFE\\\\xFF#include <iostream>\\\"))\"", "definite": true, "rows_held": 1855}
{"image": "59cf5863ffe9ae244ddc998c9a9687347232f3ca89814529acd87f281dd80b7a", "round": 9223372036854775811, "reader": "SRC/src/clang/unittests/Basic/DiagnosticTest.cpp", "held": "what is emitted is the same only on trust: the text \"diag::err_cannot_open_file\" became \"::llvm::diag::err_cannot_open_file\"", "definite": true, "rows_held": 698}
{"image": "59cf5863ffe9ae244ddc998c9a9687347232f3ca89814529acd87f281dd80b7a", "round": 9223372036854775811, "split": "trial", "readers": 104, "records_alone": 5, "comparison": 8, "records_with_undecided": 86, "refused": 5}
```

### Judgment 5

```json
{"image": "603163efad513c3c03c99de1d7ba7902381e5d4b32c58bf770d7632e3b2b2880", "round": 9223372036854775812, "asked": 101, "answers": 101, "ms": 4078}
{"image": "603163efad513c3c03c99de1d7ba7902381e5d4b32c58bf770d7632e3b2b2880", "round": 9223372036854775812, "reader": "SRC/src/clang/lib/Lex/LiteralSupport.cpp", "not_asked": "{\"mismatch\", \"pattern_residue\", \"site_refuted\", \"spelling\"}"}
{"image": "603163efad513c3c03c99de1d7ba7902381e5d4b32c58bf770d7632e3b2b2880", "round": 9223372036854775812, "reader": "SRC/src/clang/lib/Lex/PPDirectives.cpp", "not_asked": "{\"mismatch\", \"pattern_residue\", \"spelling\"}"}
{"image": "603163efad513c3c03c99de1d7ba7902381e5d4b32c58bf770d7632e3b2b2880", "round": 9223372036854775812, "reader": "SRC/src/clang/lib/Basic/Diagnostic.cpp", "not_asked": "{\"mismatch\", \"pattern_residue\", \"site_refuted\", \"spelling\"}"}
{"image": "603163efad513c3c03c99de1d7ba7902381e5d4b32c58bf770d7632e3b2b2880", "round": 9223372036854775812, "reader": "SRC/src/clang/unittests/Basic/SourceManagerTest.cpp", "held": "what is emitted is the same only on trust: the text \"StringRef(SrcMgr::ContentCache::getInvalidBOM( \\\"\\\\xFE\\\\xFF#include <iostream>\\\"))\" became \"::llvm::StringRef(::llvm::SrcMgr::ContentCache::getInvalidBOM( \\\"\\\\xFE\\\\xFF#include <iostream>\\\"))\"", "definite": true, "rows_held": 1855}
{"image": "603163efad513c3c03c99de1d7ba7902381e5d4b32c58bf770d7632e3b2b2880", "round": 9223372036854775812, "reader": "SRC/src/clang/unittests/Basic/DiagnosticTest.cpp", "held": "what is emitted is the same only on trust: the text \"diag::err_cannot_open_file\" became \"::llvm::diag::err_cannot_open_file\"", "definite": true, "rows_held": 698}
{"image": "603163efad513c3c03c99de1d7ba7902381e5d4b32c58bf770d7632e3b2b2880", "round": 9223372036854775812, "split": "trial", "readers": 104, "records_alone": 5, "comparison": 8, "records_with_undecided": 86, "refused": 5}
```

### Judgment 8

```json
{"image": "d01111940c43a8cafba1a8124ecb937c9d5d12917938cdb2608397eead262e6e", "round": 9223372036854775815, "asked": 104, "answers": 104, "ms": 13433}
{"image": "d01111940c43a8cafba1a8124ecb937c9d5d12917938cdb2608397eead262e6e", "round": 9223372036854775815, "reader": "SRC/src/clang/unittests/Basic/SourceManagerTest.cpp", "held": "what is emitted is the same only on trust: the text \"StringRef(SrcMgr::ContentCache::getInvalidBOM( \\\"\\\\xFE\\\\xFF#include <iostream>\\\"))\" became \"::llvm::StringRef(::llvm::SrcMgr::ContentCache::getInvalidBOM( \\\"\\\\xFE\\\\xFF#include <iostream>\\\"))\"", "definite": true, "rows_held": 1855}
{"image": "d01111940c43a8cafba1a8124ecb937c9d5d12917938cdb2608397eead262e6e", "round": 9223372036854775815, "reader": "SRC/src/clang/unittests/Basic/DiagnosticTest.cpp", "held": "what is emitted is the same only on trust: the text \"diag::err_cannot_open_file\" became \"::llvm::diag::err_cannot_open_file\"", "definite": true, "rows_held": 698}
{"image": "d01111940c43a8cafba1a8124ecb937c9d5d12917938cdb2608397eead262e6e", "round": 9223372036854775815, "split": "trial", "readers": 104, "records_alone": 5, "comparison": 9, "records_with_undecided": 88, "refused": 2}
```

## 6. `wp799-split.py` Output (Judgments 4, 5, and 8)

```text
59cf5863ffe9 {'readers': 104, 'records_alone': 5, 'comparison': 8, 'records_with_undecided': 86, 'refused': 5}
603163efad51 {'readers': 104, 'records_alone': 5, 'comparison': 8, 'records_with_undecided': 86, 'refused': 5}
d01111940c43 {'readers': 104, 'records_alone': 5, 'comparison': 9, 'records_with_undecided': 88, 'refused': 2}
image 59cf5863ffe9 round 9223372036854775811: compared 101 (23339 ms); released 8 = 0 emitted rows only + 8 also not-emitted rows; rows {'no holder': 22, 'not emitted': 13422, 'emitted': 54}; {('Removed', 'differs'): 6, ('Added', 'differs'): 6, ('DerivedIndeterminate', 'equal'): 13397, ('DerivedIndeterminate', 'differs'): 84, ('DerivedChanged', 'differs'): 5}
    verify refuses, not asked: [('LiteralSupport.cpp', '{"mismatch", "pattern_residue", "site_refuted", "spelling"}'), ('PPDirectives.cpp', '{"mismatch", "pattern_residue", "spelling"}'), ('Diagnostic.cpp', '{"mismatch", "pattern_residue", "site_refuted", "spelling"}')]
    held by the comparison 2, of them 0 that read no changed file and have undecided rows
       SourceManagerTest.cpp | what is emitted is the same only on trust: the text "StringRef(SrcMgr::ContentCache::getInvalidBOM( \"\\xFE\\xFF#include <iostream>\"))" became "::llvm::StringRef(::llvm::SrcMgr::ContentCache::getInva | definite
       DiagnosticTest.cpp | what is emitted is the same only on trust: the text "diag::err_cannot_open_file" became "::llvm::diag::err_cannot_open_file" | definite
image 603163efad51 round 9223372036854775812: compared 101 (4078 ms); released 8 = 0 emitted rows only + 8 also not-emitted rows; rows {'no holder': 22, 'not emitted': 13422, 'emitted': 54}; {('Removed', 'differs'): 6, ('Added', 'differs'): 6, ('DerivedIndeterminate', 'equal'): 13397, ('DerivedIndeterminate', 'differs'): 84, ('DerivedChanged', 'differs'): 5}
    verify refuses, not asked: [('LiteralSupport.cpp', '{"mismatch", "pattern_residue", "site_refuted", "spelling"}'), ('PPDirectives.cpp', '{"mismatch", "pattern_residue", "spelling"}'), ('Diagnostic.cpp', '{"mismatch", "pattern_residue", "site_refuted", "spelling"}')]
    held by the comparison 2, of them 0 that read no changed file and have undecided rows
       SourceManagerTest.cpp | what is emitted is the same only on trust: the text "StringRef(SrcMgr::ContentCache::getInvalidBOM( \"\\xFE\\xFF#include <iostream>\"))" became "::llvm::StringRef(::llvm::SrcMgr::ContentCache::getInva | definite
       DiagnosticTest.cpp | what is emitted is the same only on trust: the text "diag::err_cannot_open_file" became "::llvm::diag::err_cannot_open_file" | definite
image d01111940c43 round 9223372036854775815: compared 104 (13433 ms); released 9 = 0 emitted rows only + 9 also not-emitted rows; rows {'no holder': 26, 'not emitted': 15013, 'emitted': 54}; {('Removed', 'differs'): 7, ('Added', 'differs'): 7, ('DerivedIndeterminate', 'equal'): 14963, ('DerivedIndeterminate', 'differs'): 111, ('DerivedChanged', 'differs'): 5}
    held by the comparison 2, of them 0 that read no changed file and have undecided rows
       SourceManagerTest.cpp | what is emitted is the same only on trust: the text "StringRef(SrcMgr::ContentCache::getInvalidBOM( \"\\xFE\\xFF#include <iostream>\"))" became "::llvm::StringRef(::llvm::SrcMgr::ContentCache::getInva | definite
       DiagnosticTest.cpp | what is emitted is the same only on trust: the text "diag::err_cannot_open_file" became "::llvm::diag::err_cannot_open_file" | definite
```
