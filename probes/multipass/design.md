# Multi-pass application: design

Status: design, not measured. Sections 8 and 9 say what would refute it and
how cheaply that can be known. Paths are of Slip's `probes/277-forced`
(cfc882952) unless marked; Kiln references are of Kiln main 147b63a1d.

## 0. Verdict

Multi-pass holds, but not as "pass 1 moves what it can, pass 2 moves the
rest". That form has two holes:

- Pass 1 has to *write* a half-moved image, and writing a half-moved image
  is exactly what failed (rounds 2 to 5 of the forced run: every refusal
  class but five appears only once something stays).
- A pass 2 that *moves* entities on the edited tree changes lookup again, so
  its planner still predicts its own post-image. "Kiln answers lookup
  directly" is true of the tree a pass starts from, never of the tree it
  produces.

It holds when three things are added:

1. **A bridge**: a small created edit that makes the old spelling and the new
   spelling of every reference valid at once (section 3.2). With it, a
   reference site that cannot be edited, or whose edit is refuted, keeps its
   original bytes and still resolves. Failure is absorbed at the *site*, and
   no entity is pinned for it.
2. **Passes cut by edit algebra, not by leftovers**: a renaming pass that
   moves declarations (units, judged against the rule), then identity passes
   whose edits are independent reference respellings planned from Kiln's
   records of the real edited tree and judged by plain equality, then a pass
   that removes the bridge.
3. **Ties demoted from plan-time fixed point to repairs**: only physical
   ties close the stay set in advance; every lookup tie fires after a judge
   refutation, on the entities of the refuted site only.

