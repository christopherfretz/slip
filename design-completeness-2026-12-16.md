# Completeness: the cliff, its seeds, and the fewest moves to the 90s

2026-12-16. Design for the completeness problem of the root-namespace
migration (`llvm::` to `mason::`). It follows
`fable-completeness-2026-12-12.md` and `c6-tie-rule-review-2026-12-13.md`
and replaces their ranking. Measure: moved % of owned = movers / (movers +
stayers), with `wrong` 0.

Inputs: Slip main `02c8c521a` on Kiln `bc441d23d`; the two main stores
(lib/Support slice `llvm-mason-2149-…`, 1490/2837 = 52.5%; SupportTests
`llvm-mason-21913-…`, 1668/3889 = 42.9%); the control store on the Kiln
candidate `8b3b70bf0` (`llvm-mason-336711-…`, 714/2837); Slip source at
main; Kiln source at the pin and at Kiln main `c5fdfc12b`.

## 0. The answer in one page

1. **The stayers are not many small problems. They are one cliff.** About
   30% of the owned entities form a single connected core (kind-35
   ordinary-lookup ties plus identity ties). Pin any one member of it and
   35-40% of everything owned stays. Measured: slice core 928 entities, one
   pin holds 1137; SupportTests core 1132, one pin holds 1369.
2. **Each target has very few seeds inside that core today.**
   - Slice: 9 pins of 175, from two causes: `llvm::yaml::IO`
     (`declarator_placement_unknown`, `YAMLTraits.cpp`) and the 8 operators
     of `LLVM_ENABLE_BITMASK_ENUMS_IN_NAMESPACE` (`macro_body`,
     `BitmaskEnum.h:83-92`). Each cause alone holds 1138 entities. Removing
     the YAML one alone frees 0 in the fold, the BitmaskEnum one alone 0,
     both together 1139 (52.5% to 92.7%, with the other 166 pins and every
     tie left in place).
   - SupportTests: one seed before any pin, `llvm::Value` staying by S2
     (16 used members that no unit of the run defines), which holds 1393 of
     the 1397 first-round stayers; and one second-generation pin on
     `llvm::ErrorInfoBase` that holds the same set on its own.
3. **That is why progress is 1-3 points a day.** Every unit was valued
   either by ancestry ("up to 718") or by its own leave-one-out run. In a
   component with two or more seeds, ancestry credits each seed with the
   whole component and leave-one-out credits each with nothing. The unit
   that removes the YAML seed measured +52 (its 51 local pins). The unit
   that removes the BitmaskEnum seed was valued at 9 and parked. Their
   joint value is about 1139 entities, 40 points.
4. **The prioritisation should change in three ways.**
   - Units that remove core seeds are landed and measured *together*
     (unit 1). This is the cheapest 40 points available and needs no new
     design.
   - The cliff itself is removed (unit 2), because on any real codebase a
     30% core will always contain a seed. Without the kind-35 same-side
     rule the largest footprint of any single pin of today's runs is 20
     entities (slice) and 42 (SupportTests).
   - Gains are projected only by joint counterfactual folds (unit 0). No
     more ancestry numbers.
5. **The collapse on the newer Kiln (1490 to 714 movers) is the same
   cliff.** In that store the same 9 seeds hold 1200 stayers after round
   1; those stayers need wraps in hundreds of root openings; Kiln refuses
   241 cuts; whole-root refusal turns them into 757 pins in round 2. With
   round-1 pins only and no kind-35 rule that store folds to 90 stayers
   (96.8%). Removing the seeds or the cliff removes most of the demand for
   cuts.
6. **The 90s are reachable with this architecture on both targets.** The
   fold-level bounds are 92-94% (slice) and 79-93% (SupportTests) after
   units 1-2, and about 96-97% after units 3-5 and the work already in
   flight. Section 5 gives the ceiling of each bucket and what the bounds
   do not cover.

Six units, in order of measured gain per effort:

| # | Unit | Kind | Slice | SupportTests |
|---|---|---|---|---|
| 0 | Fold replay and the cliff number in the product | harness, small | protects the others | same |
| 1 | Core seeds, landed and measured together | existing work + one rule | 52.5 to about 92.7 (fold) | 42.9 to 78.9, up to 92.4 (fold) |
| 2 | Selected-route ties (the cliff) | planner, structural | 92.2 alone; worst pin 1137 to 20 | 79.2 alone; worst pin 1369 to 42 |
| 3 | Boundary respelling must not pin the target | requalify + Kiln variants | up to 2.2 points | up to 13.5 points |
| 4 | Qualified repair of dependent named calls | planner + 1 new Kiln query | up to 15.9 points if a seed remains | 1.5 points |
| 5 | Segment-level refusal instead of whole-root refusal | wraps, structural | 0.3 now; hundreds of pins on the newer Kiln | 1.1 now |

Not re-proposed here (in flight): -238, -172, -228, -217.

## 1. Method

Fact blobs of every shard were decoded (kinds 1, 4, 7, 34, 35) and the
fold's stay-set fixed point (`slip_reduce::fold::fold`, pass 4) was
re-implemented outside the product, taking the run's own seeds (S1, S1g,
S2, S3, S8 rows of round 1) and pins (`pins-explain.N` plus the final
`S6 pin` rows).

Validation: with all pins the replay gives 1347 stayers on the slice and
2221 on SupportTests, equal to the stores, with identical stay sets apart
from 38 post-fixpoint rows that are not counted units. With no pins it
gives 3 and 1397, equal to round 1 of each run. On the newer-Kiln control
store the replay gives 2158 against 2123 (35 off; read its numbers as
approximate).

Every number below is a rerun of that fixed point with some pins, seeds or
tie classes removed. Limits, stated once:

- A counterfactual holds the other pins fixed. A real run re-plans: pins
  caused by the old stay set disappear and new refusals can appear at the
  new boundary. Numbers are fold-level bounds, not judged results.
