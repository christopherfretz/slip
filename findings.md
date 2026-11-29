I could not write `/Volumes/AgentWork/slip-helper/.build/review-180/c/findings.md` because the harness refuses report files from subagents. As the brief says, the full findings follow.

# WP-180 fix round 2: targeted re-check (review C)

Head `5abddbe7` (FR2 `11da40f9`, sweep `bff32245`, with main `7bf430e5` merged). Worktree `slip/.worktrees/rev-180c`.

**Verdict: do not merge yet.**
- **Closed:** every re-check-1 item, for the shapes re-check 1 named. Every re-check-1 probe now gives the right answer.
- **Two wrong answers next to the new rule.** Each gives a determinate `made` for a type the dependency was compiled against:
  - **WA-C1:** a read-only definition passes on the owned macro's influence. End to end, the run says `Verified`.
  - **WA-C2:** only the latest `#undef` is consulted, and the spec states the same rule.
- **One must-fix:** `from_record` is quadratic in `#undef` events per macro (MF-C1).

**Where things are**, under `/Volumes/AgentWork/slip-helper/.build/review-180/c/`:
- `probes/rules-owned/zz_*` holds my 27 fixture dirs for `crates/slip_digest/tests/rules/owned/`.
- `probes/rules-owned-all/` holds all 57 fixture dirs, including the first review's and re-check 1's.
- `probes/zz_review180.rs` adds `zz_probes_c` (H1–H3, K1–K3), `zz_probes_c6` (U2) and `zz_cost`, with per-probe row output.
- `probes/zz_cross_tu_c.ownership_observers.patch` holds re-check 1's `zz_cross_tu` plus my `zz_cross_tu_c`.
- Mutants: `switch.py`, `mut/switch.applied.patch` and `mut/rt/*.log`. The summarisers are `summ.py` and `mut/summ.py`. Logs are in `logs/`.

The originals were deleted and the sources reverted; `git status --short` is empty. I initialised the `kiln` submodule in the worktree at `040bc36b`.

## Status of the re-check-1 items
- **WA1 (q01b, external guard in a read-only file): closed.** `<order>` is indeterminate with cause `ownership/skipped-group-reads-owned-macro`. The cross-TU external-guard shape is NotVerified in both orders.
- **WA2 (q01, dispatch header with no declarations): closed.** Indeterminate, cause reads-owned-macro.
- **WA3 (q12, foreign guard plus a non-MI tail): closed.** Indeterminate, cause reads-owned-macro.
- **MF1 (heuristic): closed.** q13, q13b and p13 are determinate `made`. The heuristic code is gone, so n3 to n6 no longer apply.
- **MF2 (header-unit import): closed for D**, which is `fixed M acme::T` ×2. A transitive read-only header unit (H2) still lists `made acme::T`. Only `UnitInfo/imports` keeps it safe, and the spec does not say so (SF-C3).
- **SF1 (n1, n7, n8): closed.** The suite now kills n1 and n7. n8 as re-check 1 wrote it is now equivalent (N-C1), and the stronger F_earlier is killed.
- **SF2 ("whose body was read"): closed.** §2.1 defines it as `skipped_by_own_macro` (`verify.md:335-342`), and the code matches.
- **N1: adopted.** q14 is named as limit (ii)/(a), and q15 is adopted as `skipped-else-own-guard-tail`.
- **§9.2 overclaim: mostly closed.** The unconditional "closed" is gone. WA-C1, WA-C2 and the observer-side `-D` case (SF-C1) are still unnamed, so `verify.md:582` ("What remains outside these checks is named as a limit below") still overclaims.

## Wrong answers

### WA-C1. A read-only definition, `#undef` or include passes on an owned macro's influence
**Where.** `crates/slip_kiln/src/inclusions.rs:492-556` (`cond_reads_info`) collects only the direct reads of the skipped conditional and its earlier branches. `crates/slip_digest/src/owned.rs:1340-1355` (`cond_reads_owned_macro`) counts only definitions whose own `#define` is in a non-read-only file. So a read-only file can derive its own macro from an owned one under a taken conditional. A later skip that reads the derived macro then sees only a read-only definition.

