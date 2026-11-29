# WP-208 review: `walk/depth` independent of memo warmth (PR #48, head b35bbdb9)

The harness refused to write `/Volumes/AgentWork/slip-helper/.build/review-208/findings.md` ("subagents should return findings as text"), so that file does not exist. This message is the findings document in full.

## Verdict

**Do not merge as trusted base yet.** There is one must-fix. It is a hang, not a wrong answer.

- **What holds:** I found no wrong answer. Nothing depends on walk order or warmth, and nothing is determinate where a cold walk gives `walk/depth`. Every fixture with fewer than 200 names is byte-identical to main.
- **The must-fix (MF1):** a shared DAG type or value whose height passes 200 now takes exponential time. The PR makes cold re-walks happen on warm DAGs, and an aborted result is not reused across key boundaries. Main answered these inputs instantly, but wrongly.
- **Test gaps:** 6 of my 8 mutants survive the whole non-`zz` suite.

## Wrong answers

None found. The evidence is in Q3: 5 public probe families, an internal probe of every memo, and `slip parse` at -j1 against -j8. All are clean on head and catch the bug on main.

## Must-fix

**MF1: exponential time when a shared DAG passes `DEPTH_LIMIT`.**

Where:
- `keys.rs:346` calls `take_types()` (`walk.rs:720-727`). That puts `type_nesting` and `abort_memo` aside at every key boundary.
- `types.rs:181-187` only inserts into `abort_memo` while `type_nesting > 0`, and clears it when `type_nesting` returns to 0.
- `keys.rs:376-391` never memoises an aborted key, apart from a namespace at depth 0.

How it blows up:
- Inside a key, `type_nesting` restarts at 0, so sibling template arguments that reach the same too-deep type are never deduplicated.
- Each sibling re-walks the whole sub-DAG down to the limit. That is 2^(levels in the window).
- Before WP-208 the warm entries always hit, so these inputs never re-walked.
- The cold-first form, (c) below, already hangs on main.

Reproductions, in debug `slip_digest::digest` with `names: false` and `Detail::All`:
```cpp
// (a) main 0.005 s (0 walk/depth, warm-wrong); head n=65 0.005 s, n=66 > 40 s
template <class A, class B> struct P {};
typedef int T0; typedef P<T0, T0> T1; /* ... typedef P<T{k-1},T{k-1}> T{k}; to T66 */ void f(T66);
// (b) main n=120 0.024 s; head n=60 0.012 s, n=80 > 60 s
template <auto A, auto B> int g = 0; int x0; constexpr int* v0 = &x0;
constexpr int* v1 = &g<v0, v0>; /* ... v{k} = &g<v{k-1}, v{k-1}>; k = 1..80 */
// (c) pre-existing, hangs on BOTH sides: n=65 0.003 s, n=66 > 60 s
template <class A, class B> struct P {}; template <class T> using D = P<T, T>;
void f(D<D<...66 levels...<int>>>);
// (d) typedef P<T{k-1}, Q<Q<T{k-1}>>> T{k}: head n=24 3.3 s, n=60 > 50 s; main n=600 0.06 s
```

Proposed fix:
- Add a per-walk abort memo keyed by depth: `(entity, view, depth) -> result`. It covers keys and views, and also `probe_u`, `content` and `const_memo`. Fill it when a computation aborts with `self_rooted` unchanged.
- Stop discarding the type `abort_memo` at key boundaries.
- Neon must prove in the handback that an aborted result is a function of (entity, view, depth) under WP-208's invariant.
- Memory is bounded by entries × 201.
- This also removes the linear slowdowns in Q5.
- Add regression tests for (a), (b) and (c) with a wall-clock guard. Each must end quickly with `walk/depth`.

## Should-fix

- **SF1: `view_cause` is computed outside the key's height window** (`keys.rs:314-330`).
  - `entity_view_res` can run `probe_u` and `existing_res`, and it runs before `start_height()`.
  - A warm key hit does not recompute `view_cause`, but a cold walk at the same depth does.
  - My probes found no divergence.
  - Fix: move `start_height()` above the `view_cause` computation.
