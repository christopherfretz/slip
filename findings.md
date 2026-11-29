I couldn't save `findings.md`: the harness refused the write because subagents must return findings as text. The complete document follows; please save it to `/Volumes/AgentWork/slip-helper/.build/review-122/e/findings.md` yourself.

# WP-122 FR4 re-check e (Kiln K1 tripwire, per-node bless, locator-broken; trusted base)

I re-checked head `4c5ebad5a`, which holds main `d3740ce0b`, in `/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-122e`. That worktree ends clean: `git status --short` is empty.

I used one temporary worktree, `zz-122e-fr3`. It was first at FR3's `65bad21ea`, for the before-and-after node dump, then at `4c5ebad5a` with Kiln `41741ec90`, for Q1. That worktree, its Kiln worktree, `/build/slip-helper/target-zz-122e-fr3` and `/build/slip-helper/zz-122e` are all removed.

Everything is in `/Volumes/AgentWork/slip-helper/.build/review-122/e/`:
- **Probes:** `probes/q2`, `q2b`, `q3`, `w1` and `cc/q3`.
- **Harnesses:** `zz_probe.rs` (patched to compare unit keys as well as names), `zz_nodes.rs`, `judge2.py`, `q6.sh` and `kexp.sh`.
- **Mutants:** `mut/mine_e.py`, `mut/run.sh` and `mut/results.txt`.
- **Logs:** `logs/`.

## Verdict

**Merge FR4 as trusted base.**
- I found no wrong answer, and nothing in FR4 must change.
- The tripwire is exact (one theoretical gap, see N2), lives only in the tests, and fires as designed on the Kiln K1 fix. I ran the gate with Kiln `41741ec90` to confirm this.
- N3 holds: every qualified site-9 pair is digested, with Rule 13 on and off.
- The per-node bless is deterministic and hides nothing.
- Every count that moved in main's merge is explained.
- Every regression suite passes.

There are three should-fixes, none of which is a wrong answer:
- **SF1:** N3's qualified site-9 record has no test.
- **SF2:** a node past `MAX_INCLUDE_DEPTH` is refused under the generic cause, where the spec says the named one.
- **SF3:** one locator-broken arm has no test.

## Wrong answers

None. Each pair below was judged with the net off and on, and with Rule 13 off and on:
- 34 pairs where a qualified site-9 lookup changes meaning (Q2);
- the qualified-form controls in `q2b`;
- the include-depth pairs (Q3).

Every changed unit came out CHANGED, added, removed or refused. No pair had every unit equal.

clang proves every Q2 meaning change. A `static_assert` on the lookup's result holds in A and the opposite one holds in B, with `clang++-19 -std=c++20 -fsyntax-only -DPROOF [-DB]`.

## Must-fix

None.

## Should-fix

### SF1. N3 has no test: the site-9 record for a qualified name is unpinned (my mutant E2 survives)

- **Where:** `crates/slip_digest/src/operands.rs:1508-1511` (`site9_reached`).
- **The mutant:** E2 records `name_lo` only when the name is unqualified. It passes every `--lib` test, `--test reach` and the gate.
- **It is observable:** under E2, several `probes/q2` pairs become unaccounted and are refused:
  - the `_BitInt(sizeof(NA::NB::make(x))*8)` pair;
  - the `g1<int>` explicit-instantiation `noexcept` pair;
  - the friend `noexcept` pair;
  - the `vector_size` pair;
  - the declarator-qualifier pair.
- **Logs:** `logs/q2-E2.log`, against the baseline `logs/q2.log`.
- **Severity:** over-refusal only. The site-9 record can only accept a node, so fewer records can only refuse more.
- **Proposed fix:** add a lib test next to `fr4_sf3_site9_proof…` (`reach.rs:5543`). It should assert that the orphan `UnresolvedLookupExpr` of `NA::NB::make(x)` and of `::make(x)` is accepted through the site-9 arm in two places: a `_BitInt` width and an explicit-instantiation `noexcept`. The q2 probes are ready-made fixtures, and the test kills E2.

