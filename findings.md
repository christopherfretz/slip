# WP-126 fix round 3: re-check findings (head `972f22ca`, worktree rev-126b)

## Verdict
**Do not merge as trusted base yet.**

I found no wrong answer. All 8 meaning-change pairs differ, and clang accepts both sides of each. All of re-check 2's MF1 pairs are now equal in the equal harness. SF1 and SF2 are closed.

But MF1 is not closed as a class. Three over-refusal shapes on valid, meaning-preserving requalifications remain. Under the brief's rule they are must-fix:
- MF-A: names in a friend head's written types (`decltype(K)`, `Arr<K>`).
- MF-B: instantiated class templates whose friend head depends on the outer parameter.
- MF-C: several friends in one macro invocation.

All three fail closed. If the coordinator rules them tracked follow-ups, the round is otherwise sound.

All probes are in `/Volumes/AgentWork/slip-helper/.build/review-126/d/probes/` (62 pair directories, `-DB` for side B). clang++-19 `-std=c++20 -fsyntax-only` accepts both sides of every pair named below. Logs are in `d/logs/` and mutation logs in `d/mut/`.

## Wrong answers
None.

## Must-fix

**MF-A: friend head names inside written types still go to the wrong unit (the MF1 class, signature/groups path).**
- Pairs, each an unqualified friend class template made qualified:
  - `eq_q2v3`: `template<decltype(K) p> friend struct X;` in a plain class. Differs at `N::X::<operands>` and `N::S::<friend N::X>::<operands>`.
  - `eq_ty3`: `Arr<K> *p`. Differs at the same two units.
  - `eq_ty7`: member form with `decltype(K)`. Only in B: `O::S::<friend O::In>::<operands>`.
- It still differs with the memo bypassed for every type, so SF1 is not the cause.
- These are equal: typedef NTTP types (`Sz`, `GSz`, `std::size_t`, and in an instantiated template), array bound `[K]`, and `Yd<int>*`.
- Cause, from reading the code:
  - `operands::begin` (`crates/slip_digest/src/operands.rs:363`, `:382`) builds X's groups from `signature` over every redeclaration of X. On side A that includes the friend redeclaration.
  - On side A, `signature`'s `FriendFormAnswer::None` path (`operands.rs:760`) writes no head. On side B, the Row path writes the heads.
  - So the operands inside a written type (`K` under decltype, `K` as a template argument) are met in one unit on one side and in another unit on the other.
  - The `FriendHeads` remap (`operands/ledger.rs:413`) covers rows whose name is written directly. It does not cover these.
- Proposed fix: make `begin` skip a friend redeclaration that is not the entity's own declaration when it collects groups (as the head names are now claimed by the friend unit). Or have the None path write the same head key the Row path writes. Pin `eq_q2v3`, `eq_ty3` and `eq_ty7`.

**MF-B: an instantiated class template with an outer-dependent friend head differs.**
- Pairs:
  - `eq_q1_spec_rows_outer_nttp_type_V`: `template<class V> struct S { template<V v> friend struct Y; };` with `S<int>` used, made `N::Y`. Only in A and only in B: `N::S<int>::<friend N::Y>`.
  - `eq_q1_spec_rows_dependent_nttp_type`: `typename V::type v` with `S<A>`. The same, plus only in A `N::Y::<operands>`.