**Probes.** In all three, `readonly.txt` is `dep.h` plus any helper, and `a.cpp` is `#define NS legacy` / `#include "y.h"` / `#include "dep.h"`.
- `zz_r07-launder-cond-define`, where dep.h is:
  ```
  #ifdef Y_H
  #define DEP_SKIP_Y 1
  #endif
  #ifndef DEP_SKIP_Y
  #include "y.h"
  #endif
  ```
- `zz_r07b-launder-cond-include`: `#ifdef Y_H` / `#include "dep_skip.h"` / `#endif`, where `dep_skip.h` is read-only and does `#define DEP_SKIP_Y 1`, followed by the same skip.
- `zz_r07c-launder-cond-undef`: read-only `dep_cfg.h` has `#define DEP_WANT_Y 1`. dep.h has `#ifdef Y_H` / `#undef DEP_WANT_Y` / `#endif` / `#ifdef DEP_WANT_Y` / `#include "y.h"` / `#endif`.

**Actual.** All three give `made acme::CondY` with `<order>` determinate.

**End to end.** In `zz_cross_tu_c` with the r07 shape, u0 owns `own/user_types.h` and u1 includes it before `dep/dep.h`. The run gives `run: Verified` in both orders.

**Why it is wrong.** In the dependency's own TU `Y_H` is undefined, so the dependency includes `y.h` and bakes in `legacy::CondY`.

**Realistic?** Yes. Dependency config headers routinely derive their macros from user configuration macros (`#ifdef USER_NO_X` / `#define DEP_NO_X`).

**Fix (linear, no Kiln change).**
1. Walk conds, defs, undefs and incs once, in preprocessing order, with a conditional stack. Inclusions nest, so one global stack covers the include chain.
2. Mark a `#define`, `#undef` or entered inclusion as **influenced** if it was made while an open taken group on that stack read an owned or influenced definition, or read a hit `#undef`.
3. Treat an influenced definition or undef as non-read-only in `read_def_files` and `read_undefs`, and do the same for the files an influenced inclusion enters.

A fail-closed interim alternative: when a read-only-chain instance has a taken group that read an owned macro and contains a recorded define, undef or inclusion, make `<order>` indeterminate.

### WA-C2. Only the latest `#undef` is read, so owned history behind it is lost
**Where.** `inclusions.rs:516-533` keeps only the latest event before the conditional (`latest`). `owned.rs:1349-1352` checks only that event's `ended_file`. The spec has the same rule, "most recently cleared" (`verify.md:381` and `:3556`), so the spec rule itself is incomplete.

**Probes.** Read-only `dep_cfg.h` has `#define DEP_WANT_Y 1`. Read-only `dep.h` has `#ifdef DEP_WANT_Y` / `#include "y.h"` / `#endif`. The owned main file sits between them and contains:
- `zz_s01b-undef-define-undef`: `#undef DEP_WANT_Y` / `#define DEP_WANT_Y 2` / `#undef DEP_WANT_Y`
- `zz_s02b-undef-push-define-pop`: `#undef` / `push_macro` / `#define` / `pop_macro`, which pops back to undefined
- `zz_s02d-define-push-undef-pop`: `#undef` / `#define` / `push_macro` / `#undef` / `#define` / `#undef`

**Actual.** All three give determinate `made acme::CondY`.

**Why it is wrong.** In each probe, owned code ended the read-only definition. The baseline is "defined", so the dependency's TU includes `y.h`. But the latest event ends an owned definition, so `undef_hit` is false.

**Controls, all correct:**
- `zz_s01` (undef, then a re-`#define` that is read) is refused.
- `zz_s02c` (push, undef, push, pop) is refused.
- `zz_s02` (push, undef, pop restoring the read-only definition) gives `fixed M`.
- `zz_s03` (`#undef` inside a skipped group) is determinate.

**Why there is no trivial fix.** Mutant c2 ("any non-read-only undef hits") fixes all three probes. But `wp180_sweep_axis2_macro_expansion` kills it, because an owned define followed by an owned undef must stay determinate.

**Fix.**
- Walk the name's events backwards from the latest one before the conditional.
- It is a hit if some non-read-only `#undef` or `pop_macro` ended a read-only, command-line or predefined definition, and no later read-only `#define` of the name restored it.
- Restate §2.1 and §9.2 in these terms.

## Must-fix