- Tie classes were removed whole. Unit 2 keeps some kind-35 rows (selected
  routes, refused certificates); its real result is below the "no kind 35"
  line by what those rows hold.
- The store does not record which Kiln error is behind
  `spell_rejected:admit_image_lookup_failed`, nor which kind-35 sites are
  witnessed. Where a split needs that, the text says so instead of
  guessing.

## 2. Census by root cause

### 2.1 What the first-pin-class view says, and why it misleads

`stayer_census.by_rule` of the runs:

| Rule | Slice | SupportTests |
|---|---|---|
| S6:ordinary_lookup | 561 | 631 |
| S4:adl:h_reach | 272 | 381 |
| S6:pin | 173 | 550 |
| S7 (both directions) | 151 | 337 |
| PhysicalFriend | 117 | 216 |
| S4 other (h_op, h_imp, h_ent, h_named, h_dep, h_ro) | 70 | 101 |
| S1g, S2 | 3 | 5 |

This says how each stayer was reached, not why. The same 1140 slice
entities appear under five rules.

### 2.2 Primary and propagated

| | Slice (2837) | SupportTests (3889) |
|---|---|---|
| Stayers | 1347 | 2221 |
| Seeds before pins (S1g, S2) | 3 | 5 |
| Pins counted as units | 173 | 550 |
| Propagated | 1171 | 1666 |
| Propagated inside the one giant closure | 1131 | 1392 |
| Propagated elsewhere | 40 | 274 |
| Stayers per pin outside the giant | 1.25 | 1.5 |

So 84% of the slice stayers and 63% of the SupportTests stayers are one
propagated set. Outside it a pin costs itself and a quarter to a half of a
neighbour.

### 2.3 The giant closure and its seeds

The kind-35 graph alone has one large component: 633 counted entities on
the slice (22 components, the next has 22) and 711 on SupportTests. With
the identity ties (kind 4 primaries, kind 34 friends) the component is 928
and 1132. With the directed S4 holds a single pinned member holds 1137
(40.1% of owned) and 1369 (35.2%).

Slice, the pins inside the closure (all taken in round 1):

| Pin | Class | Site | Holds alone |
|---|---|---|---|
| `llvm::yaml::IO` | declarator_placement_unknown | `YAMLTraits.cpp` (out-of-namespace definitions) | 1138 |
| `llvm::BitmaskEnumDetail::operator~`, `|`, `&`, `^`, `|=`, `&=`, `^=`, `any` | macro_body | `BitmaskEnum.h:83-92`, invoked at `:189` | 1138 each |

| Counterfactual, all ties kept, other pins kept | Stayers | Moved |
|---|---|---|
| actual | 1347 | 52.5% |
| remove the `yaml::IO` pin only | 1348 | 52.5% |
| remove the 8 BitmaskEnum pins only | 1347 | 52.5% |
| remove all 9 | 208 | 92.7% |
| round-1 pins only (42) | 1182 | 58.3% |
| round-1 pins without the 9 (33) | 43 | 98.5% |

SupportTests:

| Counterfactual, all ties kept | Stayers | Moved |
|---|---|---|
| actual (553 pins) | 2221 | 42.9% |
| no pins at all (round 1 of the run) | 1397 | 64.1% |
| no pins, S2 seeds removed | 0 | 100% |
| all pins, S2 `Value`/`User` seeds removed | 2209 | 43.2% |
| the same, and the `ErrorInfoBase` pin removed | 820 | 78.9% |
| S2 seeds removed, primary-class pins only (249) | 296 | 92.4% |

`llvm::Value` stays by `S2:member[used=16]`: its members
(`Value::Value(Type *, unsigned)`, `DoPHITranslation`, …) are used and
are defined in `lib/IR`, which this run does not compile. The 50 owned
entities of `include/llvm/IR` all stay. `ErrorInfoBase` is pinned by
`spell_rejected:admit_image_lookup_failed` at `Error.h:204` and `:276`,
where `llvm::Error` already stays (it is in the `Value` closure) and the
unqualified `ErrorInfoBase` could not be respelled. It is a consequence of
the first seed and then a seed of its own.

With `Value` gone from round 1, SupportTests would meet the slice's two
seeds next (it compiles the same `YAMLTraits.cpp` and `BitmaskEnum.h`), so
it needs all three removed.

### 2.4 Why "up to 718" became +52

The projection counted the stayers whose first `via` chain leads to the
YAML declarator pin (`yaml::IO`, 696; 718 with its neighbours). That is the
giant closure seen from one seed. The BitmaskEnum pins hold the same set
("up to 450" in the same triage is the same set seen from the other side).
The fold answers for the YAML unit: 0 from the giant, plus the local
footprint of the 51 YAML pins it removes (measured +52, pins 175 to 124).
Nothing was wrong with the unit. The valuation method cannot see redundant
seeding. The same error, reversed, valued the BitmaskEnum unit at 9.

Rule from here on: a projected gain is a fold rerun with the unit's pins
removed, and for seeds of one component a *joint* rerun (unit 0).

### 2.5 What each tie class holds

All pins kept, one tie class removed:

| Removed | Slice stayers | Moved | SupportTests stayers | Moved |
|---|---|---|---|---|
| nothing | 1347 | 52.5% | 2221 | 42.9% |
| kind 35 (ordinary lookup) | 220 | 92.2% | 810 | 79.2% |
| kind 35 at operator sites only | 672 | 76.3% | 866 | 77.7% |
| kind 7 `h_reach` only | 1177 | 58.5% | 1958 | 49.7% |
| all kind 7 | 1133 | 60.1% | 1873 | 51.8% |
| kind 4 + 34 (identity, friends) | 990 | 65.1% | 1597 | 58.9% |
| kind 34 only | 1237 | 56.4% | 2013 | 48.2% |
| kind 35 + `h_reach` | 200 | 93.0% | 731 | 81.2% |
| every tie (pins and seeds only) | 176 | 93.8% | 555 | 85.7% |

