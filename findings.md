## Verdict

**Merge as trusted base.** I found no pair on which `slip verify` wrongly says `Verified`. `slip declare` never silently writes a list other than the one asked for, with one exception (S2 below): the list it writes there is fail-closed. Two should-fix items and a spec gap need a ruling or a small fix round. Neither blocks the merge.

As your instructions said, I did not write `findings.md`. This text is the findings document. Probes, logs and the case archive are in `/Volumes/AgentWork/slip-helper/.build/review-172/s2fu/`. `/build/slip-helper/zz-172s2fu` is removed, and `git status --short` in the worktree is empty.

## Wrong answers
None.

## Must-fix
None.

## Should-fix

**S1. Four `differs` fixtures carry a code that does not fit them, and the validator cannot tell.**
- Where: `crates/slip_digest/tests/rules.rs:2946-3040`. Fixtures: `chained-existing-left`, `chained-existing-left-kept`, `rebuilt-existing-left`, `probe-abort-holds0-clean-r2`.
- All four say `hand-lists-unmoved-space`. The ruling defines that code as "a hand entry in a namespace no rule moves, which the enumeration rightly leaves out". That is false here:
  - `acme` is moved: `relocate acme => :: modern`, so `m(acme) = legacy`.
  - Leaving `acme::y()` out is not right. These fixtures verify only with it listed.
- My CLI copy of `chained-existing-left` (P1) shows this:
  - Rules `relocate legacy => :: acme`, `relocate acme => :: modern`, `enumerate`.
  - pre: `legacy::g`, `acme::{y,z}`. post: `acme::{g,y}`, `modern::z`.
  - Result: `enumerated 0 0 0` and `not verified`.
  - With `existing acme::y()` and `kept acme::y()` added (P1h): `verified`.
- This is a limit of the package, not a fixture artifact. The enumeration cannot know which members of a chained source namespace stay behind.
- The validator only checks that a code is in the allowed set, so any allowed code passes on any fixture (Q3).
- Fix:
  - The coordinator rules a code for this class, for example `produced-space-member-stays`, and the spec documents it as a limit.
  - The test ties each fixture to its code, either with a fixed table of fixture to code or with per-code checks. For example, `hand-lists-unmoved-space` would require every `-` entry's space to have `m(n) = n`.

**S2. `members` on a produced space is silently ignored.** This is the S1 class (silent amendments) again, newly reachable through `State::Produced`.
- Where: the `scope_produced` check at `crates/slip_reduce/src/existing.rs:537` comes before W5.
- P1 plus `members acme` gives `enumerated 0 0 0`, no error and no review line. Partial flatten plus `members llvm::cl` behaves the same.
- Before this PR, `members` (or `unlisted` for what moved) was the user's handle on this shape. Now the only way is hand `existing` lines, one per entity.
- Fix, either of:
  - refuse `members` on or beneath a produced space with a named error, telling the user to write `existing` lines;
  - preferably, let an explicit `members` override `Produced` and show it in the review. That restores a cheap opt-in for S1's shape.

**S3. Spec gap.**
- `spec/verify.md:945` says a produced space "and every space and entity beneath it" is not listed.
- The code resets that at a matched descendant (`existing.rs:483-489`), which is what expanding moves need.
- The spec should state the reset, and the S1 limit: members of a chained source namespace, or of a partially flattened one, that stay must be listed by hand, with `kept`.

## Notes
- **`block-extern-in-existing-template`:** the generated list does include `lf(T)`.
  - verify then gives `not verified` with one finding, `derived_changed acme::S<int>::f()::<definition>`. The hand list gives three findings.
  - This is a fail-closed over-refusal of an instantiated block-scope extern. It is outside Stage 2 and rare in LLVM.
  - The review shows the name as `lf(type-parameter-0-0)`, without `acme::`. Cosmetic.
- **Misleading review line:** with `unlisted acme::newlib` and `existing acme::newlib::q()`, the review prints `given … acme::newlib::q()`. That form means "held by no list", but a list holds `q`. Wording only.
- **`Spaces::decide` relies on its caller:** it refuses F3 only because the CLI adds the parents of `unlisted` entities to `members`. F5 is checked only in the CLI. A future library caller of `decide` would bypass both. Consider moving the parent-add into `decide`.
- **One nesting is not refused:** a hand whole entry, or a hand entity, *beneath* an `unlisted` namespace is honoured. This matches the spec, which refuses only the other nesting.
- **Not this unit:**
  - EX1 (`outer => outer :: inner`) and R1 (a nested target under a chained source) are `stale` by §9.2's counting whatever the list says.
  - NW1, renaming a nested namespace during the migration, gives `added legacy::lib (the moved part of acme::lib)`. That is the WP-144 view-unit over-refusal.
  - In my Q2 tree, `acme::newlib::S::S<T>(T)` comes out indeterminate with a hand list too. Worth triage elsewhere.
- **How common in LLVM:** both over-refusal shapes (S1, S2) need chained namespace rules or a partial flatten. A single root move `legacy => acme` is untouched, because its produced space `legacy` was `Plain` anyway.

## Stage 2 review items
| Item | Status |
|---|---|
| M1 (item 9 reasons) | Done (allow-list, 33 codes), but see S1: 4 codes are wrong and the validator cannot detect it |
| M2 (WP-180) | Out of scope; owned by WP-180 FR4 |
| S1 F3, F4, F5 | Fixed, on every path |
| S2 (H1, I1–I3) | Fixed: H1 verified, I1 verified without listing `llvm::cl`, I2 and I3 `not verified` |
| S3 / R-M2 | Fixed and killed |
| Notes (section 43, doc comment) | Fixed |