### MF-C1. `Inclusions::from_record` is quadratic in undef events per macro, and runs on every parse
**Where.** `inclusions.rs:516-525`.
- For every undefined read of every skipped conditional in the TU, it scans all undef events of that name. That covers all files, not only read-only chains.
- Each step calls `is_before_in_tu` once or twice, and each call builds two `tu_loc_chain` Vecs.
- `crates/slip_kiln/src/parse.rs:682-685` calls it eagerly whenever `pp_record` is on, whatever the ownership.
- The doc comment at `inclusions.rs:174` ("Linear over record.incs(), record.defs(), and record.conds()") is false.

**Measurement** (`zz_cost`, debug build). "Parse" includes one `from_record`. "Again" is a second `from_record` call on its own. Main `7bf430e5` has no `from_record`, and its parse takes about 30 ms.

| Probe | n | Parse | Again |
|---|---|---|---|
| G1: n `#ifdef ZZ_Mi` groups in a read-only header | 1000 / 2000 / 4000 | 31 / 37 / 44 ms | 0.5 / 0.9 / 2.7 ms |
| G1b: n groups reading an owned macro | 1000 / 4000 | 13 / 29 ms | 0.5 / 2.4 ms |
| G2: n `#define ZZX` / `#undef ZZX` pairs, then n `#ifdef ZZX` | 1000 / 2000 / 4000 | **2.3 s / 9.6 s / 38 s** | 2.4 / 9.5 / 37.7 s |
| G3: a `.def` included n/4 times, defining the optional macro on every other include | 250 / 500 / 1000 | 68 / 247 / 853 ms | 49 / 251 / 806 ms |

- **Storage is bounded per group.** `read_def_files` and `read_undefs` are Vecs of distinct files per skipped conditional, never per token.
- **The digest side is cheap.** `init_inclusions` per-file versus every-file ownership is 1.5 vs 0.6 ms, and 52 vs 50 ms on G3.
- **Time per group is O(reads × events of that name × include depth).** G3 is the LLVM X-macro idiom: `.def` files `#undef` their macros at the end and are included many times per TU.

**Fix.**
- Number every directive in TU order once, or cache `tu_loc_chain` per directive.
- Sort each name's events once, and binary-search the latest event before each conditional.
- Correct the doc comment, and pin G2 at n=4000 under a time bound.

## Should-fix

### SF-C1. The command-line limit is named for one side only
**Where.** `collect_def_origins` maps `<built-in>` and the command line to `None` (`inclusions.rs:306`). So a macro defined on the observer's own command line is never treated as owned.

**Probes** (in `zz_probes_c`):
- **K1:** `-DOWN_H` on the observer's command line. `dep/dep.h` has `#ifndef OWN_H` / `#include "../own/own.h"` / `#endif`, and `own.h` is entered directly first.
- **K2:** `-DDEP_NO_OWN`, with `#ifndef DEP_NO_OWN` in dep.h.

Both give `made acme::T` with `<order>` determinate. A dependency built without the flag includes `own.h`.

**Spec gap.** Limit (iii)/(b) (`verify.md:399-404` and `:3575-3579`) names only "a macro that the dependency's own build defines on its command line (-DDEP_BUILD) and the observer's translation unit never defines". The mirror case is not named. The code is defensible, since counting command-line definitions as owned would refuse every `#ifdef NDEBUG` in system headers.

**Fix.** Widen the limit to "a condition that reads a macro defined, or left undefined, by any build's command line or predefines", and pin K1 and K2. K3 (an owned redefinition of a `-D` macro) is correctly refused.

### SF-C2. Two branches of the new rule are untested (mutants c6 and c7 survive)
- **c6:** the read-only-main-file branch (`owned.rs:1280`) is untested. Probe U2 (`zz_probes_c6`) kills it:
  - the main file is `dep/m.cpp` (read-only), compiled with `-include own/own.h` (guard `OWN_H`);
  - the main file contains `#ifndef OWN_H` / `#include "../own/own.h"` / `#endif`;
  - on head this is correctly indeterminate, cause reads-owned-macro.
