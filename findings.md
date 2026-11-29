**WP-208 FR1 re-check: PR #48, head `fd315ab71` (round `cd4814555`)**

## Verdict

**Do not merge as trusted base.** FR1 fixes MF1: the cost is now linear. It also clears SF1 and SF2, and the first review's order harness is clean. But FR1 introduces two wrong answers, both in the new abort memos, and neither is present on round 0 (`ae62f84cf`):

- **WA1:** a constant's cause depends on `#include` order (`value/order` against `walk/depth`).
- **WA2:** `rule_use` depends on declaration order.

Four of my six mutants survive. One of them (X5) shows that the code behind WA1 is effectively dead.

## Wrong answers

### WA1: in computing mode, the constant abort-memo lookup uses the wrong depth (must-fix)

**Where:** `crates/slip_digest/src/value.rs`.
- `compute()` (line 1175) stores pure aborts at `(v, d_outer)`, with `d_outer = w.depth` taken before `enter()` (line 1227).
- `const_digest` in computing mode looks them up at `d_outer = w.depth.saturating_sub(1)` (line 1127). It is called inside `write_value`, at `d_outer + 2` for a scalar and `+3` for an aggregate relocation.

**What goes wrong:** the key never matches, so the lookup misses. With no clean memo either, the result is `OUT_OF_ORDER` (line 1137). That does not count as an abort, so the parent is memoised as **clean** with a `value/order` digest. Sometimes the lookup instead hits an entry stored by a deeper query, and gives `walk/depth` where the child is clean.

**Public-API reproduction** (C++26; fixture in `/Volumes/AgentWork/slip-helper/.build/review-208/b/zz_208b.rs`, test `zz_const_dag_deep_child`):
```
// prefix.h
namespace std::meta { using info = decltype(^^int); template <class T> consteval T extract(info r);
  template <class R> consteval info __kiln_reflect_constant_array(R&& r); }
template <auto V> struct A {}; template <class T> struct W {};
struct D1 { struct D2 { ... struct D150 {}; ... }; };  using DT = D1::D2::...::D150;
constexpr DT* a0[] = {nullptr, nullptr};
constexpr DT* const* p0 = std::meta::extract<DT* const*>(std::meta::__kiln_reflect_constant_array(a0));
constexpr const void* a1[] = {p0, p0};
constexpr const void* const* p1 = std::meta::extract<const void* const*>(std::meta::__kiln_reflect_constant_array(a1));
// b0.h:  W<W<...14...<A<p1>>...>>* deep_use;      b1.h:  A<p1>* shallow_use;
// main.cpp: #include "prefix.h" then b0.h,b1.h  vs  b1.h,b0.h
```

`deep_use` at m = 14:

