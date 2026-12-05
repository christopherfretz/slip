**Verdict: FIX.** FR2 at 622621242 fixes every finding from re-check b. All of b's probes pass on the head, and the regression suites are green. But I found two new wrong answers (one silent miscompile in each of two classes) and one new crash on valid input.

- **WA-C1:** class D is not closed for identifiers that become macros.
- **WA-C2:** the new `opening_writes_inline` misreads a directive line as `inline`. Its reader is the known second reader (`Tokens::lex_starts`), which FR2 now leans on for a semantic decision.
- **MF-C1:** a hidden `#if 0` group plus a plain reopening of an inline namespace makes the planner abort with `inconsistent basis`, even when nothing moves. This is new in FR2.

Probe commits are `5fcb8c6f0` and `69a766848` in `/Volumes/AgentWork/slip-helper/slip/.worktrees/review-194c`, not pushed. The worktree sits on 622621242 with your g1 fix `a3b396587` cherry-picked (as `eabc077b5`). The test root `/build/slip-helper/zz-review194c` is removed. Logs and mutant tooling are in `/Volumes/AgentWork/slip-helper/.build/review-194/c/`.

## Findings

**WA-C1. A copied header whose identifiers become macros (class D: a copy means what its source meant).**
- Probes in `crates/slip_refactor/tests/zz_review194c.rs`, `zz_c_q2_class_d`:
  - d1: `namespace legacy::v1 { m(); #define v1 v2  s(); m2(); #undef v1 }`, policy `stay legacy::v1::s()`.
  - d1b: the same with a nested `namespace v1 {` opening.
  - d2: `#define NM(x) x` / `namespace legacy::NM(v1) {`, where an argument token becomes a macro.
  - d7: `#define NSX NS1` / `namespace legacy::NSX {`, then `#define NS1 v2` in the body.
- All four are accepted in round 0. The copies `} namespace legacy::v1 {` and `} namespace acme::v1 {` now expand `v1` to `v2`.
- clang++-19 `-std=c++20`, run by hand in `.build/review-194/c/clang/`: pre ok; post fails with "no member named 'v1' in namespace 'legacy'; did you mean 'acme::v1'?". So `s` silently lands in `legacy::v2`.
- Cause: `header_macros_change` collects names only from the header's expansions. When the header expands nothing it returns `false` before looking at any event.
- Fix direction: in the window, a define/undef/pop of *any* identifier the header spells, or that its expansions' replacement lists spell, must refuse. Read this from Kiln's record and the parse, not by re-lexing. The spec's class D row (`spec/migrate.md` `directive`) needs the same widening.

**WA-C2. The written-`inline` test reads across directive lines (class A, and a second reader FR2 now relies on).**
- Probes in `zz_c_q3_first_opening`:
  - f1: `a.h` has `namespace legacy { inline namespace v1 { s } }` (s stays). `b.h` has `namespace legacy {\n#define FI inline\nnamespace v1 { m } }`.
  - f1c: the same with the inline-first opening read-only, which goes through pass 1's `inline_reopening`.
- Both are accepted, so `acme::v1` is opened plain and is not inline.
- clang: pre ok; post fails with "no member named 'm' in namespace 'acme'; did you mean 'acme::v1::m'?".
- Cause: `opening_writes_inline`'s second test, `expanded_kinds_around(ext.full.lo, …).0`, takes the last token before `namespace` in the file's bytes. That comes from `Tokens::lex_starts`, which lexes `#define` lines as ordinary tokens, so it sees `inline`.
- That branch has no non-`zz` test (mutant C4 survives). Deleting it fixes f1 and f1c but breaks f7 (`namespace legacy::INL v1` with `#define INL inline`): accepted, and `legacy::s` is lost.
- Needed: Kiln's per-opening written-`inline` record, which is the feature request (worded correctly, see Q5), or a Kiln answer about the token actually preceding the opening in the stream the parser read.

**MF-C1. A mixed root with no mover anywhere aborts the planner (class C: every refusal cures; new in FR2).**
- Probes in `zz_c_q4_hidden_group_no_mover`. Shape: `b.h` has `namespace legacy {\n#if 0\nint hidden;\n#endif\nnamespace v1 { … } }`, where `v1` is a plain reopening of an inline `v1` in `a.h`.
  - h1 (every entity stays) fails with a driver error in round 0: "inconsistent basis: the opening at b.h:72 lands in `acme` with no mover to pin".
  - h2 (round 0 correctly refuses `inline_reopening` and pins m) hits the same error in round 1.
  - h3 (a root mover) hits it in round 1.
