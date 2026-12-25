# Joint Stand-In Run End Report (`wip/joint-f7c-state` @ `a95ad0a5f85d`, `kiln` `98e0a8b98a8b`)

- **Label (verbatim):** "F7 + the front end's 98e0a8b98a8b + blame commit + WP-702 part B (304478507449) + kept-name cure (unreviewed); refuses changed derived rows; accepts equal undecided rows without the code comparison, known to let wrong images through when the destination has code; `SLIP_MUT_ADL=none`"
- **Target & flags:** `clang` -> `llvm`, `BasicTests` closure (`104` units), destination FULL, x86_64, C++17, clang level 19, libstdc++ 14, `--closed-world --placement-assumptions --judged-control --judge-rounds 40 --max-rounds 12`, policy `moves clang::PreprocessedEntity`, `SLIP_MUT_ADL=none`, fresh store.
- **Outcome:** `stop_reason = gate_rejected`, `rc = 0`, wall time **`34:41.01`**, peak RSS **`1,626,496 KB` (`1.55 GiB`)**.
- **`final.patch`:** **`0` bytes**, sha256 `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855` (nothing published).
- **End movers / stayers (`summary.json` `stayer_census`):** **`0` movers of `772` (`0.0%` moved)**, `861` stayers (`574` `S6:pin`, `287` `-:abandoned`, `pinned_by_class = {judge: 574}`).
- **Pins by cause across all 14 judgments (`574` total):**
  - `diagnostic`: **2** (`jr=2`: `clang::TargetOptions`, `clang::isASCII(char)`)
  - `binding`: **2** (`jr=5`: `clang::isDigit(unsigned char)`, `clang::isHexDigit(unsigned char)`)
  - `file`: **13** (`jr=8`)
  - `unverifiable`: **541** (`538` at `jr=8`, `3` at `jr=10`)
  - `inputs`: **16** (`jr=12`)
- **End `run_wide.reasons` (`jr=14`):** `["site_unobserved"]`.
- **End `unpublished.slots` (`1` slot):** `SRC/src/clang/include/clang/Basic/CustomizableOptional.h:107` (`lo=3939..3957`, text `llvm::hash_combine`, `slot: null`).
- **Kept artifacts:** `summary.json`, `store/` (all shards, plans, overlays), `rounds/`, `migrate.log`.

## 1. Per-Judgment Table (`jr=1..14`, Positive Verdict Counts)

| Judgment | Plan (`mr`) | Movers / 772 | Accepted (pos.) | Rejected | Not parsed | `Hashing.h:366` rej | Sites (`confirmed / reader / blinded / refuted / unobserved`) |
|---|---|---:|---:|---:|---:|---:|---|
| `jr=1` | `mr=1` (0 stays) | 772 | 11 | 1 | 92 | 0 | `1,012 / 19,949 / 25,171 / 0 / 0` |
| `jr=2` | `mr=1` (0 stays) | 772 | 57 | 4 | 43 | 0 | `8,102 / 19,949 / 18,081 / 0 / 0` |
| `jr=3` | `mr=2` (2 pins) | 770 | 23 | 9 | 72 | 0 | `9,126 / 20,241 / 16,713 / 5 / 0` |
| `jr=4` | `mr=2` (2 pins) | 770 | 91 | 13 | 0 | 0 | `25,839 / 20,241 / 0 / 5 / 0` |
| `jr=5` | `mr=2` (2 pins) | 770 | 91 | 13 | 0 | 0 | `25,839 / 20,241 / 0 / 5 / 0` |
| `jr=6` | `mr=2` (2 pins) | 770 | 91 | 10 | 3 | 0 | `18,959 / 20,236 / 6,890 / 0 / 0` |
| `jr=7` | `mr=3` (4 pins) | 768 | 25 | 7 | 72 | 0 | `9,127 / 20,251 / 16,713 / 0 / 0` |
| **`jr=8`** | **`mr=3` (4 pins)** | **768** | **93** | **11** | **0** | **0** | **`25,840 / 20,251 / 0 / 0 / 0`** |
| `jr=9` | `mr=4` (624 stays) | 148 | 88 | 1 | 15 | 0 | `19,904 / 22,160 / 3,928 / 0 / 0` |
| `jr=10` | `mr=4` (624 stays) | 148 | 101 | 2 | 1 | 0 | `21,633 / 22,160 / 2,199 / 0 / 0` |
| `jr=11` | `mr=5` (627 stays) | 145 | 89 | 1 | 14 | 0 | `20,093 / 22,094 / 3,803 / 0 / 0` |
| `jr=12` | `mr=5` (627 stays) | 145 | 102 | 1 | 1 | 0 | `21,697 / 22,094 / 2,199 / 0 / 0` |
| `jr=13` | `mr=6` (0 movers) | 0 | 91 | 0 | 13 | 0 | `23,087 / 20,282 / 2,592 / 0 / 0` |
| `jr=14` | `mr=6` (0 movers) | 0 | 104 | 0 | 0 | 0 | `25,678 / 20,282 / 0 / 0 / 1` |