Kind 35 is the amplifier: 1127 entities on the slice and 1411 on
SupportTests. Once it is gone the other classes together hold 44 and 255.

On the slice, 425 of the entities between "operator sites only" and "all
kind 35" hang on two single-candidate named sites: `Mask<E>()` inside the
pinned `operator~` (`BitmaskEnum.h:147`) and `NextPowerOf2(…)` inside
`Mask` (`:124`) and inside `SmallDenseMap` (`DenseMap.h:968`). The chain
is: pinned operator, `Mask`, `NextPowerOf2`, `SmallDenseMap`, and from
there the reach and identity ties. Unit 4 is about this shape.

### 2.6 Pins: primary and second-generation

Pins by the round that took them: slice 42 / 119 / 14; SupportTests 365 /
119 / 20 / 5 / 2 / 41 / 1. The slice's round 1 has a stay set of 3 and
shows what refuses with almost nothing staying: 134 sites in
`YAMLTraits.cpp`, the BitmaskEnum and YAML macro bodies, three `using
namespace llvm;` directives. Round 2 has 1182 stayers and brings classes
that only exist at a boundary. SupportTests has its boundary in round 1
because `Value` already holds 1397.

| Class | Slice pins | SupportTests pins | Generation |
|---|---|---|---|
| spell_rejected:admit_image_lookup_failed | 38 | 246 | boundary: 0 sites in slice round 1, 79 in round 2 |
| declarator_placement_unknown (alone or mixed) | 61 | 105 | mostly primary; `CommandLine.cpp`, `Program.cpp`, `Signals.inc` appear only at a boundary |
| stay_not_honoured | 12 | 50 | boundary (a stayer inside a root that moves) |
| macro_body | 20 | 33 | primary |
| directive_visibility_unknown | 18 | 24 | primary |
| spell_rejected:anchor_unnamed | 12 | 28 | primary |
| rebuilt (generated `AArch64TargetParserDef.inc`) | 0 | 29 | primary, not a source edit |
| unnamed_view, found_split, contested, stringized, other | 14 | 38 | mixed |

`admit_image_lookup_failed` is the largest class of SupportTests and it
pins the *target*: 835 of its 846 round-1 sites are plain unqualified names
written in text that stays, naming an entity that moves (`hash_code` in
`APInt.h`, `ErrorInfoBase` in `Error.h`, `SMLoc` in `SourceMgr.h`,
`endianness` in `Endian.h`, `OptionValue<DataType>` in `CommandLine.h`).
The targets are hub types. That is how a boundary refusal becomes a core
seed.

With the boundary classes removed and kind 35 removed (primary pins only):
slice 158 stayers (94.4%), SupportTests 284 (92.7%). By class, footprint
and what removing the class frees, under that setting:

| Primary class | Slice pins / freed | SupportTests pins / freed | Main files |
|---|---|---|---|
| declarator_placement_unknown | 61 / 82 | 105 / 104 | `YAMLTraits.cpp`, `CommandLine.cpp`, `MicrosoftDemangleNodes.cpp`, `AArch64TargetParser.cpp`, `Host.cpp` |
| macro_body | 20 / 26 | 33 / 40 | `YAMLTraits.h` macros, `YAMLIOTest.cpp`, `BitmaskEnum.h` |
| directive_visibility_unknown | 18 / 24 | 24 / 35 | `ADL.h`, `Process.inc`, `Program.inc`, `MicrosoftDemangleNodes.cpp:18` |
| anchor_unnamed | 12 / 15 | 28 / 31 | `FormatProviders.h`, `bit.h`, `Casting.h` |
| rebuilt | 0 | 29 / 29 | `AArch64TargetParserDef.inc` |
| the rest | 8 / 8 | 30 / 35 | `APFloat.cpp`, others |

### 2.7 The newer-Kiln control store

| Counterfactual | Stayers | Moved |
|---|---|---|
| replayed actual (1012 pins; store 2123 stayers) | 2158 | 23.9% |
| round-1 pins only (57), all ties | 1200 | 57.7% |
| round-1 pins only, no kind 35 | 90 | 96.8% |
| all pins, no kind 35 | 1057 | 62.7% |
| round-1 pins without the 9 seeds (48), all ties | 61 | 97.8% |
| pins that alone hold 300 or more | 10 (the same 9, and one round-2 pin) | |

Pins by round: 57 / 757 / 128 / 44 / 26. 835 of the 955 later pins carry
`stay_not_honoured`. The round-2 flood is what 1200 stayers cost when every
one of them needs a wrap and 241 cuts are refused. It is a consequence of
the cliff more than of the Kiln change.

## 3. The coupling mechanisms

| Mechanism | Where | What it does | Required by C++? |
|---|---|---|---|
| Kind 35, ordinary-lookup candidate set | emitted by `collect_ordinary_definition` (`slip_refactor/src/relocate/holds.rs`); ingested in `fold.rs` (`FACT_KIND_ORDINARY_LOOKUP`, `ordinary_edges`, both directions) | every non-member candidate that unqualified lookup finds at a dependent call's definition is tied to the holder, same side, both ways | **No.** C++ requires that each instantiation still selects the same function and that the template still parses. The rule keeps the whole candidate set equal, which the strict digest needed and the outcome tier does not |
| Kind 4, primary and its specialisations (S7) | `fold.rs` `primary_to_dependents`, `dependent_to_primaries` | a specialisation and its primary share a side | **Yes.** A specialisation is declared in the namespace of its primary |
| Kind 34, friend defined in a class | same edges | the friend's text is inside the class | **Yes** |
| Kind 7 `h_reach` (forward only) | `fold.rs` `route_is_alive`, `route_repair`, `choose_row_repair` | a function found by ADL follows the types that bring it | **Yes** for operators. For named calls only until the call is qualified |
| Kind 7 other rows (directive, named, entity) | same | a found entity stays reachable by the written route | Yes as written; a respelling can replace some |
| S2 (used, declared only) | pass-4 seeds | an entity whose used member is defined outside the run stays | **Yes**, given the run. The seed on SupportTests is a gap of the run, not of the tool |
| H-F and block refusals (`stay_not_honoured`, `macro_body`, `include_split` on a root) | `fold.rs` rule H-F (about lines 3128-3200); `wrap.rs` `plan_root_wraps` ("or refuses the root once") | one stayer that cannot be wrapped pins every mover of the root opening | **No.** C++ needs the stayer in the old namespace. Any two certified cut points around it do that. The root is Slip's unit of refusal |
| Respelling refusal pins the target | `requalify/spell.rs` `admit_moved`; `claims.rs` | a staying reference that cannot be respelled pins the entity it names | The pin is sound. That the admission fails for a plain type name is the defect |
| Pins are permanent across rounds | harness loop | a pin taken against a large stay set stays when the set would shrink | No; harmless once the stay set is small from round 1 |

