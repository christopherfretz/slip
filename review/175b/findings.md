The PR should not merge yet. FR1 fixed most of review 1, but four shapes still give plans that move a stayer or don't compile, and fact writing is still quadratic, now in `ownership.rs`. Writing `findings.md` was refused, so the full text is here.

The worktree is clean (`git status --short` is empty), and the probes' work directory under `/build/slip-helper/test/` has been removed. Probes ran on debug builds only. Everything is in `/Volumes/AgentWork/slip-helper/.build/review-175/b/`:
- the probes, `zz_probe_175.rs` and `zz_probe_175b.rs`;
- the logs `probe1.log` to `probe7b.log`, `pitfalls.log` and `base.*.log`;
- the mutants in `mut/` (`results.txt`, `spec.json`).

**How I checked compilation:** a probe rewriter applies each plan:
- it renames the root `legacy` to `acme` in blocks that are not AllStayers;
- it wraps each Mixed run as `} … namespace legacy { … } namespace acme {`;
- it runs `clang++-19 -std=c++20 -fsyntax-only` on the pre-image and the post-image.

Every "post-image fails" below has a pre-image that compiles.

## Wrong-answer

**W1. A member-level `#include` whose file declares stayers is ignored, so B1 is still open across files.**
- **Where:** `crates/slip_refactor/src/relocate/members.rs:173`. `if mf != file || … { continue; }` drops every member that comes from another file. Only an Include barrier is recorded.
- **Probe `b1_other_file_owned`:** `inner.h` holds `namespace a { void sfn(); }` (an S2 stayer). It is included inside `namespace legacy { #include "inner.h"  struct Mine {}; }`.
- **Probe `b1_other_file_readonly`:** the same, with `dep/inner_ro.h` (an S1 stayer).
- **Result:** the outer block is `AllMovers`, so the stayer moves to `acme::a`. The post-image fails: `use of undeclared identifier 'legacy'`.
- This contradicts 09 §5.3 and the WP-177 fixture `tests/transform/migrate/move-readonly-include-wrapped`, which expects the include to be wrapped in `legacy`.
- **Fix:**
  - Record the units an included file declares, including those in its nested openings, as members at the `#include` line's range, keyed by unit.
  - A mixed include then becomes an `include_split` refusal, an all-stayer include is wrapped, and an all-mover include moves.
  - Add a fold test with the fixture's shape.

**W2. A nested opening written wholly by a macro is dropped.**
- **Where:**
  - `members.rs:158-167`: the nested-Namespace branch records a span only when the opening is in the same file and inside the body. Otherwise it just `continue`s.
  - `members.rs:112`: pass 1 also rejects the opening itself, because its body span is a macro span.
- **Probe `b1_macro_opens`:**
  ```
  #define DECL_IN_A(n) namespace a { void n(); }
  namespace legacy { DECL_IN_A(sfn) struct Mine {}; }
  ```
- **Result:** the outer block is `AllMovers`, so `sfn` moves. The post-image fails: `use of undeclared identifier 'legacy'`.
- **Fix:** when a nested Namespace member cannot be a candidate, record its units as members at the macro invocation's file range, so the whole invocation is wrapped as one unit (09 §5.3). Alternatively, record a barrier that refuses the plan.

**W3. A nested unnamed namespace is never recorded.**
- **Where:** `members.rs:82`. `canonical_path` is `None` for an unnamed namespace, so the opening is skipped and the outer block sees only its span.
- **Probe `b1_unnamed_nested`:**
  - A dependency declares `namespace legacy { namespace { struct U { void f(); }; } }`.
  - Owned code has `namespace legacy { namespace { void U::f() {} } struct Mine {}; }`.
  - `U` has internal linkage, so it is in no ownership list and not in the stay set.
- **Result:** the outer block is `AllMovers`. The post-image fails: `use of undeclared identifier 'U'`.
- The same blind spot hides any S3 to S6 stayer declared in an unnamed namespace under the old root.
- The plain case, `b1_unnamed_nested_plain` (owned content only), compiles.
- **Fix:** give unnamed openings a path segment (the parent path plus an anonymous marker) so they take part in containment and dispositions. Alternatively, key their members to the parent block, with the unit from `namespace_scope_unit`.