*(At `jr=14`, 0 readers are rejected, 0 did not parse, 104 of 104 accepted. At `jr=10`, the 2 rejected readers were `DiagnosticTest.cpp` [`r4/deduction x1, r4/partial_match x6`] and `Targets/RISCV.cpp` [`r4/base_clause x2`]; at `jr=12`, only `DiagnosticTest.cpp` remained rejected.)*

## 2. The 18 Kept-Name Places & Every Place Left `Unobserved` / `blinded` at `jr=14`

- **The 18 F7/F7b `jr=8` kept-name places:**
  - At `jr=8`: **18 of 18 `Confirmed`** (`0` `blinded`, `0` `Unobserved`).
  - At `jr=14` (last judgment): **18 of 18 `Confirmed`** (`0` `blinded`, `0` `Unobserved`).
- **Every place left `Unobserved` or `blinded` at `jr=14` (last judgment):**
  - `blinded`: **0**.
  - `Unobserved`: **1** — **`SRC/src/clang/include/clang/Basic/CustomizableOptional.h:107`** (`lo=3939..3957`, written text `llvm::hash_combine`, `classes=['proposed']`, `rung=0`, `unpublished.slots[0]`), confirming the predicted gap once movers are held back.

## 3. `Hashing.h:366` and `rows_between.py --any-plan` (F7 vs Joint-F7c)

- **`Hashing.h:366` not-waived rows in joint-f7c:** **0 of 104 readers** across all 14 judgments (down from **63 of 104** in F7 `jr=8`).
- **`python3 scripts/rows_between.py --any-plan <F7> <joint-f7c>`:**
  - Exit code `0`, **`832` reader judgments compared** (`8` matched overlay rounds `jr=1..8` x `104` readers).
  - **`no evidence` skipped lines:** **`13`** (`jr=9..14` in `joint-f7c` and `jr=9..15` in F7 have different plans/overlays).
  - **At `jr=8` (`verify.9223372036854775815`):** **`{'only that place': 63, 'equal': 40, 'OTHER ROWS DIFFER': 1}`**.
    - All **63 of 63** `Hashing.h:366` readers dropped cleanly (`2 -> 0` or `1 -> 0`, `only that place`).
    - **40** readers are identical (`equal`).
    - **1 `OTHER ROWS DIFFER` (in all 8 matched judgments `jr=1..8`):** `FileEntryTest.cpp` (`Hashing.h:366 0 -> 0`): gained 1 decided row `raw-ostream.h:66 derived_changed<> 0 -> 1 bindings in the match of llvm_gtest::StreamSwitch<type-parameter-0-0, decltype((void)(std:...`.

### `rows_between.py` Summary + `jr=8` Per-Reader Output