The largest risk is the bridge itself: it is a pair of using-directives, and
using-directives leak (hiding and ambiguity at the global step, no effect on
argument-dependent lookup, no effect on declarations that must be written in
the entity's own namespace). The design routes each leak to the judge and a
repair, but how many sites leak on real code is not known. Experiment E0
(section 8) answers that with one clang build and no Slip code.

## 1. The evidence that sizes the design

From the kept store of the forced closure run (398 commands, 7,697 owned
entities, 5 rounds, nothing published):

| Fact | Number |
|---|---|
| Stay seeds in round 1 (S1g 21, S2 7, S4 1, S7 3) | 32, so 99.6% proposed |
| Refused sites in round 1 | 153: `shadow_declined` 113, `linkage_identity` 29, `spell_rejected` 8, `tag_declares` 2, `stay_not_honoured` 1 |
| `contested`, `pasted`, `uses_disagree`, `found_split`, `unnamed_view` in round 1 | 0 |
| Stayers after round 1's 94 pins | 1,643 |
| Refused sites in round 2 | 403, all new: `contested` 187, `uses_disagree` 67, `pasted` 54, `spell_rejected` 32, `tag_declares` 31, `found_split` 20, `stay_not_honoured` 10, `unnamed_view` 2 |
| Final stay rows that root (following `via=`) in an S6 pin | 2,221 of 2,253, in 435 roots |
| Of those, rooted in round 1's pins | 1,711 |
| Of those, rooted in a `shadow_declined` pin | 1,321 |
| `PhysicalFriend` stayers | 788, all hidden friends of 8 classes (`DenseMapIterator` 428, `detail::DenseSetImpl` 222, `iterator_facade_base` 123, 5 others 15); 761 of them are per-instantiation entities |
| Claims in round 2's reduce | 2,569,721: keep 2,205,703, replace 351,137, refuse 12,881 |

Three readings follow, and the design rests on them.

- **Ties are consequences.** With no seed, nothing is tied. The stayers hang
  off about 400 pins, three quarters of them off 94 pins of the first round,
  and more than half off one class (`shadow_declined`) whose sites carry no
  edit at all (a built-in or overloaded `&` token that the judge can simply
  compare).
- **The round-2 classes are products of the half-moved state**, including
  the X-macro group (`pasted`, `uses_disagree`) and `contested`. None exists
  in the all-move proposal.
- **`contested` is 187 unqualified name tokens** (128 plain, 41 after
  `const`, 12 explicit-specialisation heads, 5 class heads, 1 other), 129 of
  them on three subjects (`fltSemantics` 72, `VersionTuple` 32, `PointerType`
  25). Why some observers ask for an edit there and others for none could not
  be read from the store (a refused edit set carries no edits). What is
  measured is only that the class is empty until the stay set grows.

## 2. The general contract

This is the primitive. Nothing in it is about namespaces.

### 2.1 Objects

- **Image** `T(k)`: the plan `T(0)` plus one *flat* edit set `F(k)` against
  the files of `T(0)` (section 4). `T(0)` is the original tree. An image is a
  store object with a content id; an observer parses it through the existing
  overlay form (`slip_cli/src/image.rs`, `PostImage::Overlay`).
- **Site**: a byte range of a file of the pass's *base* image.
- **Rung**: one candidate for a site: pieces, as today's `replace` claim.
  Rung 0 of every site is "the base image's bytes".
- **Proposal**: `(site, ordered rungs, subjects, unit)`. A proposal has no
  `refuse` and no `keep` stance. An observer that has nothing to propose at a
  range emits nothing.
- **Unit**: a set of sites that are valid only together (a declaration's
  move with the openings and declarative names it needs). A site in no unit
  is **independent**: any subset of the accepted independent sites of a pass
  is itself a valid image.
- **Derived edit**: an edit that is a function of the pass's state and is
  recomputed, never banked (the bridge; its removal).
- **Pass**: one base image, one proposal sweep, one or more judge rounds,
  one banked image. A pass declares its **judge kind**:
  - `renaming(rules)`: the image differs from its base by the rules. Judge:
    every observer compiles, and the existing verify comparison of base
    against image under the rules, by outcome.
  - `identity`: no entity changes name or place. Judge: every observer
    compiles, and the verify comparison of base against image under *no*
    rule. Nothing is predicted: the base image's digests are the expectation.

### 2.2 The steps of a pass k

1. **Observe.** Every observer parses `T(k-1)` and runs the pass's observer,
   which reads Kiln's records of that real tree and emits proposals.
2. **Reduce.** Proposals are joined by site. Rungs from different observers
   are merged into one ordered ladder (order: the pass's own ranking, then
   bytes; deterministic). Units are joined transitively. Reduce rejects
   nothing for disagreement. What remains a reduce-time outcome is geometry
   only: two sites that cross without nesting become one site whose ladder is
   the consistent combinations, or, failing that, the lower-ranked site is
   dropped and listed.
3. **Apply.** The chosen rung of every site (initially each ladder's first)
   and the derived edits make `ES(k)`; `F(k) = flatten(F(k-1), ES(k))`.
4. **Judge.** Every observer that reads a file `ES(k)` changed parses `T(k)`.
   Verdicts are per site and per unit: accepted, or refuted with the judge's
   evidence (a diagnostic with its written site and instantiation frames, or
   a verify finding with its place and keys).
5. **Step back.** Every refuted independent site takes its next rung; at the
   end of its ladder it takes rung 0 and, if rung 0 is itself refuted, hands
   its subjects to the pass's **repair** (a function the transformation
   supplies: section 3.4). A refuted unit goes to the repair directly. All
   step-backs of a round are applied together and judged again. After `J`
   judge rounds (default 3) every site still refuted takes rung 0 and every
   unit still refuted is undone; if the image still does not judge clean the
   pass is abandoned and `T(k) = T(k-1)`.
6. **Bank.** `T(k)` is banked when every observer compiles it and every
   surviving site is accepted. Its last judge sweep is the observe sweep of
   pass k+1 (one parse, both jobs).
7. **Final gate**, once, after the last pass: verify `T(0)` against `T(n)`
   with the declared changes, by outcome; then the real compiler, the link
   and the tests. A refutation here is mapped through `F(n)`'s provenance to
   its pass and site, stepped back there, derived edits are recomputed, and
   the image is judged and gated again. A banked image is a checkpoint, not a
   commitment.

### 2.3 Invariants a reviewer can hold every pass to

- I1. Every banked image compiles in every observer.
- I2. A pass's correctness never depends on a prediction of its own
  post-image. Predictions only choose and order rungs.
- I3. The stay set (which declarations are where) changes only by a unit
  repair, never by the outcome of an independent site.
- I4. `apply(F(k), T(0))` is byte-identical to
  `apply(ES(k), apply(F(k-1), T(0)))`.
- I5. Everything not edited, and every edited site at rung 0, is compared by
  the judge like any other code. There is no "kept, therefore not looked at".

### 2.4 Termination and worst case

The pass list is fixed by the transformation (three for a migration; one for
a transformation with no expand step). Each pass has at most `J` judge
rounds, and a round only moves sites down their ladders, which are finite.
The final gate may replay: at most `R` times (default 2), then the refuted
edits' units are undone and listed. Worst case in parse sweeps:
`1 survey + n * (1 + J) + R`; with `n = 3, J = 3, R = 2`, fifteen. The
expected case is section 5.

### 2.5 What a transformation supplies

| Supplied | Rename of one entity | Scripted constexpr transform | Namespace migration |
|---|---|---|---|
| Pass list | one renaming pass, or expand (new name as a using-declaration or alias beside the old) / identity respell / contract | one pass per `slip::pass` the script declares; default one | move / lean-off / contract |
| Observer per pass | written-ref rows of the entity | the script, run on the base image | section 3 |
| Rungs | the new token; rung 0 with the expand step | what the script emits; rung 0 | section 3.3 |
| Units | declaration and its redeclarations | groups the script names | section 3.1 |
| Repair | undo the unit | none (undo) | section 3.4 |
| Judge kind | renaming | declared by the script: `identity` if it claims behaviour is unchanged, else renaming or "compiles and declared outcomes" | renaming, identity, identity |
| Derived edits | the forwarder | none | the bridge |

The expand / migrate / contract shape is a recipe, not part of the
primitive. The primitive is: proposals with ladders, judged application,
step-back by site or unit, banked images, flat edit sets.

## 3. Namespace migration on the contract

### 3.1 The stay set before any judge: physical closure only

Seeds: S1 (a dependency's text), S1g (generated or rebuilt opening), S3
(policy), S8 (frozen), an opening no edit kind can write (macro-written,
until the edit kind of section 3.6 exists), and S2 (declared here, defined
in a library that is not rebuilt) as a *target setting*, default on, since
only the link can judge it.

Closure, to a fixed point, by these ties and no others:

| Tie | Why it is physical |
|---|---|
| members follow their class, enumeration or namespace unit | one text |
| `PhysicalFriend` (kind 34): a friend defined in its class | the friend has no text outside the class; it is a member of the class's namespace by construction |
| S7 explicit and partial specialisations, deduction guides | a specialisation is declared in a namespace that encloses its primary; a guide in the primary's scope |
| S7 friend-first entity and its class; block-scope extern and its writer | an unqualified friend or block-scope declaration declares into the innermost enclosing namespace of its writer |

Read as: these only fire from a seed. A specialisation written in a stuck
block holds its primary; a stuck primary keeps its specialisations in old
blocks (a wrap, section 3.3). With the closure's 32 seeds this set is small.

Not in the closure, and no longer evaluated before the judge: every class of
S4 (`h_op`, `h_imp`, `h_dep`, `h_ro`, `h_ent`, `h_named`, `h_reach`), kind 35
ordinary-lookup pairs, and every S6 pin that came from a site refusal. They
are advance proofs that some lookup would break. Section 3.4 says how each
reaches the judge.

Counting: 761 per-instantiation friend entities move or stay with a handful
of class templates. The census must print moved % both per entity (today's
number) and per written declaration, so that neither a pin on one iterator
template nor its release reads as 400 entities of work.

### 3.2 The bridge

For the root pair and for every nested namespace that has a direct member on
both sides in the image, a pair of directives:

```cpp
namespace mason {}                                // only if not yet declared here
namespace llvm  { using namespace mason; }        // old spellings reach movers
namespace mason { using namespace llvm; }         // movers reach what stayed
```

What it gives, by the language rules:

- `llvm::X` for a moved `X`: qualified lookup finds no direct member of
  `llvm` named `X` and follows the directive. Nested names follow for free
  while the old side has no namespace of that name; where it has one (stuck
  code in `llvm::sys`), the nested pair is needed.
- An unqualified name used from moved code that names something still in
  `llvm` is found when lookup reaches the global namespace.
- An existing `using namespace llvm;` in a source file reaches `mason`
  transitively, so the pairing of existing directives stops being a pass-1
  edit.
- Code no command compiles (an inactive `#if` branch, another platform's
  file) keeps its old spellings and still has a chance of compiling. A hard
  rename gives such code none.

Placement: one prelude per file, bound before the first opening the pass
renames in that file (an insertion; the machinery that adds a directive next
to an existing one already exists in `relocate/wrap_directives.rs` and the
`insertions` section of the edit set). Every observer that sees a moved
declaration has then seen the bridge. The judge, not a placement proof,
decides whether that suffices.

Declared to verify as `created` units, one per directive, and accepted only
when the directive's scope and nominee are a pair the declared rules name.
Nothing else about a created directive is relaxed.

The alias form `namespace llvm = mason;` is better where it is legal (it
serves declarative names and has no leaks), but it is ill-formed in any
translation unit that still opens `llvm`, and generated openings already do
in this closure. It is an optimisation for a later package, not the design.

Where the bridge does **not** give the old meaning (each is a judge
refutation, never a silent pass, because the judge compares every site):

| Leak | What the judge sees | Repair, in order |
|---|---|---|
| A declarative qualified name (`void llvm::f() {}`, `template <> struct llvm::Tr<X>`, a qualified friend function) must name a direct member | error | this is a pass-1 edit, not a leak: section 3.3 b |
| A declaration of a stayer, or a specialisation of a stayer, sits in a moving block | error or a new entity | wrap it in an old-root block |
| A specialisation of a mover sits in a stuck old-root block | error | the primary's unit moves back (physical tie) |
| A stayer's name is found at the global step and a global or new-root name of that spelling exists | ambiguity, or another entity (a changed key) | rooted qualified respelling of the site |
| An overload set is split across the sides | changed callee or error | forwarder using-declaration for that (namespace, name); else the name family moves back together |
| Argument-dependent lookup needs a function on the other side from its argument types | changed callee or error | forwarder using-declaration in the argument type's namespace; else the function's unit moves back |
| Old-root direct member with a mover's name exists (the dependency case: a dependency's overload of a moved function name) | changed callee | as split overload set |
| Text derived from a type's name at run time | a failing test | none in Slip; listed |

### 3.3 Pass 1, `move` (judge kind: renaming)

Base `T(0)`. Planned by the existing survey, placement and
`slip_reduce/src/fold.rs` restricted to section 3.1, `relocate/blocks.rs` and
`relocate/wrap.rs` for openings, and the existing requalification only as a
source of rungs.

Sites:

- a. **Openings** of namespaces under the old root. One unit per block:
  rename the root name when every declaration in the block moves; wrap (close
  and reopen around the minority) when both sides are present.
- b. **Declarative qualified names** whose nominated namespace is under the
  old root: the root token is respelled. Same unit as the declaration it
  redeclares.
- c. **References.** The ladder is: the planner's candidate if it produced
  one without declining; then rung 0 (the bridge carries it); then the rooted
  qualified name of the entity the site resolved to in `T(0)`, in the
  namespace section 3.1 gives it (no lookup is predicted to write it; it is
  not offered for declarative names, operator tokens, or calls whose row
  shows argument-dependent candidates). A site for which the planner
  declined, for any of today's reasons, simply starts at rung 0.
- d. **The bridge**, derived.

A rename inside a stringized macro argument starts at rung 0: the literal
then does not change, and the verify rule for changed stringizations is
needed only when a later pass respells it.

There is one plan sweep. The round loop that re-plans because pins changed
the stay set is gone: a site outcome cannot change the stay set (I3).

### 3.4 Repairs: how each demoted tie reaches the judge

A repair runs when a site is refuted at every rung including rung 0, or a
unit is refuted. It receives the refuted site's row from `T(0)` (the entity
resolved, its routes, its argument-dependent bringers) and the judge's
evidence, and returns one of, in this order:

1. a **wrap** of one declaration to the other side's block (forward
   declarations and specialisations of stayers: today's `tag_declares`);
2. a **forwarder**: a using-declaration for one (namespace, name), created
   and declared, placed at the candidate side (the unit and placement of the
   existing forwarder design);
3. **co-location**: the smallest of the old ties that names the entities of
   the refuted site moves that unit back (S4 for an argument-dependent
   failure: the function follows its bringer; kind 35 for an ordinary-lookup
   pair; the name family for a split set), with the physical closure applied
   to the result;
4. a **hard pin** of the site's subject, with the evidence as its reason.

So the tie tables are kept as generators and consulted per refuted site.
What is deleted is their use as a fixed point over every entity before any
evidence exists. `h_reach` is different: it describes code outside the run,
so no site of the run can refute it; it is reported (`adl_reach_lost`), not
repaired.

`shadow_declined` needs no repair path at all: its sites have no edit. They
are judged like any unedited code (I5).

### 3.5 Pass 2, `lean-off` (identity), and pass 3, `contract` (identity)

**Lean-off.** Base `T(1)`. The work list is Kiln's using-directive witness
index (Kiln `spec/ast.md` §18.16.7) queried for each bridge directive: every
lookup of the unit that found a declaration through it, exactly, or the list
of lookups it cannot answer for. Per witness:

- a qualified name whose leaning component is the old root: replace that
  component's token;
- an unqualified name found through the bridge: prepend the rooted qualifier
  of the namespace the route ends in;
- an existing `using namespace llvm;` whose every witness is a mover:
  respell the nominee. This site is not independent: its unit is the
  directive with its witnesses.

Rung 0 is "keep leaning". Sites inside macro bodies and macro arguments are
proposed only where an edit kind can write them (section 3.6); otherwise
they stay leaning. A lookup the index answers `Unknown` for is not edited.
The judge is equality with `T(1)` under no rule, so blame is the edited site
itself and step-back never cascades.

This pass is also where the idea of a later pass doing what the first could
not decide is literally true: the predictor that today decides, before the
move, how every reference must be spelled after it, is replaced by reading
which references actually lean, after it.

Units that a repair moved back in pass 1 are *not* retried here in the first
version. A retry is one more renaming pass restricted to those units, planned
exactly as pass 1 on `T(2)`; it is worth building only if E1 shows refuted
units, rather than physical ones, to be the bulk of the stayers.

**Contract.** Base `T(2)`. Derived edit: remove every prelude, then insert
one prelude in each file that still holds a leaning site or an `Unknown`
lookup, before the outermost namespace-scope declaration that contains the
file's first such site. Judge: equality with `T(2)`. A refuted file keeps its
pass-1 prelude. If the pass does not judge clean in `J` rounds the bridge
stays whole.

Contraction is a target setting (`full`, `keep`): when the compilation
database does not cover every configuration, removing the bridge can break
text no observer parses, and nothing in the run can know.

