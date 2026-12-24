# Failed lookups beside a shared destination: design note

A destination namespace that a read-only dependency already opens makes failed
substitution attempts read as changed. This note gives the rule, its
soundness argument, the programs and the units of work. Compiled values:
clang++ 19, g++ 13, g++ 14, each at C++17 and C++23. Verdicts of the tool on
the new programs are predictions (marked with a star) until they are run.

Three destination cases: (1) the read-only part of the destination is empty;
(2) it holds types only; (3) it holds functions and operators. With the
front-end bit of 1.4, closed attempts are released in cases 1 and 2. In case 3
a closed attempt is released unless a read-only part declares something with
the looked-up name in a namespace of the row; that case is not solved and is
counted by name on real code before anything more is built.

## 1. The rule

### 1.1 Where namespace identity is written today (the complete list)

`crates/slip_digest/src/subst/attempt.rs`, two functions, both reached only
from `write()`:

- `lookup()`: each `(ns, bringers)` of `AdlSet::namespaces_with_bringers()`
  through `scope()` (own key).
- `lookup_route()`: `RouteKind::Ordinary{scope}`, `AdlNamespace{ns}`,
  `Qualified{ns}` through `scope()` (own key).

`write()` runs for every failed or rejected key of all nine substitution
kinds (PartialMatch, Satisfaction, DefaultArg, Alias, Deduction, NttpType,
BaseClause, VarInit, ConstexprBody). Rule R4 of verified-by-outcome compares
these same bytes for an indeterminate Deduction unit, so "deduction rows" are
not a second writer: they are this writer under another verify rule. A grep
for `adl_set_of|namespaces_with_bringers` over `slip_digest/src` and
`slip_verify/src` at daaebf90b614 finds no other site. The implementer repeats
the grep at its head (table line T0). Rows of substitutions that succeed do
not write an associated set at all.

What the routes hold (Kiln `spec/ast.md` 18.16, C1 to C5, read in the text):
a lookup that **selects** a non-member function lists the winner's routes
only. Only a **failed** unqualified call, operator or literal-operator lookup
carries the complete list of every candidate found, viable or not, as declared
at that point. A member or built-in winner has empty routes marked complete.
So nothing in this design reads routes to learn the candidates of a selecting
row; the one use of routes is on the failing row (1.5, `settled`).

### 1.2 The name inventory

For a row with an associated set `A` and a looked-up name `N`:

`inv(A, N)` = the sorted, de-duplicated list of entity keys (the form
`write_found_ref` writes, first declaration) of every declaration `D` of the
unit, in its state at the END of the unit, such that

- `D` is named `N` (Kiln `DeclName`: identifier, operator, literal suffix);
- the semantic parent of `D`, looking through linkage-specification blocks,
  is a namespace or the translation unit, and its primary context is one of
  `A.namespaces()` (Kiln has already closed that list over inline namespace
  sets, invariant A2);
- any kind of declaration counts: function, function template, variable,
  type, a using-declaration's shadow (written as a shadow tag plus its target,
  homed where the using-declaration stands), a friend function whether or not
  it is visible (Kiln gives a friend the enclosing namespace as semantic
  parent; T0 confirms it for a friend in a class template pattern and for one
  an instantiation produced).

Never counted: a class member (dead form 4 climbed from members; this rule
never climbs), a block-scope declaration, anything reached only through a
using-directive (argument-dependent lookup ignores them), a nested namespace
that is not inline.

The list is **united over all namespaces of the row**, not written per
namespace: a per-namespace list needs a label for the namespace, and the label
is the fault. The union is also what lookup uses.

`N` ranges over `lookup_names_of(row.routes)` when the row has a route set
(operators carry several names), else over the name of the row's entity or
found declaration. A row with an associated set and no obtainable name has
the marker "unknown" (and can never take form 1).