Why one unplaceable member pins a whole group, in the two places it
happens:

- **Through the core.** The member is in the 30% core, or its pin lands
  on one (a hub type pinned by a respelling refusal). Kind 35 carries it to
  every template that could have called anything in the same overload
  family, and from each template to every other family it names. Operator
  families (`==` 91 sites, `!=` 60, `+` 39, `<<` 24) and the range helpers
  (`adl_begin` 54 sites, `adl_end` 50, `make_range` 15) are the hubs.
- **Through the root opening.** The member must stay, its tight cut is not
  certified, and the whole `namespace llvm { … }` of that file is refused
  (`BitmaskEnum.h`: 12 pins from one site; `Value.h`: 27).

## 4. The units

Rules that hold for all of them: no second reader; no emulation of lookup,
overload resolution, ADL, templates, preprocessing or placement in Slip; a
missing answer is a Kiln request with a repro; every release is checked by
verify at the outcome tier (every type, callee, chosen specialisation and
value compared before and after).

### Unit 0. Fold replay and the cliff number, in the product

**What.** A read-only replay of pass 4 over a finished run's basis and
facts, with pins, seeds and tie classes selectable, and two numbers added
to every summary:

- `cliff`: the largest counted stay set that a single pinned owned entity
  produces (today 1137 and 1369);
- `core_seeds`: the pins and seeds whose own closure is above a threshold
  (today 9 and 2), by class and site.

**Where.** `slip_reduce::fold::fold` already takes the pins part and the
facts; add an entry that runs pass 4 only and returns the stay set
(`crates/slip_reduce/src/fold.rs`), a subcommand next to the census in
`crates/slip_cli/src/migrate_run.rs` (`stayer_census_json`), and the two
fields in the summary. `xtask` prints them in the curve line.

**Kiln.** Nothing.

**Gain.** None by itself. It replaces ancestry projections, which cost
this project a week of mis-ranked units, and it makes a cliff visible the
hour it forms.

**Wrong.** Read-only.

**Tests.** A fixture with two independent pins in one kind-35 component:
removing either leaves the component staying, removing both frees it; the
replay must report closure N for each and N for both. Replay equals the
run's own stay set on every corpus fixture.

### Unit 1. Core seeds, landed and measured together

**What.** Three removals that are worth nothing apart and about 40 points
together.

- (a) The BitmaskEnum seed: the using-declarations written in the body of
  `LLVM_ENABLE_BITMASK_ENUMS_IN_NAMESPACE`. This is the existing parked
  package -198. It moves to the top of the queue and is qualified on a
  branch that also holds -238, against a control that holds neither.
  Qualifying it alone will again show about 9.
- (b) The YAML seed: -238, in flight. Nothing to add except the joint run.
- (c) The closure rule for SupportTests. An owned entity whose used
  members are defined by no unit of the run is a gap of the run. Slip
  already lists such entities (`t2_entities` in the round ledger). Make it
  a first-class report line, `closure_gap <entity> used=<n>`, and fix the
  target: the registry entry for SupportTests marks the layers it does not
  build (`include/llvm/IR` at least; 50 owned entities, all stayers today)
  as read-only, or adds the units that define them. Read-only headers stay
  by rule, so this is an honest change of the denominator (3889 to about
  3839) and removes the seed.

**Where.** (a) and (b) in their packages. (c): `bench/targets.toml` and the
ownership policy of the target; the report line where `t2_entities` is
written (`crates/slip_cli/src/migrate_run.rs`); `xtask/src/corpus/migrate.rs`
prints the count beside moved %.

**Kiln.** (a) consumes the in-place session's macro-root check
(`kiln_driver/src/requal/in_place.rs`, `verify_macro_opening_contents`,
present at the pin) and the shared-token agreement Kiln already enforces
(`NsViewError::SharedMacroToken`). (c) nothing.

**Gain.** Slice: fold 1347 to 208 stayers with the other pins fixed
(92.7%); with round-1 pins only, 43 (98.5%). Expect 88-93% judged: new
boundary pins will appear around the 40-200 remaining stayers, and each
has roughly a one-in-three chance of landing in the core while the cliff
exists. That risk is why unit 2 follows immediately. SupportTests: 78.9%
with every other pin kept, up to 92.4% if the boundary pins of the old
world do not come back; expect 75-88%. On the newer Kiln: the round-2
stay set drops from about 1200 to 61 at fold level, which removes most of
the wraps that produce the 757 round-2 pins. Run the joint branch on that
candidate too; it is the cheapest test of whether the pin move still
collapses.

**Wrong.** (a) and (b) change nothing in what verify compares. (c) makes
entities stay; staying is the safe side.

**Repro (a).**

