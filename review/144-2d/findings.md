I found no wrong answer and no must-fix in this fix round. There are two should-fix items and five notes. Writing `findings.md` was refused, so the full text is below.

# WP-144 PR 2c fix round 1: re-check (`0d11f3a1`, head `4b0eafd7`)

The trusted-base change in `owned.rs` only ever adds causes, so it fails closed. It changes no digest byte in a run without an `existing` list: I compared 20 digests, and they are identical across the fix round and between main and the branch.

All regressions pass on `4b0eafd7`:
- `declare`: 45/45
- `records`: 14/14
- `pitfalls`: 21/21
- the `slip_digest` lib tests and `rules` (702 run, 5 pending)

No run hit status 137 and `capped-run` killed nothing.

`git status --short` is empty at the end. I had to initialise `kiln` in the worktree (it was not checked out); it is at the pinned `040bc36b`.

The `zz_` probes are deleted from the worktree. Copies are in `/Volumes/AgentWork/slip-helper/.build/review-144/2d/`: `zz_rev2d.rs`, `zz_bytes.rs`, `bytes.sh`, `mutants2d.py`, `runmut2d.py`, `all.sh`, the logs (`zz1.log`, `zz2.log`, `bytes-*.log`, `reg-*.log`, `runmut.log`) and `mut/`.

The merge check passed. `git diff 0d11f3a1 4b0eafd7` on `declare.rs`, `owned.rs` and `records.rs` is main's own WP-156 diff (`284baa7c..3f2a2a8f`), line for line, with one exception (N1).

## Wrong-answer
None.

## Must-fix
None.

## Should-fix

**SF-A. P5 accepts a class member when the member's key parent has no pre-image record** (`crates/slip_cli/src/declare.rs:860`, `pre.keys.get(&pid).is_some_and(|pk| pk.kind != KeyKind::Namespace)`).
- Probe (`zz_mf1`, `MF1-static-in-function`): `namespace acme { int f() { static union { int lu; int lv; }; return lu; } }`.
- The record `acme::f()::local(0)::(anonymous union)()` is the implicit constructor of a function-local anonymous union, so it is a class member. Its key parent is `Unit(id)`, and no pre record has that id.
- `relocate legacy => :: acme` with `existing acme::f()::local(0)::(anonymous union)()` is accepted ("OK existing 1"). The walk never uses it: `existing_use` is empty.
- In `FL-fh-ctor` it is listed next to `acme::f()` and `acme::h()`. The result is EQUAL, but this entry is reported as unused. So it fails closed.
- Fix: `is_none_or(|pk| pk.kind != KeyKind::Namespace)`. Every namespace has a record, so a parent that is not in `pre.keys` is never a namespace. Add this fixture.

**SF-B. The "entity rule into a listed namespace" refusal is unpinned.** Mutant M3e survives: it pushes `target_parents` only for namespace rules (`declare.rs:1066`, `if is_ns && …`).
- HEAD refuses these cases correctly, in both line orders:
  - `relocate legacy => :: other` / `relocate legacy::g() => acme::newlib :: g` / `existing acme::newlib` (ENT-into);
  - SA4 with an entity second rule (SA4-entity-rule).
- But no test in `tests/declare.rs` has a non-namespace `relocate` whose target lies under a listed namespace.
- Under the mutant the list would be accepted and verify would report findings (it fails closed). Add the case to `wp144_pr2c_existing_followups`.

## Q1: `owned.rs` `finish_probe_cause` (`owned.rs:471`), trusted base

**Can `ans == true` arrive with a `Some` cause?** No, on either path.
- `listed_res` gives `(true, None)` for the direct and `p_listed` arms.
- `existing_res` gives `(true, None)` for `n_listed`, the probe match and the local match.
- `resolve_probe_abort` returns `(forced, None)` under the oracle and `(false, Some(c))` otherwise.
- So `if ans { return None }` drops nothing, and recording on `ans` is the same as before.
- Tripwire T1 (`assert!(cause.is_none())` inside `if ans`) never fired across the lib tests, `rules` (702 fixtures) and `records`.

**Can the fallback attach a stale cause from another toggle?** No.
- Each oracle toggle is a fresh `Walk` (`fresh_with_override` calls `Walk::new`), so `probe_causes` is per walk.
- Under `probe_override`, every abort arm returns a `None` cause: `resolve_probe_abort` and both `in_progress` arms. Nothing is recorded in an oracle walk.
- Within the real walk, the fallback reuses the same entity's own earlier top-level abort cause, and `cause.or_else` prefers the current one. So the cause reported is always a real abort of that entity.
- A memo entry can now hold `(false, Some(c))` when the latest computation of that entity was clean. That is intended ("cannot drop an earlier abort cause"). It only marks more units indeterminate and changes no key id.