**W4. `namespace_scope_unit` keys implicit instantiations, not their template, so MF1 is still open for templates.**
- **Where:** `crates/slip_refactor/src/relocate/mod.rs:397-434`. For a member of `OT<int>`, the walk stops at `OT<int>`, but the unit that moves is the template `OT` (09 §2).
- **Probe `unit_member_spec_owned_tmpl`:**
  - Owned code declares `template<class T> struct OT { void f(); static int s; };`, and the policy is `stay legacy::OT`.
  - Beside a mover, owned code defines `template<> void OT<int>::f() {}` and `template<> int OT<long>::s = 1;`.
  - These members are keyed `OT<int>` and `OT<long>`, which are not in the stay set, so the block is `AllMovers`.
  - The post-image fails: `no template named 'OT'`.
- **Probe `unit_s2_through_instantiation`** (an SF2 case):
  - `template<class T> struct TT { void m(); };` has `m` declared only, and `t.m()` is called on a `TT<int>`.
  - That puts `legacy::TT<int>` in the stay set (S2), but the template `TT` in `h.h` is `AllMovers`.
  - `TT` moves, and the post-image fails: `use of undeclared identifier`.
- **Fix:**
  - In `namespace_scope_unit`, map a class-template instantiation (implicit or explicit), and so its members, to the primary template's entity.
  - Apply the same mapping to `declared_only_members[].unit` in `defined.rs`.
  - Explicit and partial specialisations stay their own units.
  - Add fold tests for both shapes.

## Must-fix

**MF2'. Fact writing is still quadratic in namespace openings, now in `ownership.rs`.**

The preprocessor part of MF2 is fixed:
- `bucket_pp_records` (`members.rs:279`) makes one pass per file, then a binary search per opening.
- The search key is the record's `lo`, the lower bound is inclusive at `body_lo`, and each record is counted once.
- `extract_facts_from_digest` reuses `slip_digest::Output`, with no second digest walk. A probe comparing the wrapper with the from-digest path passed.

The old probe looks flat (4.10, 4.19 and 4.70 s at 10, 400 and 1,600 openings) only because the digest dominates it. Fact time alone, from the digest, in debug with std headers:

| Openings | Facts | Share of parse |
|---|---|---|
| 10 | 65 ms | 1.7% |
| 400 | 92 ms | 2.3% |
| 1,600 | 236 ms | 5.9% |
| 3,200 | 576 ms | 13.5% |
| 6,400 | 1,698 ms | 39% (17.8% of parse plus digest) |

- At 1,600 openings it already passes the 5% budget.
- Without std headers, 6,400 openings cost 1.62 s of facts against 0.36 s of parse. One opening holding 6,400 structs stays linear at 0.33 s.
- **Where:** `crates/slip_refactor/src/relocate/ownership.rs:65-80`. The loop over every decl under `from` calls `keys.key(e)` (`slip_digest/src/query.rs:320`) for every namespace opening as well. Each call recomputes the namespace's key across all its openings.
- **Measurements:** with timing added to that loop, it takes 144, 428 and 1,444 ms at 1,600, 3,200 and 6,400 openings. Skipping Namespace decls makes it linear: 0.087, 0.18 and 0.34 s.
- **Probes:** `zzb_mf2_scaling` and `zzb_mf2_variants`.
- **Fix:**
  - Skip `DeclKind::Namespace` in that loop, since a namespace is never a needed key or a specialisation.
  - Memoise the key per entity.
  - Add a test of the fact/parse ratio at 10 and 1,600 openings.

**SF2'. Incomplete use records are pooled across all observers, so one bad TU pins every class that has a declared-only member.**
- **Where:** `crates/slip_reduce/src/fold.rs:397,479,586`. The fold sets `any_incomplete_use_record |= fact.incomplete`, then tests `if (is_virtual || any_incomplete_use_record || …)`.
- The flag comes from errors, incomplete preprocessing and invalid owned decls (`defined.rs:197-201`), and from `UnresolvedMemberExpr` (`defined.rs:289-295`).
- **Probe `zzb_sf2_global_incomplete`:**
  - Observer `a.cpp` includes `nc.h`, which declares `class NonCopyable { NonCopyable(const NonCopyable &); }`.
  - Observer `b.cpp` never includes `nc.h`, and has one error: `int broken = not_declared_anywhere;`.
  - **Result:** `legacy::NonCopyable` gets `[S2DeclaredOnly]`. Without the error line it is not in the stay set.
- 09 §4 S2, as ruled in `7b130c29`, works per member ("incomplete for that member"). In a large codebase, one broken TU pins every C++03 non-copyable class, which is exactly what the ruling was meant to prevent.
- **Fix:**
  - Emit `incomplete` per observer, and apply it only to the declared-only members that observer saw.
  - Also decide whether an observer with errors should fail the fold. Today it folds silently.