```cpp
// b.h, owned
namespace llvm { namespace D { template <class E> E operator~(E); } }
#define ENABLE() using ::llvm::D::operator~
namespace llvm { enum class F { A }; ENABLE(); inline F g(F x) { return ~x; } }
```

Today `llvm::D::operator~` is pinned `macro_body`. Expected: the `llvm`
token of the replacement list is rewritten once, every expansion in the
run agreeing; everything moves.

**Repro (c).**

```cpp
// v.h, owned
namespace llvm { struct Value { Value(int); int f(); };
                 inline int use(Value &v) { return v.f(); } }
// t.cpp, the only unit; nothing defines Value::Value or Value::f
#include "v.h"
int g(llvm::Value &v) { return llvm::use(v); }
```

Expected: `closure_gap llvm::Value used=1` in the report; with `v.h`
read-only the S2 seed is gone and `Value` counts as a dependency.

**Permanent tests.** The repro fixtures; the two-seed fixture of unit 0
with real pin classes (a declarator pin and a macro-body pin in one
component), asserting the joint result.

### Unit 2. Selected-route ties: remove the cliff

**What.** Kind 35 stops being a same-side rule over the definition-time
candidate set. A dependent site becomes an obligation that the planner
discharges by the first rung that applies:

1. **Nothing splits.** Holder and every candidate are on one side under
   the round's stay set. No work.
2. **Kiln certifies the site as written.** For each split site and each
   observer, `dependent_site_admissible(session, site, observer)` under
   the round's real session. `Ok(DependentLost)` releases the site: the
   lost definition candidates are listed, the selected functions of every
   recorded row are still found by an admissible route, the template-id
   still parses, nothing is gained. Its `adl_scope` says whether the
   guarantee covers all instantiations (`AllInstantiations`, reach `None`
   or `Fixed`) or the recorded rows (`RecordedRows`).
3. **A typed refusal becomes the smallest tie or pin that answers it.**
   - `SelectedLost { selected }`: tie the holder to that one function
     (both directions), not to the family. Unit 4 replaces this tie by an
     edit where it can.
   - `Gained`, `GainedExisting`, `AdlGained`, `ShapeChanged`,
     `RewriteTargetChanged`, `TemplateIdBasis`: pin the holder. The
     refusal is about where the holder would stand.
   - `NoEvidence(_)`: keep all rows of the site, as today, counted by
     reason. A reason that holds more than a handful of entities is a Kiln
     request.
4. **The judge is the second channel.** A verify refusal at a released
   site (step 2r: selection rows differ) or a post-image parse failure
   inside a holder with a released site adds the site to a reinstated
   list, a basis part keyed (file, site). The list only grows, so the loop
   ends.

Sites with no recorded row in any observer (unwitnessed):

- reach `None` or `Fixed`, certificate `Ok` with `AllInstantiations`:
  released, no policy needed, the guarantee does not depend on rows;
- reach `Dependent`, operator site, certificate `Ok`: released under the
  closed-world premise and listed (`pattern_unwitnessed`), which is the
  decision already taken for operator sites;
