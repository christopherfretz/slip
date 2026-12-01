# Design F1-ADL: lookup holds for calls that cannot be respelled

Fable design revisit, 2026-12-01. Replaces ledger rows 42 and 44, `adl_partners`, and the ADL half of WJ2. Standard references use N4950 numbering, which Kiln's `overload/adl.rs` also uses.

## 0. Verdict

1. **The defect class is wider than F1.** Today's ties are computed per keyless *entity* and read the namespace of the *entity*. The language constraint is on the unit of the *declaration lookup found* (here the using-declaration), whatever the entity is. Kiln's rows also lose that declaration: `found` holds the template, not the shadow, when the entity is a specialisation.
2. **The relation is a hold, not a tie.** "The found declaration is on the side of at least one entity that brings its namespace" is a disjunction. Only the one-bringer case is an equivalence. Modelling it as iff ties is what makes the interim keep every class of `llvm`.
3. **Only the selected function's routes are needed.** The full ADL found set is not (theorem in §1). Kiln records per call the routes by which the winner was found; Slip does set algebra over unit sides and nothing else.
4. **Routes plus landing sides suffice for correctness.** Retention is planned from the routes and arrivals are fenced by two σ-free guards. Kiln's counterfactual resolution (WP-3848 class) is needed only for precision when the destination already has residents. It is not on the LLVM path.
5. **The interim can be narrowed now, with today's records:** drive the using-declaration tie by uses. Estimated cost on `lib/Support`: about 0 extra stayers with no policy, against +347 measured for the WP-221 interim.

## 1. Model and the invariant

- Every namespace-scope unit `u` under the root has a side `σ(u)`: S (stays, `legacy::P`) or M (moves, `acme::P`). Everything else is fixed.
- A namespace `legacy::P` becomes two views; a declaration lives in the `σ` view of its pre-image namespace. Textual order is preserved.
- `unit(d)` is the unit whose text holds declaration `d` (closure types and local classes: their owner, WK1).

A *lookup* `L` is one unqualified call, operator use, literal-operator use or implicit lookup, per instantiation. It has a holder `h`, a pre-image candidate set `C`, and a winner `w` (function, member, or built-in).

**Theorem (subset).** If `w ∈ C_post ⊆ C_pre`, overload resolution selects `w` again. "Best viable" is pairwise ([over.match.best]/2), so removing losers cannot change the winner.

So the planner owes exactly two things per lookup:

- **I1, retention:** a non-member function winner is still found post-image by at least one route. Member and built-in winners need nothing.
- **I2, no arrival:** nothing is found post-image that was not found pre-image.

I1 is constructive (holds, §3). I2 is fenced (guards, §4). `slip verify` stays the proof.

## 2. The rules, by construct (Q1)

A **route** is one way lookup found the winner: the declaration found `f` (a using-declarator's shadow, or the function's own declaration) plus where.

