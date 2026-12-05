**Verdict: FIX.** WP-194 FR1 (head 91f07defd) is not yet fit as trusted base. It closes the shapes from the first review, but one of its own changes caused a regression (WB1), it turned a non-convergence into a silent wrong answer (WB2), and its F3, F5 and F6 bug classes are still open. Five findings are wrong behaviour; I also found one F6 over-pin (MF-B1) and one ABI-only miscompile (MF-B2).

Probe commit: **4aaaf074e**, in worktree `/Volumes/AgentWork/slip-helper/slip/.worktrees/review-194b`, not pushed. It holds:
- `crates/slip_refactor/tests/zz_review194b.rs`: probes q2a–q2p, q3a–q3g2, q4a–q4j. Each probe runs the cure loop up to 4 rounds and compiles the input and output in every view with clang++-19 `-std=c++20`.
- `crates/slip_refactor/tests/zz_review194b_old.rs`: the first review's probes, ported to this head.
- `crates/slip_model/tests/zz_review194b_shard.rs`: the shard section 45/46/47 probe.

No Kiln reproduction is needed; every finding is in Slip. I removed the test root `/build/slip-helper/zz-review194b` and the comparison worktree. All sources match `orig.sha` and `git status` is clean.

## Findings

**WB1 – regression from FR1 (class A: one writer predicate).** Probes q2b and q2b3.
- `dep/cfg.h`: `#define RO_BEGIN OWN_BEGIN`
- owned `a.h`: `#define OWN_BEGIN namespace legacy {` … `OWN_BEGIN m() }` … `RO_BEGIN s() }`, policy `stay legacy::s()`.
- Result: the plan is accepted and the output has `#define OWN_BEGIN namespace acme {`, so s moves silently.
- Clang on the output: "use of undeclared identifier 'legacy'" at `legacy::s()`. The same probe passes at c3e794c3f.
- Cause: `chain_owned` classifies the RO_BEGIN path as OtherMacro, so it drops out of the kind-40 `owned_macro_sites`. But the owned-macro-body renaming in `blocks.rs` still renames the owned definition, because it only checks who owns the file holding the definition.
- q2b3 (the RO block also holds mover m2): refuse(macro_body) at a.h:7:1 with pin `legacy::m2()`. The next round is accepted and both s and m2 move. The pin set leaves out m, the mover whose expansion does the renaming, so the cure does not cure.

**WB2 – class B to C; FR1 turned a non-convergence into a silent wrong answer.** Probe q3a.
- `h.h`: `namespace legacy { t(); #ifdef A m() #else PRE s() #endif }` with `PRE` = `static_assert(true); inline int`. Views: a.cpp with `-DA`, b.cpp without.
- Result: accepted, and s moves to acme in view B.
- Clang (view B): "no member named 's' in namespace 'legacy'; did you mean 'acme::s'".
- Old base: refuse(crossing), pin none.
- Cause: the keep-whole decision comes from one unit's parse (view B has no movers there), while the multi-view basis says Mixed.

**WB3 – class C: refusals that never cure.** Probe q3b.
- `#ifdef A m #else t #endif` plus `#ifndef A PRE s() #endif`, same two views.
- Result: refuse(contested) at h.h:2:11 with pin none, every round, so it never converges (old base: crossing, pin none).
- The variant compiles in both views. This contradicts the handback's claim that plain divergence was not seen in a compiling variant, and shows the `push_refuse` empty-pins invariant does not hold end to end.

**WB4 – F6 class not closed (also fails on the old base).** Probe q3g.
- `a.h`: `namespace legacy { s(); inline namespace v1 {} }`; `b.h`: `namespace legacy { namespace v1 { m() } }`.
- Result: accepted, and `acme::m` fails: "did you mean 'acme::v1::m'".
- Cause: the code's `staying` list leaves out owned openings that hold no stayer, so the empty inline opening is not counted. Spec row 35 ("while one of its openings moves") would refuse this shape.