- **c7:** that a macro defined in a rebuilt file counts (`!= Class::ReadOnly` at `owned.rs:1348`) is untested. Probe `zz_u01-rebuilt-macro-ro-skip` kills it:
  - rebuilt `gen.h` has `#define GEN_HAS_Y 1`, and dep.h has `#ifndef GEN_HAS_Y` / `#include "y.h"`;
  - under rebuilt ownership it is correctly indeterminate; under undeclared and every-file ownership it is determinate `made`.

**Fix:** adopt both probes.

### SF-C3. Header units: state the safety net and pin H2
`UnitInfo/imports` (`order.rs:27`) makes `<order>` indeterminate in every unit that imports a header unit. That is what keeps the following safe:
- **D:** `fixed M` ×2, with Collision.
- **H1:** a skipped group inside a read-only header unit reads an owned macro. Only the `UnitInfo/imports` cause shows, so I cannot tell whether rule 2 fired.
- **H2:** a read-only header unit `dep/wrap.h` includes `own.h`, which was entered first. It gives **`made acme::T`** plus `fixed M acme::T` and `decl/trapped`, and `<order>` is indeterminate only through `UnitInfo/imports`.

What is missing:
- Neither §2.1, §9.2 nor `spec/landed/verify/WP-180.md` states this.
- MF2's seed covers a direct import of an owned header (D) and an owned header unit (H2b). It does not cover an owned header reached inside a read-only header unit (H2).
- In every real-import probe, Kiln produced `Entered` rows with `IncContext::Inclusion` conditionals, so `imported_skipped_conds` was empty in H1 to H3. That path is tested only by synthetic injection (`crates/slip_digest/tests/rules.rs:3633-3720`).

**Fix.**
- State in §2.1 and §9.2 that `UnitInfo/imports` is what makes header-unit TUs safe.
- Pin H2 with its present list, marked as known-wrong behind that cause.
- Add one real-import probe that reaches `IncContext::Imported`, or state that only BMI-loaded units produce it.

### SF-C4. The fixture device now hides determinacy in 26 existing fixtures
The `#ifdef POST` / `#ifdef B` pre/post switch defines a macro in the owned main file and tests it in a group in a file on a read-only chain. That triggers rule 2, so FR2 added `indeterminate <order>` to 26 existing dirs:
- 19 in `owned/`;
- `observers/s17-through-first` and `observers/s9-u0`;
- in `views/`: a4, f6, `h-read-only-specialisation…`, and both `wp144-…-ro-first`.

Scanning their headers, I found no other conditional except one fixture's own `#ifndef OWN_H`. They keep their lists, but they no longer pin a determinate verdict. Mutants F_wa1drop, F_earlier, c4 and c5 flip all of them, which shows how much of the suite now rests on this one device.

**Fix:** have the harness supply the switch macro as a predefine (a `<built-in>` or command-line origin, which is not owned), and revert the 28 expect files.

### SF-C5. Realistic over-refusals (within the ruling; name them)
- **`zz_t01-ro-def-owned-xmacro`:** owned code defines `HANDLE(n)` and includes a read-only `.def` with `#ifndef HANDLE` / `#define HANDLE(n)` / `#endif` defaults. This is LLVM's `Instruction.def` idiom (`#ifndef HANDLE_INST`) used as a dependency, and it is indeterminate.
- **`zz_t02-owned-feature-macro`:** an owned `#define DEP_LEAN 1` before a read-only header with `#ifndef DEP_LEAN`. This is the `WIN32_LEAN_AND_MEAN` / `NOMINMAX` idiom, and it is indeterminate.
- **Corpus:** in LLVM 19 on Linux such owned feature macros are rare. The grep found mostly Windows-only files, plus `regutils.h` for `NDEBUG`.

**Fix:** list both in §9.2 as interim over-refusals that the Kiln WP-3728 narrowing will remove.

## Notes
- **N-C1.** n8 as re-check 1 wrote it (`!n8 && kind == Else`) is now an equivalent mutant. The walk-back also fires on `cond.opener() != c` (`inclusions.rs:540-543`), which covers `#else`. The real mutant is F_earlier (no `visit(step)`), and 30 dirs and 6 tests kill it.
- **N-C2.** c1 (drop `&& row_tainted` from `exempt_self`, `owned.rs:1306`) is equivalent, so the conjunct is redundant but harmless:
  - A row with `reads_earlier_self` on a read-only chain of a non-read-only file is always seeded through `body_not_read`, so it is always tainted.
  - For a read-only file the exemption does nothing.