| Construct | Rule in the standard | Route survives iff | Consequence |
|---|---|---|---|
| ADL in an associated namespace `N`, with bringers `B` (the associated entities whose innermost namespace is in `N`'s inline set) | [basic.lookup.argdep]/3, /4 | `σ(unit(f)) ∈ { σ(unit(b)) : b ∈ B }` | The hold. `N` outside the root: always. |
| Using-declaration in `N` | /4 searches `N`; a using-declarator found is replaced by what it names ([basic.lookup.general]/3) | Same rule, with `f` the **using-declaration**. The target's side is irrelevant to lookup. | F1. That the using-declaration still names its target is U2's job (respelling), not a hold. |
| Using-directive in `N` | /4: ADL performs a *search* of `N`, which does not follow directives (C++20 /4.1 says "ignored") | Never an ADL route | No ADL hold ever names a directive. A directive counts only on the ordinary route. |
| Hidden friend, or any friend found through its class | /4, second bullet: declared as a friend of an associated class | Always: the class is associated by the same arguments and the friend's text is the class's | No hold. (F2 is a fold defect, WP-222.) |
| Operators | [over.match.oper]/2: lookup only if an operand has class or enumeration type; /3.2: non-member candidates by unqualified lookup plus ADL, **member functions ignored** | Ordinary and ADL route rules | A class-scope operator never turns ADL off; a block-scope declaration does ([basic.lookup.argdep]/1). Cannot be respelled, so always a hold class. |
| Template arguments | /3.2: the associated entities of the type arguments; the namespaces of template template arguments | Same rule; a template template argument's bringer is **the template** | Kiln lists the template as a bringer (today `Unattributed`, refused). |
| Enclosing class, bases, member enums, pointers, references, arrays, function types, overload-set arguments | /3 | Same rule; each bringer is a class or enumeration with a unit | Aliases bring nothing (canonical types). |
| Inline namespaces | /4: the inline namespace set | Same rule. Bringer and `f` may be in different namespaces of one inline set. | Render obligation: an M view of an inline namespace is opened `inline`; a non-inline resident of that name refuses (S5 class). |
| Rewritten and reversed candidates (`!=` → `==`, relational → `<=>`) | [over.match.oper]/3.4 | The route of the **selected** candidate, under the rewritten name | Same hold. Arrivals count for every looked-up name (§4). |
| `co_await` | [expr.await]/3: `operator co_await` by [over.match.oper], unary | As operators | Hold class. |
| Range-`for` `begin`/`end`; structured-binding `get` | [stmt.ranged]/1; [dcl.struct.bind]/4: ADL only | ADL route rule | Hold class with no token. Needs a Kiln row (§5 part D). |
| Ordinary half, found in a namespace scope under the root | [basic.lookup.unqual]: stops at the first scope that declares the name | `σ(unit(f)) = σ(h)`. Through a directive `D`: also `σ(unit(D)) = σ(h)`. | For a lookup that cannot be respelled this is a true tie (holder with `f`). |
| Ordinary half, found in block, class or template scope, or outside the root | | Always (barring arrivals) | No hold. |
| ADL turned off | [basic.lookup.argdep]/1: ordinary lookup found a class member, a block-scope function declaration, or a non-function | Pre-image off: there is no ADL route. Post-image off: needs a non-function arrival. | Arrival guard. |
| Dependent calls | [temp.dep.candidate]: ordinary from the definition, ADL also from the instantiation | Per-specialisation row, same rules | One hold row per specialisation row. |

`how = Both` has routes of both halves; one surviving route is enough.

## 3. The relation and the fold

### 3.1 Which lookups get a hold

A hold replaces a respelling where no qualifier may be written:

- H-op: role `Operator` and `UdSuffix` rows, `co_await`;
- H-imp: implicit lookups;
- H-dep: per-specialisation rows and dependent entries;
- H-ro: rows in read-only text or a macro body;
- H-ent: the entity is keyless or a hidden friend;
- H-named: a named call found by `Adl` alone. Applied by default; a fold option `respell_adl_named` turns it off once a requalifier implements R6a. Fail-closed default.

Named non-dependent calls found by ordinary lookup (`Unqualified`, `Both`) in editable text stay with the requalification rules (R2–R5, U2).

This is the eager, fold-time form of `09` S4 (b) and the §11.3 ADL pin set, with Kiln's routes replacing Slip's computed sets.

### 3.2 Fact kind 7, `lookup_holds`

```
HoldRow := class:   h_op | h_imp | h_dep | h_ro | h_ent | h_named
           site:    file offset of the token or construct (reports only)
           holder:  UnitRef
           routes:  non-empty list<Route>
Route   := found: UnitRef
           kind:  ord_ns | ord_udir(directive: UnitRef) | adl_ns(bringers: non-empty list<UnitRef>)
UnitRef := keyed(key) | pinned (keyless: always stays) | fixed (outside the root)
```

- Written by the extract from Kiln's routes only (§5). σ-free.
- A row with any always-surviving route is not written. Neither is a row whose `found` unit is the holder (`ord_ns`) or one of the bringers (`adl_ns`).
- Rows are deduplicated per blob by `(routes, holder if an ord route is present)`. An ADL-only row has no holder.
- A content-keyed holder (`static_assert`) of a row with an ord route and no ADL route gets an `unkeyed` entry at its span, as WJ2 does today.
- **Fail closed:** a row of a hold class whose routes are missing or not flagged complete, or a bringer with no unit (`Holder::Text`), fails the extract with `lookup_unknown`.

### 3.3 Fold rule `S4Adl` (a `FoldRule::step_stay`)

A route is *alive* under the current stay set (non-stayers move):

- `ord_ns`: `σ(found) = σ(holder)`.
- `ord_udir(D)`: `σ(found) = σ(D) = σ(holder)`. Sufficient; U1 pairing is not credited.
- `adl_ns(B)`: `σ(found) ∈ σ(B)`.

A row with no live route is violated. Each route's repair is the smallest set of units to add to the stay set:

| Route | State | Repair |
|---|---|---|
| `adl_ns` | `found` moves, all of `B` stay | `found` stays |
| `adl_ns` | `found` stays, all of `B` move | the least-key bringer stays |
| `ord_ns` | sides differ | the mover of the pair stays |
| `ord_udir` | sides differ | every mover of the three stays |

Take the repair with the fewest units, ties broken by route order (ADL first) then key. Add them with `StayReason::S4Adl` and iterate with S7. The stay set only grows, so it terminates; adding stays can always repair a row, so there is no refusal from this rule. The fold report lists each `S4Adl` stayer with one witnessing site.

After the fixed point a guard re-checks every row and fails the fold closed (`adl_hold`) if one is violated, mirroring the tie guard.

WJ2 keeps its ordinary-route ties to a keyless unit. Its ADL part becomes rows with `found: pinned`, which stops tying every partner.

## 4. Arrivals (I2) and the counterfactual question (Q3)

Where an arrival can come from, given the split model:

- **ADL.** The post-image search of a view of `N` finds pre-image members of `N` (all in `C_pre`) plus, in the M view, **residents**: declarations already under `to`. So an arrival needs a resident and a moving bringer.
- **Ordinary.** The S view of the chain is a subset of the pre-image chain, so nothing new is found unless the stop scope empties on the holder's side and an outer declaration is revealed. The M view adds residents.

Two σ-free guards cover both.

- **G-res (resident guard).** For each hold row, each namespace `X` that is the rule image of an associated namespace or of a namespace on the holder's chain, and each of the row's looked-up names: if `X` declares the name in this translation unit (function or not), write `arrival(units, X, name)`. `units` are the bringers of that namespace, or the holder. Fold: if any of them moves, `refuse(adl_arrival)`, pinning them. Slip maps a namespace to its rule image, as the `existing` fact already does. Kiln answers "is this name declared in `X`" and gives the looked-up names.
- **H3 (stop-scope hold).** For a row with an ordinary found set in a namespace under the root and without Kiln's `ORD_OUTER_CLEAR` flag: at least one declaration of the stop-scope set is on the holder's side. Repaired like `ord_ns`.

**Answer to Q3.** The per-call routes plus each unit's landing side suffice for retention, which is all a tie can express. They also suffice for correctness with G-res and H3 in place. They do not suffice to decide whether an arriving resident would *win*: that is overload resolution in the post-image world. Slip must not do it, and the pre-image found set cannot contain a declaration that was hidden or not associated.

So:

- Kiln's counterfactual query is **not** an input to the ties. It runs per translation unit, and ties are needed before any σ exists.
- It is the precision tool for G-res: asked post-fold, per refused row, under the folded σ, to turn `adl_arrival` into "kept" when the winner is unchanged.
- LLVM (`llvm` → an empty `acme`) never reaches G-res. The operator's migration (dependencies already in the new root) will, so the query is worth having before that run.
- 195-K must refuse on `NotRecomputed`. The two silent-"same" paths found on 11-30 make WP-3848 unusable until fixed.

## 5. Kiln request KR22: the routes of the selected function (Q2)

**Compared with what exists.**

- `AdlSet::namespaces()` says where ADL looked. It does not say what was found where, nor which entity brought each namespace. Slip re-derives both (`adl_partners`, `inline_root`, `member_namespace(found)`: row 42), which is emulation.
- `found` drops the shadow for specialisations, so F1 is invisible to any reading of today's rows.
- KR16 fixes wrong or missing sets (K1–K5) and adds `ExprId`; it does not add routes. KR14 asks for the stop scope on definition found sets only.
- The brief's candidate (the whole ADL result per call) is a superset of what is asked here. It is rejected: hundreds of `operator<<` per call in `llvm`, and its only use would be re-running lookup in Slip.

**Request text.**

> For every written-reference entry, per-specialisation row and substitution row whose lookup is an unqualified call, an operator ([over.match.oper]), a literal operator or an implicit lookup, when written references are on:
>
> **A. Bringers.** `AdlSet` gains, per associated namespace, the associated entities that brought it, and lists the templates of template template arguments as entities.
> - A1: every namespace has at least one bringer.
> - A2: `b` brings `N` iff `N` is in the inline namespace set of `b`'s innermost enclosing namespace.
>
> **B. Looked-up names.** `lookup_names(row) -> &[DeclName]`: the written name, then each rewritten name whose candidates were considered ([over.match.oper]/3.4).
>
> **C. Routes of the selected function.** `routes(row) -> &[Route]`, where `Route { found: DeclId, kind }` and `kind` is one of:
> - `Ordinary { scope, udir: Option<DeclId> }`;
> - `AdlNamespace { ns }`;
> - `AdlFriend { class }`.
>
> `found` is the declaration as lookup returned it, before shadows are stripped (the using-shadow when there is one), also when the entity is a specialisation.
> - C1: non-empty iff a non-member function was selected.
> - C2: **all** routes are listed. The same function found in two associated namespaces, or by ordinary lookup and by ADL, has one route each; no first-wins.
> - C3: `how == Adl` iff no `Ordinary` route; `Both` iff both kinds.
> - C4: `ns ∈ adl_set.namespaces()`, `class ∈ adl_set.classes()`, and `found` is a member of `ns`.
> - C5: a `ROUTES_COMPLETE` flag per row. A row without it is refused by Slip.
> - C6: a rewritten or reversed selection carries the routes of the rewritten name's lookup.
>
> **D. Rows that do not exist today.** The `begin`/`end` of a range-based `for`, the `get` of a structured binding, and `operator co_await`: one row each (a role `Implicit` with the construct's id), with A–C. For every row: ADL status `Applied | Suppressed(by) | NotPerformed`.
>
> **E. Ordinary stop set.** KR14 (stop scope, per-declaration visibility) extended from definition found sets to rows of role `Operator`, `UdSuffix` and `Implicit`. Plus a flag `ORD_OUTER_CLEAR`: no scope enclosing the stop scope declares the name.
>
> Cost target: A and C are recorded where the winner is known, by re-scanning the associated namespaces for the winner only. Interned. No new lookup except E's outward walk.
>
> Parts A–C and E are **implementation**. Part D's row shape is a small **design** choice (Kiln's). The counterfactual resolution (KR23, below) is **design**.

**Reproductions** (each: the dump Slip expects).

| # | Source | Expected |
|---|---|---|
| R1 | F1 (`x.h`, `m.cpp` of the brief) | `\|`: one route `AdlNamespace{legacy}`, `found` = the shadow of `using detail::operator\|`; `legacy` brought by `F` |
| R2 | `namespace legacy { inline namespace v1 { struct A {}; } int rf(A); }` `rf(legacy::A{})` | `legacy` and `legacy::v1` both brought by `A` |
| R3 | `namespace m { template <template <class> class X> struct W {}; } namespace n { template <class> struct TT {}; template <template <class> class X> int g(m::W<X>); }` `g(m::W<n::TT>{})` | `n` brought by the template `TT` |
| R4 | `namespace d { struct T {}; int f(T); } namespace e { using d::f; struct U {}; } using namespace d; int r = f(d::T{});` and `struct V : e::U, d::T {}; int s = f(V{});` | first: `Ordinary{udir}` and `AdlNamespace{d}`; second: adds `AdlNamespace{e}` with `found` = the shadow |
| R5 | `namespace n { struct Q { friend int operator\|(Q, Q) { return 0; } }; }` `n::Q{} \| n::Q{}` | `AdlFriend{Q}` |
| R6 | F1 with `operator==` in `detail`, `using detail::operator==;`, use `fx != fy` | names `[!=, ==]`; route through the shadow; `REF_REWRITTEN` |
| R7 | `template <class T> T merge(T a, T b) { return a \| b; }` with R1's header, `merge(legacy::fx, legacy::fy)` | the specialisation row carries R1's route |
| R8 | `namespace d { struct R { int *b, *e; }; namespace i { int *begin(R &); int *end(R &); } using i::begin; using i::end; }` `for (int x : r)` | two `Implicit` rows, routes through the shadows |
| R9 | `namespace n { enum E { a }; } int k = n::a \| n::a;` | built-in: no routes, `ROUTES_COMPLETE`, ADL `Applied` |
| R10 | `namespace o { enum E { a }; int operator+(E, long); namespace in { struct Z {}; int operator+(Z, int); int u() { return Z{} + 1; } } }` | stop scope `in`; `ORD_OUTER_CLEAR` not set |

**KR23 (design, Kiln; extends WP-3848).** Counterfactual call resolution: given a row and a view (a side per declaration, and the namespace split), re-run lookup and overload resolution. The answer is `Same | Changed(selected) | NotRecomputed`, and never `Same` without a recomputation. Used post-fold to narrow `adl_arrival`. Not blocking.

## 6. Interim, until KR22 is pinned (Q4)

Replace the WP-221 tie (ledger row 44) with a use-driven one, from records Slip already reads. Let `u` be a namespace-scope using-declaration under the root, in `N`, naming functions or function templates `T(u)`. Let `origin(e)` be `e` or the template it specialises (Kiln's `spec_info` / `instantiated_from`).

- **I-a (ADL route).** For each entry or specialisation row with `how ∈ {Adl, Both}`, `origin(entity) ∈ T(u)` and `N ∈ adl.namespaces()`: tie `u` to each class and enumeration of the set that brings `N` (the existing `adl_partners` attribution). No set, or `Unattributed`: `unit_unknown`, as today.
- **I-b (ordinary route).** For each row of role `Operator` or `UdSuffix`, each specialisation row and each dependent found set with `how ∈ {Unqualified, Both}` and `origin(entity) ∈ T(u)`, where `N` is the holder's namespace or encloses it: tie the holder to `u`.
- **I-c (no row exists).** A using-declaration naming `begin`, `end` or `get` keeps the WP-221 coarse tie.
- **I-d.** The rest of the coarse tie is deleted.

Iff ties over-tie only when a use has two or more bringers of `N`. This is sound for every use the plan's observers see, which is the same boundary as WJ2.

It needs the Kiln pin at 1.4.0 (WP-218): at `fba458ceb` K1 can drop a bringer, which fails open. Until that pin, row 44 stays.

**Cost on `lib/Support`** (wide ownership, 140 TUs). I measured nothing new; this is reasoned from the WP-221 runs in `.build/impl-221-fr1/llvm/` and the corpus.

| | No policy | `stay llvm::FPClassTest` |
|---|---|---|
| No tie (wrong) | 480 stayers, 0 refusals | 481, 0 |
| WP-221 interim (measured) | 827 stayers; 3 rounds; `MacroBody` pins 245, `IncludeSplit` pins 60 + 2 | 827 |
| This interim (estimate) | about 480, 0 refusals from it | 481 + at most 4 |

Reasoning:

- The only function-bringing using-declarations into `llvm` that ADL uses are the nine in `LLVM_ENABLE_BITMASK_ENUMS_IN_NAMESPACE()` at `BitmaskEnum.h:189`.
- The bitmask enumerations of `llvm` in Support's reach are four: `FPClassTest`, `ModRefInfo`, `BinaryStreamFlags`, and `Regex`'s flags (unit `Regex`).
- With no policy all four are defined and move with the invocation, so nothing is added.
- Under `stay FPClassTest` the invocation and the enumerations actually used with those operators stay together. If the planner cannot wrap the invocation, the `MacroBody` pin set is those at most 4 units, not 245.
- `using std::begin/end` in `llvm::adl_detail` has no class beside it, so I-c costs nothing.
- The STLExtras `IncludeSplit` (60 pins) disappears: its using-declarations are reached by ordinary lookup from holders in the same block.

The full design should cost the same or less, since a hold replaces the iff, plus a handful of `S4Adl` stayers where an S2 operator's bringers all move. Both figures are to be measured by packages 1 and 6.

## 7. Packages (Q5)

Permanent tests are named `adl_hold_*`. All are render-plus-verify tests with clang results recorded, unless marked otherwise.

| # | Package | Owner, order | Unblocks |
|---|---|---|---|
| 1 | **Interim use-driven tie** (§6). Deletes the coarse tie except I-c; rewrites ledger row 44. | Slip; now for I-a/I-b behind the coarse tie, switch-over at the 1.4.0 pin | LLVM `stay` runs without +347 stayers |
| 2 | **KR22 A–C** (bringers, names, routes) | Kiln; Thursday, first | 4 |
| 3 | **Fold rule `S4Adl`** and fact kind 7 format (`spec/migrate.md` §2.2 kind 7, §4.3), against hand-built facts | Slip; now, parallel with 2 | 4 |
| 4 | **Extract `lookup_holds` from routes.** Deletes `adl_partners`, `inline_root`, `enclosing_namespace`, `adl_using_ties`, the ADL part of WJ2, ledger rows 42 and 44, and package 1. | Slip; after 2, 3 and the pin | F1 class closed for rows that exist |
| 5 | **KR22 D–E**, then Slip: H-imp rows, G-res, H3; removes I-c | Kiln, then Slip | Implicit lookups; arrivals fenced |
| 6 | **LLVM measurement**: `lib/Support` and `lib/IR`, no policy and `stay llvm::FPClassTest`; every image verified; stay-set delta and `S4Adl` list reported; fact bytes within +10 % and fold time within +20 % | Slip; after 4 | Evidence for the migration run |
| 7 | **KR23** counterfactual call resolution (design at Kiln) and its use to narrow `adl_arrival` | Kiln design, then Slip; after 5 | The operator's migration with residents in the new root |
| 8 | *Optional:* **mirror a using-declaration on both sides** instead of holding it. It declares no entity, so a copy in each view keeps every route. Needs verify's alternates (WP-143). | Slip; design note first | `stay` of one enumeration no longer holds its siblings |

**Acceptance tests.** "P" is the package that lands it.

| Test | Shape | Expected | P |
|---|---|---|---|
| `f1` | the brief's repro, `stay legacy::F` | the using-declaration stays; exit 0; verified. The old wrong image stays a rejected verify fixture. | 1, 4 |
| `f1_control` | same, `stay legacy::K` | `F` and the using-declaration move together; nothing held | 1, 4 |
| `two_enums` | F1 plus `enum G` using `\|`; `stay F` | 1: `G` tied. 4: `G` stays as `S4Adl`, reported. | 1, 4 |
| `named_adl_using` | `using detail::combine;` called as `combine(legacy::fx)` | as `f1` | 1, 4 |
| `using_from_outside` | `using ::ext::operator\|;` in `legacy` | as `f1` | 1, 4 |
| `using_type_no_tie` | a using-declaration of a type | no tie (mutant control) | 1 |
| `directive_ignored` | `using namespace detail;` in place of the using-declaration | pre-image selects the built-in; no row; any split verifies | 1, 4 |
| `directive_ordinary` | same, use inside `legacy`, `stay` the user | user, directive and operator on one side | 4 |
| `hidden_friend` | R5, class stays or moves | no hold; verified | 4 |
| `inline_ns` | R2 as an operator, `stay A` | the operator stays | 4 |
| `enclosing_no_bringer` | `X` in `legacy`, `Y` and the operator in `legacy::d` | only `Y` holds | 4 |
| `template_arg` | found only through a template argument's namespace | that argument's class holds | 4 |
| `ttp_bringer` | R3 under the root | the template holds; no `Unattributed` refusal | 4 |
| `split_bringers` | `operator<<(OS &, X)`, `OS` moves, `X` stays | no hold; operator on either side verifies | 3, 4 |
| `found_stays` | `stay` the operator, sole bringer moves | the bringer stays as `S4Adl` | 3, 4 |
| `rewritten` | R6 and a `<` through `<=>` | as `f1` | 4 |
| `spec_row` | R7 with the template in a read-only file | as `f1` | 1, 4 |
| `ordinary_only_operator` | `legacy::operator==(ext::P, ext::P)` used in `legacy` | user and operator on one side, both directions | 4 |
| `both_routes` | R4 | no refusal (removes the N-3 over-refusal) | 4 |
| `block_scope_off` | a block-scope declaration turns ADL off | no row | 4 |
| `closure_bringer` | the bringer is a closure type | its owner holds; owned by no declaration: `lookup_unknown` | 4 |
| `macro_using` | the `LLVM_ENABLE_BITMASK_ENUMS_IN_NAMESPACE()` shape, `stay` one enumeration | the invocation stays, or `MacroBody` with a pin set of bringers only | 1, 4 |
| `incomplete_routes` | a row without `ROUTES_COMPLETE` (hand-built) | `lookup_unknown` | 4 |
| `fold_guard` | a violated row after the fixed point (hand-built) | `adl_hold` | 3 |
| `range_for`, `structured_get`, `co_await` | R8 and siblings | as `f1` | 5 |
| `resident_arrival` | a dependency's `acme::operator\|` template, `F` moves, built-in winner | `refuse(adl_arrival)` pinning `F` | 5 |
| `outer_reveal` | R10, split so the stop scope empties on the holder's side | H3 holds one stop-scope declaration | 5 |
| `llvm_stay_fpclasstest` | `lib/Support` | all images verified; stay-set delta at most 5 | 1, 6 |

Mutants for packages 3 and 4, each killed by a non-`zz` test:

- hold applied as iff;
- the bringer read from the entity's namespace instead of `found`'s;
- the least-key choice replaced by "all bringers";
- the guard removed;
- H-named dropped without the option.

## 8. What goes to kiln-helper now

- KR22 as written in §5, with R1–R10, marked: A–C first, D–E second, D's row shape is Kiln's design.
- KR23 as a design request behind WP-3848's fixes.
- A note that KR14 and KR16 item 3 are subsumed where they overlap: routes carry the stop scope and visibility for selected functions, and name the rewritten form.

## Kiln's answer (kiln-helper, 2026-12-01)

Kiln filed KR22 as two WPs:
- **WP-3885:** parts A–C. This is the first ADL-area item after the freeze.
- **WP-3886:** parts D and E. Part D's row shape is role `Implicit` with the construct's id and a sub-kind (`BeginEnd`, `Get` or `CoAwait`).

KR23 is **WP-3887**, a design item that waits for WP-3848. WP-3789 (the K1 fix) is in Kiln's release/1.4, so package 1's interim works at the 1.4.0 pin.

Kiln confirmed invariants A1, C1, C2, C3, C5 and C6. A member operator or a built-in selection gives empty routes plus `ROUTES_COMPLETE`. Kiln amended two invariants, and the amended forms are the contract:
- **A2** follows [basic.lookup.argdep]/3. A bringer `b` brings `N` when either:
  - `N` is `b`'s innermost enclosing namespace `E`; or
  - `N` is reached from `E` by repeatedly adding the enclosing namespace of an inline namespace, or by repeatedly adding the inline namespaces directly contained in a namespace already in the set.

  For R2, `A` brings both `v1` and `legacy`.
- **C4:** `ns` is exactly the namespace that declares `found`. For a shadow, that is the namespace of the using-declaration. A function in inline `v1` gets no second route through `legacy`.

The §3.3 rule reads `adl_ns(B)` with `B` the bringers of that `ns`. Because the bringer set follows A2, it already holds every entity whose inline set reaches `ns`.

## Amendment A3 (2026-12-01, WP-226 review F4): "outside the root" is not "always"

The §2 table says that an ADL route into an associated namespace `N` outside the root, and an ordinary route that finds a declaration outside the root, are always alive and need no hold. clang 19 disproves both whenever the root is itself nested or inline:

- **Inline root:**
  ```cpp
  namespace outer { inline namespace legacy { struct B{}; } TagF f(legacy::B); }
  ```
  Under the rule `outer::legacy => acme`, once `B` moves, `f(acme::B{})` no longer finds `outer::f`.
- **Nested root:** `outer::f` is called from `outer::legacy::u`. Once `u` moves to `acme`, the call fails.

Ruling:
- Such rows are **not dropped**. The extract (package 4) writes them with the outside declaration as `UnitRef::fixed`.
- The fold's σ(fixed) = S, together with the liveness of §3.3, then gives the right answer: the bringer or holder stays.
- A `fixed` found does **not** count as on the side of every bringer.
- Rows are dropped only where clang shows the route cannot change. Package 4 must prove any such drop with a clang case and a test.