```text
verify.9223372036854775808 {'OTHER ROWS DIFFER': 1, 'equal': 102, 'only that place': 1}
verify.9223372036854775809 {'OTHER ROWS DIFFER': 1, 'equal': 82, 'only that place': 21}
verify.9223372036854775810 {'OTHER ROWS DIFFER': 1, 'only that place': 18, 'equal': 85}
verify.9223372036854775811 {'OTHER ROWS DIFFER': 1, 'only that place': 63, 'equal': 40}
verify.9223372036854775812 {'OTHER ROWS DIFFER': 1, 'only that place': 63, 'equal': 40}
verify.9223372036854775813 {'OTHER ROWS DIFFER': 1, 'only that place': 61, 'equal': 42}
verify.9223372036854775814 {'OTHER ROWS DIFFER': 1, 'only that place': 18, 'equal': 85}
verify.9223372036854775815 FileEntryTest.cpp ['ok', 'ok'] Hashing.h:366 0 -> 0, OTHER ROWS DIFFER; 1 decided rows left
    raw-ostream.h:66 derived_changed<> 0 -> 1 bindings in the match of llvm_gtest::StreamSwitch<type-parameter-0-0, decltype((void)(std:
verify.9223372036854775815 OpenCLOptions.cpp ['ok', 'ok'] Hashing.h:366 2 -> 0, only that place; 0 decided rows left
verify.9223372036854775815 CodeGenOptions.cpp ['ok', 'ok'] Hashing.h:366 2 -> 0, only that place; 0 decided rows left
verify.9223372036854775815 Lanai.cpp ['ok', 'ok'] Hashing.h:366 2 -> 0, only that place; 2 decided rows left
verify.9223372036854775815 ARC.cpp ['ok', 'ok'] Hashing.h:366 2 -> 0, only that place; 2 decided rows left
verify.9223372036854775815 HeaderSearch.cpp ['ok', 'ok'] Hashing.h:366 2 -> 0, only that place; 0 decided rows left
verify.9223372036854775815 DependencyDirectivesScanner.cpp ['ok', 'ok'] Hashing.h:366 2 -> 0, only that place; 0 decided rows left
verify.9223372036854775815 Mips.cpp ['ok', 'ok'] Hashing.h:366 2 -> 0, only that place; 2 decided rows left
verify.9223372036854775815 BPF.cpp ['ok', 'ok'] Hashing.h:366 2 -> 0, only that place; 2 decided rows left
verify.9223372036854775815 MacroInfo.cpp ['ok', 'ok'] Hashing.h:366 2 -> 0, only that place; 0 decided rows left
verify.9223372036854775815 PPMacroExpansion.cpp ['ok', 'ok'] Hashing.h:366 2 -> 0, only that place; 3 decided rows left
verify.9223372036854775815 PPC.cpp ['ok', 'ok'] Hashing.h:366 2 -> 0, only that place; 2 decided rows left
verify.9223372036854775815 NoSanitizeList.cpp ['ok', 'ok'] Hashing.h:366 1 -> 0, only that place; 0 decided rows left
verify.9223372036854775815 MSP430.cpp ['ok', 'ok'] Hashing.h:366 2 -> 0, only that place; 2 decided rows left
verify.9223372036854775815 Targets.cpp ['ok', 'ok'] Hashing.h:366 2 -> 0, only that place; 3 decided rows left
verify.9223372036854775815 TargetInfo.cpp ['ok', 'ok'] Hashing.h:366 2 -> 0, only that place; 2 decided rows left
verify.9223372036854775815 LiteralSupport.cpp ['ok', 'ok'] Hashing.h:366 2 -> 0, only that place; 2 decided rows left
verify.9223372036854775815 PPDirectives.cpp ['ok', 'ok'] Hashing.h:366 2 -> 0, only that place; 2 decided rows left
verify.9223372036854775815 OSTargets.cpp ['ok', 'ok'] Hashing.h:366 2 -> 0, only that place; 2 decided rows left
verify.9223372036854775815 AVR.cpp ['ok', 'ok'] Hashing.h:366 2 -> 0, only that place; 2 decided rows left
verify.9223372036854775815 ProfileList.cpp ['ok', 'ok'] Hashing.h:366 2 -> 0, only that place; 0 decided rows left
verify.9223372036854775815 X86.cpp ['ok', 'ok'] Hashing.h:366 2 -> 0, only that place; 2 decided rows left
verify.9223372036854775815 NVPTX.cpp ['ok', 'ok'] Hashing.h:366 2 -> 0, only that place; 2 decided rows left
verify.9223372036854775815 OpenMPKinds.cpp ['ok', 'ok'] Hashing.h:366 2 -> 0, only that place; 0 decided rows left
verify.9223372036854775815 Module.cpp ['ok', 'ok'] Hashing.h:366 2 -> 0, only that place; 2 decided rows left
verify.9223372036854775815 Builtins.cpp ['ok', 'ok'] Hashing.h:366 2 -> 0, only that place; 2 decided rows left
verify.9223372036854775815 LangOptions.cpp ['ok', 'ok'] Hashing.h:366 2 -> 0, only that place; 0 decided rows left
verify.9223372036854775815 LoongArch.cpp ['ok', 'ok'] Hashing.h:366 2 -> 0, only that place; 2 decided rows left
verify.9223372036854775815 AMDGPU.cpp ['ok', 'ok'] Hashing.h:366 2 -> 0, only that place; 2 decided rows left
verify.9223372036854775815 Le64.cpp ['ok', 'ok'] Hashing.h:366 2 -> 0, only that place; 2 decided rows left
verify.9223372036854775815 RISCV.cpp ['ok', 'ok'] Hashing.h:366 2 -> 0, only that place; 2 decided rows left
verify.9223372036854775815 Pragma.cpp ['ok', 'ok'] Hashing.h:366 2 -> 0, only that place; 2 decided rows left
verify.9223372036854775815 M68k.cpp ['ok', 'ok'] Hashing.h:366 2 -> 0, only that place; 0 decided rows left
verify.9223372036854775815 SarifTest.cpp ['ok', 'ok'] Hashing.h:366 2 -> 0, only that place; 0 decided rows left
verify.9223372036854775815 TokenConcatenation.cpp ['ok', 'ok'] Hashing.h:366 2 -> 0, only that place; 2 decided rows left
verify.9223372036854775815 SanitizersTest.cpp ['ok', 'ok'] Hashing.h:366 1 -> 0, only that place; 0 decided rows left
verify.9223372036854775815 PPCaching.cpp ['ok', 'ok'] Hashing.h:366 2 -> 0, only that place; 0 decided rows left
verify.9223372036854775815 PNaCl.cpp ['ok', 'ok'] Hashing.h:366 2 -> 0, only that place; 2 decided rows left
verify.9223372036854775815 TCE.cpp ['ok', 'ok'] Hashing.h:366 2 -> 0, only that place; 2 decided rows left
verify.9223372036854775815 Hexagon.cpp ['ok', 'ok'] Hashing.h:366 2 -> 0, only that place; 2 decided rows left
verify.9223372036854775815 SystemZ.cpp ['ok', 'ok'] Hashing.h:366 2 -> 0, only that place; 2 decided rows left
verify.9223372036854775815 PPLexerChange.cpp ['ok', 'ok'] Hashing.h:366 2 -> 0, only that place; 0 decided rows left
verify.9223372036854775815 Sparc.cpp ['ok', 'ok'] Hashing.h:366 2 -> 0, only that place; 2 decided rows left
verify.9223372036854775815 PreprocessorLexer.cpp ['ok', 'ok'] Hashing.h:366 2 -> 0, only that place; 0 decided rows left
verify.9223372036854775815 DirectX.cpp ['ok', 'ok'] Hashing.h:366 2 -> 0, only that place; 2 decided rows left
verify.9223372036854775815 ARM.cpp ['ok', 'ok'] Hashing.h:366 2 -> 0, only that place; 2 decided rows left
verify.9223372036854775815 ModuleMap.cpp ['ok', 'ok'] Hashing.h:366 2 -> 0, only that place; 2 decided rows left
verify.9223372036854775815 XCore.cpp ['ok', 'ok'] Hashing.h:366 2 -> 0, only that place; 2 decided rows left
verify.9223372036854775815 TokenLexer.cpp ['ok', 'ok'] Hashing.h:366 2 -> 0, only that place; 0 decided rows left
verify.9223372036854775815 Lexer.cpp ['ok', 'ok'] Hashing.h:366 2 -> 0, only that place; 2 decided rows left
verify.9223372036854775815 Sanitizers.cpp ['ok', 'ok'] Hashing.h:366 1 -> 0, only that place; 0 decided rows left
verify.9223372036854775815 CSKY.cpp ['ok', 'ok'] Hashing.h:366 2 -> 0, only that place; 2 decided rows left
verify.9223372036854775815 PPExpressions.cpp ['ok', 'ok'] Hashing.h:366 2 -> 0, only that place; 2 decided rows left
verify.9223372036854775815 Attributes.cpp ['ok', 'ok'] Hashing.h:366 2 -> 0, only that place; 2 decided rows left
verify.9223372036854775815 WebAssembly.cpp ['ok', 'ok'] Hashing.h:366 2 -> 0, only that place; 2 decided rows left
verify.9223372036854775815 Preprocessor.cpp ['ok', 'ok'] Hashing.h:366 2 -> 0, only that place; 2 decided rows left
verify.9223372036854775815 MacroArgs.cpp ['ok', 'ok'] Hashing.h:366 2 -> 0, only that place; 0 decided rows left
verify.9223372036854775815 VE.cpp ['ok', 'ok'] Hashing.h:366 2 -> 0, only that place; 2 decided rows left
verify.9223372036854775815 InitHeaderSearch.cpp ['ok', 'ok'] Hashing.h:366 2 -> 0, only that place; 0 decided rows left
verify.9223372036854775815 SPIR.cpp ['ok', 'ok'] Hashing.h:366 2 -> 0, only that place; 2 decided rows left
verify.9223372036854775815 IdentifierTable.cpp ['ok', 'ok'] Hashing.h:366 2 -> 0, only that place; 4 decided rows left
verify.9223372036854775815 AArch64.cpp ['ok', 'ok'] Hashing.h:366 2 -> 0, only that place; 2 decided rows left
verify.9223372036854775815 SanitizerSpecialCaseList.cpp ['ok', 'ok'] Hashing.h:366 1 -> 0, only that place; 0 decided rows left
verify.9223372036854775815 SourceManagerTest.cpp ['ok', 'ok'] Hashing.h:366 2 -> 0, only that place; 3 decided rows left
verify.9223372036854775815 {'OTHER ROWS DIFFER': 1, 'only that place': 63, 'equal': 40}
verify.9223372036854775816 in one run only, or for another plan: SKIPPED, no evidence
verify.9223372036854775816 in one run only, or for another plan: SKIPPED, no evidence
verify.9223372036854775817 in one run only, or for another plan: SKIPPED, no evidence
verify.9223372036854775817 in one run only, or for another plan: SKIPPED, no evidence
verify.9223372036854775818 in one run only, or for another plan: SKIPPED, no evidence
verify.9223372036854775818 in one run only, or for another plan: SKIPPED, no evidence
verify.9223372036854775819 in one run only, or for another plan: SKIPPED, no evidence
verify.9223372036854775819 in one run only, or for another plan: SKIPPED, no evidence
verify.9223372036854775820 in one run only, or for another plan: SKIPPED, no evidence
verify.9223372036854775820 in one run only, or for another plan: SKIPPED, no evidence
verify.9223372036854775821 in one run only, or for another plan: SKIPPED, no evidence
verify.9223372036854775821 in one run only, or for another plan: SKIPPED, no evidence
verify.9223372036854775822 in one run only, or for another plan: SKIPPED, no evidence
judgments compared: 832
```