**Is it a soundness fix?** It is conservative rather than strictly needed.
- The warm `false` answer is computed cleanly. What the old code lacked was oracle agreement, not a wrong key.
- The cost is that an entity whose probe aborted once at top level stays indeterminate after warm-up, and so do its members (N5).

**Where the fallback fires** (tripwire T2):
- 20 times in the lib tests, all for namespaces during the `ns_table` build;
- twice in `rules` (`wp144_probe_abort_clean_and_aborted_directives`, non-namespace, `existing_res`).
- Mutant O1 (drop the fallback for non-namespaces only) survives everywhere. Consumers already fall back to `probe_causes[e]` for `e` itself (`keys.rs:283`, `ns_refs.rs:470`), so the `existing_res` half is redundant in the tests (N3).
- O3 (drop the `ans` guard) survives: no test has an entity that aborted and later answers `true` (N3).

**Does any key change without a list?** No.
- Code: `listed_res` returns early when `existing` is empty, and `existing_res` when `!has_existing()`, before `finish_probe_cause`. `probe_override` is `None` in every production walk.
- Probe (`zz_bytes.rs`, `bytes.sh`): four sources (ADL with an inline namespace and an anonymous union, the real `requires { [] {} }` key cycle, 210 nested unnamed namespaces aborting `walk/depth`, enums and C linkage). Each is digested under three tables (none / `acme→legacy` / `legacy→acme` + `other→x_old`), with and without an `existing` list. That is 20 hashes of the whole `Output` per commit, with `parse_with_tables`.
  - `0d11f3a1~1` vs `0d11f3a1`: identical, all 20.
  - `3f2a2a8f` (main) vs `4b0eafd7`: identical, all 20, including the list runs.

## Q2: MF1

**The first review's probe (AU) now passes.**
- `existing acme::au` / `acme::bu` are accepted and verify EQUAL with every entry used, in either line order.
- `au` alone leaves 2 findings (`bu`), which is correct.

**Variants.** Every class member is refused, except SF-A:
- **Anonymous union in an unnamed struct at namespace scope** (`struct { union { int sa; }; int sc; } sobj;`):
  - refused: `…::sa`, `…::sb`, `…::sc`, the union class, its object and the constructor;
  - accepted: `acme::sobj` and the struct (used by the walk).
- **Anonymous struct in a namespace-scope anonymous union:**
  - `acme::ua`, `acme::ub` and `acme::uc` are accepted (namespace parent, used); the class-parented duplicates `acme::(anonymous union for ua)::…` are refused;
  - it verifies EQUAL with the full list (AS-full); without `ub` it leaves 2 findings.
- **Unnamed namespace** (`namespace { union { int nu; int nv; }; }`): `nu` and `nv` are accepted as locals and verify EQUAL with the full list (UN-full, `existing_local` 0–3).
- **Class field through an anonymous-union chain** (`struct C { union { int cu; struct { int dd; }; }; }`): everything is refused (`C::cu`, `C::dd`, `C::(anonymous union…)::…`, the constructor, `C::k`); only `acme::C` itself is accepted.
- **`static` anonymous union in a function:** the implicit constructor is accepted (SF-A).

## Q3: MF2

§2.3 as changed (`spec/verify.md:856`):

> A named namespace matched by a `relocate` line's rule (mapping its parent chain through the file's rules) or enclosing (or equal to) a rule's target parent chain (where moved entities arrive; a rule whose matched entity merely lies under the listed namespace and moves elsewhere is accepted, because the rule still applies to that entity and the namespace's remaining members are existing), …

The code matches this text:
- `map_traced(probe)` uses the mapped parent, the rule's own key space.
- `under` climbs each `raw_parent` (the unmapped post-image id where the entity lands) through `post.keys`, comparing against `k.id()`.
- Root and C-linkage targets are left out; neither can be a named namespace.
- Comparing in the unmapped space is right: `listed(n)` compares `U(n)`, the unmapped dependency-view key, against `existing`.

Results, in both line orders unless noted:
- **Refused (correct):**
  - SA1: an inline namespace on the target chain, listing `acme` or `acme::v1`.
  - SA3: a nested target with C++17 `namespace acme::inner::x {}` in the post-image only, listing `acme`.
  - SA3b: a pre-and-post `acme::inner`; listing `acme::inner` (encloses) and `acme::inner::x` itself (matched).
  - SA4: two rules, only the second's target under the listed namespace. Also with the rules swapped (line 2 order error, fine), a mid-file `existing` (line 2), and an entity second rule.
  - SA8.
  - SELF: the target is the listed namespace, `:: acme` + `existing acme`, and `acme :: newlib` + `existing acme::newlib`; the parent `acme` is refused too.
  - ENT-into.
