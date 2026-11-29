I could not write `/Volumes/AgentWork/slip-helper/.build/review-175/c/findings.md`, because subagents are not allowed to write report files. The brief says to put the whole text in this message instead, so here it is.

# WP-175 fix round 2: targeted re-check (head `a2e5821f`)

**Verdict: not ready to merge.** FR2 closes W1–W4 for the shapes re-check 1 named, and closes MF2', SF2', S1, S2/S3 and S4. All 19 of the 20 mutants I ran are killed; the quadratic one survives (MF-D). But going past neon's V-list found five shapes that still move a stayer or break compilation:
- WA1: explicit instantiations of a member or of a variable template are not members.
- WA2: one included root is nested in one observer and a root in another.
- WA3: function and variable template instantiations are not mapped to their template.
- WA4: an explicit specialisation stays while its primary moves. Neon's V4f asserts this.
- WA5: a declared-only hidden friend.

There are also four must-fixes.

**How I checked.** I reused re-check 1's rewriter with two fixes:
- it puts a newline around each wrap, so a wrapped `#include` stays a directive;
- it does not rename an opening that the observers report as `in_included_root`.

Each run printed the refusals. I compiled the pre-image and post-image with `clang++-19 -std=c++20 -fsyntax-only`.

**Where everything is:** `/Volumes/AgentWork/slip-helper/.build/review-175/c/`:
- probes: `zz_probe_175c.rs` (new) and `zz_probe_175b.rs` (re-check 1's, re-run);
- logs: `probe_b.log`, `probe_c1.log`, `probe_c_sf2.log`, `probe_c_mf2.log`, `probe_c_ikc.log` and `regress.*.log`;
- mutants: `mut/` (`spec.json`, `results.txt`).

All probe runs were debug builds. Every "post fails" below has a pre-image that compiles. When a failure comes only from a use outside the blocks that my rewriter does not requalify, I say so and do not count it.

## Wrong-answer

**WA1. Explicit instantiations of a member or of a variable template, written at member level, are not members. The block moves them.**
- **Where:** `crates/slip_refactor/src/relocate/members.rs:203,264`. Pass 3 walks `ast.decls.members(d)` and reads `rows_of(m)` only for those decls.
- **Why:** Kiln §19.1 (pin `040bc36bf`) keys an explicit instantiation's row to the first declaration of the specialisation it names.
  - For `template void S<long>::m();` and `template int S<long>::sm;`, that declaration is a member of the class `S<long>`, not of the namespace.
  - `template int vv<int>;` is missed the same way.
  - The rows exist, but no namespace member leads to them.
- **Probe `rows_explicit_inst_member`:**
  - A dependency declares `template <class T> struct S { void m() {} static int sm; };`.
  - Owned `c.cpp` has `namespace legacy { template void S<long>::m(); template int S<long>::sm; struct Mine {}; }`.
  - Both specialisations are S1 (`S<long> [S1Dependency]`), but the block's only member is `Mine`.
  - The block is `AllMovers`. The post-image fails: `no template named 'S'`.
- **Probe `rows_explicit_inst_variable`:** `template int vv<int>;`. The block is `AllMovers`. The post-image fails: `explicit instantiation of 'vv' does not refer to ...`.
- `extern template void ft<int>(int);` (in `w4_function_template_declared_only`) is not a member either.
- The function form `template void ft<int>(int);` is recorded and compiles.
- **Question 2, on removing the O5 fallback:** neon's claim holds.
  - A template and its pattern share one row (`kiln_parse/src/extents.rs:72-80`, `ext_row` → `share(t, d)`).
  - So the pattern-extent fallback was dead. Member templates and their out-of-line definitions work: `rows_member_template_ool_dep` compiles.
  - What is wrong is the assumption that every written row belongs to a namespace member.
  - An empty `rows_of(m)` is skipped silently. That is harmless for implicit instantiations, but it hides this case.
- **Fix:** attribute rows to an opening by file-range containment at member level, not by `members(d)`.
  - Either walk `decl_extents.iter()` once per file, or walk the explicit instantiations (`SpecKind::ExplicitInstantiation*`, member and variable ones included).
  - Key each row to its unit with `namespace_scope_unit`.
  - Add fold tests for the three shapes.

**WA2. An owned header with its own `namespace legacy {`, included at member level in one observer and at file scope in another, gets one disposition. No rename of it compiles in both observers.**
- **Where:** `crates/slip_reduce/src/fold.rs:606-624`. `BlockAcc` drops `namespace_path` and ORs `in_included_root`. The `include_split` refusal covers only `Mixed` blocks (`:999`).
- **Probe `inc_own_root_two_obs`:**
  - `x.h` is `namespace legacy { struct Y {}; }`.
  - `h.h` is `namespace legacy { #include "x.h" struct Mine { legacy::Y y; }; }`. The observer `m.cpp` includes it.
  - `n.cpp` includes `x.h` directly and uses `Y`.
- **Result:** `x.h` is `AllMovers`, with views `(["legacy"], false)` and `(["legacy","legacy"], true)`.
  - Renaming `x.h`'s token breaks `m.cpp` (`h.h:3: use of undeclared identifier 'legacy'`), because it produces `acme::acme`.
  - Not renaming it breaks `n.cpp` (`unknown type name 'Y'`).
- Single-view shapes are correct:
  - `inc_own_root_mixed`: two `include_split` refusals, each pinning `Y`;
  - `inc_own_root_allmove`: compiles;
  - `inc_own_root_allstay`: compiles.
- **Fix:**
  - Keep the opening's path, or `in_included_root`, per view in `BlockAcc`.
  - When observers disagree and the block is not `AllStayers`, refuse `include_split`, pinning the block's subtree movers in every view.
  - Add the two-observer test.

**WA3. Function and variable template instantiations are not mapped to their template. The stay set holds a key with no unit, and the template moves.**
- **Where:** `crates/slip_refactor/src/relocate/mod.rs:407-414`. `canonical_unit_entity` maps only `ClassTemplate`.
- **Probe `w4_function_template_declared_only`:**
  - `legacy` holds `template <class T> void ft(T); extern template void ft<int>(int);` beside `Mine`. `m.cpp` calls `legacy::ft(1)`.
  - **Result:** `stay legacy::ft<int>(int) [S2DeclaredOnly] kept=true`, but `legacy::ft`'s block is `AllMovers`.
  - This is the case S2 exists for: the instantiation is defined in a binary that nobody rebuilds.
- **Probe `w4_variable_template_declared_only`** (`template <class T> extern T vt;`) gives the same result: `vt<int>` stays and `vt` moves.
- **Fix:**
  - Map implicit instantiations, and specialisations named by an explicit instantiation, of `FunctionTemplate` and `VarTemplate` to the primary, as for classes.
  - Add a fold guard: an owned stay-set key that no members fact records as a unit is an error (`unit_unknown`), never a silent move. The guard would also catch WA5.

**WA4. An explicit specialisation pinned by S2 stays while its primary moves. Neon's V4f asserts this.**
- **Where:** `fold.rs:750`. S7 propagates only from the primary to its dependents. Test `relocate_fold.rs:2239-2261` (V4f) asserts "EP<int> S2 must NOT pin primary EP".
- **Probe `w4_explicit_class_spec_s2`:**
  - `template <class T> struct EP {}; template <> struct EP<int> { void missing(); };`, with `e.missing()` used.
  - **Result:** `EP<int>` is wrapped in `legacy` and `EP` moves.
  - The post-image fails: `no template named 'EP'; did you mean 'acme::EP'`. An explicit specialisation must be declared in a namespace that encloses its template's.
- The same happens with the specialisation in another file (`_separate`), and with a function (`w4_explicit_function_spec_s2`: `no function template matches ... 'fs'`).
- 09 §4 S7 says a specialisation stays "**iff** the primary stays".
- **Fix:**
  - Propagate S7 upward as well. When an owned template's specialisation, partial specialisation, guide or explicit instantiation stays under S2–S6, its primary stays, and the other dependents follow.
  - Reverse V4f.
  - Partial specialisations are fine: `w4_partial_spec_inst` maps `P<int*>::m` to the primary `P`, and `P<T*>` follows by S7. This compiles, and the same "iff" makes it right.

**WA5. A declared-only hidden friend that is used enters the stay set as its own unit. No member records that unit, so the friend moves with its class.**
- **Where:** `crates/slip_refactor/src/relocate/defined.rs:135`. The friend's semantic context is the namespace, so `unit_decl == e`.
- **Probe `hidden_friend_declared_only`:**
  - `struct Mine { friend void hf(Mine &); };`, with `hf(m)` called.
  - **Result:** the stay set has an unnamed key `[S2DeclaredOnly] kept=true`, and the block is `AllMovers`.
- 09 S4 says a hidden friend "stays or moves with its class".
- **Fix:** record a friend declared only inside a class as a declared-only member of its lexical class's unit. The class then follows the member rule: the friend is used, so the class is pinned. The WA3 guard would also catch this.

## Must-fix

**MF-A. A `macro_body` refusal on a nested block has an empty pin set, so the plan cannot converge.**
- **Where:** `fold.rs:1008-1016`. The refusal pins `subtree_movers[i]` of the nested block. The root, which M1 renames, is `Mixed` and has no refusal.
- **Probe `b1_macro_opens_split`** (re-check 1's `OPEN_A`/`CLOSE_A` shape) gives `refusals=[(66, 92, MacroBody, [])]`.
- **Probe `inc_in_macro_nested_opening`** (`BEGIN_A` / `#include "inner.h"` / `END_A`) gives the same: `MacroBody, []`.
- FR2's own N3 test (`relocate_fold.rs:1261-1285`) has exactly this shape and does not check the pins.
- With `--on-refusal pin`, round 2 changes nothing. Under any reading that applies the root's rename, the stayer moves.
- The root form, `inc_in_macro_root_opening`, is right: it pins `Mine`.
- **Fix:**
  - A nested block's `macro_body` must pin its root opening's subtree movers. 09 §5.3 says "the block stays whole", and the wrap has to close every opening up to the root. Record the refusal on the root.
  - Assert the pins in the test.

**MF-B. Entities local to one translation unit share one key across translation units, and the fold merges them into one entity.**
- **Where:** `crates/slip_refactor/src/relocate/ownership.rs:106,131` (W3's `is_internal_unit`), together with `fold.rs:545`, which merges by key.
- **Probe `internal_same_name_two_tus`:**
  - Read-only `dep.h` has `static void helper()`, seen by `a.cpp`.
  - The unrelated `b.cpp` has its own owned `static void helper()`.
  - **Result:** `stay legacy::helper() [S1Dependency] kept=true`. `b.cpp`'s helper is pinned and listed in `kept`.
- **Probe `internal_same_name_policy`:** `stay legacy::helper()` pins every TU's static `helper`.
- The trusted base leaves these out of `made`/`fixed` because they are local. Its residents use `(key, file)` (`existing_local`).
- At LLVM scale, this pins every owned `static dump()` or anonymous-namespace `Impl` whose name a read-only TU also uses.
- What did not go wrong:
  - in `internal_linkage_owned`, no owned TU-local entity reached the residents (only `acme::res_s` and `acme::(anonymous)::res_anon`, which are correct `existing_local` entries);
  - nothing reached `kept` unless something pinned it.
- **Fix:** key internal-linkage units in the ownership fact and the fold by `(key, file of the declaration)`, as residents are. Or skip owned ones entirely, since they need no S1, and keep only read-only ones for S1, scoped to their file.

**MF-C. The `unknown entry` error prints the line number, not the line text that 09 asks for.**
- **Where:** `crates/slip_model/src/migrate.rs:261-263,303-308` writes `policy: 2: unknown entry`. The tests are `slip_model/tests/migrate.rs:99-107` and `slip_reduce/tests/fold.rs:1936-1938`.
- 09 §20's fixture `migrate-policy-unknown-entry` expects `policy: allow-overload legacy::swap: unknown entry`. 09 §3.1 gives the form `policy: <line>: unknown entry`, and the fixture shows `<line>` is the line as written.
- `spec/migrate.md:493` copies the ambiguity.
- **Fix:** print the trimmed line without its comment, and say so in `spec/migrate.md`.
- The names-nothing text matches its fixture:
  - `tests/transform/migrate/stay-s3-policy-names-nothing/test.txt:5` expects `slip: policy: stay legacy::does_not_exist() names no entity`;
  - the fold writes `policy: stay legacy::does_not_exist() names no entity`, and the CLI adds the `slip:` prefix.
  - It is not "as written", though: a leading `::` and repeated blanks are normalised (`migrate.rs:316`). That is a note, unless you want the text verbatim.

**MF-D. `fold_mf2_openings_linear_ratio_10_vs_1600` does not catch the quadratic behaviour it guards against.**
- **The mutant:** FR1's code put back. `Namespace` decls go back into the loop, the memo is dropped, and keys are recomputed whenever `needed_keys` is not empty.
- **Result:** facts/parse at 1,600 openings rose from 3.70% to 7.71%, so fact time doubled, and the test still passed. Its bound is `< 15%` (`relocate_fold.rs:1738`).
- **Fix:** assert on growth, not on an absolute ratio. Measure facts at 1,600 and 6,400 openings and require a time ratio of at most about 5×; the quadratic gives about 5–12×. Or compare µs per opening at the two sizes.

## Should-fix

**SF-A. `ObserverErrors` names the file that holds the error, not the observer.**
- **Where:** `fold.rs:323-350`, `observer_error_file`. The production `StoreShards` (`slip_cli/src/transform/store.rs:54`) has no `observer_file`. So the name comes from the first error's location prefix, which is tried before `shard.inputs`.
- **Probe `sf2_error_in_readonly`:** the error is in `dep/bad.h`, included by `a.cpp`. The fold says `observer …/dep/bad.h has errors: …`.
- **Fix:** prefer the shard's main input (`inputs[0]`, or the command's file) over the message prefix, and implement `observer_file` on `StoreShards`.

## Notes

- **N-a.** In `internal_linkage_policy_wildcard`, `stay legacy::c::*` makes `legacy::c` and its unnamed child `Mixed`, by propagation from the root. Each stayer is then wrapped on its own, instead of leaving the whole `namespace c { … }` unchanged. This compiles. Wrapping a nested all-stayer block as one run would give smaller edits.
- **N-b.** The alias template probe `w4_alias_template` pins `TT` and moves `AT`. The post-image needs `AT`'s target requalified to `legacy::TT`. That is the R-rules' job, not the fold's.
- **N-c.** Incompleteness is per observer, and it is correct when two observers see the same member (`sf2_same_member_one_incomplete`, both orders): the incomplete observer pins `NC`, and the complete one alone does not. It is conservative in one way: any dependent `t.operator int()` anywhere in an owned file makes that observer count every declared-only member it saw as used (V5a). That matches the ruling.
- **N-d.** Error accounting:
  - an observer with only warnings folds (`sf2_warning_only`);
  - `#error` and a missing include each fail the fold, reporting the first error;
  - so does any status other than `Ok` (`Rejected` and `Failed`, which includes a Kiln-internal failure), and any `errors > 0`;
  - `-Werror` produced no unit in the fixture, so I could not exercise it end to end.

## Status of re-check 1's items

| Item | Status |
|---|---|
| W1 (member-level `#include` stayers) | **Closed for one view.** Re-check 1's probes all plan correctly, as do transitive includes, an included file holding only a macro, a macro that opens a namespace in an included file, `-D` variants, and an `#include` inside a macro-written opening. **Open across views (WA2).** |
| W2 (macro-written nested opening) | **Closed** (`b1_macro_opens` compiles). The N3 nested refusal has an empty pin set (MF-A). |
| W3 (unnamed nested namespace) | **Closed.** Covers `b1_unnamed_nested`, and an unnamed namespace inside an inline namespace inside a nested named namespace, with an S1 and with an S2 stayer. TU-local keys are merged across TUs (MF-B). |
| W4 (instantiation members) | **Closed for class templates:** a member of a nested class, a member template, a static data member declared only or defined, and an instantiation of a partial specialisation. **Open for function and variable templates (WA3)**, and for an explicit specialisation pinned without its primary (WA4). |
| MF2' | **Closed: linear.** Debug with std headers: facts take 57, 121 and 336 ms at 10, 1,600 and 6,400 openings (1.25%, 2.63% and 7.00% of parse), or 40–45 µs per added opening. Without std headers: ×3.91 from 1,600 to 6,400, and ×4.27 from 6,400 to 25,600. The ratio test does not catch the regression (MF-D). Neon's own release figure at 6,400 openings, 16.47% of parse, is over the 5% budget; the budget table should say so. |
| SF2' | **Closed.** `zzb_sf2_global_incomplete` now fails with `observer b.cpp has errors: b.cpp:1:14: use of undeclared identifier 'not_declared_anywhere'`. Incompleteness is per observer. The observer is misnamed when the error is in a header (SF-A). |
| S1 (deduction guide in `kept`) | **Closed:** the guide is S1 with `kept=false`. |
| S2 (withdrawn kinds) | **Closed:** `Policy::parse` rejects them. The error text is MF-C. |
| S3 (M12) | **Moot.** The wildcard version, M12', is killed. |
| S4 (O2, O3, O5, O6, O7) | **Closed:** all killed. O5 is now O5' (`rows_of` → `get`). |
| S5 (names-nothing text) | **Closed** for `stay legacy::does_not_exist()`. |
| N1 | **Closed:** the innermost opening is kept, deterministically. |
| N2 | **Closed** within one view; open across views (WA2). |
| N3 | Refused, but with empty pins on nested blocks (MF-A). |
| N4–N7 | N4 is ruled (unevaluated uses count). N5–N7 are unchanged. |

## Mutation table

I applied each mutant on its own and reverted it with `git checkout`.

| Mutant | Result |
|---|---|
| O2: movers in nested openings not counted | killed (`fold_nested_block_kills_o2_o3_o7`) |
| O3: skipped groups in nested openings not counted | killed (`fold_nested_block_kills_o2_o3_o7`) |
| O5': `rows_of` → `get` | killed (`fold_s4_cxx_kills_o2_o3_o5_o6_o7`) |
| O6: `namespace_scope_unit` stops at the first class | killed (`fold_adversarial_w4_variants` and two more) |
| O7: strict containment at the close (`}}`) | killed (`fold_nested_block_kills_o2_o3_o7`) |
| M12': `stay x::*` naming nothing is not an error | killed (`fold_policy_wildcard_normalised_sig_and_s2_s5_guards`) |
| F2 W1: members from included files dropped | killed (`fold_adversarial_w1_variants`, `fold_w1_n2_member_level_includes`) |
| F2 W4: no mapping to the primary | killed (`fold_adversarial_w4_variants`, `fold_w4_class_template_instantiation_units`) |
| F2 SF2': incomplete pooled | killed (`fold_sf2_incomplete_is_per_observer_never_pooled`) |
| F2 SF2': observer errors ignored | killed (`fold_rejects_observer_with_error_diagnostic`) |
| F2 N2: `in_included_root` dropped | killed (`fold_block_refusals_w1_w2_n2_n3`) |
| C1: include climb stops at direct includes | killed (`fold_adversarial_w1_variants`) |
| C2: `macro_expansion` barrier on a nested macro opening dropped | killed (`fold_w2_n3_macro_openings_and_braces`) |
| C3: macro-written nested opening not collapsed | killed (`fold_adversarial_w2_variants`, `fold_w2_n3_…`) |
| C4: an unnamed namespace is not under `--from` | killed (four tests) |
| C5: explicit specialisation also mapped to the primary | killed (`fold_adversarial_w4_variants`, `fold_w4_…`). What kills it is the wrong-answer V4f (WA4). |
| C6: read-only internal units never a dependency | killed (five tests) |
| C7: `include_split` never refused | killed (`fold_block_refusals_w1_w2_n2_n3`) |
| C8: N3 root `AllMovers` not refused | killed (`fold_block_refusals_w1_w2_n2_n3`) |
| MF2'-q: quadratic keying put back in `ownership.rs` | **survived** `fold_mf2_openings_linear_ratio_10_vs_1600` (3.70% → 7.71%, bound 15%; MF-D) |

## Regressions

On `a2e5821f`, all green:
- `slip_reduce --test fold`: 24 passed.
- `slip_refactor --test relocate_fold`: 32 passed, 1 ignored (the release benchmark).
- `slip_model --test migrate`: 6 passed.
- `slip_cli --test pitfalls`: 21 passed.

There was no status 137 and no `capped-run` kill. No kept-pitfalls comparison was needed, so I made no private `SLIP_TEST_ROOT`.

## Housekeeping

- The worktree's Kiln submodule was empty. I initialised it at the pin, `040bc36bf`, using the main checkout as `--reference`.
- Every mutant was reverted.
- The probes are copied to `.build/review-175/c/` and the originals deleted. Their work directory under `/build/slip-helper/test/` is removed.
- `git status --short` in `/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-175c` is empty.

## Kiln findings

None. Kiln behaves as §19.1 says; WA1 comes from Slip reading only `members(d)`.