| Build | b0 first | b1 first |
|---|---|---|
| head | `50938343 value/order` | `f5078749 walk/depth` |
| round 0 | `e1b93de0 walk/depth` | `e1b93de0 walk/depth` (correct, order-independent) |
| main | `bf12e782 None` | `bf12e782 None` (main's old determinate-but-wrong bug) |

- The same split appears for every m from 14 to 20.
- `shallow_use` is `94560edf None` everywhere.

**Internal probe** (`zz_208b_value.rs`): hand-built `c0` (null of a k-deep pointer type), `c1 → c0`, `c2 → c1`, queried at every depth from 0 to 200, cold against warm.
- **Result:** 13,827 problems in 282,204 checks.
- **Warm `value/order` where cold is clean:** 579 at k=4, 1,683 at k=10, 4,843 at k=30.
- **Warm `walk/depth` where cold is clean:** 109 for each k, for example warm-up `c0@150`, query `c2@192`.
- **The cold walk itself is wrong:** with no warm-up at all, c2 gives `value/order` at depths 193–195 instead of `walk/depth`.

**Fix:**
- Carry compute's `d_outer` in `Ctx` (for example `cx.d_outer`) and look up `(i, cx.d_outer)`.
- A hit already does `aborts += 1`, so the parent then correctly becomes a pure abort rather than a clean entry.
- Never return `OUT_OF_ORDER` for a child that `todo` skipped because of `has_const_abort`.
- Add a test of every depth from 0 to 200 for a three-level constant chain, cold against warm, by symbol and by value.

### WA2: `rule_use` is not replayed on a `key_abort_memo` hit (must-fix)

**Where:** `crates/slip_digest/src/keys.rs:344-348`. The hit returns `k` without the `rule_use` effect the cold walk has:
- an `Ok` key runs the set at lines 452-460;
- `Err` or a failed `enter` runs `forget` at lines 374 and 398.

`Counting` is "last trace wins". So the sequence set at depth 0, forget at 199/200, hit at 0 leaves f forgotten; a cold walk recomputes at 0 and sets it.

**Public-API reproduction** (`zz_rule_use_abort_memo`):
- Rule: namespace `acme` → `legacy`.
- Common head: a 205-deep `DT`, `template <auto F> struct A {}`, `template <class T> struct W {}`.
- Declarations: `namespace legacy { void f(DT*); void h(); }`.
- Sources:
  - control: `A<&legacy::f>* s1; A<&legacy::f>* s2;`
  - between: `s1;` then `W^64<A<&legacy::f>*>* deep_ref;` then `s2;`
  - after: `deep_ref;` then `s1; s2;`

Results at m=64, stars=1:

| Build | between | control / after |
|---|---|---|
| head | `rule_use=[Use { rule: 0, via: 1, direct: 1, kept_via: 0 }]` | `direct: 2` |
| round 0 | `direct: 2` | `direct: 2` |
| main | `direct: 2` | `direct: 2` |

The same happens at stars=2. An internal probe (`zz_208b_keys.rs`) confirms that a hit gives `direct: 1` while the same walk with `key_abort_memo.clear()` gives `direct: 2`, at deep = 199 and 200.

This also contradicts the new spec text in `spec/digest.md` §12.1: "without altering clean accounting (`rule_use`, …)".

**Fix:**
- Store the key's `rule_use` effect with each `key_abort_memo` entry and replay it on a hit: for a `Key`, the mapped key as passed to `rule_use::map`, `unmapped`, `in_owned_view` or `in_dep_view`; for a `None`, a forget.
- Alternatively, do not serve abort memos while `rule_use` is collecting. That loses the MF1 protection on rule walks.
- The robust option is to make `Counting` independent of trace order instead of last-wins.
- Apply the same treatment to the type, content and constant abort memos, whose cold walks contain nested keys (see SF-B).

## Must-fix

- **MF-A = WA1:** `value.rs:1127` against `value.rs:1175/1227`.
- **MF-B = WA2:** `keys.rs:344`.

## Should-fix

- **SF-A (test gaps, mutants X2, X4, X5, X6 survive):**
  - X2: the replay of `local_names` on a constant abort hit (`value.rs:1100`) is untested.
  - X4: the `node_aborts` exclusion in the type abort memo (`types.rs:210-212`) is untested.
  - X5: the computing-mode constant abort lookup (`value.rs:1127-1130`) can be deleted with no test failing. That is WA1 seen from the test side.
  - X6: the `in_rewalk` guard (`keys.rs:315`) is untested.
  - Add a non-`zz` test for each.
- **SF-B:** the `in_rewalk` guard exists only on `key_abort_memo`. During a rewalk (`rule_use` and `record_parents` put aside), the type, constant, content and probe abort memos are still filled. Later hits then also skip the nested `rule_use` and `record_parents` effects, in the same way as WA2. I did not reproduce this separately. The fix is the WA2 replay, or the same `in_rewalk == 0` guard on every abort-memo store.
- **SF-C:** `content_operands` and `content_emits` (`decl.rs:99-101, 122-124`, read in `units.rs:817`) are last-write and not replayed on a `content_abort_memo` hit (`decl.rs:61`).
  - With two different deep entry depths, a hit keeps the other depth's operands where a recompute would write its own.
  - The last-write order dependence is older than FR1. FR1 only changes which write is last.
  - Fix: write operands only from a depth-0 or clean computation, or key them by entry depth.
- **SF-D (cost constant):**
  - (a) at n=600 takes 0.78 s on head against 0.037 s on main (first review).
  - Growth is now linear, but each node past the limit costs about 200 entry depths, at 28–54 KB of RSS per deep level in debug.
  - This is acceptable, but the spec's bound "entries × 201" is in practice the real figure, not a worst case. Document it.

## Notes

- `types.rs:321` clears `abort_memo` at the end of an outermost incomplete-array type. This is safe, but it limits sharing.
- `rooted` in `key_in` is captured after `view_cause` and `enter`. That predates FR1.
- `NODE_LIMIT`: see Q5.

## First-review items

- **MF1 (exponential time):** fixed. Growth is linear; numbers in Q4.
- **SF1 (`view_cause` outside the height window):** fixed. It is now resolved inside the window (`keys.rs:349-353`).
- **SF2 (surviving mutants O2, O3, O4, O5, O7, O8):** fixed. All six are killed by non-`zz` tests.
- **SF3 (doc and spec gaps):** mostly fixed.
  - §12.1 now describes the height rule and the abort memos, and `NODE_LIMIT` is logged as a known limit.
  - But §12.1 claims clean accounting is untouched, and WA2 shows otherwise.
  - Neon's handback lists `wp208_tests::every_memo_*` (my first-review probe, adopted). It does not cover constants in computing mode.

## Q1: is the proof sound?

**No, with the two holes above.**
- Every `aborts +=` site is one of four things: depth, node (`node_aborts`), a cycle (`cycle_aborts`, now counted at every cycle return), or an abort-memo hit.
- Every pure-abort predicate checks:
  - `aborts` changed;
  - `cycle_aborts` and `node_aborts` unchanged;
  - `self_rooted` unchanged;
  - plus `!cx.tainted` for constants, and `probe_override.is_none()` for listed and existing.
- **`NODE_LIMIT`:** a `NODE_LIMIT` hit cannot be stored as a pure abort. X1, which drops the cycle check on keys, is killed. X4, which drops the node check on types, survives untested.
- **Per walk:** every memo is a per-walk field.
  - `key_abort_memo`, the type `abort_memo` and `depth_aborted_ns` are swapped with `ProbeMemos` (`walk.rs:652-659`); X3, which removes that swap, is killed.
  - `UnitState::abort_types` is per unit.
  - `probe_override` is per-walk configuration.
  - `local.rs` and `owned_lists.rs` restore `cycle_aborts` and `node_aborts`.
- **The holes:**
  - the constant computing-mode key does not match (WA1);
  - side channels are not replayed on hits: `rule_use` (WA2); and for nested effects, `record_parents`, content operands and emits (SF-B, SF-C).

## Q2: side channels on abort-memo hits

| Side channel | Status |
|---|---|
| `left_out`, `op_refs`, `local_uses` | Replayed on type hits (`types.rs:110-123`) |
| `local_names` | Replayed on constant hits (`value.rs:1100`), but untested (X2) |
| `rule_use` | **Not replayed** on key hits (WA2) or on nested effects in type, constant and content hits |
| `record_parents` | Not replayed for nested keys (same class, not reproduced) |
| `content_operands`, `content_emits` | Not replayed (SF-C) |

## Q3: order independence

- **First review's internal every-memo harness:** 0 problems on head.
  - no rules: 3,089 queries × 13 depths, 18,546 cold `walk/depth` results;
  - rules plus `existing`, with `probe_u`, listed and existing queries interleaved with real keys in one walk: 2,802 queries × 13 depths, 20,225 cold `walk/depth` results;
  - 760 s.
- **First review's public probes:** 11 of 11 pass on head (main had 105k problems in the first review).
- **Names on against off:** 10 deep and constant sources, digests and causes identical.
- **`slip parse` -j1 against -j8:** the first review's 8-TU fixture (`deep.h`, 4 include orders). All 10 store files outside `runs/` are byte-identical.
- **New and failing:** the constant every-depth probe gives 13,827 problems (WA1), and the `#include`-order public probe fails for m = 14..20 (WA1).

## Q4: cost (debug)

Cases at three sizes, head:

| Case | n=66 | n=600 | n=2000 | HWM at n=2000 |
|---|---|---|---|---|
| (a) | 0.010 s | 0.781 s | 2.824 s | 15.8 → 71.7 MB |
| (b) | 0.016 s | 1.670 s | 6.478 s | 20.2 → **88.8 MB** |
| (c) | 0.006 s | 0.369 s | 0.379 s | 25.3 MB |
| (d) | 0.209 s | 2.300 s | 8.610 s | 16.5 → 124.0 MB |
| rewalk | 0.159 s | 0.889 s | 2.963 s | 72.3 MB |

- **Linear `W^66`:** 3,000 uses take 0.221 s (main 0.27 s); 12,000 uses take 1.012 s (W60: 0.869 s). Growth is linear.
- **lib/Support sample** (CommandLine, APFloat, VirtualFileSystem, Path, JSON; 2 reps; `map_unit` only):

| | head | main | change |
|---|---|---|---|
| wall | 52.58 s | 53.27 s | −1.3% |
| CPU | 52.55 s | 53.29 s | −1.4% |
| peak HWM | 179.9 MB | 175.7 MB | +2.4% |
| mean HWM | 143.7 MB | 142.3 MB | +1.0% |

  Every digest counter is identical between head and main on all 5 TUs.

## Q5: `NODE_LIMIT`

I tried three shapes near 10,000 nested blocks, from n=9,970 to 10,002, comparing cold and warm in one TU:
1. a use of `decltype(t+1)` in a return type, deep in a function;
2. a function template body with an ADL call to `f(T, decltype(T{},1)*)` declared after it;
3. a lambda in `decltype` with nested blocks.

None differs between cold and warm. Shapes 1 and 2 never get a key to walk past the limit (the unit itself aborts at 9,998 or 9,999). Shape 3 yields `key/cycle`.

**Classification:** reachable in principle. `node_depth` carries into keys and types (`walk.rs:774`); only `local.rs:636` and `own_spelling.rs:480` reset it. But it needs about 10k levels of recursive statement or expression nesting at the use site.

Clang rejects bracket nesting past 256 by default, so only code with deep unbracketed statement nesting could reach it. That is not real code. If it were reached, the result would be a determinate key that differs (a wrong answer), not a cause-only difference. It is logged as open; X4 should still get a test.

## Q6: mutation table

Each mutant was applied alone and run against `--lib` plus `depth_dag`, `determinism`, `rules`, `api_keys`, `owned_lists`, `rule_use` and `equal`, with `--skip zz_`. The unmutated baseline is green in 154 s.

| Id | Mutation | Result | Killed by (non-`zz`) |
|---|---|---|---|
| O2 | `local.rs`: `max_depth` not restored | killed | `wp208_tests::max_depth_restored_across_local_and_alias_due`, plus 8 others |
| O3 | `own_spelling.rs`: same | killed | `wp208_tests::every_memo_at_every_depth_no_rules`, `own_spelling::tests::*`, `equal`, `rules` |
| O4 | type abort memo keyed at depth 0 | killed | `wp208_tests::type_abort_memo_deep_then_shallow`, `variant_3_decltype_dag`, `value::tests::nesting_is_bounded` |
| O5 | rewalk keeps `rule_use` | killed | `wp208_tests::deep_rewalk_keeps_class_rule_use` |
| O6 | `depth_aborted_ns` at any depth | killed | `records::tests::wp208_deep_nesting_order_independent`, `every_memo_*` |
| O7 | content height 0 | killed | `wp208_tests::every_memo_*` (both) |
| O8 | `probe_u` height 0 | killed | `wp208_tests::every_memo_at_every_depth_rules_existing` |
| MK | `key_abort_memo` lookup disabled | killed | `wp208_tests::abort_memos_populate_and_isolate_probes`, plus a 1200 s timeout (`mf1_value_dag`) |
| MT | type abort lookup disabled | killed | `abort_memos_populate_and_isolate_probes`, `value::tests::const_abort_memo_reuses_depth_aborted_chain`, `expr_profile::…linear`, plus a timeout |
| MV | constant pure-abort storage off | killed | `value::tests::const_abort_memo_reuses_depth_aborted_chain` |
| M1 | `fits_depth` always true | killed | `depth_dag::mf1_*`, `deep_nesting_*`, `records::tests::wp208_*` |
| O1 | `<` for `<=` in `fits_depth` | killed | `expr_profile::tests::a_chain_at_the_depth_limit_is_linear`, `records::tests::wp208_*`, plus a timeout |
| R10 | drop `aborted.extend(all_hits)` | killed | `counterfactual_oracle_unions_cf_all_hits` |
| R11 | `.take(16)` | killed | `counterfactual_oracle_toggles_beyond_16` |
| R12 | `cf_except` loop off | killed | both oracle tests |
| X1 | key abort memo stores cycle-tainted results | killed | `tests::a_key_below_a_cycle_is_not_memoised` |
| X2 | constant abort hit skips `local_names` | **survived** | (none) |
| X3 | `key_abort_memo` not swapped in probe mode | killed | `wp208_tests::abort_memos_populate_and_isolate_probes` |
| X4 | type abort memo stores `NODE_LIMIT` hits | **survived** | (none) |
| X5 | computing-mode constant abort lookup deleted | **survived** | (none); corroborates WA1 |
| X6 | `in_rewalk` guard removed | **survived** | (none) |

## Q7: regressions (head)

| Suite | Result |
|---|---|
| `slip_digest --lib` | 378 passed, 4 ignored |
| `--test depth_dag` | 18 passed |
| `--test rules` | 23 passed |
| `--test equal` | 8 passed |
| `slip_cli --test pitfalls` | 21 passed |
| oracle loop (`records::tests::counterfactual_oracle_*`, 5 tests) | 50 of 50 passed (67 s) |

The 8 suites run alongside them (`api_keys` 28, `determinism` 11, `owned_lists` 10, `rule_use` 9) are also green.

## Kiln findings

No defects that affect this PR. One conformance note for the batch:
- Kiln parses more than 10,000 nested `{` (and parentheses) with no limit and no diagnostic.
- Clang's default `-fbracket-depth=256` rejects that ("bracket nesting level exceeded maximum of 256").
- A matching limit would also bound how far `NODE_LIMIT` can be reached.

## Housekeeping

- The probes are in `/Volumes/AgentWork/slip-helper/.build/review-208/b/`: `zz_208b.rs`, `zz_208b_keys.rs`, `zz_208b_value.rs`, plus scripts and logs (`mutants2.log`, `mut2-*.txt`, `time5-{head,main}.log`, `attr-{head,main,r0}.txt`, `cost-head.log`, `fifty.log`).
- The originals were deleted by explicit path, and `/build/slip-helper/zz-208b` was removed.
- The worktree is back at `fd315ab71`, and `git status --short` is empty.