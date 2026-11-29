## Re-check of WP-191 fix round 1 (PR #39, head `2badc0e8`, Kiln `fd3b10ed0`)

### Verdict
**Do not merge as trusted base yet.** The three items the round was asked to fix are closed as classes: MF1 (no debug panics), MF2 (no Builtin or Known from a fold without a Kiln row) and MF3 (generic-lambda specialisations are walked). No Phase 2 path panics on any valid shape I built.

The block is elsewhere. `operator_exprs` still gives **walk-only `Known` associated sets** wherever Kiln's row carries no ADL set, and in Phase 1 for a `co_await` with no row. I built three cases where that set is wrong, each checked with clang (W1–W3). In W1, Kiln's own SpecRef set is wrong in the same way as the walk's set, so the cross-check agrees on a wrong answer.

SF4 also has a hole: some instantiated rows are dropped with no report (MF-C). All of this is narrow, and there is still no production reader, so nothing reaches a verdict today. One more fix round is enough.

### Wrong answers
**W1: a by-value derived-to-base operand in Phase 2, with a non-member operator.**
```cpp
struct B{int v;}; namespace n1{struct D1:B{};} bool operator==(B,B){return true;}
template<class T> auto pe(T x){return x==x;} auto r1=pe(n1::D1{}); n1::D1 d; auto r2=d==d;
```
- Clang: adding `namespace n1 { int operator==(const D1&, const D1&); }` turns `r1` and `r2` into `int`, so `n1` and `D1` are associated.
- Slip, `pe<D1>`'s `==`: `Function(::operator==, how=Both)` with `assoc=Known(ns=[TU], cls=[B])`. This is missing `n1` and `D1`.
- Kiln's SpecRef ADL set is the same wrong `([TU],[B])`, so the two agree. Kiln's main row for `d == d` is right, so Phase 1 fails closed.

**W2: a member operator taking a by-value base, in Phase 1 and Phase 2.** The source is `b/clang/adl_member_byval.cpp`:
```cpp
struct B { int v; bool operator==(B) const { return true; } };
namespace n1 { struct D1 : B {}; }
B b; n1::D1 d; auto r1 = b == d;
template <class T> auto pe(B x, T y) { return x == y; } auto r2 = pe(b, d);
```
- Clang: adding `namespace n1 { int operator==(const B&, const D1&); }` makes both `int` (`static_assert` passes).
- Slip: both entries are `Function(B::operator==, how=Member)` with `assoc=Known(ns=[TU], cls=[B])`. Kiln's rows have `adl=None` by design (§18.13.7 "member … no associated set"), so this set is the walk's alone.

**W3: `co_await` through `await_transform`, in Phase 1 and Phase 2.** The source is `b/clang/coaw_xform.cpp`.
- The setup:
  - the promise has `x::X await_transform(d::Aw)`;
  - `x::X` is its own awaiter;
  - the coroutine body is `co_await d::Aw{}`.
- Clang: adding `x::operator co_await(X)` changes the result type, and adding `d::operator co_await(Aw)` does not. So `{x, X}` is associated and `d` is not.
- Slip, Phase 1 (no Kiln entry, §18.13.6): `Builtin` with `Known(ns=[d], cls=[Aw])`.
- Slip, Phase 2 (`cot<d::Aw>`, a SPEC_BUILTIN row with `adl=None`): the same wrong set.
- Even without `await_transform`, this set is walk-only (`b/clang/coaw.cpp`). There it is correct.

### Must-fix
- **MF-A: `cross_check_assoc` returns the walk's set when Kiln gives none** (`crates/slip_kiln/src/written_ops.rs:310`).
  - So does Phase 1 `co_await` (`:1941`).
  - In both places non-member ADL did run, so the fact rests on the walk alone (W2, W3).
  - Fix: give `Unknown` unless the operator is member-only (`=`, `[]`, `()`, `->`), where ADL never runs. Or get the set from Kiln (K2, K3).
- **MF-B: the walk computes sets on converted operands.**
  - `unpeel_implicit` (`:2386`) does not peel the copy/move `CXXConstructExpr` of a by-value parameter (W1, W2).
  - `handle_coawait` uses the written operand instead of the `await_transform` result (`:1876`, W3).
  - Kiln re-runs ADL "on the unconverted operands" (§18.13.7), so the walk should do the same. Once it does, W1 fails closed against Kiln's wrong SpecRef set.
