# WP-194 fix round 4, re-check e: verdict FIX

Round 4 is narrowly correct: v8 is fixed, its findings now have tests and every regression suite passes. Q1's class is still open, though, and there are two silent wrong images that round 4 did not introduce.

Head: `4869c9721`. My probes are in worktree `/Volumes/AgentWork/slip-helper/slip/.worktrees/review-194e`, committed locally and not pushed (`200d9ec38`, `a881923a7`, `c6824bcf3`, `484806d6d`). Scratch is `/Volumes/AgentWork/slip-helper/.build/review-194/e/`. I removed the test root `/build/slip-helper/zz-review194e`.

## Findings, ranked

### WA-E1 (fix): `opening.rs` `opening_run` is 193's WA-I1, reproduced on 194's head
**Bug class:** a reader decides by FileId that a run sits in one inclusion. It has no `same_entry_distance` check and no record-gap check.

**Probes** (`zz_review194e_i1.rs`, 193's shapes ported; rule `a::a::legacy => a::a::acme`):
- **i1f:** converges in round 1 with no refusal. `b.h:3` becomes `acme { … }`. The second inclusion actually spells `namespace a::inline a::legacy` (plain `legacy`, inline only by extension), but the reader takes `namespace a::inline` from the first inclusion's `#define` body and reads it as written-inline. clang++-19 rejects the post-image: `static assertion failed due to requirement 'g(0) == 2'`. The pre-image compiles.
- **i1g:** the same shape with `stay a::f()`: same wrong image, same clang error.
- **i1h:** plain root, `legacy => acme`. `b.h:3`'s `legacy` is both the namespace name (second inclusion) and the base class `other::legacy` (first inclusion). The rename edits it, giving `__is_base_of(other::legacy, other::S)` failed and `use of undeclared identifier 'legacy'`.
  - This one goes beyond the inline reader: it is "one spelled byte range, two inclusions, two meanings", and the edit is made without seeing the other meaning.
- **i1d:** fails closed (`refuse(include_split)`), and is fine.

**Record-gap check.** It is missing, confirmed by reading the code. `opening_inline` (opening.rs:518–565) uses `pp.defs()` without checking `pp.gaps()` for RESTORED or IMPORTED, or `pp.scope().is_full()`. 193 has that guard in `MacroNames::of` (193 blocks.rs:1114). A PCH or module definition would pass the (macros) check vacuously. I could not probe a PCH in this harness.

**Fix:** fail closed now:
- Use `Unclear` unless `sm.same_entry_distance(lo, name)` is `Some`.
- Use `Unclear` on RESTORED, IMPORTED or a non-Full scope.

Delete the reader when Kiln's per-opening written-inline record lands. i1h needs its own guard, or a Kiln record of every inclusion's reading of an edited range.

### MF-E1 (fix): Q1 class not closed; some refusals pin from one observer though the cure is global
**Bug class:** "every refusal cures". `moverless_opening_pins` takes this unit's root movers when there are any, and asks kind 41 only when there are none. Ruling 1 says the pins come from the basis, over every observer. The 1c path with local movers (`wrap.rs:1690`) pins only this unit's opening movers.

**Probes** (`zz_e_q1_class_c`, `_clang`, `_more`): each converges in 3 rounds; fr4's own tests assert at most 2.
- **E6 / e6c:** round 1 is `refuse(inline_reopening) b.h:4:1 pin legacy::x()`, which does not cure. Round 2 pins `legacy::v1::m()`.
- **E9 / e9c:** pins m, then n.
- **E12** (root movers x and y split across observers): pins y, then x and m.

clang++-19 accepts every view of every final image. e6m and e6x show that both {x, m} are needed, so the cure is exactly kind 41's root movers.

**Fix:** candidate FIXE always unions this unit's pins with `basis_root_movers` (in `moverless_opening_pins` and in 1c).
- E6, E9 and E12 then cure in one round, and E1–E11 stay correct.
- All seven `slip_refactor` suites stay green (lib, `relocate_blocks`, `relocate_fold`, `relocate_wraps` through `_fr4`).
- Only e6's old first-round expectation changes.

### SF-E2 (needs a ruling): W2 `nested_opening` emits `pin none` but pins cure it
This is pre-existing (WP-193 FR1 ruling 3) and inside the emitter audit's scope. `blocks.rs:642` passes `mover_keys` as subjects and `Vec::new()` as pins.
- **w2a** (inline root, `--to acme::v2`, Mixed): `pin none`, no convergence. With s and m pinned it ends `Refused` (no edit), clang ok.
- **w2b** (`[[deprecated]]` via a macro only under `-DA`): `pin none` at `a.h:7:1`. Pinned, it is clang-ok in both views.

FIXW2 (pins = the movers) cures both. Its only failure is the test that asserts `pin none`: `fr1_w2_p04b_…`, whose p04b expects `pin none`. The audit's own note ("no pin short of keeping its whole root cures") describes a cure, which contradicts the WD4 invariant. Changing it needs a ruling that reverses 193's ruling 3.

### SF-E3: the record gap in `opening_inline`
See WA-E1. Listed separately because it is a different defect class: a Kiln record with gaps is read as complete.

### N findings
- **N-E1, v8 (Q3):** round 4 is right. On pre-round-4 code (44a7b7d43's src) v8 is `Accepted` with a wrong image: clang says `non-inline namespace cannot be reopened as inline` (zz `q3-v8`). On the head it refuses with `pin legacy::x()`, then ends `Refused` (no edit), so it converges in 2 rounds.
  - It is an over-refusal only against a hypothetical planner that wraps the empty opening's header into legacy. There is no smaller pin-only cure (e6m).
- **N-E2, surviving mutant ME7:** kind 41 truncated to the first root of each file. No fr4 test or zz probe kills it. Suggested test: two renamed roots in one file, the second root's culprit moverless in its observer.
- **N-E3, digraph bodies:** e13, e13b and e13c (`namespace legacy <% … %>`) fail closed as `refuse(macro_body)`. That reason is misleading because there is no macro. Their pin sets keep the whole namespace.
- **N-E4, kind 41 cost (Q2):** see below. A possible trim: write kind 41 only for roots that hold a nested or reopened opening, which are the only ones the 1a/1c rules can need.

### FU (fix-up infrastructure), all pre-existing, none added by round 4
| Code | Kiln record it implies | Fails closed? |
|---|---|---|
| `opening.rs` `opening_run` + `run_tokens` + `opening_form` (ledger row 37) | written-inline bit or `inline` keyword Loc per namespace declaration (Kiln WP-3840, requested early) | Not fully: WA-E1 |
| `opening.rs` `header_bytes_plain` (row 60) | dropped attribute-specifier record | Yes |
| `opening.rs` `header_has_directive` + `lex_slice` (fresh Lexer at Cxx26) | pp directive record by file range | Mostly (true when unreadable) |
| `blocks.rs:1088` `header_has_attribute_tokens` (re-lex for W2) | same attribute record | No: false when `add_virtual` fails |
| `wrap.rs` `run_boundary_tokens`, `first_token_hi` (re-lex file slices) | per-file token spans | Mostly |
| `wrap.rs` `next_line_after_directive`, `is_only_ws_and_comments`, `only_ws_between` (hand byte scanners deciding comments, splices and line ends: second readers) | comment and directive spans, logical line ends | Mostly (None/false) |
| `wrap.rs:2526` `opening_body_bounds` (peeks for `{`/`}` bytes) | brace token Locs on the body | Yes in probes (e13), via the misleading `macro_body` |

**Q7:** round 4's diff adds no byte or token reading. The only `as_bytes` in it are in tests.

## Q5: the LLVM fold failure is in main, not in 194 or the Kiln bump
Fold over `lib/Support/TypeSize.cpp` alone (`zz_q5_fold`), release build:

| Commit | Kiln | Result |
|---|---|---|
| main `d90741265` | fba458ceb | FAIL `unit_unknown … llvm::details::operator-` |
| main `e01478727` | fba458ceb | FAIL (same) |
| head `4869c9721` | fba458ceb | FAIL (same) |
| 194 pre-merge `b09c7c15c` | fd3b10ed | FAIL (same) |
| `a7885814e` (WP-175 FR12 merge) | fd3b10ed | unit refused earlier in facts (`overlapping_members` in Alignment.h), so the fold never sees it |

- The `MoverUnknown` check came in `f9091278c` (WP-175 FR6), which reached main with `a7885814e`.
- `git bisect`'s first bad commit is `a85bee8c7`, "WP-175 blocker C1: an elaborated redeclaration … recorded at that member's spans". That commit fixed the Alignment.h `overlapping_members` refusal, which had been hiding this one.
- **Range:** latent since `a7885814e`, visible since `a85bee8c7`; nothing in Kiln fd3b10ed→fba458ceb or in WP-194 is involved. I did not fix it.

## Q2: kind 41 cost and determinism
lib/Support with TypeSize.cpp excluded: 141 units, 11 skipped with errors.
- **Basis:** 164,908 bytes on the head against 135,702 with mutant MF1 (kind 41 for Mixed roots only, as before round 4). That is +29,206 bytes, +21.5%.
- **Time and memory:** fold time is about 0.1 s in both; peak RSS 1.16–1.35 GiB.
- **Determinism:** reversing the observer order gives a byte-identical basis (same `ids_digest`). The code is BTreeSet-built, ordered by `open_offset`, so the basis is the same function of the plan for every observer.
- **Refusals:** the m4 counters show `refused` = 0 for both m1a and m1b.

## Q4: over-refusal
- **LLVM:** zero. The only inline namespace under llvm is `SharedLiveDebugValues` (one opening) and there is no `acme`, so neither 1a nor 1c fires.
- **Smaller pin set:** e6m and e6x show that both the root's other movers and the opening's movers are needed. The minimal pin-only cure is kind 41's root-mover set, which the basis already holds and so is decidable from it. Anything smaller needs a wrap instead of a pin.

## Q6: each finding and the non-zz test that fails without its fix
| Finding | Killing test (relocate_wraps_fr4) |
|---|---|
| MF-D1 | `class_c_moverless_observer_pins_from_the_basis` |
| SF-D1..D3 | `class_d_mutant_shapes_refuse_then_cure` |
| SF-D4 | `class_c_pin_none_only_without_a_mover_in_the_basis` |
| Q7 (user action) | `class_c_user_action_cures` |
| v8 | `pass1_moverless_opening_refuses_where_it_lands_in_acme`, `pass1_pin_none_only_without_a_mover_in_the_basis` |

## Mutants
| Mutant | Killed by |
|---|---|
| Q4a | `class_c_pin_none_only…` |
| Q4b | `class_c_moverless_observer…`, `class_c_nothing_to_move…`, `class_c_pin_none_only…` |
| MF1, MF2 | `class_c_moverless_observer…`, `pass1_moverless…` |
| MJ | `pass1_moverless…` |
| MJc | `class_c_moverless_observer…`, `class_c_nothing_to_move…` |
| P1 | `pass1_moverless…`, `pass1_pin_none_only…` |
| D1, D2, D5 | `class_d_mutant_shapes_refuse_then_cure` |
| ME3 (own: refuse whatever the landing) | 5 tests (`adv_inline…`, `class_a…`, `f6…`, `pass1_moverless…`, `sf_b1…`) |
| ME5 (own: Mixed lands only in legacy) | `class_c_nothing_to_move…` |
| ME6 (own: wrong no-pin note) | `pass1_pin_none_only…` |
| **ME7 (own: kind 41 first root only)** | **survives**, zz probes too (N-E2) |

## Q8: regressions, all pass, unfiltered
| Crate | Suite | Result |
|---|---|---|
| `slip_refactor` | `--lib` | 13 |
| | `relocate_blocks` | 23 |
| | `relocate_fold` | 37 + 1 ignored |
| | `relocate_render` | 91 |
| | `relocate_wraps` | 12 |
| | `relocate_wraps_fr1` | 15 |
| | `relocate_wraps_fr2` | 8 |
| | `relocate_wraps_fr3` | 4 |
| | `relocate_wraps_fr4` | 6 |
| | `rename` | 82 + 2 ignored |
| `slip_reduce` | `fold` | 43 |
| | `pins` | 4 |
| `slip_model` | `pins` | 5 |
| | `migrate` | 7 |
| | `edits` | 54 |
| `slip_cli` | `pitfalls` | 21 |
| | `g1` | 12 + 1 ignored |

Re-check d's 10 probes all pass on the head. Of Q1's other shapes, E1 (four observers), E2, E3 (read-only header), E4a and E4b (culprit through another file or a macro), E8, E10 and E11 are correct, converge, and clang accepts every view.

## For the fix round
1. **WA-E1 / SF-E3 (class: a FileId comparison and a record read without its gaps):** require `same_entry_distance` in `opening_run`, and give `Unclear` on RESTORED, IMPORTED or a non-Full scope. Port i1f, i1g and i1h as permanent tests. i1h needs its own guard (an edit whose bytes another inclusion reads differently).
2. **MF-E1 (class: pins taken from one observer):** apply FIXE in both 1a and 1c. Make E6, E9 and E12 permanent tests that cure in one round.
3. **SF-E2:** ask the coordinator for a ruling on W2 `pin none`, and apply FIXW2 if it reverses 193's ruling 3.
4. **N-E2:** add a test that kills ME7.