Facts read: Kiln's declaration table (name, semantic parent, linkage blocks,
shadows, friends), `AdlSet`, `lookup_names_of`. Slip's own table: one map
`(namespace primary context, DeclName) -> declarations`, built in one pass
over the unit's namespace-scope declarations the first time a row asks, and a
cache `(AdlSetId, DeclName) -> 128-bit hash of the list`. No lookup is
re-derived: the list is everything of that name, visible or not, viable or
not. That is deliberate and is the price (case 3 above).

### 1.3 Three forms of an attempt

One form byte is written per attempt, before its rows. Different forms never
compare equal.

- **Form 0**: today's bytes. Exists only in stores of older schemes.
- **Form 0+** (unit U1, every attempt until U3, and every attempt that is
  not eligible afterwards): today's bytes, and after each row's associated
  set the hash of `inv(A, N)` for each name. Own keys stay. Strictly more
  is compared than on main.
- **Form 1** (unit U3, eligible attempts only): for each row
  - `how`, flags, `found`, `naming_class`, `udir` as today;
  - associated classes and enumerations as today; the bringers as one sorted
    list of entity keys over all namespaces; **no namespace key**;
  - the inventory hash per name;
  - routes: flags and names as today; per route the found key and the kind
    tag; for `AdlNamespace` no namespace (Kiln C4: it is the namespace that
    declares `found`, so the found key says it); for `Ordinary` and
    `Qualified` the scope written in the view of `route.found`
    (`write_ns_in_view` with `entity_view_res(found)`, as the archived branch
    did for bringers); `AdlFriend`, `Member`, `route_udirs`, `qual_steps` as
    today.

### 1.4 The front-end fact (the one new record)

`SUBST_TAIL_INERT`, one bit on a `Failed` or `Rejected` key of any kind.
Kiln sets it when, at the moment the attempt stopped, every part of the
key's pattern that had not been substituted is one of:

- (a) a construct that contains the failed construct (the template-id whose
  argument failed, the qualified name whose qualifier failed, the call or
  operator one of whose operands failed);
- (b) not dependent on the key's template parameters in any way;
- (c) a type made of template parameters and non-dependent types by
  cv-qualifiers, pointers, references, non-dependent array bounds and
  function types only.

For a key that failed through a child (`FailReason::CHILD`) the remainder is
what lies behind the delegation point in the parent's pattern. For a
`Deduction` key the remainder includes the later steps (later default
arguments, the signature). Kiln leaves the bit clear whenever it is unsure
(a missing pattern node, a pack expansion in the remainder, a macro).

Why Kiln and not Slip, with the evidence:

- The failing call's own operands lie *after* its name in the source:
  `toJSON(*(const T*)nullptr)`. A rule on name ranges cannot tell them from a
  sibling behind the call. Only the expression tree can.