- **N-C3.** r03 is refused. Its owned `OWN_CFG_NO_Y` is reached only through read-only `dep0.h`. This is conservative, and I count it as a correct refusal under the ruling.
- **N-C4.** No status 137 and no `capped-run` kills anywhere.

## Q1. The new rule, probe by probe
All probes parse with `clang++-19 -std=c++20 -fsyntax-only`. With `#warning` in place of the hidden include, clang confirms that each dep.h group is skipped in `a.cpp`, except s02, which is a control.

**Re-check-1 fixtures (rules, Listed ownership)**

| Probe | Verdict now | Right? |
|---|---|---|
| q01, q01b, q12 | indeterminate, cause reads-owned-macro | yes (WA1–3 closed) |
| q02, q02b, q03, q04, q05, q06, q07, q07b, q08 | indeterminate, cause W1 (`skipped-group-in-tainted-file`) | yes |
| q01c, q12b, q12c | determinate `fixed M` | yes |
| q10, q11, q13, q13b | determinate `made` | yes (MF1) |
| q14, q15 | `fixed M` plus indeterminate | accepted interim over-refusal |
| p04 | indeterminate | yes |
| p08, p12, p13 | determinate (`made` or equal) | yes |
| p01, p01b, p03, p06, p11 | `fixed M` plus indeterminate W1 | accepted interim over-refusal |
| E1, E2, E3 | `fixed M` plus indeterminate W1 | yes |
| D | `fixed M` ×2, indeterminate via `UnitInfo/imports` | yes (MF2) |
| re-check 1's `zz_cross_tu` | NotVerified in both variants | yes |

**Attacks** (`made acme::CondY` unless the row says otherwise)

| Probe | Shape | Verdict | Right? |
|---|---|---|---|
| r01 | `#define DEP_HAVE_Y Y_H`, then `#if !DEP_HAVE_Y` (nested expansion read) | indeterminate | yes |
| r01b | `#define DEP_WANT_Y !defined(Y_H)`, then `#if DEP_WANT_Y` (clang warns `-Wexpansion-to-defined` but accepts it) | indeterminate | yes |
| r01c | `#define DEP_Y_GUARD Y_H`, then `#ifndef DEP_Y_GUARD` (tests a read-only alias) | determinate | yes |
| r02 | `__has_include("y.h") && !defined(Y_H)` | indeterminate | yes |
| r02b | `!__has_include("y.h")` only | determinate | yes |
| r03 | owned macro reached only through read-only `dep0.h` | indeterminate | conservative |
| r04, r04b | read-only redefinition before the condition, same and different value | determinate | yes |
| r04c | read-only `#ifndef Y_H` / `#define Y_H 2` / `#endif` | indeterminate | yes |
| r06, r06b | skipped `#elif` reading the owned macro; `#else` after `#elif defined(Y_H)` | indeterminate | yes |
| r06c, r06d | nested skipped group, inner and outer | indeterminate | yes |
| **r07, r07b, r07c** | influence passed on through a read-only define, include or undef | **determinate `made`** | **no (WA-C1)** |
| K1, K2 | `-D` on the observer's command line | determinate `made acme::T` | the named limit is one-sided (SF-C1) |
| K3 | owned redefinition of a `-D` macro | indeterminate | yes |
| H1 | skipped group in a read-only header unit | `made`, indeterminate via `UnitInfo/imports` | safe but masked (SF-C3) |
| H2 | read-only header unit includes owned `own.h` | `made` plus `fixed M`, indeterminate | safe but masked; the list is wrong |
| H2b | owned header unit | `fixed M` ×2, indeterminate | yes |
| H3 | import inside a skipped group of a tainted file | indeterminate W1 | yes |
| cross-TU external guard | WA1 shape, u0/u1 and u1/u0 | u1 Mismatch [Indeterminate `<order>`], run NotVerified | yes |
| **cross-TU launder** | r07 shape, both orders | **u0 and u1 Verified, run Verified** | **no (WA-C1)** |