- **Accepted and EQUAL:**
  - SA5 and SA5b, now through declare.
  - SA5c (a function moved out of the listed namespace).
  - SA7, SA7b (sibling), SA7c (inline namespace listed), SA7d (root sibling).
  - SA3-side-sibling. It has 1 finding, `Added acme::inner`, which is the same as its no-`existing` control, so the list adds no finding.
- **Accepted with findings (fails closed):**
  - SA5d: moved out, plus a new same-named entity left in the listed namespace, 2 findings.
  - SA6 (N6, per the ruling): 4 findings.
  - SA1-elided-inline: the rule names `acme :: inner` but the post-image puts `inner` inside inline `v1`. 5 findings, the same as without the list.
- **Target parent only in the pre-image** (`relocate legacy => acme::gone :: x`): `NoUnit` on the relocate line, which comes first.
- **Target parent only in the post-image:** the climb works (SA3).

No over-refusal and no wrong acceptance.

Removing `probe_id`, `under(r.parent)` and the `pre.keys` fallback is sound for the same reason: target parents are post-image ids, so they are always in `post.keys`.

The spec's error table at `spec/verify.md:992` still says "matched by or enclosing a `relocate` rule" (N2).

## Q4: SF1 / R5 (`zz_sf1`)

**Refused, each with a true message:**
- `glob()`: "is at global scope".
- `acme::cf()`, `acme::cg()` (an `extern "C" {}` block) and `gcf()`: "has C language linkage …".
- `acme::SE::P` and `acme::SE::Q`, and the unscoped `acme::U1`, `acme::U2`, `acme::AnonE1`: "not a direct member of a namespace".

**Accepted and used by the walk:**
- `acme::SE`, `acme::UE`, the anonymous enumeration;
- `acme::Al`, `acme::Td`;
- `acme::v`, `acme::lam`;
- `acme::f()`, `acme::vf(__va_list_tag *)`;
- `other`.

**Builtin.** No real-C++ record with a `Builtin` parent arose: `__builtin_va_list` shows up as `__va_list_tag` with a Root parent and is `DependencyEntity`. So the Builtin arm is covered only by the synthetic record in `tests/declare.rs` (N4).

**`<order>`.** It is refused as "is at global scope", which is not quite true: it is not an entity (N4).

## Q5: SF2 / SF3

**R10, R11 and R12 are killed for the right reason.** Each is killed by the exact assertion the handback names, with the expected message:
- R10: `unions_cf_all_hits`, "stripping gate cause must be caught via cf_all hit y".
- R11: `toggles_beyond_16`, "… caught by cf_only(t18)".
- R12: `toggles_beyond_16`, "… caught by cf_except(t3)".
- `override_hits` is a `BTreeSet`, so `pos_t18 >= 16` is deterministic.

**The real fixture reaches a real `KEY_CYCLE`.** Mutant SF3-RKC (skip the override for `KEY_CYCLE` in `resolve_probe_abort`) is killed by:
- `counterfactual_oracle_real_key_cycle`, at the `key_agreement` call (`records.rs:967`), so the kill is behavioural, not the `assert_eq!`;
- `counterfactual_oracle_catches_missing_cause`;
- 8 `rules/existing/probe-abort-*` fixtures.

That cycle is the one `key_in` hits at `keys.rs:268`, reached through `probe_u` and then `resolve_probe_abort`.