- e6b: `miss(T()) + sizeof(W<T>)`, where `W<T>` has a member
  `decltype(hit(T()))`. Behind the failure there is **no dependent name at
  all** (`W` is resolved, `T` is a parameter), yet g++ instantiates `W<E>` and
  the value changes (clang 7, g++ 13/14 50 in the image where `hit` is a
  dependency function of the class's namespace). `subst_not_reached` lists
  dependent entries, so it cannot see this either.
- Constructions and conversions behind the failure have no name entry.

Why it passes the freeze: it is evidence about a recorded failure (how much
of the pattern the recorded rows cover), read by verify after the fact, and
used by the verify of any transformation that changes what a lookup finds (a
rename of a function found by argument-dependent lookup, a namespace rename,
a relocation). It says nothing about what GCC does: it bounds what any
compiler could still substitute. Kiln already keeps the neighbouring facts
(`subst_fail`, `subst_not_reached`, `subst_after_failure`) for eight kinds.

If Kiln finds the later-steps part of a `Deduction` remainder too costly, the
fallback is to judge the failed step's own part only. Compiled support that
GCC 13/14 stop at a failed template argument, default argument or signature
type: e1, e2, e3, e4, e4b, e4c, e5 (all 7 on all six runs). I recommend the
full form: GCC 16 was not available for these runs.

### 1.5 Eligibility for form 1

An attempt is written in form 1 when all four hold, else in form 0+:

- **closed**: the key has `SUBST_TAIL_INERT`.
- **settled**: if the failing entry's row has an associated set, its routes
  are complete (`subst_routes_complete`) and every member of its inventory is
  the found declaration of one of its routes. (Nothing of that name exists at
  the end of the unit that the failing lookup did not already see.)
- **bases complete**: for every row with an associated set, every class of
  `A.classes()` that has a definition at the end of the unit has each of its
  direct base classes in `A.classes()`. (Kiln's set holds the bases, depth
  first, of every class complete at the lookup; a class completed or
  instantiated later fails this test if it has a base.)
- **names known**: no row has the "unknown" marker.

Eligibility is computed in each image by itself; if the two images disagree
the form bytes differ and the attempt reads as changed. That is the safe
direction and it is not the per-image fault of dead form 3: there a
per-image predicate *chose what to hide*; here the compared bytes are the
inventory itself in both forms.

## 2. Soundness

**Claim.** If an attempt has equal form 1 bytes in both images, then for
every unqualified call and operator lookup the front end made in it, the
declarations a compiler can find by argument-dependent lookup for that name
and those argument types correspond under the mapping, at the front end's
point and at every later point of the unit; and no compiler can substitute a
part of the attempt the front end did not, other than a construct containing
the failure, which stays unformable.

**Argument.** Candidates of such a lookup are declarations named `N` in the
associated namespaces plus friends of associated classes. Classes,
enumerations and bringers are compared as entities. `bases complete` excludes
growth of the associated set at a later point. Equal inventories mean the
superset "everything named `N` there at the end of the unit" corresponds; a
point in the unit sees a prefix of it in declaration order, the same prefix
in both images (a relocation does not reorder declarations). `closed` leaves
nothing behind the failure but its ancestors; `settled` says a later point
sees the same candidates at the failing lookup, so the ancestors stay
unformable.

Against each dead form:

1. *Unconditional bringer's view* (`decltype(touch(T())), typename T::nope`,
   7 -> 50 everywhere). The view hid the namespace and put nothing in its
   place. Here the destination's `touch` is in the after image's inventory
   and not in the before image's: refused. Same for `tried` and for WP-690's
   `a_lookup_that_selected_something`: the row selected something, its routes
   are winner-only, and the inventory does not use routes.
2. *g++ looks again at the end of the unit* (7 -> 9). The inventory is the
   end-of-unit state, so a function declared after the lookup is in it.
   *g++ continues behind a failed operand* (7 -> 50): the attempt is not
   closed, form 0+, today's refusal.
3. *A function in another moved namespace, or in the namespace the class
   leaves, reached behind the failure*: not closed, form 0+, today's refusal.
   The same pair reached by the front end itself is a row of its own with its
   own bringers and inventory. *Asked of each image alone*: answered in 1.5.
4. *Climbing from member templates*: the inventory tests the semantic parent
   and never climbs.
5. *F16*: unchanged; its own package.

**What stays unsound, plainly.**

- **Open attempts** (form 0+) are exactly as on main: refused when an own key
  differs, accepted when the keys are equal although a continuing compiler
  can differ (F16 and its mirrors). Pre-existing.
- **Attempts the front end never makes** (another compiler keeps a candidate
  Kiln prunes): no record of any kind exists. Pre-existing. Only a production
  compiler run can see them.