## Should-fix

**S1. A deduction guide for a dependency's template lands in `kept`.**
- **Where:** `ownership.rs:69-73`. `spec_entries` takes only `Specialization` and `PartialSpecialization`.
- **Probe `mf1_deduction_guide`:** the owned guide `DG(const char *) -> DG<long>;` stays only by S7 and is listed in `kept`.
- Other specialisations and explicit instantiations are S1 and not kept, which is correct (`sf1_kept_specs`).
- **Fix:** classify guides by `Keys::owned` of the template they guide.

**S2. The policy grammar still accepts withdrawn kinds.**
- **Where:**
  - `crates/slip_model/src/migrate.rs:197-242` (`StayNamespace`, `AllowOverload`);
  - `fold.rs:927,978,1004`;
  - `spec/migrate.md:238-240,466`.
- 09 §3.1 (WP-178 ruling 4) allows only `stay` (including `::*`), `moves` and `adl-hook`. Any other kind is an input error.
- **Fix:** reject the other kinds when parsing, and update `spec/migrate.md`. The test at `crates/slip_reduce/tests/fold.rs:1871` then needs rewriting.

**S3. M12 survives, although the handback says it is killed.**
- Removing the `PolicyNamesNothing` else-branch of the `StayNamespace` arm (`fold.rs:984`) leaves every test green.
- The nearest tests, `fold.rs:1932` and `relocate_fold.rs:482`, do not reach that branch.
- This is moot if S2 removes `stay-namespace`. Otherwise, add tests for a `stay-namespace` entry and a `stay x::*` entry that name nothing.

**S4. The mutants aimed at the new B1 and MF1 code mostly survive** (O2, O3, O5, O6 and O7 in the table). Add fold tests for:
- nested movers next to an outer stayer;
- a skipped preprocessor group inside a nested opening;
- the pattern extent of a member template;
- a member of a class nested two levels deep;
- adjacent closes `}}` at the containment boundary.

**S5. The `PolicyNamesNothing` message does not match the WP-177 fixture.**
- `fold.rs:227` writes "policy: `{kind} {target}` names no entity in any observer".
- `tests/transform/migrate/stay-s3-policy-names-nothing/test.txt:5` expects `slip: policy: stay legacy::does_not_exist() names no entity`.

## Notes

- **N1.** For the nested form `namespace a::b {`, `by_file[path].insert(open_offset, …)` keeps whichever decl comes later in decl-id order. The results are correct today, but they depend on that order.
- **N2.** An owned included file can have a Mixed block while its root opening is in the includer. It would then get a wrap that closes a block it does not open. The transform must refuse this as `include_split` (goes with W1).
- **N3.** When `OPEN_A`/`CLOSE_A` macros write the nested opening, `body_lo == open_offset`. The runs are right, but the transform must refuse with `macro_body`.
- **N4.** A member used only in `decltype` or `sizeof` is pinned by S2. That is conservative, and the spec should say whether unevaluated operands count.
- **N5.** `mf3_same_name`: an entity that is a dependency in one observer and owned in another becomes a resident by union. That is consistent with per-inclusion ownership.
- **N6.** In `sf1_kept_specs`, the specialisations correctly stay. The post-image fails only because `Mine` inside the stayer run needs requalifying, which is the transform's job, not the fold's.
- **N7.** In my probe, an overloaded member call with a dependent argument produced no incomplete record. So the probe never exercised the `UnresolvedMemberExpr` path in `defined.rs:289`.

## Status of the first review's items