- reach `Dependent`, named call: released when the certificate is `Ok` and
  the site keeps at least one definition candidate (the lost list is
  shorter than the site's rows); held when it would lose its whole
  definition set. This goes one step beyond the decision already taken
  (operators only, opt-in). It needs a yes or no; section 6 says what each
  answer costs.

The extraction-time keep classes of the current tie package (selected
ordinary routes, outside shadows, every template-id, every named site
without rows) are removed where the certificate now answers the same
question; the classes that remain are "coverage incomplete" and "verify
cannot compare this site" (the digest walk admits no set for it).

Loop rule, in the same unit: **floor, then lift**. The run first reaches
its accepted image under today's rule. The lift then folds with the new
rule from that state, with its own judge budget. The result is the
accepted image with the most movers. A release can therefore cost rounds,
never movers. A `verify_rejected` after a release refolds with the site
reinstated instead of ending the run (`xtask/src/corpus/migrate.rs`, the
`VerifyRejected` outcome).

**Where.**

- `crates/slip_refactor/src/relocate/holds.rs`,
  `collect_ordinary_definition`: emit one row per (holder, site,
  candidate) with the site's role and reach instead of bare pairs.
- `crates/slip_model/src/migrate.rs`: the row format (the tie package's
  branch already carries `OrdinaryLookupClass`; reduce it to the two
  remaining keep classes plus the reinstated list).
- `crates/slip_reduce/src/fold.rs`: the kind-35 ingest (`ordinary_edges`,
  `ordinary_seeds`) builds edges only from reinstated sites, `SelectedLost`
  ties and `NoEvidence` sites; holder pins join S6.
- `crates/slip_cli/src/worker.rs`, `map_shard_migrate_plan`: the
  certificate calls, in the workers that already hold the projection
  session; results travel as a new refusal reason next to the existing
  ones (`requalify/rejected.rs`).
- `crates/slip_digest/src/relax.rs` (`collect_relaxed`,
  `finalize_set_site`): step 2r accepts a changed definition set at a
  released site when the selection rows are equal, including candidates of
  discarded substitutions. Without this the release shows up as
  `verify_rejected` units, as it did for ten units after the last
  split-lookup change.
- `crates/slip_cli/src/migrate_run/judge.rs` and
  `xtask/src/corpus/migrate.rs`: the reinstated list and the floor-then-lift
  loop.

**Kiln.** Everything exists on Kiln main `c5fdfc12b` and none of it is on
the pin `bc441d23d`, except the reach record:

| Record or query | Pin | Kiln main |
|---|---|---|
| `AdlReach` on written references | yes (`kiln_ast/src/written_refs.rs`) | yes |
| selection coverage, WP-5165 (`selection_coverage`, `selection_coverage_index`) | no | yes (`kiln_ast/src/written_refs_selcov.rs`) |
| `template_id_parse_admissible`, WP-5243 | no | yes (`kiln_driver/src/requal/template_id.rs`) |
| `dependent_site_admissible`, WP-5250 | no | yes (`kiln_driver/src/requal/dependent_site.rs`) |

So unit 2 is built and measured on the integration branch now and lands
after the pin move. Unit 1 is what makes the pin move likely to hold.

**Gain.** Standalone on today's stores, fold level, every pin kept: slice
1347 to 220 stayers (92.2%), SupportTests 2221 to 810 (79.2%). With the
boundary pins of the old world gone: 158 (94.4%) and 284 (92.7%).
Subtract what the kept rows hold. The step-0 replay of the tie package on
an older basis (486 pins) put the selected-ordinary class at 85 entities
of 2837, the verify-cannot-compare class at 60 and coverage gaps at 5;
with a third of the pins expect less. Expect 88-92% on the slice and
78-88% on SupportTests from this unit alone, and after unit 1 a floor that
no longer depends on luck: the largest single-pin footprint among today's
pins falls from 1137 to 20 and from 1369 to 42, and the largest identity
component is 71 and 89.

For comparison, the tie package as built (witnessed sites only, every
unwitnessed site held) measured +118 planned movers in its own replay and
528 against 526 on the collapsed base. That stage cannot cut a component
whose spine is operator sets that the slice never instantiates.

**Wrong.** A release is made only with Kiln's certificate for the exact
session, per observer. At witnessed sites verify compares the selection
rows of both images. At unwitnessed sites no instantiation exists in the
closed world, so no type, callee, specialisation or value can differ; the
definition-time hazards (template-id parse, a gained candidate, a changed
shape, a lost sole binding) are the certificate's refusals and the
post-image parse of Kiln and of clang. Every unwitnessed release is
listed. Any disagreement reinstates the site.

**Repro.**

```cpp
namespace llvm {
struct A {}; struct B {}; struct P {};
bool operator==(A, A); bool operator==(B, B);
bool operator==(P, P);                                  // pinned by policy
template <class T> bool same(T x, T y) { return x == y; }
template <class T> bool both(T x, T y) { return x == y && y == x; }
inline bool use() { return same(A{}, A{}) && both(B{}, B{}); }
}
```

Today the pin on `operator==(P, P)` holds `same`, `both`, the other two
operators and `use`. Expected: only `operator==(P, P)` stays; verify finds
`same<A>` and `both<B>` selecting the same functions; the report lists the
lost definition candidate at both sites.

**Permanent tests.** One fixture per refusal variant reaching the planner
(the Kiln DONE cases are the source); the gained-twin fixtures already on
the tie package's branch; the C++17 `read<T>(…)` template-id fixture; the
`declval<T>()` no-argument fixture; an unwitnessed named site that would
lose its whole set (held) and one that keeps a candidate (released,
listed); a verify-refused release that reinstates and converges; the
floor-then-lift rule (a lift that fails returns the floor image); `cliff`
below a fixed bound on the corpus targets.

### Unit 3. A boundary respelling must not pin the target

**What is known.** `spell_rejected:admit_image_lookup_failed` is 38 pins on
the slice and 246 on SupportTests. The sites are ordinary unqualified type
names in text that stays, whose target moves; the refusal pins the target.
It comes from `admit_moved` in
`crates/slip_refactor/src/relocate/requalify/spell.rs`, which asks Kiln for
the image path under a counterfactual that re-homes every opening of the
child namespace at once, and maps any `NsViewError` to this one reason.
The concrete split session is tried afterwards (WP-450) and still refuses
"unresolved openings, unsupported macro shapes, dependent lookup and
disagreements".

**What is not known.** Which Kiln answer is behind the 846 sites. The
store keeps the reason, not the variant.

**What.**

1. Record the variant: the refusal carries Kiln's error
   (`NotPlainText`, `MacroNamespaceName`, `SharedMacroToken`, the split
   session's refusal, …) and the rung that produced it, into
   `pins-explain` and the census. This part is independent of everything
   else and lands first.
2. Ask once, under the round's real session. The nominal whole-child
   counterfactual is dropped where a planned session exists; the question
   becomes Kiln's `respell_admissible_projected` for the written spelling
   at the site with the session's actual split segments
   (`with_split_segments`, `retained_namespace_lookup`).
3. Every variant that still refuses a plain type name is a Kiln request
   with the reduced site. No Slip-side reading of the namespace structure.
4. In the fold the pin stays the fallback. After unit 2 it costs its
   local footprint.

**Where.** `requalify/spell.rs` (`admit_moved`, `admit_verdict`),
`requalify/claims.rs` (the retry at the `AdmitImageLookupFailed` arm),
`requalify/rejected.rs` (the reason carries a sub-code),
`crates/slip_cli/src/migrate_run.rs` (census).

**Kiln.** `respell_admissible_projected`, `with_split_segments`,
`retained_namespace_lookup`, `split_nominee_emptiness` are at the pin
(`kiln_driver/src/requal.rs`). Further requests follow from step 1.

**Gain.** Upper bound: the distance between "all pins, no kind 35" and
"primary pins, no kind 35": 62 entities on the slice (2.2 points), 526 on
SupportTests (13.5 points). How much of that units 1 and 2 already remove
by shrinking the boundary is the first thing to measure; this unit is
sized after that run and after step 1. If the class is below 1% of owned
after unit 2, stop at step 1.

**Wrong.** A respelling is written only with Kiln's admission for the
exact session; verify compares the named type at every use.

**Repro.** The corpus sites are `Error.h:204`
(`Error(std::unique_ptr<ErrorInfoBase> Payload)`) with `llvm::Error`
staying, and `APInt.h:544` (`friend hash_code hash_value(const APInt &)`).
The reduced form:

```cpp
namespace llvm { class ErrorInfoBase {};
                 struct Error { Error(ErrorInfoBase *); ErrorInfoBase *get() const; }; }
```

with `llvm::Error` pinned by policy. Expected: `ErrorInfoBase` moves and
both uses read `::mason::ErrorInfoBase`. Whether this reduced form refuses
today is not established; step 1 decides which shape is the fixture.

**Permanent tests.** One fixture per recorded variant; the census
sub-codes; the target is not pinned when the respelling is admitted.

### Unit 4. Qualified repair of dependent named calls

**What.** A new rung between 2 and 3 of unit 2, for named calls only. When
a site's selected function would be lost (or the site has reach `None` and
its definition set would be lost), write the callee qualified instead of
tying the two entities:

- reach `None` (no argument, or the name is not called: `Mask<E>()`,
  `declval<T>()`, `&f<T>`): the definition lookup is the only binding, so
  a qualified name that resolves to the same set is equivalent for every
  instantiation;
- reach `Fixed`: equivalent when Kiln certifies that the fixed associated
  set contributes no candidate;
- reach `Dependent`: equivalent for the recorded rows only. Qualifying
  switches ADL off for instantiations that do not exist yet. Off by
  default; a listed policy like the unwitnessed release.

Operators are never rewritten.

**Where.** The planner rung beside the certificate call in
`crates/slip_cli/src/worker.rs` (`map_shard_migrate_plan`); the spelling
ladder in `requalify/spell.rs` and the claim in `requalify/claims.rs`
(a dependent call site becomes a claimable written reference); the fold
drops the `SelectedLost` tie when the claim is certified.

**Kiln.** One new query, not on Kiln main today:
`dependent_site_respell_admissible(session, site, spelling, observer)`.
`dependent_site_admissible` certifies the as-written form only. The new
query answers, for a planned qualified spelling: the qualified lookup set
under the session; per recorded row, that the selected function is
unchanged; the scope of the guarantee (`AllInstantiations` or
`RecordedRows`); and the template-id parse basis. DONE cases: `Mask<E>()`
qualified is `AllInstantiations`; `NextPowerOf2(x)` with a type-dependent
`x` is `RecordedRows`; a site whose rows select two functions on different
sides refuses; a C++17 template-id whose qualified name finds no template
refuses.

**Gain.** Slice: the 425 entities of section 2.5 hang on two such sites
(15.0 points) for as long as a BitmaskEnum-like pin exists; the whole
named-site class is 15.9 points between the two kind-35 lines.
SupportTests: 1.5 points. After unit 1(a) the particular chain is gone, so
the measured gain on these two targets will be small. The unit is ranked
fourth because it is what keeps the next macro-body pin on a real
codebase from holding a container library.

**Wrong.** The rewrite is written only with the certificate. Verify
compares the callee of every instantiation. For `Dependent` reach the
changed pattern is listed.

**Repro.**

```cpp
namespace llvm {
unsigned long NextPowerOf2(unsigned long);
namespace D {
template <class E> unsigned long Mask() {
  return NextPowerOf2(static_cast<unsigned long>(E::Last)) - 1; }
template <class E> E operator~(E v) {                    // pinned
  return static_cast<E>(~static_cast<unsigned long>(v) & Mask<E>()); }
} }
```

Today the pin holds `Mask`, `NextPowerOf2` and every other template that
calls `NextPowerOf2`. Expected: the staying `operator~` reads
`::mason::D::Mask<E>()`; nothing else stays.

**Permanent tests.** The three reach cases; the policy off and on for
`Dependent`; a refused spelling falls back to the tie.

### Unit 5. Segment-level refusal instead of whole-root refusal

**What.** Today the map writes two halves around every stayer run of a
root opening or refuses the root once, and rule H-F then pins every mover
of the root's subtree. Change the unit of refusal from the root to the
segment between two certified cut points:

- when the paste at a run's `lo` (or `hi`) is refused, try the previous
  (next) member boundary, and so on outward; the members taken in become
  collateral stayers and are pinned with the reason `seam_widened`;
- when a run reaches the opening's own brace, that side needs no half;
- when a root would end with more collateral than movers, keep the root
  and wrap the mover runs instead (the same halves with the two names
  exchanged);
- only a root with no certified cut at all is refused whole, as today.

**Where.** `crates/slip_refactor/src/relocate/wrap.rs` (`plan_root_wraps`,
`certify_run`, `certify_member_run`, `leading_cut`, `trailing_guard`);
`crates/slip_reduce/src/fold.rs`, rule H-F (`subtree_movers`,
`BlockRefusalKind::StayNotHonoured`): a refused run pins its widened
segment, not `subtree_movers[r]`; `crates/slip_refactor/src/relocate/blocks.rs`
where `Reason::StayNotHonoured` and `Reason::MacroBody` are pushed for a
root. Spec: `spec/migrate.md` 4.4 and 9.2.

**Kiln.** `placement_certificate` (`kiln_driver/src/requal/landing.rs`) is
at the pin and is asked per candidate boundary. Optional request if the
number of calls shows in the plan time: one query returning the certified
member boundaries of an opening.

**Gain.** On today's stores the class is small: removing the pure
`stay_not_honoured` pins frees 8 entities on the slice and 41 on
SupportTests (0.3 and 1.1 points). On the newer-Kiln control store 835
pins carry the class; removing only the 416 pure ones moves the fold from
2158 to 1834 stayers with ties and from 1057 to 721 without kind 35. How
many of the 241 refused cuts have a certified neighbour is not in the
store; measure it with the certificate before building. If most refusals
are per-position (an inactive branch, one directive), widening removes
most of the class. If they cover whole headers, only Kiln can.

**Wrong.** Every cut that is written is certified by Kiln; collateral
members stay, which is the safe side; verify is unchanged.

**Repro.**

```cpp
namespace llvm {
int a();
#if COND
int s();          // must stay; no certified paste directly around it
#endif
int b();
int c();
}
```

Today `a`, `b` and `c` are pinned `stay_not_honoured`. Expected: the
halves sit at the nearest certified boundaries (around the directive
group); `a`, `b` and `c` move.

**Permanent tests.** A refused `lo`, a refused `hi`, both; a run that
widens to the brace; the exchanged-names form; a root with no certified
boundary (refused whole, as now).

## 5. Are the 90s reachable

Yes, on both targets, at fold level, with the architecture as it is plus
unit 2. What the numbers rest on:

| Bucket | Slice entities | SupportTests entities | After which unit | Ceiling of the bucket |
|---|---|---|---|---|
| The giant closure | 1140 | 1396 | 1 (seeds), 2 (for good) | all of it; unit 2 leaves the selected-route ties, about 1-3% |
| Boundary pins of the old world and their neighbours | 62 | 526 | shrink with 1 and 2; rest unit 3 | most of it; unknown split until the variants are recorded |
| declarator_placement_unknown | 82 | 104 | in flight (-238, -217) | high; these are `using namespace llvm;` files with out-of-namespace definitions, a shape every codebase has |
| macro_body | 26 | 40 | 1(a), in flight for the YAML macros | high when every expansion agrees |
| directive_visibility_unknown | 24 | 35 | Kiln work in flight | high |
| anchor_unnamed | 15 | 31 | in flight (-172) | high |
| stay_not_honoured | 8 | 41 | 5 | most of it |
| Generated files (`rebuilt`) | 0 | 29 | policy, not an edit | none by source edit: report as not movable |
| Required ties around the remaining pins (identity, friends, operator reach) | about 0.3 per pin | about 0.5 per pin | none | none; this is C++ |
| Owned but not built (`include/llvm/IR`) | 0 | 50 | 1(c) | leaves the denominator |

Expected path, judged numbers, with the uncertainty that fold bounds
deserve:

| After | Slice | SupportTests |
|---|---|---|
| today | 52.5% | 42.9% |
| unit 1 (with -238) | 88-93% | 75-88% |
| unit 2 | 90-94%, stable | 82-91%, stable |
| units 3, 4 and the in-flight pin classes | 94-96% | 90-95% |
| unit 5 and the residue | 96-97% | 95-97% |

What the bounds do not cover, and would lower them:

- New refusals at the new boundary. The forwarder attempt showed a 89%
  census decaying to its floor. The difference here: units 1 and 2 write
  no new declarations and need no anchors; a failed release reinstates
  one site; the floor image is kept by construction.
- `verify_rejected` units. Moved % counts entities, and a unit that verify
  rejects is not done. The relax change of unit 2 is what keeps released
  sites from surfacing as rejected units; report rejected units beside
  moved % on every line.
- The pin move. Unit 2 needs Kiln main. If the joint branch of unit 1
  does not hold on the candidate pin, the 757-pin flood is not only the
  cliff, and unit 5 plus Kiln's triage of the refused cuts move ahead of
  unit 2.

What stays out of reach by design: generated sources, entities whose
definitions the run does not see, and text that only macro arguments or
stringization spell. On these two targets that is 1-3%. It should be
reported as a separate "not movable by source edit" line so that "moved %
of movable" and "moved % of owned" are both visible.

## 6. Order, measurements, decisions

Order:

1. Unit 0 (hours). Unit 3 step 1, the variant record (hours).
2. Unit 1: unpark the BitmaskEnum package; one branch with it and -238;
   one control without both; slice and SupportTests on the current pin,
   and the slice on the candidate pin. The SupportTests registry change in
   the same run.
3. Unit 2 on the integration branch, in parallel with 2; lands after the
   pin move.
4. Re-run unit 0 on the new stores. Size units 3, 4 and 5 from that census,
   not from this one.

Measurements that decide:

- After step 2: if the slice is below 85%, read `core_seeds` of the new
  store. A new seed in the core confirms the one-in-three risk and makes
  unit 2 the only way forward; it does not make unit 1 wrong.
- After unit 2: `cliff` below 100 on both targets. If not, another
  amplifier exists (the identity components of 71 and 89 are the next
  candidates); design it before unit 3.
- After unit 2: `admit_image_lookup_failed` as a share of owned decides
  unit 3; the count of refused cuts with a certified neighbour decides
  unit 5.

Stop rules:

- Unit 2 raises `verify_rejected` by more than 10 units that reinstatement
  does not cure in 2 rounds: the certificate and verify disagree. That is
  a Kiln request, not a wider tie.
- Any `wrong` above 0: the release that produced it is turned off by
  class, the site becomes a permanent fixture, and the class returns only
  with a certificate that refuses the fixture.

One decision is needed from the owner of the policy, for unit 2: may an
unwitnessed *named* dependent call (no instantiation anywhere in the run,
ADL reach depends on the template arguments) lose some, not all, of its
definition-time candidates, listed in the report? Operators are already
allowed, opt-in. If the answer is no, such sites keep their ties; the cost
is bounded by the named-site line of section 2.5 (15.9 points on the
slice while a core seed exists, 1.5 on SupportTests) and by unit 4, which
removes most of the need by rewriting the call instead. Unit 2 is worth
building either way.

## 7. Kiln records, in one table

| Record or query | Unit | At the pin `bc441d23d` | On Kiln main `c5fdfc12b` |
|---|---|---|---|
| in-place macro-root check, shared-token agreement | 1(a) | yes | yes |
| `AdlReach` on written references | 2, 4 | yes | yes |
| selection coverage (WP-5165) | 2 | no | yes |
| `template_id_parse_admissible` (WP-5243) | 2 | no | yes |
| `dependent_site_admissible` (WP-5250) | 2 | no | yes |
| `respell_admissible_projected`, `with_split_segments`, `retained_namespace_lookup` | 3 | yes | yes |
| variants still refusing a plain type name | 3 | to be filed from the variant record | |
| `dependent_site_respell_admissible` | 4 | no | no: new request |
| `placement_certificate` | 5 | yes | yes |
| certified member boundaries of an opening (batch) | 5 | no | no: optional request |