**WB5 – F5 class D not closed (pre-existing).** A header copy that contains a macro invocation only means what the source meant if the macro state is unchanged at the copy point.
- q4a: `namespace legacy PUSHX {` where PUSHX is `_Pragma("push_macro(\"X\")")`. After the rewrite, `static_assert(X == 1)` fails with "'2 == 1'".
- q4c: `#define SEP ::` / `namespace legacy SEP v1 {` then `#undef SEP` / `#define SEP` inside the body. The output fails with "expected '{'".
- FR1 does fix the digraph directive case (q4b now refuses).

**MF-B1 – the F6 deviation over-pins (fail to cure).** Probe q3d.
- Inline opening holds {s, a1, a2}; a plain opening holds m; policy stays s.
- Round 0 pins m; round 1 pins a1 and a2; in the end nothing moves.
- A hand-built image with no refusal compiles and binds (`legacy::v1::s`, `acme::v1::{a1, a2, m}`; scratch in `/Volumes/AgentWork/slip-helper/.build/review-194/b/q3d`).
- Suggested rule: the first opening of the namespace in each target, in TU order, writes `inline`.

**MF-B2 – ABI-only silent change (class D).** Probe q4d.
- `namespace VIS legacy {` with VIS = hidden visibility, then VIS redefined to `[[deprecated]]` inside the body.
- The copy compiles but silently changes visibility.

**SF-B1.** Untested paths; these mutants survive:
- B1: the writer predicate ignores the closing brace.
- B2: the writer join on nested-form chain openings.
- B5: `name_copy_range` no longer checks that the copied bytes equal the macro name.
- B6: F6 not-owned openings no longer counted as staying.

**SF-B2.** Shards: there is no committed test for sections 45, 46 and 47 coexisting in order. Only my zz probe covers it.

**SF-B3.** The rule-2 follow-up package is recorded too thinly to be picked up alone. It needs the shape, the spec rows and a test list.

**N-B1 – pre-existing, WP-193/195 scope.** Probe q4j: an owned `NSNAME` macro also used elsewhere (`NSNAME::s()`). Renaming its definition rebinds that use to `acme::s`, which fails to compile.

## Answers

**Q1.** All seven findings and the SFs have their reproductions as non-zz tests, and each test fails without the fix (shown by the mutants below). The first review's probes `zz_f1`–`zz_f6` pass on the head and every `zz_cures` case converges. Classes A, D and F6 are not closed (WB1, WB5, WB4).

OpeningWriter is **not** the only writer predicate. The owned-macro-body renaming in `blocks.rs` (definition-file ownership only) and `opening_wrote_inline_keyword` (final spelling location) still decide independently, and WB1 is the result.

Finding-to-test table (tests are mostly in `crates/slip_refactor/tests/relocate_wraps_fr1.rs`):

| Finding | Test(s) | Mutant(s) that fail it |
|---|---|---|
| F1 | `class_a_one_writer_predicate_for_m4`, `fold_n3_owned_macro_braces_refuse_nothing`, `fold_w2_n3_macro_openings_and_braces` | R1b, R1a |
| F2 | `f2_owned_macro_block_wraps_one_run_from_the_fold`, `class_b_runs_come_from_the_fold`, `move_owned_macro_block_name_votes` | R2 |
| F3 | `f3_no_mover_keeps_the_root_whole`, `class_c_every_refusal_cures` | R3b, R3c, B3 |
| F4 | `f4_inexact_owned_macro_header_refuses`, `class_d_wraps_write_only_the_sources_bytes` | R4a, R4c |
| F5 | `f5_directive_in_header_refuses`, `class_d_wraps_write_only_the_sources_bytes` | R5, B4 |
| F6 | `f6_inline_namespace_split_refuses_and_cures` | R6 |
| F7 | `routine_rule1_avoids_empty_blocks_at_any_depth`, `routine_rule4_read_only_macro_refuses_owned_exact_wraps_inexact_refuses` | R7c, R7a |
| SF (N3) | `owned_macro_inline_header_respelled_with_inline` | N3 |
| SF (M9) | `p04c_owned_inline_macro_gets_the_full_wrap_exactly` | M9 |

