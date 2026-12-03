**Verdict: FIX.** There is no V finding, but this round has two P2 findings and one P1. Regressions are all green. Probe commit: `02fd7a6cd`, local only and not pushed. It sits in `/Volumes/AgentWork/slip-helper/slip/.worktrees/review-194f` as four commits on top of `9f4f3217f`, and they touch test files only.

## Findings, ranked

**P2-1: residual pass 1 takes up to three rounds to cure. This is the FIXE class again.**
- **Probe:** `zz_q3_pass1_residual`.
- **Shapes:**
  - p1ra: the read-only first declaration is inline, the unit has local movers, and the other observer has none.
  - p1rb: the same, with a root mover in the other observer.
  - p1rc: two openings.
- **Proof:**
  - p1ra takes 3 rounds: pin `legacy::v1::m()`, then pin `legacy::v1::n()`, then accepted.
  - p1rb takes 3 rounds: pin `m`, then pin `legacy::w()`.
  - p1rc takes 2 rounds.
  - Every refusal note says `kiln/written-inline`.
- **Cause:** pass 1a pins only the opening's local movers. It does not take the union with `basis_root_movers` that `moverless_opening_pins` and 1c already take.
- **Fix, tested:** the FIXP1 patch is in `.build/review-194/f/mut/mutate.py`. With it, all three shapes cure in one round. The `zz` probes and `relocate_wraps`, `_fr1` to `_fr5` and `relocate_blocks` all pass (0 failed).
- **Needed test:** p1ra, p1rb and p1rc as `class_e` variants that must cure in one round.
- **For you:** this may meet revisit trigger (b), since FR5 claimed the FIXE class closed. It is P2, not a wrong answer, so that call is yours.

**P2-2: two re-blessed dead ends.** `q3f` (`_fr2`) and the `_fr4` none-user case each moved from "accepted, clang ok" to a `pin none` refusal.
- No pin and no user action cures either one, which breaks the design rule that a refusal names a pin set that cures.
- The handback disclosed it. A planner cure exists: don't rename a root the basis lists no mover for.
- **Needed test:** both cases must converge, either to accepted or to a curing refusal.

**P1-1: `MultiRead` ignores `#embed`.**
- **Probe q2f:** `a.cpp` includes `b.h` and also `#embed`s it. The plan is accepted and `b.h` is renamed. Clang then fails `static_assert(sizeof(data) == 63)`, and `slip verify` rejects the image (`not_parsed`).
- **Probe q2g:** same as q2f, but the embed and the include are in different TUs. Same result: accepted, then rejected by clang and by verify.
- **Cause:** `slip_kiln::inclusions` lumps `Embedded` into `Other`, and `MultiRead` only counts `Entered` and `Imported`.
- **Fix:** an edited file that any observer embeds must refuse, whether in the same TU or another. Give `Embedded` its own outcome in slip_kiln, or get it as a Kiln record, rather than patching around it in Slip.
- **Needed test:** q2f and q2g as non-`zz` tests.
- You said `MultiRead` will be replaced by the 193-K2 `ReadingFact` guard. That guard needs to cover embeds, q2g's cross-TU form included.

## Lower classes

**P3: over-refusal.**
- V25 and q3e (re-blesses).
- Most fr4/fr5 cure loops end with everything pinned, i.e. an identity image. That makes verify mostly vacuous on those images.

**FU / second reader.** No new byte peeks in the diff; `members.rs` and `opening_body_bounds` are unchanged.
- **q8a** (a file header with `LB`/`RB` macro braces) refuses as `macro_body` with the correct label.
- **q8b** (only the `}` comes from a macro) is accepted and the driver's clang checks pass.
- So the N3 relabel test (`opening_writer == File`) did not mislabel either shape.

**MF: mutants that survived** (the needed tests follow from each):
- **R1:** `MultiRead` fails open on an incomplete record. Needs a `--lib` test on a synthetic record with `incomplete` set.
- **R2:** the blocks guard ignores a multi-read macro-definition file. Needs an opening written by a macro defined in a file read twice.
- **R3:** `MultiRead` drops `Imported`. Needs a planner-level test with header-unit rows; G1 refuses module flags upstream, so the CLI can't reach it.

**SF.**
- `MultiRead` does not fail closed on RESTORED or IMPORTED gaps in the inclusion record. Only TRUNCATED, LOC_SPACE_EXHAUSTED, a non-full scope and an unplaced skipped include set `incomplete`.
- q2e, a Kiln defect that fails closed: `#include "b.h"` followed by `#import "b.h"` with no guard. Kiln reports "redefinition of 'm'"; clang accepts because the import is skipped. This one goes to kiln-helper.

**N.**
- G2's "equivalent" claim holds. `plan_blocks` refuses the same root, the edit set is atomic, and after the cure the root is all stayers. It is dead code with no test.
- `relocate/members.rs:1555` (`unit_unknown: overlapping_members`, from WP-175) refuses the whole libc++ TU at `__memory/pointer_traits.h:43`. There, `_LIBCPP_CLASS_TRAITS_HAS_XXX(...);` gives member spans 1614..1666 and 1614..1667. This is outside FR5.

**Q1: the `written_inline` premises are clean.** Every shape matched clang, and no answer was a wrong `Plain` or `Inline`:
- two-file include orders, and a header included by one TU only;
- macro-written openings, including libc++'s macro shape;
- the nested form `a::inline b`;
- a namespace first declared inline in a dependency;
- inline-set extensions, anonymous inline namespaces, `extern "C++"`, and the `__atomic` case.