- **MF-C: the SF4 hole.** `emit_unmatched_spec_rows` silently skips any SPEC_BUILTIN row with `adl=None` in a walked spec (`:672`).
  - That also covers class-operand member-only `[]` (and, per §18.13.7, a `co_await` with no operator co_await).
  - The probe is `b/clang/sf4_hole.cpp`, with `K<CP>` where `CP` has `operator const int*`. Four rows are neither matched nor reported:
    - `alignas(sizeof(T{}[0]))`;
    - `explicit(sizeof(T{}[0]) == 4)`;
    - `using U = decltype(T{}[0])`;
    - the requires-clause of `rq<CP>`.
  - Fix: skip a row only when the walk visited that (spec, loc) and found it non-overloadable.

### Should-fix
1. **Key mismatch, an over-refusal.**
   - Kiln keys rows in static-member, enum and anonymous-union initialisers on the enclosing class spec. The walk keys them on the member (Var, Enum).
   - The walk entry becomes `Unknown(no-kiln-row)` and the row is reported unwalked.
   - This is 45 of the 48 Builtins lost in Q4 (libstdc++ `__numeric_traits_integer::__digits`, and `basic_string`'s anonymous union `_S_local_capacity + 1`).
   - Repro: `template<class T> struct N { enum { w = sizeof(T)*8 }; static const int d = w - 1; }; int n1 = N<int>::d;`
2. **A spurious Unknown on rebuilt non-dependent calls whose `loc` is `begin_loc(callee)`.** The duplicate check `find_main_kiln_row` (`:1608`, `:2111`) has no SpecCall bounds. There are 10 such entries: `isReferenceToRange` `LessThan` and `handleErrors` `isA`.
3. **A spurious Phase 2 Unknown for a rebuilt `=` on an enum LHS.** An example is `a = (mk(), lib::e2)`. The Phase 2 branch (`:2032`) ignores the no-row forms.
4. **Mutants O1 and O2 survive** (table below).
   - Add tests that inject rows, like `wp191_unknown_flag_bits_are_unplaceable_m2`:
     - two same-entity rows in the SpecCall window must give `Unknown`;
     - a Phase 1 class-operand `[]` with its REF_BUILTIN row removed must give `Unknown(no-kiln-row)`.
5. **Phase 1 misses Dependent pattern entries where Kiln has DEPENDENT rows:**
   - `alignas`;
   - `explicit(bool)`;
   - an alias-declaration in a class template;
   - constructor initialisers in class-template constructors and constructor templates.

   There is no unmatched-row pass for main-table DEPENDENT rows. This looks pre-existing.

### Notes
- **The Phase 1 no-row `Builtin` forms are safe** (`:2050`, `:2614`).
  - `=` on a non-class: an enum cannot have `operator=`; a reference LHS is non-class; a class-typed union member is a `CXXOperatorCallExpr` with a row.
  - `[]` with no record operand, and `&C::m`.
  - None of them ever does ADL, so their walk sets are never consulted. It is worth saying so in the doc.
  - Widening the form to any `=` is an equivalent mutant: a `BinaryOperator Assign` never has a class LHS.
- **Dependent-callee entries carry walk `Known` sets with no Kiln ADL.** These are at `:1805`, `:1830`, `:1855` and `:1955`, plus the Phase 1 Unknown-callee paths at `:1395`, `:1420` and `:1540`. An example is a fold over `is_same_v`. This is pre-existing.
- **`op_range` positions:**
  - Phase 2 Dependent call entries inside instantiated generic lambdas report `op_range` at the callee's `[`, not at `(`.
  - The Phase 1 Dependent `->` entry reports its `op_range` at the member name.
- **The handback's count:** it claims 12 variant probes. I count 10 tests: 8 `wp191_fr1_*`, plus `reviewer_probes` and `m8`.

### The first review's items
| Item | Status |
|---|---|
| MF1 | Closed. Six asserts, all Phase-1 gated (`:1384`, `:1409`, `:1531`, `:1616-1645`, `:1913`, `:2019`). |
| MF2 | Closed for folds. MF-A is a separate class it does not cover. |
| MF3 | Closed. Generic-lambda specs are walked, nested ones included. |
| SF1 | Done. M2a and M2b are killed. |
| SF2 | Done. M8 is killed. |
| SF3 | Done. M4b is killed (`spelling.rs:670-678`). |
| SF4 | Partly done. Main and spec cross-checks are in; the MF-C hole remains. |
| SF5 | Done. `check_std_config` had no other caller. |
| Notes | The PR number, the "parked" and "equal today" text, `decl_gen` and `bits-member-syntax` are all fixed. The three fail-safe differ pairs were information only. |

### Q1–Q7
**Q1. MF1–MF3 are closed as classes.**
- All 17 of the first review's shapes and 26 new ones ran under the debug build with no panic. The new shapes cover nested generic lambdas, generic lambdas in default arguments, lambdas in an NSDMI of a nested class template, constrained generic lambdas, surrogate calls, a recursive `auto self`, and call chains. The chains include `t(1)(2)`, `(t)(1)(2)`, `x.f(3)(4)(5)` and macros that expand to two calls.
- The remaining `unwrap`, `expect` and indexing on Phase 2 paths are either on indices the walk built itself, or test-only.
- The `(` fallback was unique and correct in every collision shape. A wrong pick would need two same-entity rows between the callee's end and the first argument, and I could not build one.
- The full list of Builtin and Known constructors is in MF-A and the notes. W1–W3 are the ones not backed by a Kiln row or a no-row form.

**Q2. SF4 is not complete.**
- What "non-allocation" excludes (rows naming `operator new`/`delete`, placement and class-specific forms included) is right. Allocation rows are not indexed into `spec_decls` either.
- SPEC_BUILTIN rows with `adl=None` in a walked spec can be lost (MF-C).
- A row cannot match the wrong spec, because rows are keyed by (spec, loc) and entity.

**Q3. Nothing reaches a verdict today.**
- `operator_exprs` and `associated_set` have no caller outside `slip_kiln`. `slip verify`, `slip parse`, G-pat and the reach audit never read them.
- Nothing stops a future consumer from treating `Unknown` as an empty set, so the spec should state that `Unknown` makes the unit indeterminate.

**Q4. Regressions against `5127ad81`, 179 TUs (fixtures and 5 `lib/Support` TUs).**
- Phase 1 is unchanged.
- In Phase 2, known callees went from 235 to 357 and known sets from 388 to 347. 62 known sets became Unknown:
  - 48 Builtins became `Unknown(no-kiln-row)` (should-fix 1);
  - 10 rebuilt calls (should-fix 2);
  - the remaining 4 I did not break down.
- The gains are 157 SpecCall-matched `Function` entries and 70 unwalked-row reports.

**Q5.** SF1–SF3 and the notes are done as asked. SF5: `run_front_end`'s `Err` becomes `Err(e.to_string())`, carrying the front end's error text. It goes up to `slip_cli` `worker.rs:325` and `image.rs:631`; `NotSyntaxOnly` and `NotOneInput` become a `rejected` shard (`parse.rs:665-679`).

**Q6.** See the mutation table.

**Q7.** All green, with no flake from `counterfactual_oracle`:
- `slip_kiln --lib`: 39 passed;
- `written_operators`: 59 passed;
- `slip_digest --lib`: 368 passed;
- `--test rules`: 22 passed;
- `--test spelling`: 96 passed.

### Mutation table
Every mutant was reverted with `git checkout -- <file>`.

| # | Mutant | Result | Killed by |
|---|---|---|---|
| M1 | `cross_check_assoc` always trusts Kiln | killed | `wp191_forced_km1_disagreement_fails_closed`, `adversarial_both_orders_*`, `assoc_set_enclosing_*_wa1` |
| M2a | main-row `KNOWN_REF_FLAGS` check off | killed | `wp191_unknown_flag_bits_are_unplaceable_m2` |
| M2b | spec-row `KNOWN_SPEC_FLAGS` check off | killed | the same test |
| M3 | REF_BUILTIN takes the previous row's entity (`written.rs`) | killed | `check_walk_agrees_linear_smoke`, `walk_agrees_with_kiln_row`, `builtin_selection_*` (2), `adversarial_*` (2), `wp191_ref_builtin_enum_no_entity` |
| M4a | `Label` added to `left_out` | killed | `wp191_ref_builtin_excluded_and_unplaceable_fails_closed`, `wp160_label_recording` |
| M4b | `spelling.rs` `Label => false` | killed | `s10_2_rule1_every_role` |
| M5 | map-run `tool_kiln` check off | killed | `wp173_old_kiln_pin_plan_and_map_run_are_refused` |
| M6 | `check_kiln_version` off | killed | the same test |
| M7 | `flags_disagree` ignored | killed | `wp191_unplaceable_and_flag_disagreement_fail_closed` |
| M8 | Phase 2 udir set to `None` | killed | `wp191_phase2_using_directive_m8` |
| MF1 | Phase 2 `debug_assert` re-enabled | killed | `wp191_fr1_folds_fail_closed_direct_and_macro` |
| MF2 | walk-only Builtin in Phase 2 | killed | the same test |
| MF3 | `described_template` queuing dropped | killed | `wp191_fr1_generic_lambdas_two_types_*`, `wp191_fr1_reviewer_probes_all_shapes` |
| SF4 | `emit_unmatched_spec_rows` skipped | killed | `wp191_fr1_requires_clauses_*`, `_decltype_*`, `_folds_*` |
| O1 | SpecCall fallback takes the first of several matches | **survived** | none (I could not build an input that hits it) |
| O2 | any `[]` counts as a Phase 1 no-row form | **survived** | none (it needs a missing Kiln row) |
| O3 | every SPEC_BUILTIN row skipped as unmatched | killed | `wp191_fr1_folds_fail_closed_direct_and_macro` |
| O4 | concept `info.constraint` not walked | killed | `wp191_fr1_requires_clauses_direct_and_macro` |
| O5 | Phase 2 duplicate skip without the main-row check | killed | `wp191_fr1_folds_fail_closed_direct_and_macro` |
| O6 | unmatched rows of unwalked specs skipped | killed | `wp191_unqueued_spec_fails_closed_sf4` |

### Kiln findings
I could not produce kiln++ dumps, because the binary is not built in this target dir. Each reproduction below gives the source, the command `kiln++ -std=c++20 -fsyntax-only -fkiln-dump-written-refs <file>`, and the rows as read through Slip's API.

- **K1: the SpecRef ADL set is computed on converted operands.** This contradicts §18.13.7's "unconverted operands". Source: W1.
  - Expected for `pe<n1::D1>`'s `==`: `adl-ns=[n1, ::] adl-cls=[D1, B]`, as on the main row for `d == d`.
  - Observed: `([::],[B])`.
- **K2: the `co_await` SPEC_BUILTIN row has no ADL set.** Non-member `operator co_await` ADL did run, so §18.13.7 ("whenever non-member ADL ran") says it should have one. Source: `coaw_xform.cpp` plus `template<class T> task cot(T t){ co_await t; } task x2 = cot(d::Aw{});`
  - Expected: the set of the `await_transform` result, `{x, X}`.
  - Observed: `adl=None`.
  - The matching request: a non-dependent `co_await` with no operator applied has no entry at all (§18.13.6). Ask for a REF_BUILTIN entry that carries its ADL set.
- **K3 (a feature request): member operator rows carry no associated set** (§18.13.7, by design). For operators other than `=`, `[]`, `()` and `->`, non-member ADL still runs ([over.match.oper]/3.2). W2 shows that the set matters. Ask for the set on those member rows.
- **K4 (a doc gap): §18.13.1 lists only "`=` on an enumeration".** Kiln also records no entry for `int = class` (`i = c` with `operator int`, clang's DR507 path) or for `p[e]` with an enum index (clang overloads `[]` only for record operands).

### Hygiene
- The probe `zz_191b.rs`, the clang shapes in `clang/*.cpp`, the logs and the mutant files are in `/Volumes/AgentWork/slip-helper/.build/review-191/b/`. The original probe was deleted by explicit path.
- `/build/slip-helper/zz-191b` is removed.
- `git status --short` is empty, HEAD is `2badc0e8`, and Kiln is at `fd3b10ed0`.