The harness refused my write to `/Volumes/AgentWork/slip-helper/.build/review-180/b/findings.md` (subagents may not write report files), so the full findings are below. Please save them to that path.

# WP-180 fix round 1: targeted re-check (review B)

**Verdict: do not merge yet.** W1 is closed for the shape the ruling named, but the same hole stays open in three neighbouring shapes. Each gives a determinate `made` for a type the dependency was compiled against. These three are the wrong answers below. M1 is closed for the ruled shape. S1, S2, S4 (m11, m13) and N2 are closed. FR1 also caused a masked regression on header-unit `import` (MF2).

I reviewed `db9e4d2d` (FR1 `e4cd2ee8` merged with main `7b130c29`).

Probes are in `/Volumes/AgentWork/slip-helper/.build/review-180/b/probes/`:
- `rules-owned/zz_*` holds 21 fixture directories, which go in `crates/slip_digest/tests/rules/owned/`.
- `zz_review180.rs` is the first review's real-disk test with a new `zz_probes_b` (E1 to E3).
- `zz_cross_tu.ownership_observers.patch` is a cross-TU test for `crates/slip_cli/tests/ownership_observers.rs`.

The mutant switch is `b/mut/switch.py`, the applied diff is `b/mut/switch.applied.patch`, and the logs are in `b/mut/rt/`. All originals are deleted and the sources reverted. `git status --short` is empty.

## Status of the first review's items

| Item | Status |
|---|---|
| W1 (zz_p04) | **closed for zz_p04**: indeterminate `<order>` with `ownership/skipped-group-in-tainted-file`. **Open in neighbouring shapes**: WA1, WA2, WA3 |
| M1 (zz_p13) | **closed**: `made acme::f1()`, `made acme::f2()`. Over-refusal remains through the heuristic: MF1 |
| S1 relied | **closed**: `relied gen.inc` on `generated-inc-after-direct` and `skipped-through-rebuilt`. The mutant is killed |
| S2 through | **closed**: the `skipped_cutter` fallback at `own_lists.rs:330` matches the spec wording "name the first read-only file that cut the chain" |
| S3 cost | measured by the coordinator; not re-measured |
| S4 m11 / m13 | **closed**: both are killed now (table below). `zz_p03` was adopted as `skipped-transitive-two-levels` |
| N2 | **closed**: `snippet.rs` `extract_inclusions` returns `Err` |

## Wrong answers

All three share one root:
- **Mechanism:** a skipped conditional group in an instance reached through a read-only chain hides an inclusion, or declarations, of an owned header that was entered first.
- **Why the interim rule misses it:** the rule (`owned.rs:1220-1250`) looks only at instances of *tainted* files. It also skips every instance that the heuristic at `owned.rs:1144-1170` marks as "body not read".
- **The overclaim:** §9.2 (`spec/verify.md:533-544`) says the guard-skipped inclusion hole is "closed".

### WA1. An external include guard in a read-only file hides the inclusion
The external (Lakos) include guard is common in old codebases.

**Probe:** `zz_q01b-external-guard-ro`. `readonly.txt` is `dep.h`, and the rule is `relocate legacy => :: acme`.
```
// y.h (owned)
#ifndef Y_H
#define Y_H
namespace NS { struct CondY { int v; }; }
#endif
// dep.h (read-only)
#ifndef Y_H
#include "y.h"
#endif
namespace dep_ns { void take(int); }
// a.cpp
#define NS legacy
#include "y.h"
#include "dep.h"
int u(legacy::CondY* p) { return p->v; }
```
- **Actual:** `made acme::CondY`, with `<order>` determinate.
- **Control:** the same `dep.h` with a plain `#include "y.h"` (`zz_q01c`) gives `fixed M acme::CondY`.
- **Why it is wrong:** the dependency's own TU includes `y.h` and bakes in `legacy::CondY`.
- **Where:** `dep.h` is read-only, so it is never tainted (`owned.rs:1063`, `!= Class::ReadOnly`), and the group is never examined.

### WA2. A dispatch header with no declarations escapes the W1 check
**Probe:** `zz_q01-dispatch-no-decls`.
- `x.h` is `#if DEP_WANTS_Y && !defined(Y_H)` / `#include "y.h"` / `#endif`, with no guard.
- `a.cpp` includes `x.h`, then `y.h`, then `dep.h`. `dep.h` (read-only) is `#define DEP_WANTS_Y 1` / `#include "x.h"`.