**The `in_progress` cycle arms are still synthetic-only.** R8s and R9s (the first review's R8 and R9, run with `--skip counterfactual_oracle_toggles_key_cycle`) both survive the lib tests, `rules` and `records`.
- The handback's argument that these arms are unreachable on valid ASTs holds as far as I traced it:
  - `listed_res` recurses only to the namespace parent;
  - `key_in` checks `keys_in_progress` before `entity_view_res`.
- So SF3 is closed for the real `KEY_CYCLE` path. The `listed_in_progress` and `in_progress` guards are defensive and pinned only synthetically, which is acceptable as stated.

## Status of the first review's items

| Item | Status |
|---|---|
| MF1 | Closed |
| MF2 | Closed: SA5 and SA5b EQUAL through declare; spec prose updated (table wording N2) |
| SF1 | Closed (Builtin covered only synthetically, N4) |
| SF2 | Closed |
| N2 / R10 | Closed |
| SF3 | Closed for the real cycle path; the `in_progress` guards remain synthetic-only, with a stated reason |
| N1 (oracle cost) | Open, unchanged: test-only |
| N4 | Closed by MF2 (R2–R4 code removed; R1 is now killed) |
| N6 | As ruled (a verify-time finding) |
| N7 (alias target) | Open, unchanged |
| N8 | Not re-tested |
| N3, N5, N9, N10 | Hold |

## Mutation table
K = killed, S = survived. Logs are in `/Volumes/AgentWork/slip-helper/.build/review-144/2d/mut/`.

| # | Mutant | Result | Killed by / reason |
|---|---|---|---|
| R1 | drop the `target_parents` check | K | `existing_namespace_with_member_moved_out_verifies_equal`, `wp144_pr2c_existing_followups` |
| R5 | refuse only `Class` parents | K | `existing_anon_union_member_accepted_and_verifies_equal`, `followups` |
| R6 / MF1 | restore the `Field` clause | K | `existing_anon_union_member…`, `followups` |
| R8s | `listed_res` cycle ignores the flip, synthetic test skipped | S | arm unreachable on real ASTs; synthetic-only |
| R9s | `existing_res` cycle override off, synthetic test skipped | S | same |
| R10 | drop the `cf_all` union | K | `counterfactual_oracle_unions_cf_all_hits` |
| R11 | `.take(16)` | K | `counterfactual_oracle_toggles_beyond_16` (`cf_only(t18)`) |
| R12 | no `cf_except` loop | K | `toggles_beyond_16` (`cf_except(t3)`) |
| MF2-SA5 (FR1) | restore `under(r.to_parent)` | K | `existing_namespace_with_member_moved_out…`, `followups` |
| SF1-CL (FR1) | accept `CLinkage` | K | `existing_anon_union…`, `followups` |
| SF3-RKC (FR1) | no override for `KEY_CYCLE` | K | `real_key_cycle`, `catches_missing_cause`, 8 `rules/existing/probe-abort-*` |
| LPC (FR1) | no `probe_causes` fallback in `listed_res` | K | `toggles_beyond_16`, `unions_cf_all_hits` |
| O0 | no fallback at all | K | same as LPC |
| O1 | no fallback in `existing_res` | S | redundant with the consumers' `probe_causes` fallback (N3) |
| O3 | drop the `if ans` guard | S | untested; fails closed (N3) |
| M3a | do not climb the target chain | K | `followups` |
| M3b | ignore equality with the target parent itself | K | `existing_namespace…`, `followups` |
| M3c | `map_traced` check off | K | `wp144_existing_resolution_and_errors`, `followups` |
| M3e | `target_parents` only for namespace rules | S | SF-B |
| M3f | push the mapped `new_parent` | K | `existing_namespace…`, `followups` |
| T1 | tripwire: `ans` with a cause | never fired | — |
| T2 | tripwire: fallback fires | 20 hits (lib, namespaces, `ns_table` build), 2 (`rules`, `existing_res`) | — |

FR1's 14 claims: I re-ran 7 (MF1/R6, MF2-SA5, MF2-SA4/R1, SF1-CL, R5, SF3-RKC, ListedProbeCause) plus R10, R11 and R12. All are killed.

## Notes

**N1. The merge dropped two parse-error asserts.** Merges `b38cab01` and `4b0eafd7` took main's `parse_with_tables` form of `records::tests::with_units` and `a_unit_without_a_key_is_kept`. That dropped the `assert_eq!(p.errors, 0, "parse errors")` lines the fix round had added (`records.rs` near lines 628 and 713). Re-add them inside the new closures.

**N2. The error table is stale.** `spec/verify.md:992` still says "a namespace matched by or enclosing a `relocate` rule". Align it with the new §2.3 wording ("matched by a rule, or enclosing or equal to a rule's target parent chain").

**N3. Two untested pieces in `owned.rs`.**
- The `existing_res` half of the fallback (O1) has no observable effect in any test.
- The `ans` guard (O3) is unpinned.
- Both only reduce indeterminacy, never add a key change. If the fallback is kept as a design choice, consider a test where an entity aborts cold and later answers `true`, to pin O3. Otherwise document that the `existing_res` fallback is belt-and-braces.

**N4. Two refusals are covered only synthetically or worded loosely.**
- The `Builtin` refusal has no real-C++ reproduction; it is covered only by the synthetic record.
- The `<order>` message says "at global scope". It would be more accurate as "is the order unit, not an entity".

**N5. The fix round makes more units indeterminate.** A transient top-level probe abort now leaves the entity and its dependents indeterminate even after the memo warms up. This only matters with an `existing` list, and it fails closed. It may cost `verified` on deep code (the TOO_DEEP shapes), so watch it in the first corpus run. Whether to keep this conservative behaviour is the coordinator's call.

## Kiln findings
None.