## Q1: produced spaces, end to end
Each case ran `slip parse --owned`, then `slip declare --existing-list`, then `slip verify`. Both images of every case compile with `clang++-19 -std=c++20 -fsyntax-only`.

- **Correct migrations, verified:**
  - H1, and H1 with its lines in reverse order (H1r);
  - IN1: an inline namespace under a produced `acme`;
  - IN2: a produced inline namespace (`acme::v1 => acme :: v2`);
  - UN1: an unnamed namespace under a produced space;
  - AL1: code reaching the space through a namespace alias;
  - FL1: flattening with members in both before, `llvm::detail` beside `llvm::cl::detail`;
  - R2 and R2b: a descendant target also produced by another rule, both line orders;
  - R3c: the reset case with three rules (`legacy2 => acme :: sub` under a chained `acme`), lists `acme::sub::y()`, with `kept`;
  - R3m: verified, and correct, with one unused entry.
- **Wrong variants, all `not verified`:** P2w, P3w, IN1w, IN2w, UN1w, AL1w, FL1w, FL1w2, R1w, R1w2, R3w, R3s (a swap of identical bodies), EX1w and EX1w2.
- **Over-refusals:**
  - P1 and FL2p (a staying member in a chained or flattened source). The hand `existing` and `kept` lines fix both (P1h, FL2ph). See S1 and S2.
  - N1 (targets nested the other way): the edit cannot be expressed. Fails closed.
  - R3cr: refused by the line-order check, as designed.

## Q2: item 3
- **Refused, with nothing written** (no `DECL`, no list file, no `existing/` record):
  - F3 and F4 with the `existing` line given *after* the `unlisted` line;
  - F3 at depth 2, F4 on a namespace;
  - `members` on and beneath a hand whole entry, in both orders;
  - a direct `existing` + `unlisted` conflict;
  - `unlisted` of a scoped enumerator, an unscoped enumerator, and the specialisation `S<char>`.
- Each refusal is the same with and without `--existing-list`. The `decide` checks are covered too (N-amend-whole-reduce and O4 were killed).
- **Accepted, correctly:** `unlisted` of an anonymous-union member, a friend `ff(F)` and a deduction guide. Each is a namespace-level candidate, and the review shows an `unlisted` line. An instantiated hidden friend cannot be named (`no unit`).
- **Generated whole entries:** a generated whole entry can never contain an `unlisted` line, because `descendant_amended` and the parent-add stop it. So no new hole. The only new silent case is S2.

## Q3: item 1
- I read all 33 reasons. 29 fit their fixtures; the four in S1 do not.
- The neon agent's AST argument holds. `clang++-19 -Xclang -ast-dump` shows two declarations:
  - the pattern `lf 'int (T)'`, whose semantic parent is the method;
  - the instantiation `lf 'int (int)'`, with `parent` set to `NamespaceDecl acme`.
- So `deliberately-wrong` is right for `block-extern-in-existing-template`. A real run is in the Notes.
- Yes, a fixture with a wrong code satisfies the validator.

## Q4: old probes
I re-ran all 44 Stage 2 cases with this head.
- 33 are identical, including the wrong-answer probes U1b, U2b and U3b.
- The intended changes: F3, F4 and F5 are now refused; H1 is now verified; I1–I3 no longer list `llvm::cl`.
- T and the three Q6-hand cases differ only because the original runs were manual multi-step sequences.

## Q5: mutation table
Every mutant was reverted with `git checkout -- <file>`.

| Mutant | Killed by (non-`zz`) |
|---|---|
| N-reason (allow-list check dropped) | `rules::wp172_item9_enumerate_txt_validation` |
| N-chained-space (`scope_produced = false`) | `existing::wp172_followup_chained_rules_and_produced_spaces` |
| N-chained-expand (reset dropped) | same |
| N-amend-whole-cli (`finish_amendments` call dropped) | `declare::wp172_followup_silent_amendments_f3_f4_f5` |
| N-amend-whole-reduce (F4 check in `decide` dropped) | `existing::wp172_followup_silent_amendments_refused_in_decide` |
| N-amend-member (F5 check dropped) | `declare::…f3_f4_f5` |
| R-M2 (`unlisted` climbs one level only) | `existing::wp172_followup_unlisted_three_and_four_levels_down` |
| O1 produced scope not inherited by descendants | `existing::…chained_rules_and_produced_spaces` |
| O2 reset by `moved` instead of `matched` | same |
| O3 CLI F3/F4 check at depth 1 only | `declare::…f3_f4_f5` |
| O4 `decide` F4 check at depth 1 only | `existing::…refused_in_decide` |
| O5 CLI direct `existing` + `unlisted` conflict dropped | `declare::…f3_f4_f5` |
| O6 CLI `members` check dropped | `declare::…f3_f4_f5` |

All 13 were killed. The Stage 2 review's only survivor, R-M2, is now killed.

## Q6: regressions
All green, run one at a time:

| Suite | Result |
|---|---|
| `slip_reduce --lib` | 6 passed |
| `slip_reduce --test existing` | 10 passed |
| `slip_digest --lib` | 368 passed, 4 ignored |
| `slip_digest --test rules` | 24 passed |
| `slip_cli --test enumerate` | 12 passed |
| `slip_cli --lib` | 32 passed |
| `slip_cli --test declare` | 47 passed |

The flaky `counterfactual_oracle_*` test did not fail.

## Kiln findings
None.

## Files
Everything is in `/Volumes/AgentWork/slip-helper/.build/review-172/s2fu/`:
- `zz_cases_fu.tgz` (all case trees and outputs)
- `zz_run.sh`, `zz_mk.sh`, `zz_rerun_all.sh`, `zz_q6.sh`, `zz_mutants.py`
- `rerun.log`, `mutants.log`, `q6.log`, and the `mut/` and `q6/` folders