How it fails:
- Both `x.h` instances have a skipped group, no defines, no child inclusion and no declarations. `owned.rs:1144` therefore marks both as body-not-read.
- The read-only instance seeds the taint, so `x.h` is tainted.
- `check_tainted_skipped_groups` then excludes both instances (`owned.rs:1236` `!body_not_read[idx]`).
- **Actual:** `made acme::CondY`, determinate.
- This breaks the ruling ("any skipped group in a tainted file") and the spec's "whose body was read": instance 1's body was read.

### WA3. A body skipped by a guard defined elsewhere, with a non-MI tail
**Probe:** `zz_q12-foreign-guard-tail-decl`.
- `own.h` is `#ifndef OWN_DONE` / `namespace NS { struct T {...}; }` / `#endif` / `namespace xns { int own_tail(); }`.
- `a.cpp` includes `own.h`, then has `#define OWN_DONE 1`, then includes `dep.h` (read-only), which includes `own.h`.

How it fails:
- The second entry is `Entered`, because the tail defeats the multiple-include optimisation.
- `skipped_by_own_macro` is false, because `OWN_DONE` is defined in the main file.
- The tail declaration defeats the no-decl heuristic, so the row is not a seed.
- **Actual:** `made acme::T`.
- **Control:** without the tail (`zz_q12b`), Kiln's MI detection gives `SkippedGuard`, and the result is `fixed M acme::T`.

### Fix for WA1 to WA3 (one rule; no Kiln change needed)
Extend the interim check:
- **Scope:** every instance whose site is on a read-only chain, plus the instances of read-only files.
- **Trigger:** a skipped group whose condition, or an earlier branch of the same conditional, read a macro definition located in a non-read-only file. Mark it indeterminate.
- **Data:** the reads are already available. `cond_read_earlier_self` (`inclusions.rs:191`) walks `record.reads()` and `def_origin`. Record the defining `FileId` per skipped group instead of only the same-file bit.
- **Coverage:** this catches `#ifndef Y_H` (WA1), `!defined(Y_H)` (WA2) and `OWN_DONE` (WA3). It leaves `#ifdef _WIN32`-style groups alone, because those read no owned definition.

Separately, the minimal fix for WA2 is to exclude from the W1 check only instances with `skipped_by_own_macro`, not every heuristic body-not-read instance. Experiment n9 shows it fixes zz_q01 with the whole suite passing: rules 744 run, rebuilt 24 passed.

Until this lands, §9.2 must list the external-guard shape as an open hole with pending cases q01, q01b and q12.

## Must-fix

### MF1. The body-not-read heuristic (`owned.rs:1144-1170`) is untested
The heuristic is the no-defines, no-child, no-declaration candidate path. It has three problems:
- **Untested:** mutants n3 (path removed), n4 (`has_defines` ignored), n5 (`has_child_inc` ignored) and n6 (no declaration scan) all survive the implementer suite.
- **Over-refuses** on realistic LLVM `.def` use, where a read-only file includes a `.def` in an initializer and the `.def` has a default-definition group:
  - `zz_q13b`: the `.def` is `#ifndef DECL` / `#define DECL(n)` / `#endif` / `DECL(f1)` / `#undef DECL`. The read-only use is `inline const char* names[] = { #include "funcs.def" };` and the owned use is `namespace legacy { #include "funcs.def" }`.
  - Its result is `fixed M acme::f1()` plus indeterminate, where per inclusion the answer is `made`. That is M1 coming back through the heuristic.
  - `zz_q13`, the enum variant, is indeterminate only.
- **Feeds WA2:** it hides instances from the W1 check.

**Fix:**
- Drop the candidate path. Experiment n10 (path dropped, plus n9) passes the whole suite and removes both over-refusals.
- Let the WA1 rule cover any foreign-guard skip.

### MF2. Regression: a header-unit `import` of an owned header now reads as owned
**Probe:** `zz_review180.rs` D, where `dep/dep.h` (read-only) is `import "../own/own.h";` after a direct `#include`.
- **First review (pre-FR1):** `fixed M acme::T` ×2.
- **Now:** `made acme::T` ×2, with causes `decl/trapped` and `UnitInfo/imports`. This is exactly the first review's mutant m10.

**Why:**
- The import produces an `Entered` row whose body was read, so it no longer seeds (`owned.rs:1059`).
- The header unit's locations do not chain back to `dep.h`.

The run does not verify today only because `UnitInfo/imports` marks every importing unit indeterminate. In addition, `inclusions.rs:170` drops conditions with `IncContext::Imported`, so W1 cannot see groups inside header units either.