### SF2. A node deeper than 64 inclusions, inside an extent the locator can record, is refused under the generic cause

- **Where:** `reach.rs:2305` and following, the outward loop of `locate_rows` (`reach.rs:2286`).
- **What happens:** past `MAX_INCLUDE_DEPTH` the loop gives up and returns no owner. The node is then unowned and refuses the whole TU under `spelling/unreached`, with `digest.reach.locator_broken=0`.
- **Probes:** `probes/q3/b_node_{64,65,80}`. Each has a node 64 or more inclusions below a declaration in the main file. With Rule 13 off, every unit is refused, TU-wide, under `spelling/unreached`. At depths 62 and 63 the node is placed correctly and only its unit is refused.
- **Severity:** it fails closed, so it is not a wrong answer.
- **Spec conflict:** `spec/digest.md:2786-2789` says an "inclusion chain it cannot follow" is refused under its own cause, `reach/locator-broken`. This path does not do that.
- **Proposed fix:** in `locate_rows`, tell "gave up at the bound" apart from "reached the main file". Treat the first as a broken locator, or give it a named cause, in `apply_net`'s cause selection (`reach.rs:646`). Add `b_node_64` as a test.
- **Alternative:** narrow the spec sentence to extents only.

### SF3. A skipped `Derived` owner whose extent cannot be recorded is untested (my mutant E5 survives)

- **Where:** the `Skipped` (Derived) branch, about `reach.rs:2207-2232`.
- **The mutant:** E5 ignores `record_locator_span`'s result for the `Skipped` extent rows.
- **Why it survives:** the only end-to-end broken-locator tests use other owners. For a `Derived` owner that has a body, the body-span record still breaks the locator, which masks the mutant.
- **Which way it errs:** toward unsoundness. An unrecorded `Skipped` row that does not break the locator lets an enclosing row take the node, which is what M3 forbids.
- **When it shows:** only with a bodyless `Derived` declaration whose extent crosses a chain of 65 or more inclusions.
- **Proposed fix:** add a lib test for that case, in the style of the existing skipped-`Derived` tests, that asserts the locator is broken.

## Notes

### N1. With Rule 13 on, a broken locator still refuses the whole TU in any real TU

When nothing can be placed, every orphan lookup that would otherwise be accounted through its owner becomes unaccounted. In `probes/q3/a_split_{64,65,80}` and `c_deepdecl_{64,65,80}`, the `other(1)` orphan in `keep()` refuses every unit under `reach/locator-broken`, with counter 1, even with Rule 13 on.

This fails closed, and 65 levels of inclusion is exotic. But this sentence reads as if a broken locator were harmless with Rule 13 on: "A broken locator with every node accounted refuses nothing" (`reach.rs:46-47`, `docs/wp/WP-122.md:294`). The cycle test's Rule-13-on assertion passes only because that fixture has no other orphan.

Proposed fix: reword the sentence, add the a and c probes as tests, and list "a declaration 65 or more inclusions deep refuses the TU" in the WP's limits.

### N2. The tripwire matches by location key, not by node identity

The key is "dir (side): place kind unit=…" (`tests/reach.rs:184`). A different node of the same kind, at the same place and in the same unit, could hide behind it only if one of the blessed nodes vanished at the same moment. When both are present, the duplicate arm in `check_tripwire` (`tests/reach.rs:264-292`) catches it, and any other place, kind, unit, side or pair is caught too.

Expression ids are not stable across Kiln pins, so matching by location is right. Adding `deps` and `parents` to the key would narrow the gap at little cost.

### N3. E3 is equivalent for soundness

In E3, `include_chain` returns its partial chain at the bound. Any common inclusion found in the partial chains is the true innermost common inclusion, so E3 only makes the locator more permissive. No test is needed.

### N4. E6 is killed only incidentally

E6 splits `include_chain`'s bound to 8. Only `reach_stdlib_units` kills it, with "tables off must refuse whole TU (13053) vs tables on (13976)", because libstdc++ extents run deeper than 8 inclusions. No named N2 test covers the `include_chain` side of the shared constant; `fr4_n2_…` covers only the outward search. A split-extent test at depth 63 would pin it.