- The uninstantiated variants are equal, and qualified-to-requalified is equal.
- DBG trace:
  - Side A's instantiated friend (d=30) targets the pattern's redeclaration (decl 25, lexical parent = S's pattern), form None. Its head is depth 1 with the unsubstituted parameter type (QualType 107, i.e. `V`).
  - Side B's instantiated friend (d=27) targets `N::Y` (19), head depth 0, type `int` (QualType 12).
  - So the key-form head differs between the sides.
  - Also, per-specialization rows are not remapped by `FriendHeads`: `operands/ledger.rs:344` is `let u = unit_of(w, m);` with no `friends.friend_of(...)`, unlike the holder loop at :314.
- Proposed fix:
  - In the None path for an instantiated friend, digest the head of the friend as written in the specialization, not the pattern redeclaration's head. Or digest the pattern's head with the pattern's base on both sides.
  - Apply the `friend_of` remap in the spec-rows loop at :344.
  - Pin both pairs. See also Kiln question K1.

**MF-C: several friends in one macro invocation.**
- Two friends in one invocation (`eq_q1_two_friends_one_macro`, `eq_q1_two_friends_one_macro_param`): only in B `N::S::<operands>`.
  - Cause: `expansion_loc` collapses the whole invocation to one point inside both spans. The "exactly one" rule (`ledger.rs:427`) then gives the name to no friend.
- An unresolved and a resolved friend in one invocation (`eq_q1_unresolved_and_resolved_one_macro`): only in A `N::S::<operands>`, only in B `N::S::<friend N::X>::<operands>`.
  - Cause: the unresolved friend is not a span (DEPENDENT/unresolved rows are excluded at `ledger.rs:474`). Its head names fall inside the resolved friend's span and go to the wrong friend.
- Proposed fix: for names inside a macro, match by spelling location within the invocation's expansion range, refined by the macro-argument or body token offset, not by the single expansion point. Or, better, use Kiln feature request K2, which removes the span heuristic. At minimum, pin the three pairs as pending.

## Should-fix
1. **Friend function template over-refusal (Q4).** Already pinned pending. Cause confirmed, see Q4. Track it as its own unit; it is not MF1.
2. **`#include` in the middle of a friend head** (`eq_q1_include_mid_head`): only in B `N::S::<operands>`. The span ends at `expansion_span(name_loc).hi`, which is in a different file from the head's `template` token. Rare. The fix comes with MF-C/K2; pin it pending.
3. **Unpinned guards** (mutants D1 and D4 survive):
   - "exactly one" versus "at least one" (`ledger.rs:427`) is unpinned. D1 changes which unit takes the residue in the two-friends probes, but no test sees it.
   - The `in_key == 0 && type_nesting == 0` guard on `mark_in_head` (`operands.rs:435`) is unpinned.
   - Pin both with operands-harness pairs once MF-C settles the intended rule.

## Notes
- **Disclosure.** A path-rewrite bug in my mutant script applied mutant FR3-SF1-bypass-all to the implementer's worktree `/Volumes/AgentWork/slip-helper/slip/.worktrees/wp-126-fr3` (`crates/slip_digest/src/types.rs`) for one aborted run. I found it at once, reverted it with `git checkout -- crates/slip_digest/src/types.rs` (back to the committed blob), and confirmed `git status --short` there is empty. No build or test was run there.
- D3, D5 and D6 survive, but I judge them equivalent:
  - D3: with the bypass reduced to the dependent bit only, canonical types fold every shape I could build. The INSTANTIATION bit is a defence.
  - D5: spans that include DEPENDENT rows.
  - D6: `redeclaring_friend` without the None check. A qualified friend has no lexical redeclaration.
- Ending state:
  - rev-126b: `git status --short` is empty, with no zz copies left.
  - `/build/slip-helper/zz-126d`: removed.
  - wp-126-fr3: clean.

## Status of re-check 2's items
| Item | Status |
|---|---|
| MF1 | Closed for every listed pair (all equal in the equal harness). Not closed as a class: MF-A, MF-B, MF-C. |
| SF1 | Closed. fpow went from about 137 s (bypass-all mutant) to fast, and `wp126_fr3_fpow_22_is_fast` kills the mutant. No reuse across bases changes a verdict (Q2). |
| SF2 | Closed. M2, M4, M4b, M5 and WA1b′ are killed. M3 is equivalent (Q3). |
| n3–n5 | Pinned `# pending`, `needs: kiln` (#967), as claimed. |

## Q1: MF1 as a class
- **Re-runs, equal harness:**
  - Equal as required: q3a, q3b, q3c, q3g, q3i, q3m, q3k, r1, r2, r3, e07, e07b, e07c, o2, o2b.
  - The negatives dfre_q3d, q3e, q3h and r4 still differ.
- **The five attack shapes:**
  - Overlapping macro friends: over-refusal (MF-C).
  - Head written entirely by a macro argument: equal. So is a macro-argument head plus a body name in the same invocation, and a friend plus a member in one invocation.
  - Header included twice: equal, whether in two classes or twice in one class. With an `#include` mid-head it differs (should-fix 2).
  - Unresolved row next to a resolved one: equal on separate lines; inside one macro it differs (MF-C).
  - Head name also used in the body: equal. Also equal: old-root migration through a macro, and spec rows with a dependent requires-clause.
- **Meaning-change pairs.** All 8 differ, and clang accepts both sides of each:

| Pair | Change |
|---|---|
| `df_q1_nttp_type_outer_in_two_friend_macro` | `V v` vs `int v` |
| `df_q1_concept_outer_macro_arg` | `C<V>` vs `D<V>` |
| `df_q1_constant_outer_include_twice` | different constant |
| `df_q1_ttp_concept_outer_unresolved_neighbour` | different concept |
| `df_q1_nttp_type_unqualified_both` | different NTTP type |
| `df_q1_constant_differs_same_value_outer` | K vs L, same value |
| `df_q1_head_also_in_body_change_head_only` | head changed, body kept |
| `df_q2_inst_dependent_decltype_differs` | different decltype operand |

  No wrong equal: where attribution fails, the name is left unmet or the head key differs, so the result fails closed.

## Q2: the SF1 bypass condition
No wrong answer:
- Alias that discards the template parameter (member form): equal.
- Instantiation-dependent `decltype` and an instantiation-dependent array bound: equal.
- Non-dependent `decltype(K)` with a default-argument type: equal.
- D3 (dependent bit only) survives the suite and all my probes.

A type without the bits canonicalises to a base-independent form in every shape I tried. MF-A reproduces with the memo bypassed for all types, so it is not a memo problem.

## Q3: M3
Not reached. M3 survives the suite and all of these probes:
- the member form `Eq1<n> W`;
- the nested TTP `template<int n, Eq1<n> W> class TT`;
- an outer-parameter type-constraint argument;
- a TTP concept argument;
- a namespace NTTP concept argument, and a fold-expression requires-clause.

A type-constraint's arguments arrive converted, so they go through the profile path (`D_NTTP`), not the `refs.rs:58` template-parameter write. The equivalence claim holds for these shapes.

## Q4: friend function template inside a class template
- **Cause (confirmed by DBG):**
  - On both sides the friend targets a FunctionTemplate redeclaration lexically inside `S`.
  - Side A (unqualified): `friend_form` is None, so nothing is written.
  - Side B (qualified `N::peek`): a Row with kind Function and flags `DEPENDENT`, so it goes through `write_unresolved_friend_form` (`own_spelling.rs:1236`). That writes kind, flags, the written qualifier, the candidate ref, found, the unit-form heads and requires.
  - So the friend unit's key is asymmetric.
- **Not a Kiln defect.** Kiln defers a qualified friend template in a templated class (`kiln_sema/src/decl.rs:5561`), and clang does the same: it does not diagnose a mismatched qualified friend template in an uninstantiated class template.
- **Not the MF1 class.** The problem is the unit's form or key, not names attributed to the wrong unit.
- **Related shape:** a non-template friend function made qualified in a class template also differs (`eq_q4_fn_nontmpl_unq_to_qual_in_tmpl`). Only in A: `N::S::friend N::g(int)`, and the `<friend N::g(int)>` keys differ, even though that target is non-DEPENDENT on side B.
- **Equal:** qualified-to-requalified in a template (`N::peek` to `::N::peek`, the old-root migration), and all plain-class controls.
- **Frequency** (rough grep of `.corpus/llvm/src/libcxx/include`):
  - about 219 friend function templates in 51 files, mostly unqualified and inside class templates (random, iomanip, complex, `__bit_reference`, tuple, ...);
  - 7 qualified, of which 2 are `experimental::fundamentals_v2::get_underlying` in a class template;
  - friend class templates in libcxx plus `llvm/include`: 106, 6 qualified, 12 with an NTTP, for example `template <class _Tp, size_t _Size> friend struct array;` and the concept-constrained `counted_iterator`. These are relevant to MF-A and MF-B.
- **Advice:** do not block the merge on Q4. It predates the round, fails closed, and is pinned pending. It matters for the migration only when an unqualified friend must gain an old-root qualifier.
- **Proposed fix:** when side B's target is a DEPENDENT Row whose candidate is the same entity that side A's None path reaches, digest both through one canonical form. That means the written qualifier is compared as spelling only, as for the resolved Row.

## Q5: mutation table
Suite: the non-zz differ, equal, operands, indeterminate and tables tests. The base is green. I re-ran each survivor against all my probes as well; no verdict changed.

| Mutant | Result | Killed by (non-zz) |
|---|---|---|
| B2 | KILLED (13) | equal wp126-fr3-member-*, wp126-friend-member-requalify-* |
| M1 memo-always | KILLED (23) | equal wp126-fr3-requalify-decltype-nttp, operands |
| M2 | KILLED | differ wp126-fr3-member-nested-outer-vs-own, -outer-vs-own-param, -type-constraint-arg-outer |
| M3 | survived | equivalent (Q3) |
| M4 | KILLED | equal wp126-fr3-member-requires-sizeof-pack |
| M4b | KILLED (4) | operands wp126-fr3-friend-head-names-met |
| M5 | KILLED (2) | wp126-fr3-requalify-requires-on-ttp-use, -requires-sizeof-ttp-in-tmpl |
| WA1b′ | KILLED (8) | differ wp126-fr3-qualified-concept-differs, -ttp-requires-differs, -var-include-differs, -var-macro-differs |
| FR3-MF1a-no-redecl | KILLED (19) | equal, operands |
| FR3-MF1a-no-spans | KILLED (19) | equal, operands |
| FR3-MF1a-raw-loc | KILLED | equal wp126-fr3-var-macro, -var-macro-every-shape |
| FR3-MF1b-no-claims | KILLED | operands wp126-fr3-friend-head-names-met |
| FR3-MF1b-no-mark | KILLED | operands wp126-fr3-friend-head-names-met |
| FR3-SF1-bypass-all | KILLED | wp126_fr3_fpow_22_is_fast (pair took 137.3 s) |
| D1: exactly one made at least one (`ledger.rs:427`) | survived | **finding** (should-fix 3); it changes the MF-C residue unit, unpinned |
| D2b: spelling location for spans and lookup | KILLED | equal wp126-fr3-var-macro, -every-shape |
| D3: bypass on dependent bit only (`types.rs:115`) | survived | equivalent (Q2) |
| D4: `mark_in_head` without the in_key/type_nesting guard (`operands.rs:435`) | survived | **finding** (should-fix 3); likely benign, unpinned |
| D5: spans include DEPENDENT rows (`ledger.rs:474`) | survived | likely equivalent |
| D6: `redeclaring_friend` without the None check (`ledger.rs:452`) | survived | equivalent: a qualified friend has no lexical redeclaration |

## Q6: regressions
All green on the clean head `972f22ca`:

| Test | Result |
|---|---|
| `slip_digest --lib` | 367 passed, 4 ignored; the flaky `counterfactual_oracle_*` did not fail |
| `--test differ` | green |
| `--test equal` | 8 tests, including fpow, green |
| `--test operands` | green |
| `--test tables` | green |
| `--test indeterminate` | green |
| `slip_cli --test pitfalls` | 21 passed |

## Kiln findings
I confirmed no new Kiln defect. Two items for kiln-helper:

**K1 (question, possible defect).** An instantiated unqualified friend class template keeps the pattern's unsubstituted redeclaration as its target. Its head is at depth 1 with the parameter type `V`, not `int`. Reproduction (side A; clang accepts it):
```cpp
namespace N {
template<class V> struct S { template<V v> friend struct Y; };
template<int> struct Y {};
S<int> s;
}
```
Question: is the friend's target in the `S<int>` specialization meant to be the pattern's redeclaration (lexical parent = the pattern), or a substituted redeclaration whose head is `template<int v>`? If substitution is intended, it is a defect, and it causes Slip's MF-B. The full pair is `.build/review-126/d/probes/eq_q1_spec_rows_outer_nttp_type_V`.

**K2 (feature request).** Expose the written names of a friend class template's head (template parameter lists and requires-clauses) on the Friend declaration itself, with spelling locations. Slip could then attribute head names structurally instead of by expansion-location spans. That removes MF-C and the mid-head `#include` case (should-fix 2). Reproduction (clang accepts both):
```cpp
// side A
namespace N { constexpr int K = 1; template<int> struct X; template<int> struct Y;
#define FR template<int k = K> friend struct X; template<int k = K> friend struct Y;
struct S { FR }; }
// side B: FR spells N::X and N::Y
```