**Fix:**
- Treat an `Entered` row produced by a header-unit `import` as a seed, as for `Imported`.
- Adopt D as a case pinned to `fixed M`.

## Should-fix

### SF1. Coverage gaps
These mutants are killed only by my probes; adopt the probes:
- **n1:** no main-file check (`owned.rs:1231`), killed only by E3.
- **n7:** `NotEvaluated` not counted (`inclusions.rs:152`), killed only by `zz_q02b` (`#elif` after a taken `#if`).
- **n8:** no `#else` walk-back (`inclusions.rs:209`), killed only by `zz_q15` (`#if defined(OWN_G)` / `#else` / body / `#endif` plus a tail).

### SF2. The spec and the code differ on "whose body was read"
- **Where:** `spec/verify.md:335` and `:359-360`.
- The spec reads as a semantic fact, but the code decides it with the heuristic in MF1.
- After MF1, define it as "skipped on a later entry by a macro an earlier entry of the same file defined (`skipped_by_own_macro`) or by MI (`SkippedGuard`)".
- §2.1's per-inclusion sentence (`:322-327`) is restored correctly: "An entered inclusion whose body was read affects only that inclusion: an unguarded owned file included in a dependency namespace by a read-only header and separately in an owned namespace by an owned file stays read-only in the first inclusion and owned in the second". The code follows it except where the heuristic misjudges a read body (q13b).