- **SF2: test gaps from surviving mutants** O2, O3, O4, O5, O7 and O8.
  - O7 and O8 applied together are caught by my `zz_208` rules probe: 4043 problems, on Content queries at depths 120-197.
  - Commit a cut-down version of the every-memo-at-every-depth probe as a lib test.
  - Add a test where one type walk reaches the same type deep and then shallow (catches O4).
  - Add `debug_assert!(max_depth >= depth)` in `finish_height` and `enter` (catches O2 and O3).
  - Add a rule-use test with a class-level rule where an entity is keyed shallow and then re-walked deep (aimed at O5). My namespace-rule probe did not catch O5.
- **SF3: the handback and spec are inaccurate or incomplete.**
  - The handback says `wp146_made_without_post` and `ownership_fold` item9 use "a depth-2 instantiated friend". In fact `wp146_made_without_post` and `wp150_fixed_unkeyable` now assert that X carries `walk/depth`.
  - `Made { post: None }` and `FixedAs::Unkeyable` are now pinned only by the forced-depth unit test `own_lists::tests::made_without_post_and_fixed_unkeyable_on_depth_abort`.
  - Neon's "cold" order is not deep-first.
  - The height rule has no normative sentence in `spec/digest.md` §12.1.

## Notes

- `keys.rs:362`: `bytes` is not set aside on a re-walk, so that counter depends on walk order. It is a counter only; no digest changes.
- `value.rs:1093-1100`:
  - A hit on the computing-mode memo adds only to `cx.child_height`. That is fine, because the root's own `fits_depth` at `:1121-1124` carries the total height out.
  - The exception is a root tainted without an abort (budget exhausted, or found in `cx.local`). This is contrived.
- `depth_aborted_ns`: it is not split by view and not swapped with `ProbeMemos`. It is correct only because a namespace chain has the same height in every view and the set is filled at depth 0. Document that, or key it by view.
- `NODE_LIMIT` is the same class of warmth dependence, and WP-208 does not cover it. Log it.
- Case (4) of `wp144_probe_abort_deep_namespace_listed` is weaker, but correct at the limit.
- In `verify_job`, `a.cpp` changes from Verified to Mismatch. That is also correct at the limit.
- My probe `zz_views_and_existing_probes` passes on main, so it does not detect the bug. The internal probe covers views instead.

## Q1: is the height exact?

Every memo the handback lists follows the same pattern:
- `start_height` runs before `enter`, and `finish_height` after `leave`;
- an entry is inserted only when `aborts` and `self_rooted` are unchanged;
- a warm hit raises `max_depth` through `fits_depth`.

| Memo | Where |
|---|---|
| keys and views | `keys.rs:330-391` |
| `probe_u` | `owned.rs:430-471` |
| `listed`, `existing_state.memo` | `owned.rs:517`, `:617` |
| `type_memo`, `type_memo_no_exc`, `unit.types` | `types.rs:105-180` |
| `content` | `decl.rs:44-110` |
| `const_memo` and by-value | `value.rs:1091-1186` (flattened DAG height is right) |

- No height is recorded after an early return.
- `local.rs:630-652` and `own_spelling.rs:462-467` save, zero and restore `max_depth` correctly, but nothing tests it.
- Memos I checked that are not depth-guarded, each for a stated reason:
  - `alias_due` and `ns_table` start from depth 0 (`ns_refs.rs:686-692`);
  - `default_reach` has its own `REACH_LIMIT`;
  - `owned_state.keyed` is written together with `keys`.

My internal probe ran every Key, View, Probe, Existing, Listed, Ty and Content query at 13 starting depths (0 to 200), in 6 warm orders, against a fresh cold walk per query and depth:

| Probe | Head | Main |
|---|---|---|
| no rules | 3089 queries, 0 problems | 105234 problems |
| rules + existing | 2802 queries, 0 problems | 64218 problems |

## Q2: the miss-then-rewalk path

- **No clean entry is overwritten.**
  - Keys and views insert only under `!already_memoised` (`keys.rs:376`).
  - `content`, `content_operands` and `content_emits` are guarded (`decl.rs:49/89/99/105`).
  - Types and `probe_u` insert only when clean.
  - A later shallow lookup still hits the clean entry.
