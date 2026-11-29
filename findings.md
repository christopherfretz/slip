**Verdict: merge WP-185 FR2 (`wp/185-tree-digest-spine`, head `65e88bb52`) as trusted base.**

I found no wrong answer. MF1, MF2 and MF3 are closed as classes: every re-check b probe passes, and the wider sweeps found nothing. What is left are two slow paths and three test gaps. They fail slow, never wrong, and nothing in production calls the tree code yet.

Two items should land before the tree is wired into verify (API-D1b):
- **SF-1:** checking places in `spine()` costs places × width.
- **K4:** a Kiln lexer scan makes `entity_tree` quadratic in file size. It goes to kiln-helper.

## Wrong answers
None.
- **Any-pruning:** 1,395,340 comparisons over 29,377 corpus trees (differ and equal, both sides, entity and definition trees), with random honest pruning shapes. These include `Pruned` next to `Leaf`, every Branch split and every insertion block. 0 wrong answers from locate, holed or copy-source; 179,896 refusals where the full tree answers.
- **Multi-place honest spines:** 184,988 single-place spines and 115,732 place sets. 0 SpineTooShallow and 0 disagreements, holed over subsets included.
- **Re-check b's field sweep:** 1,163 mutations, 0 accepted by `check`. Every whole-children forgery and root forgery gives `AuthRootMismatch`.
- **Forging `places`:** 0 results change, and no two different place sets give the same key, so `spine_key` binds `places`.
- **Forging the types table:** reasoned, not probed. A changed type that is used changes `expr_info.ty`, which `a(n)` commits (b's `expr_info` variants are rejected). An unused extra entry has no effect on any result.

## Must-fix
None.

## Should-fix

**SF-1: placing k holes in a node of width w costs O(k·w).**
- **Where:** `locate.rs:125-134` (`locate_in_tree_node` scans every child of every node on the path). It is called once per place by `spine()` at `spine.rs:430-432` and by `holed_at_places` at `spine.rs:193-202`.
- **Reproduction:** `void g(int); void f() { g(0); … g(n-1); }` with the places at the argument literals. Debug times:

  | n / k | `spine()` | `holed_at_places` | `holed_from_spine` |
  |---|---|---|---|
  | 40k / 100 | 1.17 s | 0.36 s | 0.03 s |
  | 40k / 1,000 | 2.0 s | 1.16 s | 0.29 s |
  | 40k / 4,000 | 4.7 s | 3.78 s | 1.0 s |
  | 40k / 16,000 | 15.7 s | 14.6 s | 3.5 s |
  | 40k / 40,000 | 38.2 s | 37.0 s | 8.2 s |

  - That is about 0.9 ms per place at w = 40k.
  - At a fixed k = 100 it is linear in n: 0.57, 1.17 and 2.35 s at 20k, 40k and 80k.
  - The spine-side locate is linear (SF-B is fixed). The tree-side check is the cost.
- **Fix:**
  - Check the sorted places in one descent: at each node, split the sorted places among its children with a merge over the children's bounds (O(w + k) per node).
  - Or build a per-call index of children sorted by `(lo, hi)`, binary-search it, and check neighbours for tie rule 4.
  - Use the same in `holed_at_places`.
  - Add a work-count test in the style of the `sf_b_*` tests (k = w = 4,096).

**SF-2: test gaps from my mutants.**
- **C2 survived:** `MIN_TREE_NODE_BYTES` 35 → 34 at `wire.rs:67` (used at `wire.rs:529`).
  - Impact is negligible (about 3 % more reads queued), but nothing pins the bound.
  - Fix: a `FullTree` head that claims k children with 34·k ≤ bytes left < 35·k must fail with "child count exceeds the bytes left".
- **C6 (`lexical_ctx` written only on the root) is killed only by the corpus test `attribution_differ_corpus_zero_misses`.** No focused `tree_spine` or lib test catches it.
  - Fix: a pair where only a declaration below the root changes its lexical context (`build.rs:1830`).
- **C4 (nesting bound checked after the re-entry) is killed only by a stack-overflow abort in `tree_spine`.**
  - Fix: assert `Unaccounted("tree/nesting-limit")` at 513 try-handler nestings, so the test names the failure.

**SF-3 (pathological, low priority): one entity declared many times in nested block scopes makes the builder cubic.**
- **Reproduction:** `void f() { []{ void h(int); []{ void h(int); … }(); }(); }`, nested n deep:

  | n | tree | flat walk |
  |---|---|---|
  | 100 | 0.44 s | 0.04 s |
  | 200 | 2.89 s | 0.12 s |
  | 400 | 21.1 s | 0.45 s |
  | 600 | 69 s | – |
  | 3000 | over 900 s (my timeout) | – |

  - `extern int ev;` in place of `void h(int);` gives the same curve.
  - A single redeclaration at depth 400 takes 0.21 s.
  - With C6 applied it still takes 15.85 s at 400, so most of the cost is older builder work on redeclaration chains, not this round.
  - The FR2 lexical change also makes such trees `walk/depth` at 200 and 400 nestings, where they were determinate before. That fails closed, and the flat walk reports `walk/depth` causes on the same sources.
- **Fix:** memoise the per-redeclaration work (scope keys) across one `entity_tree`.
- Related: lambdas nested with a range-for over the nested lambda take 1.98 s at 600 and 54.5 s at 3,000.

## Notes
- **(a) A latent hole in the gap rule.** `extents.rs:282` (`to_rel`) accepts a zero-length extent (`hi == lo`). If a list child had a zero-length extent at p with bytes before p, a count-1 `Pruned` block would be offered as exact (`locate.rs:689` / `:818`) while the tree picks that child.
  - The corpus has 0 such extents, and I know of no Kiln path that makes one.
  - Fix: refuse `len == 0` in `to_rel`, or mark such a block inexact.
- **(b) The public `holed` (`spine.rs:181`) ignores hole paths that leave the tree.** Acceptable while only `locate_*` paths reach it. Make it an error before outside callers get it.
- **(c) `entity_tree` needs a `STACK_SIZE` thread** (512 re-entries of about 22 KB). Say so on the public entry.
- **(d) Peak memory is linear in input size.** No input under 1 MB is a bomb.

  | Input | Size | VmHWM delta | Ratio |
  |---|---|---|---|
  | Places, 400k | 1.58 MB | 3.7 MB | 2.4× |
  | Types, 30k | 0.96 MB | 1.6 MB | 1.7× |
  | Pruned leaf nodes, 25k | 0.93 MB | 11.4 MB | 12.6× |
  | Pruned blocks, 14k | 0.97 MB | 5.1 MB | 5.5× |
  | `FullTree` wide, 28k | 0.98 MB | 12.2 MB | **12.7× (worst)** |
  | `FullTree` binary, 28k | 0.98 MB | 6.5 MB | 6.8× |
  | Child-count bombs | 41 / 152 / 37,004 B | 1.4 MB, flat | refused at once |
  | Pruned leaf nodes, 600k | 22 MB | 254 MB | 11.7× |
  | `FullTree` wide, 2M | 70 MB | 720 MB | 10.5× (73 s) |
  | `FullTree` binary, 2M | 70 MB | 376 MB | 5.5× |
  | Places, 2M | 8 MB | 16 MB | 2.1× |

  - The 1.4 MB under the bombs is the thread, not decode work.
  - **Judgement on the 387 MB pruned read:** acceptable, because the items are physically in the input. But the largest decodable input is a `FullTree`, at about 720–880 MB, and parallel workers multiply that.
  - Suggest a byte cap on spine input wherever spines are read from storage.
- **(e) The tree accepts deeper lambda nesting than the flat walk.** At 3,000 nested lambdas the tree is determinate (tree depth 27,003), while the flat walk is `walk/depth` from about 150. This is not wrong, but worth a line in §15.
- **(f) Not tested:** my range-designator nesting probe was ill-formed, so that re-entry site was not exercised.

## Status of re-check b's items

| Item | Status |
|---|---|
| MF1 | Closed. `a(n)` commits the children's bounds and `any_unknown` (`merkle.rs:954`, `:1115`, `:1283`). b's root, single-child and whole-Merkle forgeries all give `AuthRootMismatch`. My C1 (committing the node's own bounds instead) is killed by the `fr2_mf1_*` tests. |
| MF2 | Closed. See note (d). The `FullTree` child-count bombs (41, 78 and 152 B) are refused in microseconds with no rise in peak memory. Places and types are bounded by bytes left; C3 (places bound removed) is killed. |
| MF3 | Closed (Q1). |
| SF-A | Closed. |
| SF-B | Closed for the spine. The tree side is SF-1. |
| SF-C | Closed. Every production parse sets `written = true`, which gives `-fkiln-decl-extents`. A tree built without the table is refused as `tree/no-decl-extents`. |
| SF-D | Closed. The SF-D mutant is killed by `fr2_o3_sf_d_indeterminate_refused_without_places_and_in_locate`, and b's indeterminate-path probe passes. |
| SF-E | Closed. O1, O2, O3, O4 and O6 are now killed by named tests. |
| Notes | `noexcept`/`explicit` and the indeterminate-on-both-sides pairs are unchanged. The `#include` over-refusal is unchanged and acceptable (fails closed). Overlapping runs are merged, as before. |
| Mutation table | Every re-run mutant is killed; see the table below. |

## Answers

**Q1: MF1–MF3 closed as classes?** Yes.
- **Re-check b's probes:** all 27 tests in the implementer's adapted copy pass.
  - Attribution pairs: 0 misses.
  - WA6 sweep: 0 holes larger than the edit and 0 spine disagreements. With the table off it now gives `tree/no-decl-extents`.
  - `FullTree` on 2 MiB and 8 MiB threads works at 10k, 30k and 65k levels.
  - The 10M-level, deep hole-trie and sibling-list probes pass.
- **MF1:** walked the field table as above.
- **MF2:** listed and bombed every count; see note (d).
- **MF3, recursion search:** a call-graph SCC over the tree code finds `run_tasks` re-entry as the only cycle. The rest is split recursion of log depth (`merkle_summary`, `merkle_summary_from_parts`). Drop, Clone, PartialEq and Debug are all iterative.
- **MF3, the 512 bound:**
  - It fires as `tree/nesting-limit`, with no overflow, at 600 and 3,000 for try handlers and for `static_assert` in lambdas.
  - It does not fire, and does not need to, for nested lambdas, statement expressions, concept `requires`, local classes, else-if chains, condition variables, parens, ternaries, lambda parameters or range-for. Those run in the task loop, not by re-entry: up to 27,003 tree levels, determinate, no overflow.
  - LLVM and libc++ do not nest re-entry sites anywhere near 512 deep. No corpus tree hit the bound.

**Q2:**
- `lexical_ctx` on every declaration node changes no fixture digest: the only change outside `tree/` in `decl_scope.rs` is `pub(crate)`. `digests::SCHEME` is still 3.
- `spine()` never builds a spine its own `locate` refuses as SpineTooShallow: 0 over 300,720 honest spines, and the leaf rule held at every depth (960 of 960).
- C5 (a count-2 block accepted), C7 (insertion child not expanded) and C8 (pruned depth miscounted) are all killed.

**Q3:**
- **SF-A at the limit and one past:** `sf_a_no_decodable_spine_is_a_named_error` covers a `FullTree` at `MAX_DECODE_DEPTH` (decodes) and one past (`SpineLimit`). C8 is killed by `sf_a_pruned_past_its_depth_falls_back_to_the_full_tree`. A 2M-item `FullTree` decodes.
- **SF-B, chain at the innermost site (debug):**

  | Terms | `spine` | decode | `locate` | `holed_from_spine` |
  |---|---|---|---|---|
  | 10k | 0.32 s | 0.011 s | 0.04 s | 0.49 s |
  | 20k | 0.64 s | 0.022 s | 0.09 s | 1.03 s |
  | 40k (`FullTree` fallback) | 1.26 s | 3.1 s | 0.007 s | 3.6 s |

  - `spine` and `locate` are linear. The 40k row is the full-tree fallback, so its decode and holed times reflect the 5 MB full tree.
  - Block of n statements with n/10 places: `holed_from_spine` 0.24, 0.49 and 1.0 s (linear); `spine` 0.55, 1.48 and 4.6 s (SF-1).
  - `entity_tree` for the chain still takes 1.68, 4.73 and 15.2 s at 10k, 20k and 40k (K2).
- **SF-C production call sites:** `slip_cli/src/image.rs:585`, `worker.rs:353`, `worker/post.rs:300`, `verify_job.rs:422` and `:816` (unconditional), and `verify_job.rs:342` on the relaxed path.
- **SF-D:** closed.
- **The implementer's "not done" list:** each item is acceptable for trusted base.
  - O1 and O2 are now killed by `auth_leaf_and_node_hashes_bind_every_input`.
  - The 387 MB pruned read is acceptable, but see note (d) for the larger `FullTree` case.
  - `holed` ignoring out-of-tree paths: note (b).
  - The `#include` over-refusal fails closed.

**Q4:**
- Outside `tree/` the diff from main `a3599faf9` has visibility changes, `templ::decl_maps_for_tree`, `pub mod tree`, the `map.rs` directory list, tests and docs.
- No fixtures changed.
- No production code calls `slip_digest::tree`.

**Q5:** all 21 re-run implementer mutants are killed by non-`zz` tests. Of my 8, C2 survived, C4 is caught only by an abort and C6 only by the corpus test (SF-2). Full table below.

**Q6:** all green, with no flake.

| Suite | Passed |
|---|---|
| `--lib` | 382 (4 ignored) |
| `tree_spine` | 65 |
| `tree_spine_corpus` | 8 |
| `map` | 21 |
| `differ` | 7 |
| `equal` | 8 |

- No status 137 and no `capped-run` kill on unmutated code.

## Mutation table
Each mutant ran against `tree_spine`, `--lib tree::` and `tree_spine_corpus`; the lib-heavy group ran lib first. Each was reverted with `git checkout --`.

| # | Mutant | Result |
|---|---|---|
| C1 | `a(n)` commits the node's own bounds instead of the children's | killed: `fr2_mf1_root_children_pruned_bounds_forgery_rejected` and 2 more |
| C2 | `MIN_TREE_NODE_BYTES` = 34 | **survived** (SF-2) |
| C3 | places count bound dropped | killed: `fr2_mf2_places_and_types_counts_bounded_by_the_bytes_left` |
| C4 | nesting bound checked after the re-entry | killed, but only by a stack-overflow abort in `tree_spine` (SF-2) |
| C5 | leaf rule accepts a count-2 block | killed: `list_insertion_point_read_from_a_pruned_block_is_refused` (lib) |
| C6 | `lexical_ctx` written only on the root | killed, but only by `attribution_differ_corpus_zero_misses` (corpus; SF-2) |
| C7 | insertion child not expanded | killed: `sf5_zero_length_boundary_insertions_and_random_property_zero_disagreements` |
| C8 | pruned decode cost counts a Leaf's node at d, not d+1 | killed: `sf_a_pruned_past_its_depth_falls_back_to_the_full_tree` (lib) |
| N7, N8, N10, R7, R10, M-WA6, O7, SF-D | the implementer's | all killed (`tree_spine`) |
| R2, R8, M-WA1, O1, O2, O6, MF2b, MF2c, SF-A2, SF-B1, LR1, LR2 | the implementer's | all killed (lib) |
| SF-B2 | locate index bypassed | `tree_spine` timed out at 1,500 s; lib run alone: killed by `sf_b_locate_in_spine_visits_each_entry_a_bounded_number_of_times` |

## Kiln findings

**K4 (new): a lexer made for one token scans to the next `\` or `?`, or to the end of its range.**
- **Where:** `kiln_lex/src/lexer.rs:519-520`, `if end > self.clean_until { self.clean_until = next_special(self.src.bytes, start); }`.
- **Why it matters:** `kiln_lex::token_end` builds a lexer over `pos..len`, the rest of the file. So each call costs the distance to the next `\` or `?`, and calling it once per token is quadratic in a file that has few of them.
- **Standalone reproduction** (Kiln APIs only, debug, Kiln `040bc36b`):
  - Build a file `void g(int);\nvoid f() {\n` + N lines `  g(i);\n` + `}\n`.
  - For each line, call `kiln_lex::token_end(sm, interner, sm.loc(file, offset_of_g), opts)`.
  - Results:

    | N | Plain lines | Each line ending in `// ?` |
    |---|---|---|
    | 10k | 0.139 s | 0.001 s |
    | 20k | 0.595 s | 0.001 s |
    | 40k | 2.43 s | 0.002 s |

- **Effect on Slip:** `entity_tree` of that body takes 3.47, 10.3, 34.0 and 117 s at 10k, 20k, 40k and 80k statements, against a flat walk of 0.22, 0.45 and 0.99 s. With `// ?` on every line it is linear: 1.99, 4.03 and 8.08 s.
  - Timing inside the builder shows `expr_extent` (token ends) at 5.0 s of 10.5 s at 20k. It drops to 0.03 s with the `?` lines.
  - `slip_digest`'s `extents.rs:943-963` (`scan_to_semicolon_after`, `pos..len`) has the same pattern.
- **Fix:** bound the scan to the token, e.g. `next_special(&bytes[..end], start)`, since `clean_until` only needs to cover `[start, end)`. Or scan in fixed-size chunks.
- **Caveat:** a debug `kiln` at `/build/slip-helper/target-kiln-k2/debug/kiln` ran `-fkiln-dump-expr-extents` on the 80k file in 4.1 s, which is linear. That build may differ, so kiln-helper should check its own main.

**K2 (still open):** `written_first` walks the left spine. Chain `entity_tree` takes 1.68, 4.73 and 15.2 s at 10k, 20k and 40k terms.

## Housekeeping
- My probes are saved in `/Volumes/AgentWork/slip-helper/.build/review-185/c/`, and the originals in the worktree are deleted:
  - `zz_review185c.rs`;
  - `cxx/` (the C++ nesting probes, checked with `clang++-19 -std=c++20 -fsyntax-only`; the range-designator one was ill-formed past two levels);
  - `kilnrepro/`;
  - the `run-*.log` files;
  - the mutant runner and its results in `mut/` (`mutants_c.py`, `drive.sh`, `results.txt`).
- `/build/slip-helper/zz-185c` is removed.
- `git status --short` in the worktree is empty.