| Item | Status |
|---|---|
| B1 | Closed for nesting in the same file. Open for nesting through `#include` (W1), a macro (W2) and an unnamed namespace (W3). |
| MF1 | Closed for the 7 asked shapes plus 3 more. Open for members of template instantiations (W4). |
| MF2 | The preprocessor rescan is fixed, and there is no second digest walk. Still quadratic, in `ownership.rs` (MF2'). |
| MF3 | Closed. |
| SF1 | Closed except for deduction guides (S1). |
| SF2 | Implemented per the ruling. Open for pooled incomplete records (SF2') and instantiation units (W4). |
| SF3–SF5 | Closed (mutants M2–M7, M9 and M10 are now killed). |
| SF6 | `::*` and signature normalisation work. Withdrawn kinds are still accepted (S2), and M12 survives (S3). |
| SF7 | Mostly closed. M12 and O2–O7 survive (S3, S4). |

The old probe's 12 tests all pass.

These cases plan correctly and the post-image compiles:
- **B1:**
  - three levels deep, and three levels with a mover in the middle;
  - an inline nested namespace;
  - an unnamed nested namespace holding only owned content;
  - `namespace a::b {`, both inside the root and at it;
  - sibling nested openings, and empty nested openings;
  - the review-1 probe;
  - two observers with an `#ifdef`.
- **MF1:**
  - an out-of-line member template;
  - a member of a nested class;
  - a static data member of a class template;
  - an explicit specialisation of a dependency's member;
  - an out-of-line friend;
  - a deduction guide;
  - a definition inside a nested opening;
  - a member of a dependency's class template;
  - the review-1 probe;
  - a member of an owned S2 class.

The SF2 shapes:

| Shape | Pinned? | Verdict |
|---|---|---|
| DefCopy (defaulted copy constructor) | No | Correct |
| DefCopyOol | No | Correct |
| Pure (pure virtual) | No | Correct |
| VB, VB2 | No | Correct |
| Plain | No | Correct |
| VD (override without `virtual`) | Yes | Correct |
| VD2 (implicitly virtual destructor) | Yes | Correct |
| Unevald (unevaluated use only) | Yes | Conservative (N4) |
| TT<int> (template used through one instantiation) | Yes | Wrong (W4) |

Neon's 10 shapes are consistent with 09 §4 S2.

## Trusted base, merges and regressions

- The `git diff` of `slip_digest/src/owned.rs` and `lib.rs` from the merge-base to `0fcf6e16` is empty.
- The new `Keys` helpers delegate exactly, with no copy of the logic:
  - `with_read_only` (`query.rs:129`) is `with_rules(NO_RULES, read_only)` plus `owned_state.query = true`, the same as `records::facts`;
  - `owned` (`query.rs:184`) is `self.w.owned(d)`;
  - `is_program_wide` (`query.rs:191`) is `self.w.is_program_wide(self.w.entity(e), kind)`.
- `5b7ac0f7` only adds `facts: None, consulted: None` to the `Shard` literal in the `ownership_fold.rs` test. The merge commits carry main's changes only.
- **Regressions:**
  - `slip_reduce --test fold`, `slip_model --test migrate` and `slip_refactor --test relocate_fold` pass;
  - `slip_cli --test pitfalls`: 21 passed;
  - no status 137 and no `capped-run` kill.
- No kept-pitfalls comparison was needed, so I made no private `SLIP_TEST_ROOT`.

## Mutation table

M2–M12 are the first review's survivors. F_* are 5 of FR1's 15. O* are mine, aimed at questions 1 and 2.

| Mutant | Result |
|---|---|
| M2: shard with no facts section treated as "saw nothing" | killed by `fold_rejects_shard_without_facts_section` |
| M3: root digest omits observers | killed by `basis_root_and_parts_round_trip_and_guards` |
| M4: root digest omits policy | killed by `basis_root_and_parts_round_trip_and_guards` |
| M5: re-map ignores residents | killed by `observers_to_remap_remaps_wrong_basis_and_all_part_kinds` |
| M6: re-map ignores block decisions | killed by `observers_to_remap_remaps_wrong_basis_and_all_part_kinds` |
| M7: re-map ignores the basis id | killed by `observers_to_remap_remaps_wrong_basis_and_all_part_kinds` |
| M9: runs ignore barriers | killed by `fold_mixed_missing_file_fails_and_run_split_guards` |
| M10: runs ignore file bytes | killed by `fold_mixed_missing_file_fails_and_run_split_guards` |
| M11: S2 ignores `moves` | killed by `fold_policy_moves_overrides_s2_never_s1` |
| M12: `stay-namespace` naming nothing is not an error | **survived** |
| F_B1 | killed by `fold_members_nested_stayer` |
| F_MF1 | killed by `fold_members_out_of_line_dependency_member` |
| F_MF3 | killed by `fold_existing_excludes_readonly_dep_entities` |
| F_SF1a | killed by `fold_kept_excludes_all_observer_dependency_regardless_of_reasons` |
| F_SF2b | killed by `fold_s2_class_members_virtual_used_unused_and_incomplete` |
| O1: no Mixed propagation down | killed by `fold_members_nested_stayer` |
| O2: movers in nested openings not counted | **survived** |
| O3: skipped groups in nested openings not counted | **survived** |
| O5: no pattern-extent fallback in `member_extent` | **survived** |
| O6: `namespace_scope_unit` stops at the first class | **survived** |
| O7: containment strict at the close (`}}`) | **survived** |
| O8: runs written only at the root | killed by `fold_members_nested_stayer` |

## Kiln findings

None.