- **Accounting is set aside.** `rule_use` and `record_parents` are put aside and restored (`keys.rs:325-335, 372-375`). On the enter-fail path, `forget` runs only for entries that were never memoised. Only `bytes` escapes this (see Notes). But no test pins any of it: O5 survives.
- **`abort_memo` growth:** it is cleared whenever `type_nesting` returns to 0. Within one outer type walk it holds at most #types × 2 × 201 entries, so it is bounded. The clearing is what causes MF1.

## Q3: order independence, attacked

- **Public probes** (5 families, each with its headers in 4 `#include` orders):
  - The families: typedef and alias-template chains; `decltype` of deep expressions; base chains with default arguments to deep types; friend first, then direct; views and existing probes.
  - Each compares `slip_digest::digest`, a cold `query::Keys`, and warm `query::Keys` in 4 orders.
  - Head passes all 11 tests. Main fails 4 of the 5 families, for example a warm determinate key against a cold `walk/depth` under `decltype`.
- **`slip parse` -j1 against -j8:** 8 TUs including `deep.h` (202 namespaces, 202 classes, `W^66`), with 4 include orders. Every shard and plan file is byte-identical; only the timing run file differs.

## Q4: no change away from the limit

I added an identical env-guarded hook on both sides that hashes the strict outputs and the whole `Output` for every digest call. I ran nine suites on main and head:

| Suite | Calls | Result |
|---|---|---|
| `differ` | 5524 | identical |
| `equal` | 657 | identical |
| `indeterminate` | 180 | identical |
| `api_keys` | 21141 | identical |
| `resolved` | 158 | identical |
| `names` | 24 | identical |
| `rules` | 14442 | identical except 28 calls a side, all with 203-422 names (the 200+-deep fixtures); the 14414 calls under 200 names are identical |
| `map`, `relaxed` | — | not comparable by hash: they embed temp paths with the pid, so two main runs already differ; `deep=` and name counts match |

The changed test expectations are in:
- `rules.rs`, four tests: the using-directive test goes from 205 to 199 levels; case (4) is weaker; `wp146_made_without_post` and `wp150_fixed_unkeyable` now assert `walk/depth`;
- `own_lists`, a new unit test;
- `ownership_fold` item9;
- `verify_job`.

All are at the limit, and all move from a warm-dependent answer to the cold one. These are correct changes, not tests bent to pass. The WP-144 tests still assert 18 aborted, `pos >= 16` and the `cf_all` union, and they kill R10, R11 and R12.

## Q5: cost

**Your question about lib/Support CPU.** I ran a debug `digest_one` with counters on 10 lib/Support TUs:
- Warm misses were **0** on every TU, against 247k-655k warm hits per TU. For example, CommandLine.cpp: `fit_hit=599212 fit_miss=0 enter=756535 aborts=0`. So there were no cold re-walks, no aborts, and no namespace depth-abort hits.
- `map_unit` time, 10 TUs × 2 runs: main 86.68 s, head 86.52 s (**-0.2%**).
- So the +8% is not re-walks. In debug, neither the height bookkeeping nor the wider `abort_memo` key shows up. Most likely it was the concurrent gate.
- What head adds per lookup: one add and compare in `fits_depth`; a `contains` on an empty set per namespace key lookup; a `kind()` read per `key_in`; 8 more bytes per entry.
- Please re-measure release on a quiet host. If +8% persists, look first at the namespace `contains` and at cache effects of the wider entries.

**Worst case** (debug, `slip_digest::digest`):

| Probe | Main | Head |
|---|---|---|
| class chain, 260 levels × 10 methods | 1.32 s, 0 walk/depth | 5.84 / 6.20 s, 4 walk/depth |
| 3000 uses of `W^60` (fits) | 0.27 s | 0.27 / 0.29 s |
| 3000 uses of `W^66` (just over) | 0.27 s, 0 walk/depth (wrong) | 9.85 / 10.19 s, 3003 walk/depth (37×, linear) |
| typedef DAG `P<T,T>`, n=66 | 0.005 s (n=600: 0.037 s) | > 40 s, exponential |
| typedef DAG `P<T,Q<Q<T>>>` | n=600: 0.06 s | n=24: 3.33 s; n=60: > 50 s |
| value DAG `&g<v,v>` | n=120: 0.024 s | n=80: > 60 s |
| alias, cold first, n=66 | > 60 s | > 60 s (pre-existing) |

With `names: true`, `P<T,T>` doubles per level on both sides. That is exponential name strings, pre-existing and not WP-208.

