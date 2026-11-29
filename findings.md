**Re-check of WP-188 FR1 (PR #44, head `64aaa794`): G-str and `OVLY` 2, trusted base**

## Verdict
**Merge as trusted base.** WA1 is closed as a class. I tried the first review's pairs and 52 new pairs, 8 of them on forged overlays. No string change the edit does not explain was accepted, and no accepted string hid a binding change. Everything the first review asked for is done or recorded.

Two of my own mutants survive. I believe both are equivalent and cannot produce a wrong answer, but no test kills them, so they are a should-fix (SF-b). Separately, G-str never fires on real gtest `EXPECT_EQ` / `EXPECT_TRUE`. That fails closed and is not new in this round, but it bears directly on the migration (SF-a).

## Wrong answers
None.

## Must-fix
None.

## Should-fix
- **SF-a. G-str does not reach real gtest assertions, though `docs/wp/WP-188.md:13` names "gtest's `EXPECT_EQ(a, b)`" as the motivation.**
  - In real gtest the made literal passes through a second macro's argument before it reaches code:
    - `GTEST_PRED_FORMAT2_` → `GTEST_ASSERT_(pred_format(#v1, #v2, v1, v2), …)` (`.corpus/llvm/src/third-party/unittest/googletest/include/gtest/gtest_pred_impl.h:133`);
    - `EXPECT_TRUE` → `GTEST_TEST_BOOLEAN_(condition, #condition, …)` (`gtest-internal.h:1490`).
  - So `pp.origin(sm, loc)` is `Origin::Arg { … }` with `made == None`. The check at `crates/slip_digest/src/relax_str.rs:179` returns `NotSite`, and the string stays strict. I saw this with a debug print.
  - Pairs q2-eq, q2-eq-nospace, q2-eq-spaces, q2-eq-both, q2-true-msg and q2-true-msg-spaces are all honest `legacy::f` → `acme::f`, all clang-valid, and clang -E shows exactly the explained change, e.g. `Compare("legacy::f()", "1"` → `Compare("acme::f()", "1"`. Slip gives **Mismatch** (`changed`) on every one.
  - The same macros with the string replaced by `"a"`/`"c"` give **Verified** (`ctrl-gtest-nostring`), so the string is the only cause.
  - Neon's `gstr_expect_eq_both` uses a one-level mimic, so the suite never sees this. Fixing it means following the `Arg`'s `from` back to the made token, which is a design point for note §4.2 condition 2. Until then, the note and the WP should state the limit plainly.
  - This was already true at `f1cf4787`: FR1 did not touch the origin check.
- **SF-b. Two of my mutants survive with no test killing them.** I found no wrong answer under either, using the full zz suite plus targeted pairs. In both, every token absorbed into a marker still lies inside one span's range on that side, and every byte outside a run is still written. They should be killed by a test or recorded as equivalent with a proof, as was done for G5:
  - **M4**, the monotonic run-split check dropped (`relax_str.rs:362`). Adjacent copies of one argument merge into one marker: `marks` `[m,m]` becomes `[m]` on both sides. Pairs m4-dup-adjacent-*: verdicts are unchanged under the mutant.
  - **M5**, the run-boundary end check dropped, start check kept (`relax_str.rs:368`). A marker can then stand for a prefix of a name. My prefix pair (`S1(legacy::, f)` with `#a`) is refused anyway, because the claim fails.
- **SF-c. The KG5 count (219/219) uses a copy of conditions 2–4.** `kg5_alignment_counts` (`relax_str.rs:415`) re-implements the checks instead of calling the production path, so a future divergence would not show in the count. See Q4.

## Notes
- **N-a.** Nested macro arguments fail closed. `ASSERT(F(legacy::f)())` and `ASSERT2(F(legacy::f)())` give Mismatch, because the pre claim does not hold: `pre_held = {}`, `post_held = {0}` (`spelling.rs:175`). The strict path verifies the same edit (`ctrl-nested-F-nostring`). This is a coverage gap, not a soundness issue.
- **N-b.** A line splice directly before a token (`acme::T \⏎acme::C`) fails closed. Kiln locates the token at the backslash, as clang does, so the token counts as partly covered (q1b-sep-splice). With indentation after the splice it aligns normally.
- **N-c.** The note's white-space row (`m4-trusted-base-gaps.md:257`) now says inner separators are absorbed, but not why that is sound. It should say that inner separators come from bytes inside the side's range (the edit's own), or from a macro body between two parameter substitutions (outside every span, so equal by the guard).

## Status of the first review's items
| Item | Status |
|---|---|
| WA1 / MF1 | Closed. A1, A2 → Mismatch; A5 control → Mismatch; first-review probe otherwise unchanged (A3 and C3 hit the same harness panics as before) |
| MF2 | Closed. G4 killed by `gstr_mf2_alignment_line_splice_and_ucn` |
| SF1 | Closed. R1, R2, R3, R7 killed by `gstr_sf1_kills_r1_r2_r3_r7`; G5 equivalent, proof checked (Q3) |
| SF2 | Done, with the limits in Q4 |
| SF3, N1–N4 | Done, in the spec, note and landed record |

## Answers
- **Q1. Yes, WA1 is closed as a class.**
  - *Start or end of the argument, with a space, comment, newline comment or splice added or removed between the run and the macro's `(` or `,`:* 9 pairs, all **Verified**, and correctly so: clang -E strings match the edit exactly, since stringisation drops the outer whitespace. The same with a space inside the argument → Mismatch.
  - *Two marked runs separated by a splice, a comment with a newline, `/**/`, or a tab:* all one space per clang. Verified, except the splice, which fails closed (N-b). Two runs either side of `+`, with a space added before the second → Mismatch.
  - *Nested `F(…)`:* honest pairs fail closed (N-a). Spaces inside `F(` or before `()` → Mismatch.
  - *Edit ending where the markable span starts; a span holding a separator and part of the next token:* all Mismatch.
  - *Forged overlays:*
    - zero-width insertions touching both ends → Mismatch;
    - a deletion plus a post range widened to `== acme::f`, with the obligation forged there or honest → Mismatch (`==` stays unmarked in pre);
    - literal spans touching both ends → Mismatch.
  - Why it holds: a run is monotonic and lies inside one range, so everything it absorbs is that span's own bytes. Every byte outside a run is now written (`relax_str.rs:349`, `:378`, `:385`).
- **Q2. No honest pair is newly refused.** These are Verified:
  - real `<cassert>` `assert`: plain, spaced, multi-line, `legacy :: f`, two names, `::legacy::f`, adding a leading `::`;
  - the `ASSERT` mimic with spaces.

  Refused, but for reasons older than FR1: gtest `EXPECT_EQ` and `EXPECT_TRUE … << "msg"` (SF-a), nested `F()` (N-a), and the splice case (N-b).
- **Q3. The G5 proof is sound.** A run's tokens are monotonic, so its start is at or before a partly covered token's start and its end at or after that token's end, and the boundary check must fail. This also holds when the mutant overwrites `edited_by` (a token covered at its start by A and its end by B). Forged pairs f4 and f4b → Mismatch, with and without G5.
- **Q4. 219/219 measures alignment, nothing more.**
  - The 214 libstdc++ literals are 188 distinct argument locations (duplicates come from re-parsed templates) and 81 distinct texts, mostly `__glibcxx_assert` arguments; 144 contain a separator.
  - The count skips condition 1, uses no edits (so no marked runs, none next to a separator), and runs on a copy of the code (SF-c).
  - By construction it cannot see literals whose origin is an `Arg`, such as gtest's (SF-a).
- **Q5.** Table below.
- **Q6. Regressions all green:**
  - `slip_cli --test gstr` 23; `slip_digest --lib` 368 (no flake); `slip_digest --test relaxed` 14; `slip_verify --test relaxed` 18;
  - `slip_model --test editset` 45; `editset_properties` 6;
  - `slip_apply --test compose` 16; `write` 50; `patch` 10;
  - `slip_verify --lib` 1.

## Mutation table
| Mutant | Result | Killed by |
|---|---|---|
| A3 | killed | `s1_marked_and_unmarked_parts_are_distinct` |
| B2 | killed | `step_2r_*alternate_refused` |
| B6, B7 | killed | `wp187_step4_parse_options_and_production_invariance` |
| G1 | killed | `gstr_strict_cases_nested_concat_sizeof_constexpr` |
| G2, G3 | killed | same, and `gstr_stop_condition_probe` |
| G4 | killed | `gstr_mf2_alignment_line_splice_and_ucn` |
| G5 | survived | equivalent (proof checked) |
| G6 | killed | `gstr_adversarial_partly_covered_and_run_boundary` |
| G7 | killed | `gstr_adversarial_marker_payload_and_marks_distinct` |
| G8 | killed | `step_2r_kills_m7_marks_mismatch_and_empty` |
| G9, G10, G12 | killed | several gstr tests |
| G11 | killed | `gstr_tree_form_no_ns_rule_and_insertion` |
| G13 | killed | `gstr_spans_lie_triggers_unverifiable_guard` |
| G14 | killed | `gstr_outside_range`, `gstr_whitespace_outside`, `gstr_wa1_*` |
| G15 | killed | `wp188_fold_strings_report_and_strict_strings` |
| R1, R2, R3, R7 | killed | `gstr_sf1_kills_r1_r2_r3_r7` |
| R4 | killed | `guards::tests::check_overlay_spans_valid_and_invalid` |
| R5, R6 | killed | `overlay_v2_spans_round_trip_and_invariants` |
| R8 | killed | `gstr_obligation_fails` |
| WA1-before, WA1-after, WA1-adjacent (neon's) | killed | `gstr_wa1_separator_beside_marked_run_variants` |
| M3, alignment checks the first token only | killed | `gstr_mf2_*`, `gstr_whitespace_outside`, `gstr_wa1_*` |
| **M4, monotonic split dropped** | **survived** | none (SF-b) |
| **M5, boundary end check dropped** | **survived** | none (SF-b) |
| M6, boundary start check dropped | killed | `gstr_adversarial_partly_covered_and_run_boundary` |
| M7, trailing unmarked part not flushed | killed | 4 gstr tests |
| M8, separator after a run dropped | killed | `gstr_whitespace_outside` |

Every mutant was reverted with `git checkout`.

## Kiln findings
None. All 52 pairs pass `clang++-19 -std=c++20 -fsyntax-only` on both sides. Every Slip partition matches clang -E. The gtest `Arg` origin and the splice location behave as designed; the work in both cases is on the G-str side.

## Files
Everything is in `/Volumes/AgentWork/slip-helper/.build/review-188/b/`:
- `zz_r188b.rs`: the probe tests
- `pairs/`: the pre/post files for each pair
- `mut.py` and `mut.log`: the mutation runner and its results
- `reg.log`: the regression run
- `zzb-final.log` and `zz-old.log`: this round's probe run and the first-review probe re-run
- `kg5.log`: the KG5 literal dump

The rev-188 worktree is clean and `/build/slip-helper/zz-188b` is removed.