## Notes
- **N1. Fixtures were rewritten to avoid W1.** The six `skipped-*` cases (NS idiom), `skipped-non-mi-guard` and both `wp144-*-skipped-ro` were rewritten.
  - `skipped-non-mi-guard` moved from the spec's former `#ifndef … #else … #endif` example to `#if !defined(A) && !defined(B)`.
  - The classic non-MI form is now always indeterminate when tainted (`zz_q14`: `fixed M` plus indeterminate, because instance 1's `#else` arm is skipped). This is an accepted interim over-refusal; it is recorded so nobody reads the suite as covering it.
- **N2. Cross-TU behaviour is correct** (`zz_cross_tu` patch):
  - With the header owned in u0 and tainted in u1, u0 is `Verified`, u1 is `Mismatch` and the run is `NotVerified`.
  - With a skipped group added, u1 also gets `[Indeterminate <order>]`.
- **N3.** E1 (a tainted file entered by `-include`), E2 (`#include_next` inside a skipped group) and E3 (a tainted main file with `#if 0`) are all refused with the right cause.
- **N4.** Nothing hit status 137, and `capped-run` killed nothing.

## Question 1: the W1 fixtures

| Probe | Shape | Result |
|---|---|---|
| zz_p04 | first review's W1 | indeterminate, right cause (**closed**) |
| zz_q02 | skipped `#else` arm | indeterminate, right cause |
| zz_q02b | `#elif` NotEvaluated | indeterminate, right cause |
| zz_q03 | `#ifndef` of another file's guard, in a tainted file | indeterminate, right cause |
| zz_q04 | group only in l3.h, two hops past the seed | indeterminate, right cause |
| zz_q05 | `__has_include` condition | indeterminate, right cause |
| zz_q06 | `#include MACRO` in the group | indeterminate, right cause |
| zz_q07 / q07b | `#pragma once` plus guard / guard only | indeterminate, right cause |
| zz_q08 | tainted only through a skipped row of a tainted file | indeterminate, right cause |
| E1 / E2 / E3 | `-include` / `#include_next` in group / main file | indeterminate, right cause |
| **zz_q01b** | external guard in the read-only file | **made, determinate (WA1)** |
| **zz_q01** | dispatch header, no declarations | **made, determinate (WA2)** |
| **zz_q12** | foreign guard plus non-MI tail | **made (WA3)** |
| zz_q01c / q12b / q12c | controls | fixed M (correct) |
| cross-TU | owned in u0, read-only in u1 | run NotVerified (correct) |

## Question 2: the M1 probes
- **zz_p13:** made (**closed**).
- **zz_q10** (`.def` twice in one TU with different `DECL`): made both.
- **zz_q11** (owned first, then read-only): made.
- **zz_q12c** (own non-MI guard plus tail; read on one entry, skipped on the other): fixed M.
- **zz_q15:** fixed M plus interim indeterminate.
- **zz_q13b and zz_q13:** over-refused (MF1).

## Counts
**Missing refusals: 3 determinate wrong answers**, plus 1 masked:
- q01b, q01 and q12;
- D (header-unit import), masked by `UnitInfo/imports`.

**Over-refusals: 13** in all:
- **Interim rule, accepted by the ruling (the group holds no inclusion), 11:**
  - the first review's p01, p01b, p03, p06 and p11 (5);
  - the suite's s17-direct-first, eh-direct-first, type-direct-first and generated-inc-after-direct undeclared (4);
  - q14 and q15 (2).
- **Heuristic, beyond the ruling, 2:** q13b (wrong list plus indeterminate) and q13 (indeterminate).

**Correct refusals: 16:** p04, q02, q02b, q03, q04, q05, q06, q07, q07b, q08, E1, E2, E3, q01c, q12b and q12c.

## Mutation table
All mutants were compiled once behind `ZZ_MUT`. Each was run against `rules` (all 744 directories), `zz_review180` and `slip_cli --test rebuilt`. The base passes everything except the zz probes.

| Mutant | Change | Result |
|---|---|---|
| FR1-W1 | W1 check off | killed: 2 wp180_w1 tests, 9 dirs incl. skipped-group-in-tainted-file, s17-direct-first; zz E1-E3 |
| FR1-M1a | every `Entered` row seeds | killed: 21 dirs incl. skipped-xmacro-per-inclusion, wp180_m1_zz_p13 |
| FR1-M1b | `body_not_read` ignored | killed: skipped-non-mi-guard, zz E3 |
| FR1-S1 | `skipped_rebuilt` ignored | killed: generated-inc-after-direct, skipped-through-rebuilt, wp180_m13 test |
| m11 (1st review) | owned site never on a read-only chain | **killed**: skipped-through-owned-intermediate, wp180_s2 test |
| m13 (1st review) | no cutter for tainted files | **killed**: rebuilt.rs wp180_m13_hints_and_relied_on_skipped_chains |
| n1 | no main-file check | killed only by zz E3 (SF1) |
| n2 | W1 check includes body-not-read instances (experiment) | fixes zz_q01; over-refuses skipped-non-mi-guard |
| n3 | heuristic candidate path dropped | **survived** (only removes the q13/q13b over-refusals) (MF1) |
| n4 | `has_defines` ignored | **survived** (MF1) |
| n5 | `has_child_inc` ignored | **survived** (MF1) |
| n6 | no declaration scan | **survived** (only removes the q13 over-refusal) (MF1) |
| n7 | `NotEvaluated` not counted | killed only by zz_q02b (SF1) |
| n8 | no `#else`/NotEvaluated walk-back | killed only by zz_q15 (SF1) |
| n9 | W1 excludes only `skipped_by_own_macro` (fix experiment) | fixes zz_q01; whole suite passes |
| n10 | n3 + n9 (fix experiment) | fixes q13/q13b; whole suite passes; q01 still needs the WA1 rule |

## Question 5: regressions
`rules` gives 744 run and 3 skipped; the only failures are zz probes. `rebuilt` gives 24 passed. Against merge base `7b130c29`, these existing expectations changed:
1. `observers/s17-direct-first`: (a) for the `fixed` lines; (b) for `indeterminate <order>` (the `#ifdef POST` group).
2. `dependency-built-against-owned-eh-direct-first` and `-type-direct-first`: (a) out of pending, plus (b) interim indeterminate.
3. `generated-inc-after-direct/expect-undeclared.txt`: (a) plus (b) indeterminate.
4. `generated-inc-after-direct/expect.txt` and `skipped-through-rebuilt/expect.txt`: `relied gen.inc`, (a), which is S1.
5. `wp144-*-direct-first` renamed to `*-skipped-ro`: (a), but the fixture was rewritten (N1).
6. `ownership_observers::s17_guard_skipped_inclusion_today`: (a), unchanged since FR0.

There is no (c). The test-file edits in `declare.rs`, `records.rs`, `ns_*` and others only pass `inclusions` through.

## Kiln findings
There are no new Kiln defects.
- **K1, correct behaviour:** Kiln's MI detection keys on the controlling macro, whoever defines it. `zz_q12b` gives `SkippedGuard` when the guard macro comes from the main file.
- **K2, carried from the first review's K3:** a header-unit `import` gives an `Entered` row whose instance does not chain back to the import site (`decl/trapped`). Kiln should document this in `pp.md`. MF2 depends on it.
- **K3:** WP-3728 (directives inside skipped groups) would let WA1's rule narrow to groups that hold an inclusion.