## Q2. The three sweep fixes
- **Fix 1 (owned `#undef` of a read-only, `-D` or predefined macro):** s01, s02c and K3 are correctly refused, and s02 and s03 are correct controls. **s01b, s02b and s02d are wrong (WA-C2).**
- **Fix 2 (compound condition):** s04, `defined(DEP_WANT_Y) && defined(OWN_MAIN_X) && !defined(DEP_NEVER)` across three files, is correctly refused. F_compound is killed.
- **Fix 3 (tainted import site):** H3 is refused. Real imports produce no `IncContext::Imported` conditionals (SF-C3). `wp180_sweep_axis6_mf2_tainted_import_site` kills F_tainted_import.

## Q3. MF1 and MF2
- **MF1: correct.**
  - q13 gives `made acme::C`. q13b, `skipped-xmacro-default-def-init` and `-enum` give `made acme::f1()`. All are determinate.
  - p12 is equal, and p13 gives `made` ×2.
  - The LLVM-style `.def` with a default-definition group, included from both read-only and owned code, is handled correctly.
- **MF2: safe, but the reason is unstated.** D is `fixed M` again. `UnitInfo/imports` still marks every importing unit indeterminate, so D is safe either way, but the spec says this nowhere (SF-C3).

## Q4. Over-refusal counts
**Re-check-1 fixture set**
- Over-refusals: **11**, down from 13 (both heuristic ones, q13 and q13b, are gone). All are of the accepted interim kind:
  - p01, p01b, p03, p06, p11, q14, q15;
  - suite fixtures s17-direct-first, eh-direct-first, type-direct-first, and generated-inc-after-direct (undeclared).
- Missing refusals: **0**, down from 3 plus 1 masked.