- Cause: the root is Mixed only because of the hidden group, so `opening_landing` sends the empty plain `v1` header to `acme`. The first-opening rule then needs movers, and kind 41 has none, so `Err`.
- The plain-namespace control (h4) is accepted. It rewrites the file although nothing moves; that is pre-existing churn from 09 §5.2.

**SF-C1. The hidden-group residue over-refuses with an impossible action.** Probe `k4-empty-if0-only-stayers`: a header holding a directive, plus `#if 0 // nothing #endif`, and only stayers.
- It gives `refuse(directive) pin none` every round, so it never converges, in a namespace with nothing to move.
- `hides_group` counts a group holding only a comment as hiding text. The note's first action ("add an observer that parses the group") is impossible for `#if 0`.
- "No pin cures it" is true. But keeping the root whole, as `hidden_group_with_unservable_stayer…` does, would be the correct answer here.

**SF-C2. Fail-closed gaps.**
- `header_macros_change` returns `false` when the header has no expansions *before* it checks `is_complete()`. A TRUNCATED or LOC_SPACE_EXHAUSTED record can drop exactly those expansions.
- `wrap_meta::foreign_uses` never checks `is_complete()`, and does nothing without a record. A missed foreign expansion means an owned macro gets renamed while it has other uses (N-B1).
- Mutant C1 (the completeness guard dropped) survives; no test can build an incomplete record.

**SF-C3. Untested branches (surviving mutants).**
- C4: the second branch of `opening_writes_inline` (see WA-C2).
- C2: the window's upper bound, `off < at`. A redefinition after the copy point refusing is never tested.

**N-C1. B4's byte check should be deleted.**
- Probe d4e writes `_Pragma("push_macro(\"X\")")` directly in the header bytes.
- With B4 applied it still refuses `directive` at a.h:3:1, through K7b's builtin row, and no non-`zz` test fails.
- The `_Pragma`/`__pragma` text match in `header_has_directive` is therefore a redundant second reader; drop that part. The `#`/`%:` part stays until design 10.

**N-C2. K1 is defence in depth.** I found no shape where the `plan_blocks` gate alone is what catches it. Whenever K1 would add a rename vote on a read-only path, either the `OtherMacro` refusal (R1c) fires or the fold's foreign refusal (K2) does. Keeping it is fine; it is not a reader.

## Answers

1. **Closed.** Every b probe passes except `zz_routine_macro_opening_rule4`, which b already ruled not a finding (amended rule 4). WB1–WB5, MF-B1, MF-B2 and N-B1 are closed for their shapes. Class D is not closed as a class (WA-C1).

2. **Class D.**
   - Depth-2 and depth-3 redefinitions (d3, d3b, including behind a `#pragma once` header) refuse.
   - push without pop is correctly accepted (d4a). Pop then redefine refuses (d4b). A push/pop pair restoring the same definition over-refuses, which is acceptable (d4c). A `_Pragma` pop in the body refuses (d4d).
   - A redefinition in one `-D` view refuses (d5). A header macro that differs only by view still copies (d5b).
   - `__FILE__` refuses (d6a). `__COUNTER__` refuses `macro_body` (d6b). `__has_include` cannot appear in a header (it is legal only in `#if`).
   - A nested expansion that is redefined refuses (d8). Argument tokens that change meaning do not refuse (WA-C1). Incomplete records: SF-C2.
   - The window walks outward through inclusions correctly. `plan_wrap` errors if the chain spans files, so the copy point is always in the opening's file.

3. **First-opening rule.**
   - Different unit orders (f2) and a first opening in one observer only (f3) converge correctly. So does an inline header included only under a condition (f3b).
   - The rule is sound, but its `wrote` input is wrong (WA-C2), and it crashes on a hidden-group root (MF-C1).

4. **Keep-whole.**
   - Nested hidden groups (k2) are correct. A `conditional_split` in one observer cures (k5, k5b). Movers in a member-level `#include` cure (k1). Groups holding only a `static_assert` or `#define` are seen as parsed (k3, k3b).
   - The residue is uncurable by pins, but the named action is not always possible (SF-C1).

5. **Class A.**
   - `OpeningWriter` decides every *writer* question.
   - `opening_writes_inline` reads through `Tokens`. That is the same known reader (`lex_starts`), not a new one, but FR2 now bases a semantic decision on it, and it fails (WA-C2).
   - Propagating `NamespaceData::INLINE` is intended: Kiln's `spec/sema.md` says "the extension takes the first definition's inlineness". So the feature request ("not a defect: a per-opening record of the written `inline`") is worded correctly.
   - K1 and K1m agree on every shape I tried.