The result always lists the residue: every leaning site (file, range,
entity, why no rung was accepted) and every file with a prelude. Moved % is
reported with the count of leaning sites beside it; a tree with everything
moved and ten thousand old spellings is not finished, and one number must not
hide that.

### 3.6 Edit kinds: in, and separate

In this design:

- the bridge (insertion of created directives);
- the wrap of a single declaration as a repair (exists for blocks; the new
  part is asking for it per declaration after a refutation);
- the rooted qualified respelling as a rung.

Separate packages that plug into the same ladder and judge, on no critical
path of the all-owned case:

- **Macro-body edits.** In the all-move proposal no X-macro argument needs
  an edit (the classes were empty in round 1). Macro bodies that spell the
  old root lean on the bridge and only block contraction. A macro body that
  *opens* the old root is a stuck opening and, through S7, can hold the
  primaries its expansions specialise; that is the one place this edit kind
  buys moved %.
- **Inserting a forward declaration** (so that a friend can be written
  qualified and stop tying its class): separate; frees friend-first ties.
- **The alias form of the bridge.**

### 3.7 `contested`, and reduce

`contested`, `divergent`, `uses_disagree`, `found_split`, `view_split`,
`shadow_declined`, `tag_declares`, `spell_rejected`, `stay_not_honoured` and
`unnamed_view` stop being refusals. In reduce they become, respectively:
nothing (an observer with no edit emits no proposal); two rungs of one
ladder; two rungs; a repair trigger after refutation; a rung order; a site
with no edit; a repair trigger; "start at rung 0"; a unit that stays; a rung
order.

An observer that wanted the bytes left alone is not overruled: the judge
parses the edited site in that observer too, and a refutation there moves
the site down its ladder for everyone. A true conflict between commands is
then a precise thing: a site where rung 0 is refuted in one observer and
every other rung is refuted in another. It goes to the repair and, failing
that, is pinned with both pieces of evidence.

The geometry case (a respelling inside a range some other site keeps, such
as the type inside a conversion-function-id) is a proposal like any other:
the inner site is edited, the outer one was never an edit.

Each pass reduces alone, in its base image's coordinates. Flattening comes
after reduce and knows nothing of claims.

## 4. Bookkeeping

### 4.1 One flat edit set

`F(k)` is an ordinary edit set against `T(0)`'s files. `flatten(F, ES)`
maps each edit of `ES` (ranges in `apply(F, T(0))`) back through `F`'s
layout (`slip_model::landings::Layout`, `OverlaySpan`):

- range wholly in bytes `F` copies unchanged from the same file: translate
  the offsets; a new flat edit;
- range wholly inside text an edit of `F` wrote: rewrite that flat edit's
  piece list;
- range inside a copy piece: split the piece (copy before, new pieces, copy
  after) in that one destination;
- range straddling written and original bytes: one flat edit over the union.

Every flat edit carries provenance: the list of `(pass, site, rung)` it is
made of, and the union of their subjects, tiers, macro site and notes. This
is byte-range algebra over pieces, the same kind apply already does; no
program text is interpreted.

I4 is the test: for random edit sets, and for every pass of every corpus
run, both sides are compared byte for byte.

### 4.2 Why nothing downstream needs new coordinates

Because `F(n)` is a single edit set against the original files:

- the final patch is `apply(F(n))`, as today;
- verify's final comparison is `T(0)` against one overlay, as today;
- `Declared.tokens` (post-image coordinates of respelled dependent name
  tokens) and the stringized-argument acceptance read the layout of `F(n)`,
  as they read a single round's today;
- `Declared.rules` are pass 1's; identity passes add none;
- `Declared.created` is the bridge that survives contraction plus
  forwarders; `kept` is the final stay set; `changed` is recomputed from the
  flat edits that survive, by their provenance;
- "every replace is explained" holds per pass in that pass's edit set, and
  for the run through provenance: every proposal of every pass is a flat
  edit, a site at rung 0 with the refutations that put it there, or a
  dropped crossing.

### 4.3 The image as a store object

`IMG := plan, pass, flat: <EDTS id>, overlay: <OVLY id>, base: opt<IMG id>,
declared: <DECL id>, residue: list`. `base` is history only: parsing an
image never chains overlays. Shards of pass k name the image they observed;
reduce refuses a basis that mixes images.

Two changes to the execution layer:

- a map job takes an optional base image (today only a verify job does,
  `slip_exec/src/worker.rs` `Post`); its claims name the image's file blobs;
- one job may both judge `T(k)` against `T(k-1)` and observe for pass k+1.

Spec home: `spec/edits.md` §8 reserves "a run that applies edits more than
once" as M4. This is M4.

### 4.4 What Kiln must say about an image of an image

Nothing new. An image is always one overlay over the original files, which
verify jobs parse today. Kiln sees a file set; that some bytes were written
by an earlier pass is Slip's provenance, not Kiln's concern.

## 5. Cost