**Memory:**
- `(KeyRes|TypeRef|Hashed, u32)` is 72 bytes against 64, so **+8 bytes per entry**.
- `(ProbeKey, u32)` is 48 against 40.
- The `abort_memo` key is 12 bytes against 8.
- There is no second copy of anything. That fits your +1.4% RSS.

## Q6: production claims

- **No hash-order iteration in production.** I grepped every `.iter()`, `.values()` and `.keys()` over keys, views, `keyed`, `content` and `probe_u` in `slip_digest`, `slip_cli` and `slip_verify`.
  - The only production one is `owned_lists.rs:128`, which sorts at `:129`.
  - `records.rs:200` and `:228` are in `key_agreement`, which sorts.
  - The rest of `records.rs` is under `cfg(test)`, now sorted.
  - `ns_refs.rs:454` iterates a local Vec.
- **One single-threaded `Walk` per TU.** `slip_cli/src/worker.rs:300-335` digests one observer through `parse_observer_with` and `map_unit`. That builds a local `Walk::new` (`walk.rs:988`) that is never shared. Both claims hold.

## Q7: mutation table

Each mutant was applied alone, run against `--lib` plus `determinism`, `rules`, `api_keys`, `owned_lists`, `records` and `rule_use`, then reverted with `git checkout`.

| Id | Mutation | Result | Killed by |
|---|---|---|---|
| M1 | `fits_depth` always true | killed | `deep_nesting_digest_matches_query_keys`, `deep_nesting_is_order_and_warmth_independent`, `wp208_adversarial_depth_variants`, `wp208_deep_nesting_order_independent`, `wp146_made_without_post`, `wp150_fixed_unkeyable` |
| R10 | drop `aborted.extend(all_hits..)` | killed | `counterfactual_oracle_unions_cf_all_hits` |
| R11 | single toggles limited to `.take(16)` | killed | `counterfactual_oracle_toggles_beyond_16` |
| R12 | `cf_except` loop disabled | killed | `toggles_beyond_16`, `unions_cf_all_hits` |
| O1 | `<` for `<=` in `fits_depth` | killed | `wp208_*`, `expr_profile::..._depth_limit_is_linear`, `wp144_probe_abort_on_using_directive` |
| O2 | `local.rs:652` `max_depth` not restored | **survived** | — |
| O3 | `own_spelling.rs:467` `max_depth` not restored | **survived** | — |
| O4 | `abort_memo` without depth (`types.rs:124/183`) | **survived** | — |
| O5 | re-walk keeps `rule_use` | **survived** | — (my probe did not catch it either) |
| O6 | `depth_aborted_ns` filled at any depth | killed | `wp144_probe_abort_on_using_directive` |
| O7 | `content` height 0 (`decl.rs:100`) | **survived** non-`zz` | O7+O8 together caught by `zz_208` rules |
| O8 | `probe_u` height 0 (`owned.rs:464`) | **survived** non-`zz` | not confirmed separately |

## Q8: regressions (head, debug)

| Suite | Result |
|---|---|
| `slip_digest --lib` | 365 passed, 4 ignored |
| `--test determinism` | 11 passed |
| `--test rules` | 22 passed |
| `--test differ` | 7 passed |
| `--test equal` | 7 passed |
| `--test api_keys` | 28 passed |
| `slip_cli --test ownership_fold` | 9 passed |
| `slip_cli --test pitfalls` | 21 passed |

`records::tests::counterfactual_oracle_*` 50 times: 50/50 passed.

## Kiln findings

None.

## Artifacts and cleanup

Everything is in `/Volumes/AgentWork/slip-helper/.build/review-208/`:
- probes: `zz_208.rs`, `zz_208_probes.rs`, `zz_208_cost.rs`, `zz_208_accounting.rs`;
- the parse fixture: `par-src/`;
- the Q4 dumps: `dump/`;
- the mutation scripts: `mutate.py`, `mutants.sh`, and their logs.

The worktree is back at b35bbdb9 and `git status --short` is empty. `/build/slip-helper/zz-208` is removed.

One host-rule slip: a loop of mine ran `rm -f $D/main-$t.txt`, an `rm` on a variable-rooted path. The files did not exist yet and nothing else was touched; later runs truncated with `: >` instead.