**Q2.** q2a–q2p cover nested owned macros, paste and `__VA_ARGS__`/`__VA_OPT__` forms, object-to-function-like macros, per-view ownership, and nested-form roots with the stayer first or last. All are correct except q2b and q2b3 (WB1).

**Q3.** The keep-whole (M2) path fails in q3a and q3b (WB2, WB3). The `nested_opening` exception holds. The F6 deviation fails to refuse in q3g (WB4) and over-pins in q3d (MF-B1). q3c, q3e, q3f and q3g2 behave correctly.

**Q4.** `header_exact` and `name_copy_range` hold on comments, line splices, attributes in both positions, a header spanning `#if`, and `#` inside a block comment (q4e–q4i). They fail on macro-state changes (WB5, MF-B2). The bytes check in `name_copy_range` has no test (B5).

**Q5.** Rule 1 is implemented at every level (Avoid, File writers only). Rule 4 is amended and implemented through `not_owned`; the first review's probe now returns Wrap for an owned macro in the same file, which the amended rule allows, so that is not a finding. The rule-2 amendment is honest and the mapping table is present, but the follow-up package is thin (SF-B3).

**Q6.** The merge is correct: section ids 45 relaxed, 46 pins, 47 cmdline_skipped, and SECTION_NAMES has 27 entries. My probe confirms a verify shard with 45+47 and a map shard with 46 round-trip through binary, JSON and dump. A container with 45, 46 and 47 spliced into a verify shard is refused in both binary and JSON. The missing committed test is SF-B2.

**Q7.** 20 mutants run (14 from FR1's table, 6 of my own); 16 killed by non-zz tests, 4 survive. R7a needed its pattern re-pointed for rustfmt. Every mutant's source was restored exactly.

| Mutant | Result | Non-zz test(s) that fail |
|---|---|---|
| R1b | killed | `class_a_one_writer_predicate_for_m4` |
| R3c | killed | `class_c_every_refusal_cures` |
| R4c | killed | `class_d_wraps_write_only_the_sources_bytes` |
| R6 | killed | `f6_inline_namespace_split_refuses_and_cures` |
| R7c | killed | `routine_rule1_avoids_empty_blocks_at_any_depth` |
| R1a | killed | `fold_n3…`, `fold_w2_n3…`, `class_a…`, `routine_rule4…` |
| R2 | killed | `move_owned_macro_block_name_votes`, `adv_macro_members_crossing_and_owned_macro_blocks`, `f2…`, `class_b…`, `class_c…` |
| R3b | killed | `f3_no_mover_keeps_the_root_whole`, `class_c…` |
| R4a | killed | `f4…`, `class_d…`, `class_c…` |
| R5 | killed | `f5_directive_in_header_refuses`, `class_d…` |
| R7a | killed | `routine_rule4…` |
| M9 | killed | `p04c_owned_inline_macro_gets_the_full_wrap_exactly` |
| N3 | killed | `owned_macro_inline_header_respelled_with_inline`, `routine_rule4…` |
| B1 (writer predicate drops the closing brace) | **survived** | – |
| B2 (nested-form writer join dropped) | **survived** | – |
| B3 (no root fallback for nested-block pins) | killed | `class_c_every_refusal_cures` |
| B4 (`_Pragma` in a header not refused) | killed | `class_d_wraps_write_only_the_sources_bytes` |
| B5 (`name_copy_range` bytes check dropped) | **survived** | – |
| B6 (F6 not-owned openings not counted as staying) | **survived** | – |

**Q8.** All regression suites pass unfiltered: slip_refactor, slip_reduce and slip_model exit 0, and the CLI pitfalls suite passes 21 of 21.

Logs, mutant tooling and results are in `/Volumes/AgentWork/slip-helper/.build/review-194/b/` (old-base comparison in `old-base.log`, mutant tooling and results in `mut/`).