Unit: one **sweep** is every observer parsing its whole include closure once.
Passes do not make a sweep cheaper and no reuse across commands exists. What
the design changes is the number of sweeps and that the number is bounded.

At 398 commands on the shared 24-core host, a sweep is 750 to 2,000 s
(parse and digest alone 740 to 922 s; a plan round about 2,000 s).

| Run | Sweeps | Wall, this host |
|---|---|---|
| Run of record (8 plan rounds, judge, verify) | about 11 | 4.8 h, 46.9% moved |
| This design, expected: survey, plan 1, judge 1 twice, judge 2 once, judge 3 once (the last being the final verify) | 6 | 1.3 to 3.3 h |
| This design, worst case of section 2.4 | 15 | 3 to 8 h |

Add the real compiler's build and the tests once, as today.

At 4,061 commands (about ten times the work): 2 to 6 h per sweep on this
host at 8 workers, so 12 to 34 h expected. That is a statement about the
host. Every sweep is independent per command, so on 96 cores the same run is
1 to 3 h. At tens of millions of lines (some 40,000 to 50,000 commands by
this corpus's density, an extrapolation, not a measurement) a sweep is a few
hundred core-hours, the cost of the front-end half of one full build; the
run is six such builds.

Memory. Workers are unchanged (0.6 GiB peak). The coordinating process held 2.4 GiB
for 2.57 million claims, 86% of them `keep`. Proposals carry no `keep`, so
reduce input shrinks by that share, provided nothing else reads keep claims
(the `kept` list of the edit set and verify's accounting must be checked by
the implementer; this was not verified). Passes 2 and 3 reduce only leaning
sites.

Where parallelism survives: all sweeps; reduce by file; flattening by file;
blame by observer. What is sequential: the chain of passes, and the judge
rounds within one. A step-back round re-parses every observer that reads a
changed file, which for a core header is all of them; there is no cheap
round.

## 6. What becomes unnecessary

To be deleted only after the experiment named, each deletion its own change
with a closure run showing no loss.

| Machinery | Where | After |
|---|---|---|
| The pin loop: plan rounds until pins settle, pin sets, `pins-explain` | `slip_cli/src/migrate_run.rs` round loop; edit set section `pins`; `spec/migrate.md` §8 | E1 |
| Site refusals as plan outcomes, and whole-plan refusal | `spec/edits.md` §5.4 outcomes `contested`, `divergent`; reasons 31, 41 to 47, 51; `slip_reduce/src/outcome.rs` | E1 |
| S4, kind 35 and soft S6 as arms of the stay fixed point | `slip_reduce/src/fold.rs` (`fold_from_summary`; the kind 35 arm near 1786) | E1 (kept as repair generators) |
| `h_reach` rows as a hold | `relocate/holds.rs`, `survey_adl.rs` | E1 (report only) |
| Slip's own associated-set computation | `slip_kiln/src/written_assoc.rs` | E1, if no repair reads it |
| The pre-move lookup predictor: `write_claims_declining`, the world model, the rejected-spelling vocabulary | `relocate/requalify/claims.rs`, `world.rs`, `rows.rs`, `spell.rs`, `rejected.rs` | E2, run with planner rungs off: if lean-off reaches the same residue, the predictor is dead code |
| Pairing of existing directives as a pass-1 edit | `relocate/directives.rs`, `requalify/udir.rs`, U1 in `spec/migrate.md` | E2 |
| Declarator placement certificates and their refusals | `declarator_placement_unknown` path in requalify; the Kiln projection queries it calls become unused by this client | E1 |
| Expected-key prediction for spelling obligations | `slip_digest/src/spelling.rs`, `requalify/spell.rs` | when pass 1's judge is the verify comparison and passes 2 and 3 are identity |

What legitimately remains before any judge:

- producing candidates (openings, declarative names, wraps, the bridge);
- the physical closure of section 3.1;
- ownership and writability (read-only, generated, macro text without an
  edit kind);
- cross-command `#if` disagreement about *which text exists*: a site only
  some commands compile is judged by those commands; text no command
  compiles is not edited, not judged, and listed;
- geometry of crossing sites.

## 7. Where the design does not hold, plainly

1. **Without the bridge, multi-pass adds nothing** to a single judged pass
   with step-back. A site whose edit fails has no valid fallback except
   pinning its entity, and the cascade of section 1 follows.
2. **The bridge is untested and reverses an earlier position** (forward per
   entity, never by directive). That position was right for advance proof:
   a directive's reach cannot be certified. Under a judge it only has to be
   mostly right and visibly wrong where it is wrong. Whether "mostly" is 30
   sites or 3,000 on real code is E0's question.
3. **Verify may not accept leaning sites.** The digest of a dependent name
   keeps its written qualifier (the forced `operator legacy::ArrayRef<EltTy>()`
   was refuted as `changed` for that reason). A leaning site inside a template
   keeps the old root where the rule expects the new one. If by-outcome
   acceptance does not already cover it, the trusted base needs one rule (a
   namespace named through a declared bridge is the namespace the rule maps
   it to), and that rule is a real widening that needs its own review.
   Lean-off removes most such sites before the final verify; pass 1's judge
   meets them all.
4. **Blame in pass 1 can be coarse.** A failure inside an instantiation
   names a pattern site and a chain of frames; when no site of the pass is on
   the chain the repair falls to co-location, which costs moved %.
5. **Intermediate images are judged by Kiln only.** A disagreement with the
   real compiler, the link or a test appears at the end and costs a replay
   (two sweeps and a build).
6. **Residue is uglier than a pin.** A pinned entity stays cleanly in the
   old namespace. A leaning site is a moved entity still spelled the old way
   under a prelude. The trade is deliberate (the entity count moves) and has
   to be visible (section 3.5).
7. **Contraction is unsafe for unparsed text**, hence a setting.
8. **Nothing here helps a physically stuck declaration.** Generated code and
   macro-written openings stay until their own edit kinds exist; their S7
   closure stays with them.
9. **The mechanism behind `contested` was not established**, only its
   dependence on the stay set. If some of it survives with no stayers beyond
   the physical closure, it arrives as ladders with two rungs and costs judge
   rounds, not correctness.

## 8. Experiments, with bars fixed in advance

### E0. Bridge smoke test (no Slip code, one clang build, about an hour)

On a read-only corpus copy: a throwaway script (never product code, never
landed) renames the root name at every `namespace llvm` opening, including
the nested-definition form, in the files the 398 commands read; the three
prelude lines are force-included. Compile the 398 commands with clang,
syntax only, error limit off. Tally diagnostics by class and by root site
(first error of each instantiation chain).

Expected and counted apart: declarative qualified names
(`void llvm::f() {}`), which are pass-1 edits. A second iteration may fix
those from the diagnostics' locations and compile again.

- **Pass:** at most 100 distinct root sites remain; every one falls in a row
  of the leak table of section 3.2; clang accepts class-member definitions
  written through the bridge (`llvm::C::m`).
- **Fail:** more than 500 root sites, or a class outside the table with more
  than 20. Then the directive bridge is refuted as the general device. What
  survives is sections 2, 3.1, 3.4 and 4 with per-entity forwarders as the
  only bridge, and lean-off shrinks to the sites those forwarders carry.
- Between: the design proceeds with the leak classes ranked by the tally,
  and E1's bar decides.

### E1. Bridged single pass on the probe branch

On `probes/277-forced` after its step-back change: (1) the bridge prelude as
an insertion; (2) every refused or refuted reference site takes rung 0 with
no pin and no change of the stay set; (3) the stay fixed point without S4,
kind 35 and soft S6; (4) one plan round; (5) at most three judge rounds; (6)
a site refuted at rung 0 pins its subject (the repairs of section 3.4 are
not needed to read the result).

Bar, on the 398-command closure:

- an image is judged and published;
- moved at least 95% of owned, per entity (today's denominator);
- wrong 0; the real compiler builds and links; tests 1339 of 1339;
- at most 3 judge rounds;
- verify's not-accepted units no more than the run of record's 99, and every
  finding class that is new is named and traced to the bridge.

Report beside it: leaning sites (sites left at rung 0 whose reference
resolves through a bridge directive), by class of why the planner declined.

Disproved in this form if moved falls under 90% after pins, or the judge
does not converge in three rounds, or verify needs more than five distinct
new acceptance shapes.

### E2. Two real passes, without image infrastructure

Apply E1's patch to a second corpus copy and run lean-off and contract as
ordinary runs on that copy (base tree = the copy; judge = verify with no
rules between the copy and its result), then the final gate between the
original tree and the last copy in tree form. Needs only the lean-off
observer (package L1).

Bar: at least 95% of leaning sites outside macro text respelled and
accepted; preludes left in at most 5% of the files that had one; final gate
as E1. Second measurement, which decides the largest deletion of section 6:
the same with pass 1's planner rungs off.

## 9. Packages

Streams: A = B1, L1, L2; B = S1, S2; C = I1, I2, G1; D = J1; E = M1;
the hub runs E0, E1, E2. D1 closes.

| Id | Goal | Done means | A review should attack | After |
|---|---|---|---|---|
| B1 | The bridge: generator (root and nested pairs), prelude insertion, `created` units, verify's acceptance of a declared bridge directive | fixtures: all-move with one generated opening; nested namespace on both sides; new root already populated by a dependency; inline and unnamed namespaces; a linkage-specification block. Each verifies and each leak row of section 3.2 has a fixture that is *refuted* | does verify now accept any added directive; a prelude that is not before first use in some observer; a nested pair missing; a leak fixture that passes silently | E0 pass |
| S1 | Site ladder in reduce and the run loop: proposals, ordered rungs, step-back by site, no pin from a site outcome, one plan round | the round-1 and round-2 refusal classes each have a fixture that ends as an accepted rung or rung 0; a run never ends `refused` for a site; I3 holds under a test that perturbs site outcomes | any path that still changes the stay set from a site; nondeterministic rung order; a refuted site left at an unjudged rung | none (builds on the probe) |
| S2 | Physical closure only, repairs as section 3.4, census per entity and per written declaration | closure of 32 seeds equals the hand-listed set; each demoted tie has a fixture: proposed, refuted, repaired by the smallest unit; `h_reach` reported only | a lookup tie still in the fixed point; a repair that moves more than the refuted site's entities and their physical closure; the two denominators mixed | S1 |
| J1 | Judge evidence to sites: several diagnostics per unit with written sites and frames, verify findings to sites and units, pass 1 judged by the verify comparison | on E1's image, every refutation names a site or a unit; three rounds suffice on the closure; cut-short units give no verdict | a finding blamed on the wrong site; a unit accepted because its parse was cut short; first-error-only behaviour left in | Kiln pin at 147b63a1d |
| I1 | Flat edit sets and images (M4): `flatten`, provenance, `IMG`, map job on a base image | I4 as a property test and on every corpus pass; the final patch, `Declared.tokens` and the stringization rule read `F(n)` unchanged | an edit landing in a copy used twice; straddling edits; provenance lost on merge; any overlay chaining | none |
| I2 | Judge-and-observe in one job; pass driver with `J`, `R` and replay | sweeps per run equal section 5's count in the run summary; a final-gate refutation replays and is listed | observe output of a refuted image reused; replay that keeps a derived edit stale | I1, S1 |
| L1 | Lean-off observer from the directive witness index; identity judge | E2's first bar; `Unknown` lookups never edited; a directive site treated as a unit | a witness edited that was not selected; qualifier written by prediction rather than from the route; identity judge run with rules | B1 |
| L2 | Contract pass, the contraction setting, residue list, leaning-site count beside moved % everywhere moved % is printed | E2's second bar; residue list complete against a second witness query on the final image | a prelude removed from a file with an `Unknown` lookup; residue missing from the summary | L1 |
| M1 | Macro-body edit kind for root names in macro bodies (openings first, then qualifiers) | macro-written openings in the closure move, or each is listed with the expansion that disagrees | an edit to a macro whose expansions disagree; any token boundary decided outside Kiln | S1 |
| G1 | A second transformation on the contract: entity rename as expand / respell / contract, and `passes` in the scripted API | a rename fixture and a two-pass script run through the same driver with no migration code on the path | migration types leaking into the driver; a script able to skip the judge | I2 |
| D1 | Deletions of section 6, one change each | each deletion's closure run matches the previous moved %, residue and wrong | a deletion justified by the slice only | E1 or E2 per row |

## 10. Kiln

No new record is asked for. The design reads what is on Kiln main:

- using-directive witnesses (§18.16.7), for lean-off and for contraction's
  residue;
- lookup routes with directive steps on qualified and unqualified rows
  (§18.16.4);
- identity keys of written-ref rows (§18.12.10);
- the error limit with cut-short units, and diagnostics with written sites
  and instantiation frames;
- parsing through an overlay.

One acceptance check to run against Kiln main before L1 starts (a defect
report only if it fails; it is existing contract, so the freeze rule is not
engaged):

```cpp
namespace mason { struct X {}; void f(X); namespace sys { struct Y {}; } }
namespace llvm  { using namespace mason; }
namespace mason { using namespace llvm; }      // a cycle of directives
llvm::X a;                                     // witness of the first directive
llvm::sys::Y b;                                // the component `sys` is the witness
using namespace llvm;
X c;                                           // route: two directive steps
template <class T> struct S {
  llvm::X m;                                   // non-dependent, in a template
  void g(T t) { llvm::f(t); }                  // definition-time candidate
};
```

Expected: the query for each bridge directive answers `Exact`, lists these
five lookups, and terminates on the cycle. `Unknown` on any of these shapes
makes lean-off leave real residue and is worth a report.

## 11. What the probe's pending result would resize

The probe's next head steps a site back when no pin is available and pins
the subject of a stepped-back site the judge refutes, with no bridge.

- If that run publishes at 90% or more: the bridge is not needed for this
  closure's bar. S1, S2, J1 and I1 stand as written; B1, L1 and L2 become
  the answer to the two-sided production case and to residue, and move
  behind S2. E0 is still worth its hour, because the production case has
  permanent members on both sides.
- If `stepped_back` pins cascade as round 2's pins did: the bridge is the
  critical path, as written.
- The per-class counts order the work inside S1 and S2: a class with
  hundreds of sites at rung 0 says which rung (rooted respelling, wrap,
  forwarder) to build first; a class with none says which repair generator
  can be deleted instead of kept.