### N5. A parenthesised site-9 call is refused (over-refusal)

`(NA::NB::make)(x)` in a site-9 context is unaccounted (`probes/q2b`), because its `ParenExpr` parent is unreached. This is outside FR4's change; I did not check the unqualified form.

### N6. W1 is fixed by WP-212, but the pair is still refused with the net on

In `probes/w1`, with the net off, `ei<&f>()` is now CHANGED by key. With the net on, the orphan lookup at `main.cpp:6:17` is still unaccounted, so the unit is refused under `spelling/unreached`. Now that WP-212's key reads the referent, this is an over-refusal. It belongs to WP-212's reach marking, not to FR4.

### N7. Re-check d's probe harness compared units by name only

That could hide a change that shows only in a unit's key, and it is why W1 first looked open here. Such a comparison can only report "equal" where something changed, never the reverse. Every probe in this round showed changes or refusals, so no conclusion changes. The copy in `e/` compares keys too.

## Status of re-check d's items

| Item | Status | Evidence |
|---|---|---|
| W1 | Closed in main (WP-212) | CHANGED by key with the net off; still refused with the net on (N6) |
| G | Closed (interim tripwire) | Q1; Kiln `41741ec90` makes both nodes vanish |
| SF1 | Closed | `fr4_sf1_…` kills MF3-no-inner-pieces: `t.inc:1:37` is charged to `S::m` as Unaccounted |
| SF2 | Closed | `fr4_sf2_…` kills Y8: located `None` vs `Some("S")` |
| SF3 | Closed | The named tests kill O2, MF2-nosite9, MF2-site9-anyunit and Y1 on the predicate itself; the moved-node print works |
| SF4 | Open (Kiln #1) | Not re-checked |
| SF5 | Closed, with SF2 above | Cause and counter are right on every path that breaks the locator |
| N1 | Unchanged (open) | Out of scope |
| N2 | Closed, with SF2 and N4 | One shared constant |
| N3 | Closed, with SF1 | Q2 |
| N4, N5 | Accepted | Y5 and Y6 still survive |
| N6 | n/a | |

## Answers

### Q1. The tripwire

**Is it exact?** Yes, with the gap in N2.
- It matches by pair, side, place, kind and unit.
- A duplicate is caught.
- These are all caught: a node of another kind at the same location; the same kind in the same unit at another location; a third node; either node removed.
- `kiln_k1_tripwire_is_exact` kills my E1, which matches by unit only.

**Is the refused unit right?** Yes.
- `KILN_K1_REFUSED` is exactly `O::S::<friend O::In>` on side A, and both nodes sit in that friend's head.
- The over-refusal is that unit only: 1 refusal, 0 TU-wide, 0 unowned.

**Is it test-only?** Yes. `KILN_K1_*` and `check_tripwire` appear only in `tests/reach.rs`, and nothing under `src/` refers to them, so the production net is unchanged.

**What will a pin move to Kiln `41741ec90` hit?** I ran it in the temporary worktree, with minimal adapter patches:
- `slip_kiln`'s `read` now returns `Option<Arc<[u8]>>`;
- `clause_extents` and `dump_stmt_extents` were added to `Args`;
- `decl_qualifier: _`;
- `Role::Label` and `RefRole::Label`;
- the schema pin asserts were disabled.

The gate reported `unaccounted=0` and `net_refusals=0`. It then panicked with exactly the intended message: "the Kiln K1 tripwire node(s) vanished … remove KILN_K1_TRIPWIRE …" (`logs/kexp.log`).

For the pin-move WP:
- The gate covered 8,620 sides, not 8,640: 20 sides no longer parse. I did not investigate them.
- Audited nodes were 4,813, not 4,819.
- The adapter breaks listed above will need real fixes.

### Q2. N3, the dropped `qualified_lo`

N3 holds. I ran 34 pairs: each of the constructs below, written once as `NA::NB::make(x)` and once as `::make(x)`.
- explicit-instantiation `noexcept`;
- friend `noexcept`;
- qualified friend `noexcept`;
- qualified friend template argument;
- declarator qualifier;
- `_BitInt`;
- placeholder constraint;
- explicit-instantiation template-id;
- destructor;
- qualified destructor, in two forms;
- `vector_size`;
- conversion operator;
- qualified conversion operator;
- using-declaration;
- `typename T::template X<…>`, in an expression and in a declaration.

The clang PROOF asserts pass on both sides. Every pair is digested (CHANGED, added or removed units) with 0 refusals in all four modes (Rule 13 off and on, net off and on).

The lookup's location is always the name's, not the qualifier's. For example, the `_BitInt` nested case is at column 24, which is `make`. So `name_lo` matches, and `qualified_lo` was dead, as FR4 claims.

The `q2b` controls:
- A macro qualifier (`QQ make(x)`), a macro name (`MK(x)`) and a qualified `operator+` are accepted.
- The parenthesised form is N5.

Fewer site-9 records can only refuse more, so this change cannot produce a wrong answer. The remaining gap is a test (SF1).

### Q3. N2 and SF5

| Chain | Depth 62, 63 | Depth 64, 65, 80 |
|---|---|---|
| a: extent split, head deep, tail in main | Placed; only the unit is refused with Rule 13 off | Locator broken; every unit refused under `reach/locator-broken`, counter 1, Rule 13 off and on (N1) |
| b: node deep, extent in main | Placed | TU-wide under `spelling/unreached`, counter 0 (SF2) |
| c: a whole declaration deep | Fine | Locator broken; every unit refused under `reach/locator-broken` (N1) |

Nothing past the bound passes silently.

How each path that breaks the locator is covered:
- **Include cycle, and depth 66 or more:** end to end, by the FR3 and FR4 tests.
- **Missing file, end past the file:** unit tests only, `fr4_sf5_unrecordable_ends_record_nothing` (`reach.rs:5284`).
- **Ends out of order:** no test.
- **The skipped-`Derived` arm:** untested (SF3).

The counter is 1 only when the TU-wide refusal comes from a broken locator, and 0 on path b. E4 (counted but not refused) is killed by `fr3_mf3_unrecordable_extent_breaks_the_locator` and `fr4_sf5_include_cycle_breaks_the_locator_under_its_own_cause`.

### Q4. SF1, SF2 and SF3

**Do the named tests kill for the right reason?** Yes. I read the failure messages:
- SF1: `t.inc:1:37` is charged to `S::m` as Unaccounted.
- SF2: located `None` vs `Some("S")`.
- SF3: the predicate turns true under each mutant.

**Is the bless deterministic?** Yes. The gate passed three times, comparing against `nodes.txt` each time:
- with the default pool;
- with `SLIP_TEST_THREADS=1 RUST_TEST_THREADS=1`;
- with `SLIP_TEST_THREADS=7 RUST_TEST_THREADS=3`.

My independent dump (`zz_nodes`) equals `nodes.txt`. When I temporarily edited `nodes.txt`, the test failed and listed both moved nodes, including a "(none) -> …" move.

**Does it hide anything?** No.
- The tripwire check runs before the bless, so a bless cannot accept an unaccounted node.
- The 2 unaccounted lines are exactly the tripwire nodes.
- In the 30 sampled lines, each node's unit matches its source line.
- All 197 `unit_already_indeterminate` nodes sit in units with a non-empty cause (74 `using-enum`, 34 `pseudo-destructor-qualifier`, and so on).

**The counts that moved.** I dumped every node at FR3's `65bad21ea`, which reproduces 2171/178/213, and at FR4 (`logs/nodes-diff.txt`). No node in a pre-existing pair directory moved.
- **−16 `unit_already_indeterminate`:** WP-126 (`19b5df45f`) moved 4 pairs from `indeterminate/` to `differ/`:
  - `spelling-friend-in-local-class`;
  - `spelling-friend-member-template-arguments`;
  - `spelling-friend-qualified-function`;
  - `spelling-friend-template-arguments`.

  Each has an `UnresolvedLookupExpr` and a `CXXUnresolvedConstructExpr` on sides A and B, 16 nodes in all. WP-126 now reads these friend forms, so the nodes are reached.
- **+80 `sema_resolved_lookup` and +2 `sema_resolved_member`:** all in new pair directories (WP-172's `rules/existing/*` and WP-126's `wp126-*`).
- **+2 unaccounted:** the tripwire.

### Q5. Mutants

See the mutation table. The three gate-only kills still fail on real unaccounted nodes, not on the table: O4 (4 nodes), P2 (2) and Y2 (19).

### Q6. Regressions

The merge fix-up `fb903be7d` only adds `reach_net: false` at `tests/rules.rs:2828`, which is correct. All suites pass:

| Suite | Result |
|---|---|
| `slip_digest --lib` | 422 passed, 4 ignored, 1 failed: the known flake `records::tests::counterfactual_oracle_unions_cf_all_hits` (walk/depth), which passed when rerun alone |
| `--test reach` | 11 ok |
| `--test written_on_off` | 8 ok |
| `--test differ` | 7 ok |
| `--test equal` | 8 ok |
| `--test rules` | 23 ok |
| `slip_cli --lib` | 34 ok |
| `--test pitfalls` | 21 ok |

The gate reported dirs=4384, sides=8640, audited=4819, unreached=2751, unaccounted=2, unowned=0, TU-wide=0, net_refusals=1. These match FR4's claims.

## Mutation table

Each mutant ran alone with `--lib` and `--test reach`, and was reverted with `git checkout --` (`mut/results.txt`). FR4's own table has 47 mutants, of which 41 are killed. I re-ran its survivors and its gate-only kills, and added E1 to E6.

| ID | Mutation | Result | Killed by |
|---|---|---|---|
| RB8 | No body-span rows (unit branch) | Survives; equivalent | – |
| F-S3a | Third disjunct drops `!= NoOwner` | Survives; equivalent | – |
| F-skipbody | No body-span rows (skipped branch) | Survives; equivalent | – |
| Y5 | Site-9 recorded in dropped streams | Survives; accepted (d N4) | – |
| Y6 | Fold key ignores the inclusion | Survives; accepted (d N5) | – |
| O4 | Friend skip | Killed | Gate only: `reach_gate_all_pairs`, 4 unaccounted |
| P2 | Site-9 arm requires a non-templated unit | Killed | Gate only: `reach_gate_all_pairs`, 2 unaccounted |
| Y2 | Site-9 order arm removed | Killed | Gate only: `reach_gate_all_pairs`, 19 unaccounted |
| E1 | Tripwire matched by unit only | Killed | `kiln_k1_tripwire_is_exact` |
| **E2** | Site-9 `name_lo` recorded only for unqualified names | **Survives; observable over-refusal** | None (SF1) |
| E3 | `include_chain` keeps its partial chain at the bound | Survives; equivalent for soundness | – (N3) |
| E4 | Broken locator counted but not refused | Killed | `fr3_mf3_unrecordable_extent_breaks_the_locator`, `fr4_sf5_include_cycle_breaks_the_locator_under_its_own_cause` |
| **E5** | Skipped `Derived` unrecordable extent ignored | **Survives; untested arm** | None (SF3) |
| E6 | `include_chain` bound split to 8 | Killed (incidentally) | `reach_stdlib_units` (N4) |

## Kiln findings

I found no new Kiln defect.
- **K1 is fixed at Kiln `41741ec90`** (WP-3737). The gate run in Q1 confirms it: with that Kiln, the gate reports 0 unaccounted nodes and the tripwire fires. It waits for the pin move. Re-check d's reproduction still applies.
- **K2** (structured-binding `get<I>` lookups) is still open.
- **For the pin-move WP:** 20 sides stop parsing at `41741ec90`. That WP should list them and send any valid one to `kiln-helper` with a reproduction.