**Q2: other multi-read spellings are caught.** These all refuse `include_split`, cure to identity, and verify:
- `./b.h`, `sub/../b.h`, a relative `inc/` spelling;
- `-include` followed by `#include`.

PCH and module flags are refused by G1 before planning.

**Q5:** no P1 or V on the converged images of `relocate_wraps_fr4.rs` and `relocate_wraps_fr5.rs`. The three non-identity images (v10, ne2, ne2b) were Verified.

**Q6:** the 32 `inline_reopening` → `inline_mismatch` relabels (31 test lines plus 1 fixture) keep the same spans and pins.

**Your extra probe: cross-observer body tiling (`zz_q10_cross_observer_tiling`).** One view reads two members where the other reads one. 194's wraps land correctly in both views (`-DA` and none) on all five shapes, and verify returns **Verified** on all five non-identity images:
- **k1a:** a stayer under `#ifdef`, between two movers. Accepted in one round; the wrap closes and reopens inside the `#ifdef`.
- **k1b:** `#ifdef`/`#else`, with a stayer in one branch and a mover in the other. Accepted in one round.
- **k1c:** one macro token that writes two members in one view and one in the other. Refused `mixed_expansion`, pin `m2`, then accepted.
- **k1d:** a macro-written `extern "C++"` block, two members against one. Same cure as k1c.
- **k1e:** a written linkage block with an `#ifdef` stayer inside. Refused `linkage_block`, pin `m2`, then accepted.

So the WA-K1 assumption holds for 194's planner on these shapes.

## Mutant table

| Mutant | Result |
|---|---|
| K1 plain arm → Unknown | KILLED (3 tests, e.g. `non_inline_entity_is_plain_at_every_opening`) |
| K2 inline arm → Plain | KILLED (12 tests) |
| K3 unknown arm → Plain | KILLED (12+ tests) |
| K4 unknown arm → Inline | KILLED (12+ tests) |
| G1 i1h guard in blocks | KILLED (`class_i_multi_inclusion_files_refuse_and_cure`) |
| G2 i1h guard in wraps 1b | SURVIVED (equivalent, as judged above) |
| E1a FIXE moverless pins | KILLED (`class_e_refusals_cure_in_one_round`) |
| E1c FIXE 1c local movers | KILLED (same test) |
| W2 pin none | KILLED (`class_w2_nested_opening_pins_and_converges`, `fr1_w2_p04b…`) |
| ME7 kind41 first root | KILLED (`class_e_refusals_cure_in_one_round`) |
| N3 not_plain → macro_body | KILLED (`class_n3_digraph_bodies_refuse_not_plain_and_cure`) |
| R1 (mine): MultiRead fails open when incomplete | SURVIVED (MF) |
| R2 (mine): blocks guard ignores the macro-definition file | SURVIVED (MF) |
| R3 (mine): MultiRead drops Imported | SURVIVED (MF) |

The source was restored after the run.

## P3 counts (Q4, release builds)

- **LLVM `lib/Support`, `llvm => acme`:** 0 refusals. 141 units, of which 11 were skipped because Kiln reported errors. 3301 openings: 2091 renamed, 1192 kept. 4807 wraps. 52.9 s at `-j 8`, peak 1196 MiB. This matches the handback's 0.
- **libc++, the TU you asked for (vector/string/map/ranges/chrono/algorithm):** refused whole in round 0 by `overlapping_members` (the N item above), so nothing can be counted.
- **libc++, a smaller TU (utility/type_traits/cstddef/limits/initializer_list):**
  - `std => acme`: 201 of 207 openings refused, all `macro_body`.
  - `std::__1 => std::__2`: the same 201, all `macro_body`.
  - The `kiln/written-inline` count is 0, but only because it is masked: `_LIBCPP_BEGIN_NAMESPACE_STD` makes every opening macro-written, so `macro_body` refuses them first. Measuring Unknown's cost on libc++ isn't possible until macro-written openings are planned.

## Regressions (unfiltered, all pass)

| Suite | Passed |
|---|---|
| `slip_refactor --lib` | 13 |
| `relocate_blocks` | 23 |
| `relocate_fold` | 37 (1 ignored) |
| `relocate_render` | 91 |
| `relocate_wraps` | 12 |
| `relocate_wraps_fr1` | 15 |
| `relocate_wraps_fr2` | 8 |
| `relocate_wraps_fr3` | 4 |
| `relocate_wraps_fr4` | 6 |
| `relocate_wraps_fr5` | 5 |
| `rename` | 82 (2 ignored) |
| `slip_kiln --test openings` | 5 |
| `slip_cli --test g1` | 12 (1 ignored) |
| `slip_cli --test pitfalls` | 21 |

## Probe files

Probe commit `02fd7a6cd`:
- `crates/slip_kiln/tests/zz_review194f_openings.rs`
- `crates/slip_refactor/tests/zz_review194f_probes.rs`
- `crates/slip_refactor/tests/zz_review194f_cost.rs`
- the hook added to `crates/slip_refactor/tests/common/wraps_driver.rs`
- `crates/slip_refactor/tests/common/verify_cli.rs`, taken from `wp/v0-verify-wrong-images`

Logs are in `/Volumes/AgentWork/slip-helper/.build/review-194/f/`. I removed `/build/slip-helper/zz-review194f`. The worktree and `/build/slip-helper/target-review-194f` are still there for reaping.