6. **The two survivors.** Delete B4's byte check (N-C1). Keep K1 (N-C2).

7. **Cure loop.**
   - `macro_body`, `crossing`, `directive` and `conditional_split` converge on every probe.
   - `inline_reopening` hard-errors in the cure round on h2 and h3 (MF-C1).
   - `directive` with `pin none` never converges on k4 (SF-C1).
   - The b3 two-round shape converges (in `fr2_mutant_kills`).

## Finding-to-test table

| Finding | Non-`zz` test | Fails without the fix (mutant) |
|---|---|---|
| WB1 (q2b, q2b3) | `class_a_owned_macro_rename_asks_the_writer` | K1m |
| N-B1 (q4j) | `class_a_owned_macro_rename_asks_the_writer` | K2 |
| WB2 (q3a) | `class_b_c_keep_whole_comes_from_the_basis`, `hidden_group_with_unservable_stayer_keeps_the_root_whole` | C6, K3, K3b |
| WB3 (q3b) | `class_b_c_keep_whole_comes_from_the_basis`, `fr2_mutant_kills` | K4 |
| WB4 (q3g) | `class_c_first_opening_rule_cures` | K6, K6b |
| MF-B1 (q3d) | `class_c_first_opening_rule_cures` | K6 |
| WB5 (q4a, q4c) | `class_d_copied_header_means_the_same`, `fr2_mutant_kills` (q4l) | K7, K7c, K7d, K7e |
| MF-B2 (q4d) | `class_d_copied_header_means_the_same` | K7, K7b |
| SF-B1 | `sf_b1_surviving_mutants_are_killed`, `fr2_mutant_kills` | present; B1/B2/B5/B6 not re-run by me |
| SF-B2 | `slip_model` `pins.rs` `sections_45_46_47_in_order_and_refused_in_the_wrong_shard_kind` | passes |

No finding from re-check b lacks a test.

## Mutants (20; each applied alone, then restored and checked clean)

| Mutant | Result | Non-`zz` killer |
|---|---|---|
| K1 | survives | none (redundant guard, N-C2) |
| K1m | killed | `class_a_owned_macro_rename_asks_the_writer` |
| K2 | killed | `class_a_owned_macro_rename_asks_the_writer` |
| K3 | killed | `class_c_every_refusal_cures`, `f3_no_mover_keeps_the_root_whole`, `hidden_group_with_unservable…` |
| K3b | killed | `class_c_every_refusal_cures`, `hidden_group_with_unservable…` |
| K4 | killed | `fr2_mutant_kills` |
| K6 | killed | `class_c_first_opening_rule_cures`, `f6_inline_namespace_split_refuses_and_cures` |
| K6b | killed | same as K6 |
| K7 | killed | `class_d_copied_header_means_the_same`, `fr2_mutant_kills` |
| K7b | killed | `class_d_copied_header_means_the_same` |
| K7c | killed | `class_d_copied_header_means_the_same` |
| K7d | killed | `class_d_copied_header_means_the_same` |
| K7e | killed | `fr2_mutant_kills` |
| B4 | survives | none (redundant reader, N-C1) |
| C1 (`is_complete` guard dropped) | survives | none (SF-C2) |
| C2 (window ignores the copy point) | survives | none (SF-C3) |
| C3 (`hides_group` ignores nested openings) | killed | `fr2_mutant_kills` |
| C4 (`opening_writes_inline` second branch dropped) | survives | none (SF-C3, WA-C2) |
| C5 (`unservable_stayer` ignores `conditional_split`) | killed | `class_c_every_refusal_cures`, `hidden_group_with_unservable…` |
| C6 (kind 41 never written) | killed | `class_b_c_keep_whole_comes_from_the_basis`, `fr2_mutant_kills` |

K5 is not in the table: I couldn't map it to one code site, so I didn't run it.

## Regressions (unfiltered, all exit 0)

- **`slip_refactor`:** `--lib` 10; `relocate_blocks` 23; `relocate_fold` 37; `relocate_render` 91; `relocate_wraps` 12; `relocate_wraps_fr1` 15; `relocate_wraps_fr2` 8; `rename` 82.
- **`slip_reduce`:** `fold` 43; `pins` 4.
- **`slip_model`:** `pins` 5; `migrate` 7; `edits` 54. Re-check b's shard probe passes too.
- **`slip_cli`:** `pitfalls` 21 of 21; `g1` 12.