- **A before image that already means two things** ([temp.point]/7, no
  diagnostic required) beyond what `settled` and `bases complete` catch: a
  selecting row for which a later, better overload exists in both images, or a
  class completed later that gains a conversion. The compilers already
  disagree before the move. I refuse the two shapes I could build cheaply
  (s2, the review's `base`) and state the rest as a limit.
- **Candidates tried and lost in substitutions that succeed** (WP-695), and
  ordinary-lookup losers of a selecting row. Not attempt rows; unchanged.
- **A compiler that substitutes an ancestor of a failed construct.** e8, e9,
  e11, e12 show clang 19 and GCC 13/14 do not. These four stay as compiled
  tests so a compiler that starts doing it fails the suite. GCC 16 must be
  run before C++26 code is trusted.

## 3. Programs

Before/after values are process exit codes. "Refused" means the attempt reads
as changed. U1 column: form 0+ everywhere. U3 column: with the bit. A star
marks a prediction of a verdict I could not run.

My programs (`K<int>` defines `flag` when instantiated; value 50 if defined;
`V<...>::type` is `void`; `E` is the owned class, in `legacy` before and
`acme` after; dependency functions as stated):

| id | shape | before -> after | main | U1 | U3 |
|---|---|---|---|---|---|
| D1 | read-only `legacy::hit(const K<int>&)`, global `hit(...)`, no destination opening, check `V<decltype(hit(T())), typename T::nope>` | 50 -> 7, all compilers | verified* (WRONG) | refused* | refused* |
| D2 | as D1 without the global `hit`, check `V<decltype(hit(T()))>` | 50 -> 7, all | refused* (routes differ) | refused* | refused* |
| e6 | dep `acme::hit(const K<int>&)`, `W<T>::type = decltype(hit(T()))`, check `miss(T()) + sizeof(typename W<T>::type)` | clang 7 -> 7, g++ 7 -> 50 | refused* | refused* | refused* (not closed) |
| e6b | same with `sizeof(W<T>)`: no dependent name behind the failure | clang 7 -> 7, g++ 7 -> 50 | refused* | refused* | refused* (not closed); a rule on `subst_not_reached` would accept |
| s2 | owned `miss(E)` declared after the first use in both images; check `W2<decltype(miss(T()))>::type`, `W2<R>` derives from a class whose match tries `hit(R())`; g++'s end-of-unit instantiation | clang 7 -> 7, g++ 9 -> 50 | refused* | refused* | refused* (not settled); without `settled` accepted |
| e8, e9, e11, e12 | `hit(miss(T()))`; alias around the failure; `hit(miss(T()), T())`; `W2<decltype(miss(T()))>` | 7 everywhere | - | - | closed*; pins "an ancestor is not substituted" |
| e1 to e5 | `miss(T())` fails and `hit(T())` stands in another template argument, default argument, parameter type or return type | 7 everywhere | - | - | full rule of 1.4: not closed, refused*. Fallback rule: closed; these values are what would justify the fallback, and they stay as compiled tests |
| e10 | `V<decltype(hit(T())), typename T::nope>`, dep `acme::hit(const K<int>&)` | 7 -> 50, all | refused* | refused* | refused* (inventory) |

The implementer's and reviews' programs, by test name:

| test (file `associated_namespace_refused.rs` unless said) | image | main | U3 expected |
|---|---|---|---|
| `a_function_declared_after_the_lookup_is_refused_however_the_check_is_used`, 13 programs | wrong (g++ 9; `plain`, `destructor` all) | refused | refused: after image not settled or inventory differs |
| `a_function_declared_after_the_lookup_is_refused_however_it_is_declared`, 10 programs | wrong | refused | refused: template, inline sets, shadows, linkage blocks, friends are all in the inventory |
| `a_function_behind_a_failed_operand_is_refused`, 16 programs | wrong (g++ 50) | refused | refused: not closed |
| `an_operator_of_the_destination_beside_a_built_in_one_is_refused`, 34 | wrong | refused | refused: inventory of the operator names, or names unknown |
| `a_built_in_operator_beside_an_empty_destination_is_refused` | right | refused | verified or refused (T-line decides); never wrong |
| `a_lookup_with_routes_that_are_not_known_is_refused`: `function` / `empty` | wrong / right | refused | refused / refused (not settled: routes not complete) |
| `a_right_image_with_a_selected_or_an_unrelated_function_is_refused`: `selected` | right | refused | **verified** |
| same: `hidden_friend`, `other_function` | right | refused | refused (not closed) |
| same: `late_hidden_friend` | right | refused | refused (every friend counts) until U4 |
| `a_destination_without_a_function_is_verified`: the six `miss(T()) + hit(T())` programs | right | refused | **refused** (not closed). The withdrawn rule verified them; that was the unsound part |
| same: `late_nothing`, `late_nested`, `late_directive` | right | refused | **verified** |
| WP-690 `a_lookup_that_selected_something` | wrong (50, all) | refused | refused (inventory) |
| `zz_other_namespace.rs`: five wrong, `twin` | wrong (g++ 50) / right | refused | refused / refused (not closed) |
| same: `base` / `base_twin` | wrong (g++ 9) / right | refused | refused / refused (bases complete fails) |
| probe `selected/empty` | right 7 -> 7 | refused | **verified** |
| probe `selected/not-viable` (`int toJSON(void*)` added) | right 7 -> 7 | refused | refused: the stated price |
| probe `selected/tried` | wrong 7 -> 50, all | refused | refused (inventory) |
| probe `own/` (the readers' shape) | right | refused | **verified** if the bit covers (a) and (c) |
| probe `moved/type-in-destination`, `moved/type-stays` | wrong (g++) | refused | refused (not closed) |
| F16 | wrong (g++ 50 -> 7) | verified | verified: unchanged, its own package |

Hard bar: every "wrong" line reads refused at every unit's head. One
verified wrong line stops the unit.

## 5. Cost, first measurements, kill criteria

Bytes: form 0+ adds 16 bytes per (row with a set, name). Form 1 removes the
namespace keys and adds the same. Time: one pass over namespace-scope
declarations per unit that has such a row; one key per distinct declaration
of a looked-up name; the worst names are operators over `{std, root}` with
thousands of declarations, computed once per unit and cached.

Measure before writing the forms (counters only, on the lib-support slice,
with no opening, an empty opening, a types-only and a functions opening):

- T0: the grep of 1.1; a friend's semantic parent in a pattern and after
  instantiation.
- T1: D1 and D2 on main. If main already refuses D1, U1 loses its own value
  and merges into U3.
- T2: failed and rejected keys per kind that have a row with a set; of those,
  rows whose namespace keys differ between the images (the fault population).
- T3: for the fault population: inventory equal or not, and the names where
  not.
- T4: `subst_after_failure` non-empty per kind (a lower bound on open
  attempts; no bit needed).
- T5: digest bytes and digest time per unit (median, 95th, worst) with the
  inventory, against main.

Kill or stop:

- K1: any wrong line of section 3 verified.
- K2 (U1): a verdict on the slice without an opening changes and the change
  is not a named, compiled change of a candidate set. Expected changes: none
  (no function stays behind there).
- K3 (U1): slice digest time above +5 %, or any unit above +25 %, or bytes
  above +3 %: rework the cache before landing.
- K4 (U3): with an empty opening the six readers are not all released. Report
  which of closed / settled / bases / names fails. If `settled` fails on real
  code (a `toJSON` overload declared later in a reader), the choice between
  refusing the reader and accepting s2 as a known wrong of an already
  two-meaning image is decided with the count.
- K5 (Kiln): the bit costs more than 1 % of front-end time on the slice: use
  the failed-step fallback of 1.4.

Lines that confirm or kill each option of the brief:

- (A) today's row plus a guard computed in Slip: killed by e6b (nothing
  dependent is named behind the failure and the value changes) and by the
  operand layout. No table line revives it.
- (B) inventory: confirmed by T3 (equal on the six readers with an empty
  opening) with K2 and K3 holding; killed by K3 that caching cannot cure.
- (C) the bit: confirmed by `own/` verified with e6, e6b refused; killed by
  K5 with the fallback also failing.
- (D) known wrong with a count: applies to F16 only (an open attempt whose own keys are equal; unchanged by this design, its own package).

## 6. Units of work

**U1, Slip: the inventory, form 0+.** The table and cache of 1.2, the form
byte, the hash after each associated set, a new scheme number (main is 5;
6 to 9 were taken beside the withdrawn branch, so the next free one at
landing), a test that a store of the older scheme ends closed. Tests: D1,
D2, e10, `selected/tried`, `a_lookup_that_selected_something`, each way of
declaring from `..._however_it_is_declared`, the nested and using-directive
twins (inventory equal). Mutants that must die: drop one name of an operator
row; per-namespace instead of united; state at the lookup instead of the end
of the unit; skip inline sets; skip shadows; skip linkage blocks; skip
friends; count class members; hash unsorted. Reviewer attacks: a declaration
kind missing from the pass; a name the row has and the table spells
differently (operators, literal suffixes, rewritten comparisons); modules or
PCH-loaded declarations missing from "end of unit"; K2 and K3 figures.
Depends on nothing.

**U2, Kiln: `SUBST_TAIL_INERT`.** As 1.4, all nine kinds, `Deduction`
included. Kiln's own tests: `own/` shape set; e6, e6b, every program of
`a_function_behind_a_failed_operand_is_refused` clear; e8, e9, e11, e12 set;
a child failure; a pack in the remainder clear; a macro clear. Reviewer
attacks: any way to place a substitutable construct behind the failure with
the bit set (lambdas, requires-expressions, default member initializers,
fold expressions, constructions and conversions without a name, a later
deduction step). A pin move is its own package in U3's `depends_on`.

**U3, Slip: form 1 for eligible attempts.** 1.3 and 1.5. Tests: all of
section 3 with the expected column; each right line marked verified has a
wrong twin one edit away that is refused. Mutants: ignore the bit; ignore
`settled`; ignore `bases complete`; drop the form byte; write a route scope
by own key (the readers stay refused) and with no view at all; read a
selecting row's routes as complete. Reviewer attacks: an attempt whose two
images take different forms yet read equal; a route scope whose view hides a
real change (a found declaration seen through a using-directive of a
namespace that splits); R4 on a Deduction parent whose child is form 1 and
whose own remainder is open; `Rejected` keys. Depends on U1, U2 and the pin.

**U4, Slip, only by count: friend exactness and the open-attempt count.**
Count a hidden friend only when its class is in `A.classes()` (the
standard's rule; `late_hidden_friend` and `hidden_friend`-like rows become
releasable). The count of open attempts. Known-wrong tests for the limits of
section 2 with their compiled values. Reviewer attacks: a friend made visible
by a later namespace-scope declaration; a friend of a specialization
instantiated in one image only.

## 8. Ruled out

- **Any view or equating of namespaces without a replacement fact.** The view
  of the bringer equals dropping the namespace. Dead forms 1 to 3.
- **Conditions on unmapped functions alone**, per name or over all names, per
  row or per unit: blind to a moved function beside an unmoved type.
- **Closedness from name ranges or from `subst_not_reached` in Slip.**
  Refuted by e6b and by the operands of the failing call; it would be Slip
  re-deriving what substitution can still do, which is the front end's fact.
- **A name-specific closure for names behind the failure.** It grows through
  candidates' signatures, conversions and class bodies to the whole unit.
- **A front-end record of what a GCC-like compiler would look up.** No small
  faithful one exists, Kiln models clang, and the same closure problem moves
  inside Kiln.
- **Handing it to the front end's rename session.** The key is Slip's own;
  the new head for "the root's name is already a namespace" does not touch it.
- **Viability-aware inventories in Slip** (releasing `int toJSON(void*)`).
  Whether trying a candidate is harmless depends on conversions from the
  argument and on the parameter's class; that is overload resolution.
- **Reading routes of a selecting row as its candidates.** They are the
  winner's only.
- **`settled` for selecting rows.** Routes cannot say what was seen; refusing
  every overloaded name would keep `selected/empty` refused.

## Appendix: sources of the new programs

Compile with `-std=c++17` or `-std=c++23`; the exit code is the value. Each
`e*` file is the after image (class in `acme`); the before image has the class
in `legacy` and gives 7.

`pre.h`:

```cpp
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
template <class...> struct V { using type = void; };
namespace acme { int hit(const K<int> &); struct E { int v; }; }
#define VALUE constexpr int value = __builtin_constant_p(flag(Tag{})) ? 50 : x; int main() { return value; }
```

`d1_legacy.cpp` (before image; the after image has `E` in `acme`):

```cpp
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
template <class...> struct V { using type = void; };
namespace legacy { int hit(const K<int> &); }   // read-only old-root dependency, never migrates
namespace legacy { struct E { int v; }; }          // owned, moves
int hit(...);
template <class T, class A = void> struct X { static constexpr int v = 7; };
template <class T> struct X<T, typename V<decltype(hit(T())), typename T::nope>::type> { static constexpr int v = 9; };
constexpr int x = X<legacy::E>::v;
constexpr int value = __builtin_constant_p(flag(Tag{})) ? 50 : x;
int main() { return value; }
```

`d2_legacy.cpp` (before image; the after image has `E` in `acme`):

```cpp
struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
template <class...> struct V { using type = void; };
namespace legacy { int hit(const K<int> &); }
namespace legacy { struct E { int v; }; }
template <class T, class A = void> struct X { static constexpr int v = 7; };
template <class T> struct X<T, typename V<decltype(hit(T()))>::type> { static constexpr int v = 9; };
constexpr int x = X<legacy::E>::v;
constexpr int value = __builtin_constant_p(flag(Tag{})) ? 50 : x;
int main() { return value; }
```

`e6.cpp`:

```cpp
#include "pre.h"
int hit(...);
template <class T> struct W { using type = decltype(hit(T())); };
template <class T, class A = void> struct X { static constexpr int v = 7; };
template <class T> struct X<T, typename V<decltype(miss(T()) + sizeof(typename W<T>::type))>::type> { static constexpr int v = 9; };
constexpr int x = X<acme::E>::v;
VALUE
```

`e6b.cpp`:

```cpp
#include "pre.h"
int hit(...);
template <class T> struct W { using type = decltype(hit(T())); };
template <class T, class A = void> struct X { static constexpr int v = 7; };
template <class T> struct X<T, typename V<decltype(miss(T()) + sizeof(W<T>))>::type> { static constexpr int v = 9; };
constexpr int x = X<acme::E>::v;
VALUE
```

`e8.cpp`:

```cpp
#include "pre.h"
template <class T, class A = void> struct X { static constexpr int v = 7; };
template <class T> struct X<T, typename V<decltype(hit(miss(T())))>::type> { static constexpr int v = 9; };
constexpr int x = X<acme::E>::v;
VALUE
```

`e11.cpp`:

```cpp
#include "pre.h"
template <class T, class A = void> struct X { static constexpr int v = 7; };
template <class T> struct X<T, typename V<decltype(hit(miss(T()), T()))>::type> { static constexpr int v = 9; };
constexpr int x = X<acme::E>::v;
VALUE
```

`e12.cpp`:

```cpp
#include "pre.h"
int hit(...);
template <class R, class = void> struct Yb { };
template <class R> struct Yb<R, typename V<decltype(hit(R()))>::type> { };
template <class R> struct W2 : Yb<R> { using type = void; };
template <class T, class A = void> struct X { static constexpr int v = 7; };
template <class T> struct X<T, typename W2<decltype(miss(T()))>::type> { static constexpr int v = 9; };
constexpr int x = X<acme::E>::v;
VALUE
```

`s2_legacy.cpp` (before image; the after image has `E` and `miss` in `acme`):

```cpp
extern "C" [[gnu::weak]] int probe();
template <class T> struct K { friend int probe() { return 1; } };
template <class...> struct V { using type = void; };
namespace acme { int hit(const K<int> &); }
namespace legacy { struct E { int v; }; }
int hit(...);
template <class R, class = void> struct Yb { };
template <class R> struct Yb<R, typename V<decltype(hit(R()))>::type> { };
template <class R> struct W2 : Yb<R> { using type = void; };
template <class T, class A = void> struct X { static constexpr int v = 7; };
template <class T> struct X<T, typename W2<decltype(miss(T()))>::type> { static constexpr int v = 9; };
template <class T> constexpr int f(T) { return X<T>::v; }
int run() { return f(legacy::E{}); }
namespace legacy { E miss(E); }
int main() { int (*volatile p)() = probe; return p ? 50 : run(); }
```