**My probes** (27 fixtures, plus H1–H3, K1–K3, U2 and cross-TU)
- **Missing refusals:** 6 wrong answers (r07, r07b, r07c, s01b, s02b, s02d), plus the cross-TU launder shape in both orders.
- **Unnamed limit:** 2 misses (K1, K2).
- **Masked:** 1 (H2's list).
- **Over-refusals:** 2 realistic ones (t01, t02), plus r03, which is conservative.

**`tests/rules/owned/` against main `7bf430e5`**
- Main has 0 `owned/` dirs with indeterminate `<order>`; head has 28.
- 22 existing dirs changed verdict. None is a wrong answer (category (c)).

19 dirs are (b), over-refusals caused by the `#ifdef POST` / `#ifdef B` device (SF-C4):
- c-linkage-redeclared-in-rebuilt
- dependency-built-against-owned-eh-through-dependency-first, -two-levels, -type-through-dependency-first
- dependency-includes-rebuilt, dependency-macro-invoked-in-rebuilt
- generated-inc-includer-of-owned, generated-includer-of-owned
- owned-c-linkage-through-rebuilt
- rebuilt-c-block-type-not-c-linkage, rebuilt-c-linkage, rebuilt-c-linkage-owned-macro-in-rebuilt, rebuilt-c-linkage-spelled-in-rebuilt-macro
- rebuilt-declares-moved, rebuilt-includes-dependency-includes-owned, rebuilt-nested-entries-both-relied, rebuilt-regenerated-with-another-change, rebuilt-two-entries-on-one-chain, rebuilt-using-directive

The other 3 changed dirs:
- `eh-direct-first` and `type-direct-first` are (a), with correct `fixed` lists (they left pending), plus the device's (b) W1 indeterminate.
- `generated-inc-after-direct`: expect.txt gains `relied gen.inc` (a), and expect-undeclared is (a) plus (b).

New `owned/` fixtures that over-refuse: 1, `skipped-else-own-guard-tail` (q15, accepted).

Outside `owned/`, 7 more dirs gained the device's (b): `observers/s17-through-first`, `s9-u0` and `s17-direct-first`, plus `views/a4`, f6, h and both `wp144-…-ro-first`. The `wp144-*-direct-first` dirs were renamed to `*-skipped-ro` and are (a).

## Q5. Cost
See MF-C1. Storage is per group. Time is quadratic in undef events per macro name.

## Q6. The spec
§2.1 rule (2) (`verify.md:376-389`):

> "(2) in every instance whose site is on a read-only chain and in every instance of a read-only file, if a skipped conditional group has a condition — or an earlier branch of the same conditional — that read a macro definition located in a non-read-only file (excluding only a tainted file's own file under a reads_earlier_self guard skip) or tested an undefined macro most recently cleared by a non-read-only #undef / pop_macro that ended a read-only, command-line, or predefined definition, <order> is marked indeterminate with cause ownership/skipped-group-reads-owned-macro"

§9.2 (`:3550-3563`) says the same.

**Code check.** The code matches the text: `owned.rs:1273-1334` and `:1340-1355`, plus `inclusions.rs:492-556`. One difference: rule (1)'s imported clause is narrower in the code than in the text, because the code also requires that `ic.file` is not read-only in the read-only-chain case (`owned.rs:1253-1254`).

**The text is incomplete as a rule:**
- "located in" misses influence passed on through a read-only definition (WA-C1);
- "most recently cleared" misses owned history behind the latest undef (WA-C2);
- limit (iii)/(b) is one-sided (SF-C1);
- header-unit safety rests on a cause the spec never states (SF-C3).

**§9.2 overclaim.** §9.2 no longer says "closed". But `:582` ("What remains outside these checks is named as a limit below") and §8 (`:3087-3092`) still read as complete.

## Q7. Mutation table
Every mutant was compiled behind `ZZ_MUT` and run against `slip_digest --test rules --test zz_review180` and `slip_cli --test rebuilt --test ownership_observers`.

The baseline fails only my zz probes: rules ran 781, skipped 3 and failed 22, all of them `/zz_` dirs, plus `zz_cross_tu_c`.

| Mutant | Change | Result |
|---|---|---|
| n1 (re-check 1) | no main-file W1 check | killed by `wp180_fr2_sf1_e3_tainted_main_file` |
| n7 (re-check 1) | `NotEvaluated` not counted | killed by `skipped-elif-not-evaluated` and axis2 |
| n8 (re-check 1's form) | no `Else` term in the walk-back | **equivalent** (N-C1) |
| F_wa1drop (FR2) | no `check_read_only_skipped_groups` | killed: 41 dirs, 10 tests |
| F_earlier (FR2) | no earlier-branch `visit` | killed: 30 dirs, 6 tests |
| F_mf2seed (FR2) | `is_header_import` not a seed | killed by `probe_d`, axis6 and zz D |
| F_undef (sweep M1) | `undef_hit` off | killed by axis2 and `wp180_sweep_undef_located_cause…` |
| F_compound (sweep M2) | the whole compound condition exempt | killed by axis5 |
| F_tainted_import (sweep M3) | import site in a tainted file not treated as read-only | killed by `axis6_mf2_tainted_import_site` |
| c1 | `exempt_self` without `row_tainted` | **equivalent** (N-C2) |
| c2 | any non-read-only undef hits | killed by axis2; it also *fixes* s01b, s02b and s02d (WA-C2) |
| c3 | undef events after the conditional count | killed by axis2 |
| c4 | read-only-file instances not checked | killed: 24 dirs, 9 tests |
| c5 | read-only-chain instances not checked | killed: 19 dirs, 3 tests |
| **c6** | read-only main file not checked (`owned.rs:1280`) | **survived**; killed by U2 (SF-C2) |
| **c7** | rebuilt-defined macro not counted (`owned.rs:1348`) | **survived**; killed by `zz_u01` (SF-C2) |
| c8 | `DefEnd::Replaced` chain not followed | killed by axis2 |

## Q8. Regressions
Everything passes apart from my zz probes:
- `slip_digest --test rules`: 725 non-zz dirs pass, 3 skipped (pending), and the 39 other tests pass.
- `slip_kiln --lib`: 32 passed, 1 ignored.
- `slip_kiln --test snippet`: 14 passed.
- `slip_cli --test rebuilt`: 21 passed.
- `slip_cli --test ownership_observers`: 43 passed, including re-check 1's `zz_cross_tu`.
- `slip_cli --test pitfalls`: 26 passed, 1 ignored.

## Kiln findings
No new Kiln defects.
- **Re-check 1's K2 still stands.** A header-unit `import` gives an `Entered` row whose locations do not chain back to the import site. Real (non-BMI) imports also never produce `IncContext::Imported` conditionals. That deserves a line in `kiln/spec/pp.md`.
- **Expected behaviour, confirmed.** As pp.md's section on condition reads says, Kiln records nested expansions, and `defined` produced by a macro body, as reads. r01 and r01b rely on this.