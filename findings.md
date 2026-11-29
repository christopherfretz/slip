**Verdict: do not merge WP-185 FR1 (PR #38, head `9c7f9fb8`) as trusted base.** The old wrong-answer reproductions are all fixed, but two classes are still open:
- **WA1 (forgery):** one field is still not committed. A forged spine passes `check`, and `locate` then returns a hole up to the whole entity.
- **WA7 (crash):** a 41-byte spine allocates 172 MB, and recursive drop and clone still overflow the stack on honest input.

All three must-fixes are small and local. The rest of the round is solid:
- 65 new attribution pairs: 0 misses.
- The WA6 boundary sweep finds no hole larger than the edit.
- SF1, SF3, SF4 and SF5 are closed.
- No existing stream changed.

The write to `/Volumes/AgentWork/slip-helper/.build/review-185/b/findings.md` was refused by the harness ("subagents should return findings as text"), so this message is the findings document. Copy it there if you want the file.

## Wrong answers (must-fix)

**MF1 (WA1 class): the bounds and `any_unknown` of a node's whole-children `Pruned` block are not authenticated.**
- **Where:** `crates/slip_digest/src/tree/merkle.rs:521-549` (`auth_node_hash`) and `merkle.rs:873ff` (`FinishNode` in `recompute_spine_node_checked`).
- **Why:**
  - `a(n)` commits only the children root `a`, not the children summary's bounds or `any_unknown`.
  - When a node's children are one `Pruned` block (`count == child_count`), `FinishNode` takes `(mb, mu)` from it unchecked.
  - The only check is the parent's `a_leaf`/`a_merkle`. That sees `union(extent, mb)`, which does not change while the forged bounds stay inside the node's extent.
  - At the root nothing checks them at all.
- **Sweep result:**
  - I ran 1,163 mutations over 3 entities and 10 site sets.
  - They forged every field of `Pruned` (`t`, `a`, bounds variants, `any_unknown`, count ±1), every field of `SpineNode` (shallow, extent variants, `expr_info` type and value category, `child_count`, all 7 flag bits including `INDETERMINATE`), every Branch swap and every same-depth Leaf swap.
  - Only one class was accepted: the bounds of a whole-children `Pruned` (22 mutations). Every one of those changed `locate`/`holed` (`SpineTooShallow` became `Ok(Node(parent))`).
- **Reproduction 1 (the whole entity becomes the hole):**
  - `int g(int);\nvoid f() { g(12); }`, `sp = spine(&t, &[])`.
  - The root's children are one `Pruned{count 2, bounds (6,19)}`. Set `bounds = None`.
  - `check` returns `Ok(())`.
  - `locate_in_spine` gives `Node([])` for every range (honest answer: `SpineTooShallow`).
  - `holed_from_spine(forged, ["12"])` equals `holed(unrelated entity, [Node([])])`.
- **Reproduction 2 (a verdict flip):**
  - Pre `void g2(...); void f() { g2(12); }`, post `g2(2, 3)`. The honest holed digests differ, because the argument count changed outside the hole.
  - Take the honest spine for the gap `g2(12|)`. The arg list's children are `Pruned{count 1, bounds (14,16)}`; forge the bounds to `(14,15)`.
  - `check` gives Ok, `locate` gives `ListRun[0..1)`, and the holed digest equals the post's at `"2, 3"`. The edit is accepted.
- **Fix:**
  - Commit `children_bounds` and `children_any_unknown` in `auth_node_hash`, and recompute them the same way in `finalize_tree_node`, `recompute_tree_node` and `recompute_spine_node_checked`.
  - Commit (or derive) the root's own bounds and `any_unknown` in `a_root`.
  - Add a whole-children forgery test at the root and at depth. It should also kill mutants O1 and O2.
- **Spec:** the §15.3 claim that `a(n)` commits every subtree's bounds and `any_unknown` is false for this case.

**MF2 (WA7 class): memory bomb in `FullTree` decode.**
- **Where:** `wire.rs:504-521`.
- **Why:** each head may claim up to 2M children, and 2M read tasks of about 86 B are pushed before any of them is read. Each nested head adds another 2M.
- **Measured** (heads of `digest, 0, false, uv(2_000_000)`):

  | Heads | Input | Peak memory (VmHWM) | Time |
  |---|---|---|---|
  | 1 | 41 B | 172 MB | 73 ms |
  | 2 | 78 B | 345 MB | 163 ms |
  | 4 | 152 B | 690 MB | 320 ms |

  - Each case is rejected only afterwards.
  - Growth is linear, so about 3.5 KB of input would exhaust the 16 GB container. I did not trigger that.
- **Fix:** refuse `k > remaining_bytes / 35` (every child needs at least 35 B), and count pending reads against `MAX_DECODE_ITEMS`. Mutant O6 (bound removed) survives, so this needs a test.

**MF3 (WA7 class): recursive Drop and Clone.**
- **(a) `HoleTrie` has no iterative Drop** (`spine.rs:24-33`).
  - `holed_from_spine` on an honest-shape `FullTree` overflows a 2 MiB thread at 10k levels and an 8 MiB thread at 65k levels (inside the decode limit).
  - `holed(&t, &[Node{path: vec![0; 200_000]}])` aborts the 64 MiB walk thread.
  - Decode, drop, `check`, `locate` and `copy_source_from_spine` all survive the same trees on 2 MiB, so the trie is the culprit.
- **(b) `spine()` clones the tree with the derived recursive `Clone`** (`spine.rs:416`; derive at `merkle.rs:228`).
  - Honest 50,000-term `x + x + …`: `entity_tree` works (22 s debug) and `holed_at_places` works (0.64 s).
  - But `spine()` at the innermost site aborts the 64 MiB `STACK_SIZE` thread, and `t.root.clone()` alone aborts the same way.
- The derived `PartialEq` and `Debug` on `TreeNode` and `SpineNode` are recursive too.
- §15.6 claims `holed` is iterative; it is not.
- **Fix:** an iterative Drop for `HoleTrie`; compute the fallback's `full_len` by encoding `&tree.root` in place; make Clone/PartialEq iterative or remove them.

## Should-fix
- **SF-A: `spine()` emits spines its own decoder refuses** (`spine.rs:392-424`; fails closed).
  - A pruned spine costs 3 decode levels per AST level, so honest entities deeper than about 21.8k levels get an undecodable spine.
  - 30k-term chain: a 3,527,837 B pruned spine, and decode gives "spine exceeds max depth".
  - Fix: track the emitted depth. Fall back to `FullTree` (1 level per AST level) when that fits, else return an error. Add a round-trip test at the limit.
- **SF-B: `locate_in_spine` is quadratic** (`locate.rs:353-469`). `merkle_count`, `merkle_bounds` and `merkle_has_pruned_unknown` are recomputed per Branch per level. Measured in debug:

  | Case | Spine path | Direct `holed` |
  |---|---|---|
  | Chain, innermost site, 5k terms | 1.0 s | – |
  | Chain, innermost site, 10k terms | 3.6 s | – |
  | Chain, innermost site, 20k terms | 13.3 s | – |
  | Chain, 50k terms | – | 0.64 s |
  | 10k-statement block, 1,000 places | 1.78 s | 0.33 s |
  | 10k-statement block, 5,000 places | 26.9 s | 1.4 s |

  - `spine()` itself takes 12.1 s for the 5,000 places.
  - Fix: compute the summaries once per `SpineMerkle` node.
- **SF-C: `t` depends on Kiln's `decl_extents` table** (`extents.rs:240-265`, `entity_base`).
  - The same source with tables on versus off gives a different `t_root` for 3 of 4 entities (for example base 12 versus 30).
  - Production parses disagree on the table: always on at `slip_cli/src/worker.rs:319` and `image.rs:585`, but conditional at `verify_job.rs:315-321`. That is a hazard for API-D1b.
  - Fix: a table-independent base, or refuse without the table. Add an invariance test.
- **SF-D:** `locate_in_spine` returns Ok on a `FullTree` spine of an indeterminate tree (`locate.rs:245`). `check`, `holed_from_spine` and `copy_source_from_spine` refuse it. Refuse it for symmetry.
- **SF-E: test gaps from the mutants:**
  - O3: `holed_at_places(indeterminate, &[])` returns `t_root` under the mutant;
  - O4: the depth boundary;
  - O6: the child-count bound;
  - O1 and O2: only reachable through MF1.

## Notes
- **`noexcept` versus `explicit`:**
  - `noexcept(sizeof(int)==4)` versus `noexcept(sizeof(char)==1)` gives an equal flat digest, `t` and holed digest (value-based).
  - `explicit(expr)` with the same two expressions differs (expression-based).
  - This is consistent with the flat digest, so not a `t` miss, but the asymmetry may deserve a line in §15.2.
- **`#include` lines inside a body:** a range over `#include "body.inc"` locates to `ListRun[3..3)`, after the included statements, which have no extent. Tree and spine agree, and it fails closed, but a legitimate insertion just before an `#include` is rejected.
- **Overlapping runs:** `holed` merges them silently (200k runs in 31 ms). Fine, but say so in §15.4.
- **Pairs indeterminate on both sides (fail closed):**
  - a lambda in a block-scope function's default argument: `UndeclaredLocal`;
  - `explicit(expr)` on a class-template ctor: `kiln/pattern-mem-initializers`;
  - a VLA.
- **2M-sibling `FullTree`:** decode, `check` and `holed` take about 88 s each in debug, with peak memory 975 MB. This is linear (250k: 10.7 s; 500k: 21.5 s).
- **Decode limit:** 10M levels are refused in 16 ms. A 32,769-level Leaf chain still decodes, because depth counts node and merkle levels.
- **Correction to my earlier note:** `slip_kiln/src/parse.rs:1301` is a test. The production parse options are the `slip_cli` sites listed under SF-C.

## Status of first-review items

| Item | Status |
|---|---|
| WA1 forged pruned siblings | Old forgeries now give `AuthRootMismatch`. Class **not closed** (MF1). |
| WA2 lambda bodies | Fixed: all lambda pairs differ. |
| WA3 concept constraints | Fixed: nested, simple and compound (`noexcept`) requirements differ. |
| WA4 local-class names | Fixed. |
| WA5 block-scope parameter attribute | Fixed. Block-scope function `noexcept` and return type also differ (stricter than the flat digest). |
| WA6 holes larger than the edit | Fixed: the sweep (6 sources including macros and `#include`, tables on and off, every child boundary at 0 and 1 characters) found 0 larger holes and 0 spine/tree disagreements. |
| WA7 stack overflow on spine bytes | Decode depth fixed. Class **not closed** (MF2, MF3). |
| SF1 `FullTree` caches | Fixed: 20 of 20 forgeries give `Malformed`. |
| SF2 `any_unknown` | Spine and tree agree (see Notes). |
| SF3 places | Fixed as documented: 0 of 256 results change, and the key binds them. |
| SF4 paren chains | Fixed: 11 cases with casts, `static_cast`, unary `+`, references and `volatile`. Unequal for a `long` operand, as it should be. |
| SF5 boundary disagreements | Fixed: 0 disagreements and 0 Ok/Ok-different over 11,091 comparisons. |
| SF6 fallback rule | Exact in every measured case, but see SF-A and MF3(b). |
| SF7 `entity_tree` cost | 0.66 / 1.65 / 4.7 s at 5k/10k/20k (was 2.6 / 9.5 / 36). |
| Context-fact attribution | Documented in §15.2. |

## Answers

**Q1: are WA1–WA7 closed as classes?**
- **WA1:** no.
  - Everything `check` reads is committed, except a whole-children `Pruned`'s bounds and `any_unknown`, and the root's bounds (MF1).
  - Those are exactly what `locate` reads (`node_covers`, `find_covering_in_merkle`), and what `holed` then depends on.
- **WA2–WA5:** yes for my 65 pairs, all outside the `differ` corpus with a change outside the `g(1)` hole.
  - All 130 files pass `clang++-19 -fsyntax-only`.
  - No pair has the flat digest unequal while `t` and the holed digest are equal.
- **Indeterminate trees:** refused on every path except SF-D. Stripping the root flag gives `AuthRootMismatch`.
- **WA6:** yes in my sweep.
  - With `decl_extents` off, `locate` returns `Unaligned` where it needs the missing extent (range-for `int e`, `if (int q = x)`).
  - No production path reaches `locate` today. The parses that will feed it under API-D1b disagree on the table (SF-C).
- **WA7:** no (MF2, MF3, SF-B). `normalize` on adversarial tries is fast: 200k duplicate node holes in 0.83 s; nested node holes plus gaps at every statement in 44 ms.

**Q2: the should-fixes.**
- SF1–SF5: as in the status table.
- **SF6** (innermost / middle / outermost site):

  | Terms | Full tree | Innermost | Middle | Outermost |
  |---|---|---|---|---|
  | 5k | 617,828 B | 577,837 B | 290,652 B | 435 B |
  | 10k | 1,247,828 B | 1,167,837 B | 590,435 B | 435 B |
  | 20k | 2,507,828 B | 2,347,837 B | 1,180,435 B | 435 B |

  - All of these are pruned spines smaller than the full tree, and all decode.
  - 30k innermost is 3.5 MB but does not decode (SF-A).
  - 50k innermost aborts (MF3b); 50k outermost works (435 B).
- **SF7** (debug; "Kiln alone" is `written_extent` over every expression):

  | Terms | `entity_tree` | Kiln alone | Remainder |
  |---|---|---|---|
  | 5k | 0.66 s | 0.15 s | 0.51 s |
  | 10k | 1.65 s | 0.58 s | 1.07 s |
  | 20k | 4.72 s | 2.32 s | 2.40 s |

  - The Kiln part grows 4× per doubling (quadratic); the remainder grows about 2.1× (roughly linear).
  - So the superlinear cost left is Kiln K2. 50k takes 22 s.

**Q3: no existing stream changed.**
- Outside `tree/`, the diff `fa4befd3..9c7f9fb8` has:
  - visibility changes;
  - the new `templ::decl_maps_for_tree`, which old code does not call;
  - `pub mod tree;`;
  - the `tests/map.rs` walk change.
- No fixtures changed. `slip_model` is untouched, and `digests::SCHEME` is still 3.
- No production code outside `slip_digest` uses `slip_digest::tree`.

**Q4: mutants.**
- 31 of 38 killed (table below).
- M-WA2 and M-WA2b are equivalent mutants. The call operator is reached through the member loop, so the `is_call_op` exception and the post-loop push are both redundant. Dropping it from the loop (M-WA2c) is killed.
- M-WA1 (leaf-only `t`) is killed only by a lib hash test, but appears unexploitable: `a_merkle` and the `t`-root cover it.
- Real gaps: O1, O2 (reachable only through MF1), O3, O4 and O6.

**Q5: regressions.** All green at `9c7f9fb8`. There was no flake: the `counterfactual_oracle` tests passed first time.

| Suite | Passed |
|---|---|
| `--lib` | 365 (4 ignored) |
| `tree_spine` | 52 |
| `tree_spine_corpus` | 8 |
| `map` | 21 |
| `differ` | 7 |
| `equal` | 7 |

Old probes:
- 18 pass.
- The 2 "failures" are the old forgery probes, which assert acceptance; both forgeries are now rejected.
- Attribution over `differ`: 10,350 keys, 0 misses.
- `locate` over the corpus: 33,149 nodes, 0 larger holes.

## Mutation table
Each mutant ran against `tree_spine`. Survivors then ran against `--lib tree::`, then `tree_spine_corpus`. Each was reverted with `git checkout --`.

| # | Mutant | Result |
|---|---|---|
| N1–N10 | first-review mutants | all killed |
| R1 | `a_merkle` drops bounds | killed |
| R2 | `a_merkle` drops counts | killed (lib only) |
| R3 | `a_merkle` drops `any_unknown` | killed |
| R4 | `a(n)` drops `expr_info` | killed |
| R5 | `a(n)` drops flags | killed |
| R6 | L2R absorption off | killed |
| R7 | rule C keeps the first child | killed |
| R8 | SL₂ decode accepts invalid | killed (lib) |
| R9 | expr hole ignores value category | killed |
| R10 | rule A removed | killed |
| M-WA1 | `a_leaf` omits `t` | killed (lib only) |
| M-WA2 | `is_call_op` forced false | **survived (equivalent)** |
| M-WA2b | plus post-loop push off | **survived (equivalent)** |
| M-WA2c | call operator dropped from the member loop | killed |
| M-WA3 to M-WA7 | as in WP-185 | all killed |
| O1 | `a_leaf` drops bounds | **survived** |
| O2 | `a_leaf` drops `any_unknown` | **survived** |
| O3 | `holed_at_places` ignores `cause` | **survived** |
| O4 | `MAX_DECODE_DEPTH` = 65,537 | **survived** |
| O5 | `stop_places` not tracked | killed |
| O6 | child-count bound removed | **survived** |
| O7 | spine `locate` ignores pruned `any_unknown` | killed |
| O8 | `check` skips `INDETERMINATE` | killed |

## Kiln findings
- **K2 is still open (measured again).** `WrittenExtents::written_first` walks the left spine on every call (`kiln_ast/src/expr_extent.rs:217`).
  - Reproduction: `int f(int x){ return x + x + …; }`, then `ExprExtents::new(...)`, then `written_extent(e)` for every `ExprId`.
  - Result: 0.15 / 0.58 / 2.32 s at 5k / 10k / 20k terms (debug), ×4 per doubling.
  - Fix: memoise.
- K1 and K3 are unchanged, and Slip now handles both safely (K1 through bounds and `Unaligned`, K3 through `decl_extents`).
- No new Kiln defect.

## Housekeeping
Everything is in `/Volumes/AgentWork/slip-helper/.build/review-185/b/`:
- `zz_review185b.rs` (the new probes);
- `pairs/` (the 65 attribution pairs);
- `mut/zz_mutants.py` and `mut/results.txt`;
- `deep_steps.sh` and `chain_steps.sh` (stack probes, one process each);
- `run-*.log`.

The old probe file was re-run unchanged and its copy stays at `/Volumes/AgentWork/slip-helper/.build/review-185/zz_review185.rs`. Both worktree copies are deleted, `/build/slip-helper/zz-185b` is removed, and `git status --short` in `rev-185` is empty.