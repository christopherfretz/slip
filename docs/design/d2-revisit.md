# D-2 revisit: boundary forwarders that certify where they are written, and a loop that cannot lose

2026-12-14. Design revisit after package -208 (D-2a) failed its bar on both
targets. This document is the design. It replaces sections "Anchors",
"Certification" and "Packages" of `d2-forwarders-plan-2026-12-14.md`; the
direction (the direction document: D-1 judge, D-3 residue, D-2
forwarders advertised and proven) stands.

Evidence used: readback `6518a5991:evidence/208a-readback/README.md`; step 0
census `cefaf503c:evidence/208-d2a-stage0/`; the four stores
(`probes/208a-{slice,support}-{on,off}-store`, extracted under
a scratch build directory); -208 at `6ea71191d`; Kiln at `6c57c29bc`
(pinned) and `origin/main` `4ec98fc9e`; corpus text of the failing offsets.

Numbers at the start: slice OFF 1417/2837 = 49.9% (4 rounds, accepted), ON
1428 planned only = 50.3% (14 rounds, refused, 0 forwarders left);
SupportTests OFF 1408/3889 = 36.2% (7 rounds, accepted), ON 1425 planned
only = 36.6% (14 rounds, refused, 0 forwarders left). `wrong` 0 everywhere.

## 0. Decisions in one page

1. **The bridging unit is a name, not a pair**: (namespace N, function name
   f, direction). A forwarder restores, on the other root, exactly the
   pre-image lookup table of N for f at the same textual points (the
   *mirror invariant*, 2.1). Kind-35 pairs and S4 ADL holds are *demands*
   on a name bridge; they are not anchored themselves.
2. **Placement is candidate-side, always** ("A-next"): the using-declaration
   is written at the first wrap seam after the forwarded declaration, in
   the forwarded declaration's own file. -208's holder-side A-lead is
   removed. This deletes `not_declared_before` (370 / 617 pairs) and most
   of `no_anchor` (237 / 348) as classes, because the target is declared
   immediately before the forwarder in every reader, whatever the include
   order.
3. **What "declared before and visible" means is a Kiln record**
   (introduction rows, request K-1), not Slip's reading of run keys. -208
   took a `friend` declaration inside a class for a visible declaration
   (`wrap` in Error.h, `operator<` in Alignment.h): 46 + 15 + 7 slice
   observers and 88 + 20 SupportTests observers failed with "no member
   named".
4. **Proof stays C-post**: the verify parse of the exact emitted image is
   the certificate at the exact emitted point. Three of -208's verify
   checks were wrong for a name-based using-declaration and are replaced
   (2.4): shadow chains made only of declared forwarders are accepted,
   "requested set equals actual set" becomes "actual set is inside the
   mirror set", and a missing *route* record is a reporting gap, not a
   refusal. A reader broken somewhere else no longer refuses every
   forwarder it reads.
5. **Convergence is "floor, then lift"** (section 3): the OFF loop runs
   first and its accepted image is committed; the forwarder loop runs
   second with its own state and its own judge budget; the result is the
   accepted image with the most movers. ON below OFF is impossible by
   construction, not by tuning. Inside the lift, a failed forwarder puts
   back the tie it replaced and nothing else from that judge pass is
   thrown away.
6. **Plan-time prediction is a Kiln feature** (synthetic using-declarations
   in the namespace counterfactual, K-2). It is not needed for
   correctness; it removes judge rounds and lets `admit_moved` see
   forwarders. It is the one piece of novel Kiln design.
7. **Honest ceiling**: D-2 alone takes the slice to the mid or high 80s and
   SupportTests to roughly 62-72%. SupportTests is capped by pins as much
   as by ties (613 after OFF's first plan, 643 after ON's first plan with
   only 1028 stayers, 824 at OFF's end: 21% of owned). The 90s need the
   pin levers of 5.3 as well.

## 1. Why the census over-predicted

The census (step 0) promised slice 89.28% (B1) and SupportTests 56.83% (B1)
to 71.59% (B2). The real loop's best fold was 2013/2837 = 71.0% (slice,
round 2) and 2861/3889 = 73.6% (SupportTests, round 1, with 643 pins not
yet folded), and both decayed to the floor. Seven assumptions failed. Counts
are pairs reinstated over the whole run unless marked "statements".

| # | Assumption in the census | What happened | Slice | SupportTests |
|---|---|---|---|---|
| A1 | A lead anchor in the holder's file is valid when one overload is declared before it in the readers the census looked at | The real rule needed every reader of the holder's file to have a moved overload before the anchor. `not_declared_before`, e.g. `using ::mason::hash_value;` at ArrayRef.h@16576 | 370 | 617 |
| A2 | Every bridge has an anchor (38 / 125 unanchorable requests were left cut anyway) | Lead needs exactly one W1 run containing the holder; trail needs an existing eligible run. `no_anchor`, e.g. FormatProviders.h@4687 (`write_hex`, `write_integer`), ADL.h@2285 (`adl_begin`) | 237 | 348 |
| A3 | A run that carries the candidate's key declares the candidate visibly | A `friend` declaration puts the key in the class's run but is invisible to qualified lookup. `using ::llvm::wrap;` at Error.h@10870 (line 330, right after `class Error`; the namespace-scope `wrap` is near the end of the file), `using ::llvm::operator<;` at Alignment.h@4148 and APInt.h@73572 | 46+15+7 observers (round 5) | 88+20 observers (round 6) |
| A4 | A placed forwarder certifies | Verify refused well-formed forwarders: shadow chains (6 / 3 statements: `byte_swap` at Endian.h@1644/@2933/@4032, `cast_if_present` both ways in Casting.h), unknown routes (11 / 10: `map_iterator`, `checkedAdd`, `checkedMul`), route missing one shadow (1 / 1: `getSwappedBytes`, `operator*`), receipt only (15 / 12: `SaturatingAdd`), no determinate key (0 / 2: `parallelFor`, `operator==`) | 33 statements | 28 statements |
| A5 | A judge verdict is about the forwarder | A reader broken elsewhere refused every forwarder it read: slice round 8, 44 statements, all with observed shadows (26 exact, 18 supersets), six observers at `YAMLParser.h:437:72 expected ')'`; SupportTests round 11, 18 statements (15 exact, 3 supersets), `YAMLParser.cpp:608:6 reference to 'yaml' is ambiguous` in every attempt | 44 statements (194 pairs) | 18 statements (31 pairs) |
| A6 | One counterfactual fold stands for the loop | The loop never finished a judge: 4 passes, `cert.post` 0, blinded 1256 / 829 (OFF: 1 / 2 passes, 632/632 and 857/857 C-post, 0 refuted). A forwarder-failure pass returned before repairs and confirmations were kept (648 slice sites in round 11; 851, 851, 853 SupportTests sites in rounds 9-11). Rounds that reinstated took no pins. Rounds 12-13 reinstated everything left without an attempt (29 / 31 pairs), and 55 / 80 statements vanished with no reinstatement recorded | whole run | whole run |
| A7 | OFF's converged pins (213 / 823) are the pins of the ON world; kind 35 is the only spine | ON took other and more pins (slice 280, SupportTests 929); with kind 35 cut, S4 became the spine (slice ON final: `S4:adl:h_reach` 295 stayers, `S6:pin` 278). B2 for SupportTests (2784) also cut kind-7 rows that -208 never implemented | - | - |

Reading of the table:

- A1 + A2 are one design error: **anchoring at the holder**. Where the
  holder sits says nothing about what is declared before it in each reader.
  They prevented emission for 110 of 189 requested candidates in slice
  round 2 (484 pairs in that single fold: 119 `no_anchor`, 365
  `not_declared_before`), which is why the best fold was 71% and not 89%.
- A3 is a **second reader**: Slip decided visibility from its own run
  index. It produced hard errors in up to 88 readers, and each such error
  blinded ordinary sites in those readers.
- A4 + A5 are **certification errors in Slip's verify projection**
  (`slip_digest/src/forwarders.rs`: `shadow_named(shadow).is_some()`
  refuses a chain; `Image::refusals` falls back to refusing on incomplete
  reparse coverage). Of the 85 slice statements the judge flagged, 44 were
  A5, and of the remaining 41 only the A3 ones (a handful of statements)
  were ill-formed C++.
- A6 is why ON ended at the floor instead of somewhere between: the
  ordinary D-1 judge that carries OFF (632 and 857 certificates) never
  delivered a single certificate in ON.
- A7 is why even a perfect D-2a would not have matched the census: the
  number assumed pins that the forwarder world does not have, and a spine
  (S4) that D-2a does not cut.

What the census did get right: the tie structure. With OFF's pins and every
kind-35 row with an eligible route cut, the largest remaining slice
component is 23 keys (seeds yaml::Input/Output/IO). That prediction is
still the first fold of the lift stage (3.2) if bridges place.

## 2. Forwarder model

### 2.1 The object and its invariant

A **name bridge** is `(N, f, dir)`: N a namespace path under the migrated
root (possibly empty), f an identifier or operator-function-id naming only
functions and function templates in N, dir either *old* (movers of f made
visible in `::llvm::N`) or *new* (stayers of f made visible in
`::mason::N`).

A bridge is **demanded** by a tie row whose two ends are on different sides
in the candidate partition: a kind-35 row (holder H, candidate E named f in
N) or, from package 3, an S4 row (type T, function E found by ADL in N). The
bridge's **forwarded entities** are the demanded E. A bridge is one object
whatever the number of rows (slice round 2: 57 names carried 347 bridged
sites).

**Mirror invariant.** For every reader and every point p of the post-image,
the set of functions that name f denotes in `::llvm::N` (respectively
`::mason::N`) at p, shadows resolved to their terminal entities, is a
subset of what f denoted in `::llvm::N` at p in the pre-image, mapped. It
holds when:

- (M1) every using-declaration Slip writes names the same N on the other
  root (`namespace llvm::N { using ::mason::N::f; }` or the reverse) and
  nothing else;
- (M2) the destination root has no resident f in N (an entity that was in
  `::mason::N` before the migration): static limit `DestinationResident`;
- (M3) text order is kept (true for in-place wrapping).

Why this is the right invariant: a using-declaration is name-based and
brings whatever f is visible at its point, not the entities Slip asked for.
Under M1-M3 "whatever is visible" is always inside the pre-image set, so:

- a call whose pre-image winner X is in the post-image set keeps X: the
  best candidate of a set is the best candidate of any subset containing
  it. A forwarder can therefore never change a site that verified without
  it; it can only add back candidates the pre-image had;
- the same statement serves ordinary lookup (kind 35) and ADL (S4): both
  consult N's table;
- "requested entities equal actual shadows" is not a meaningful check and
  is dropped (it refused 18 + 3 supersets, e.g. `operator!=`, `operator*`
  at APInt.h@73572 and `support::endian::read` at Endian.h@2194/@15000).

Verify keeps the last word: the outcome tier still compares every callee,
type, specialization and value at every site. The invariant explains why
those comparisons pass; it is not a substitute for them.

### 2.2 Placement: A-next

For each forwarded entity E of a bridge, Kiln supplies **introduction
rows** (K-1): the redeclarations of E that are lexical members of N in
owned, directly written text, are found by qualified lookup `::root::N::f`
at their own end, and are the first visible declaration of E in at least
one reader. A friend declaration is not an introduction. A declaration
reached through an existing using-declaration is not an introduction
(2.5).

For each introduction D, the forwarder goes at the **first wrap seam after
D**: the end of the maximal same-side run that contains D, in D's file.
That seam is one of:

- a W1 cut (the chain is closed and reopened for the other root): the
  using-declaration is the first statement of the reopened other-side
  chain;
- the end of an opening whose last run contains D: Slip closes D's chain
  before the original closing brace and reopens the other root's chain
  holding only using-declarations (a *forwarder segment*); the original
  brace closes it.

```cpp
// pre-image                      // post-image (E moves, H stays)
namespace llvm {                  namespace mason {
template <class T> int E(T);      template <class T> int E(T);
template <class T>                }
int H(T t) { return E(t); }       namespace llvm {
}                                 using ::mason::E;        // A-next for E
                                  template <class T>
                                  int H(T t) { return E(t); }
                                  }
```

One using-declaration per `(seam, N, f, dir)`, however many entities and
rows it serves. Both directions use the same rule.

Properties, each by construction rather than by a check in Slip:

- **Target visible**: D is declared immediately before in every reader of
  the file. `not_declared_before` cannot occur.
- **Early enough**: other-side text cannot occur between D and the end of
  D's run, so every other-side holder that saw D in the pre-image sees the
  forwarder. Include order does not matter.
- **Anchor exists** whenever W1 can cut there. W1 already asks Kiln
  `placement_admissible` for cuts; the forwarder segment at an opening's
  end asks the same query at the offset after the last member. A refusal
  is the typed limit `NoSeam` with Kiln's `PlacementReason`.
- **Redundancy is legal**: a later introduction of the same entity in
  another file gets its own forwarder; duplicate using-declarations at
  namespace scope are allowed. K-1's `first_in_some_reader` flag prunes
  the ones that are never first (a definition in a `.cpp` after the header
  declaration).

Known gap, counted not hidden: a point of instantiation inside D's own run
(after D, before the seam) whose ADL needs the *other* root's N to contain
D. The forwarder is not yet declared there. Verify sees it as an ordinary
site difference; the site takes the ordinary path (ladder, pin). Counter
`forwarders.poi_before_seam`.

Holder-side anchors return only in package 6 (fixed endpoints: the
candidate is in a read-only header, so its file cannot be edited), and
only with a per-reader Kiln certificate (K-2).

### 2.3 Static limits (the bridge is refused at fold time; the tie returns)

| Limit | Meaning | Source of the fact |
|---|---|---|
| `NoIntroduction` | E has no introduction row (friend-only, block-scope, macro-spelled) | K-1 |
| `NoSeam` | W1 cannot cut after D, or Kiln refuses the placement | `placement_admissible` |
| `UnnamedNamespace`, `InlineNamespace` | N has an unnamed or inline segment | extract |
| `DestinationResident` | M2 | extract (already in -208) |
| `NotFunction` | f also names a type, variable, alias or namespace in N on either side | K-1 (`name_kinds`) |
| `ThroughUsing` | the row's route passes an existing using-declaration or directive (slice census: 537 held rows; SupportTests 1119) | Kiln routes; lifted in package 3 (2.5) |
| `Unkeyable` | E has no determinate comparison key (`parallelFor`, `operator==` at ArrayRef.h@20819) | extract, at fold time instead of in the judge |
| `LegacyFact` | summary predates the records | as -208 |

`NotDeclaredBefore`, `NoAnchor` (holder form) and `PostImage` (as a
catch-all) are retired. A judge refutation records the typed reason of 2.4.

### 2.4 Certification at the emitted point (C-post), and what counts as a refutation

The verify parse of the exact image is the proof. For each forwarder
statement S and each reader R that reads S's file, Kiln's AST gives the
using-declaration, its shadows (`Ast::using_shadows`), each shadow's target
(`using_target`), and whether the target is itself a shadow
(`shadow_named`) or hidden (`shadow_hider`). The per-reader verdict:

- **Proved**: S parsed; it has at least one shadow; every shadow's chain
  ends, through steps that are each a *declared forwarder* (V1) or, from
  package 3, a pre-image using-declaration unit (V2), at a function or
  function template that is a mapped pre-image member of N (so M1-M3 hold
  in this reader); no shadow is hidden; no diagnostic has its location or
  a note inside S's bytes.
- **Refuted(reason)**: `NamesNothing` (diagnostic at S), `Conflict`
  (diagnostic at S or naming S in a note), `OutsideMirror` (a chain ends at
  an entity that is not a mapped pre-image member of N), `NotFunction`,
  `Hidden`.
- **Unobserved**: R did not record S (R stopped before it).

Statement verdict in a judge pass: Refuted if any reader refutes; else
Proved if at least one reader proves; Unobserved readers do not refute.
At final acceptance the ordinary rule already requires every reader clean,
so every reader of S's file then observes S: acceptance requires Proved in
**every** such reader. Leniency exists only in intermediate passes, where
it costs nothing: no image is emitted from them.

Changes against -208, each with the readback class it removes:

- **Chains are accepted.** Two bridges of one name in opposite directions
  (a split overload set) make each using-declaration bring, besides the
  other side's functions, a shadow of its own side's functions. That is
  well-formed (a using-declaration that names an entity already in the
  scope does not conflict; clang's `CheckUsingShadowDecl` returns on the
  equivalent declaration; GCC treats it as already present). A chain whose
  terminal is in S's own namespace is a no-op. Removes "direct visible
  shadow refused" (6 / 3 statements). Package 2 opens with this repro
  under clang 19 and GCC before anything else; if either compiler rejects
  it, the fallback is a *name tie* (all same-name functions of N stay on
  one side), which is far smaller than a kind-35 tie.
- **Subset, not equality.** Removes the superset cases and, as far as the
  readback shows, "receipt only" (15 / 12: `SaturatingAdd` at
  MathExtras.h@23434 and @24170, where the second statement sees both
  overloads).
- **Routes are advertisement.** `using_declaration_routes` answering
  `Unknown` (or omitting a shadow) no longer refuses. The site is still
  compared by outcome. It is counted in `forwarders.sites_unlisted`, which
  K-3 drives to zero. Removes "route unavailable" (11 / 10) and "route
  omitted shadow" (1 / 1) as refusals.
- **Blame needs typed evidence.** A reader with a diagnostic elsewhere
  refutes nothing. Removes A5 (44 / 18 statements).

Advertisement (the operator's condition): `forwarders.tsv` in the store and
the summary list every statement (file, offset, direction, N, f, entities
brought with chains, readers, bridged sites listed, sites unlisted), and
the totals `declarations`, `names`, `entities`, `entities_pct_owned`.

### 2.5 Shadows and existing using routes (package 3)

A row whose candidate was found through a pre-image using-declaration U in
N (`using support::endian::read;` style) is today a `ThroughUsing` limit.
The same statement form bridges it: `namespace llvm::N { using
::mason::N::f; }` written at the seam after U brings U's shadows, and the
chain ends at U's pre-image target. It needs verify rule V2 (a chain step
may be a pre-image using-declaration unit whose own target matches the
pre-image) and K-1 rows for using-declarations (`kind: Using`). M1-M3
still hold: the terminal entity was in N's table at that point in the
pre-image. Using-directives stay a limit (ADL ignores them and their reach
is not N's table).

### 2.6 Operators and ADL through a forwarder

- **Operator names**: `using ::llvm::operator<<;` is an ordinary
  using-declaration of an operator-function-id. Hidden friends never need
  one: they travel with their class. The -208 failures with operators were
  all A3 (friend-only taken for visible).
- **ADL (S4 rows, kind 7)**: T on one side, E (found by ADL in N) on the
  other. ADL searches the associated namespace of T's new home; a
  using-declaration there is honoured (using-directives are not). The
  bridge `(N, f, dir)` with E forwarded is the same statement as for kind
  35, placed after E's introduction. With types on both sides the
  associated set contains both `llvm::N` and `mason::N`; the same function
  reached twice is one candidate.
- **Evidence**: at each bridged site Kiln's `using_declaration_routes` /
  `spec_using_declaration_routes` say which shadow carried the binding
  (`Selected{binding, adl}`, `Definition{candidates, open}`,
  `AdlUsingRoutes`). They feed the advertisement. The proof is the outcome
  comparison.
- **Point of instantiation**: 2.2's known gap applies; it is the only
  place where a well-placed forwarder is too late.

### 2.7 How Kiln answers each question

| Question | When | Kiln record or query | State |
|---|---|---|---|
| Where is E visibly declared, per file? | extract | K-1 introduction rows | **new, small** |
| May text be written at this seam? | plan | `placement_admissible(ast, sm, pp, file, offset)` -> `Placement{opening, prev, next}` / `PlacementReason` | exists |
| Will this using-declaration be well-formed here and bring what? | plan | K-2 `forwarder_admissible` on a session with synthetic using-declarations | **new, novel** |
| What do other plan-time lookups see with forwarders written? | plan | K-2: the same counterfactual, through `RequalSession` | **new, novel** |
| Did it parse, and what did it bring? | judge / verify | `using_shadows`, `using_target`, `shadow_named`, `shadow_hider`, diagnostics with locations and notes | exists; K-4 confirms chain semantics |
| Which sites went through it? | verify | `using_declaration_routes`, `spec_using_declaration_routes`, `AdlUsingRoutes` | exists, incomplete: K-3 |

Slip computes none of these answers. Slip's own part is set arithmetic on
keys Kiln returned (is this terminal a mapped pre-image member of N).

## 3. Convergence

### 3.1 Why a single loop cannot promise ON >= OFF

For a fixed pin set P the stay set is a least fixed point over tie edges,
so removing edges shrinks it: Stay(P, bridges) is inside Stay(P, none).
But pins depend on the image of the previous round, and the images differ
from round 2 on. ON took 280 / 929 pins where OFF took 204 / 824. No rule
inside one loop bounds ON's pins by OFF's. The guarantee therefore has to
be structural.

### 3.2 Floor, then lift

- **Stage F (floor)**: today's loop with forwarders off, unchanged, with
  its own budgets. Its accepted image I_F is committed to the store
  (`stage: floor`). If F ends without an accepted image, the run ends as
  it does today and no lift is attempted.
- **Stage L (lift)**: forwarders on, from round 1, with empty pins and its
  own state (pins, reinstated bridges, directive fallbacks, ladder rungs)
  and its own budgets. It reuses F's survey and extract. It ends with an
  accepted image I_L or with none.
- **Result**: the accepted image with the most movers; on a tie, the one
  with fewer forwarders (so I_F). The summary reports both stages:
  `floor.moved`, `lift.moved`, `lift.stop_reason`, `result.stage`.

Why L starts fresh and not from F's pins: F's pins are mostly artefacts of
the giant component (slice: 42 pins in round 1 with 2834 of 2837 moving,
204 at the end; SupportTests 613 after round 1, 824 at the end). Starting
from them caps the lift at 92.8% (slice) and 78.8% (SupportTests) before a
single tie is counted. For SupportTests the gain from a fresh start is
unproven: ON's first plan already took 643 pins.
Package 1 measures the from-floor variant once (`--lift-from floor`) so
the choice rests on a number.

Cost: one more loop per run (slice OFF plan phase 656 s of 815 s; survey
is shared). F and L share nothing mutable, so they may run concurrently on
large machines; package 1 runs them in sequence. A floor with identical
inputs is reused from the store.

### 3.3 Inside the lift: what a failed forwarder does

A forwarder does not replace a pin. It replaces a set of tie rows. Failure
gives the rows back:

1. **Fold time** (static limit, or K-2 refusal once adopted): the bridge is
   reinstated inside the same fold (the existing `RetryForwarders` loop).
   No judge pass is spent.
2. **Judge pass, statement Refuted**: the bridge is reinstated with the
   typed reason, and the pass continues to its normal end:
   - ordinary verdicts are recorded for every site not *blamed on a
     forwarder*: confirmed sites keep their rung, refuted sites advance,
     repairs (`judge_pairs::repairs`, directive fallbacks) are applied.
     The early `return Ok((None, counts))` after
     `forwarder_refusals` in `judge.rs` is removed;
   - a site is blamed on a forwarder when it is a listed bridged site of a
     refuted statement, or when it is blinded and every diagnostic of its
     blinding readers lies in a refuted statement's bytes. A blamed site
     keeps its rung and is neither confirmed nor pinned this round;
   - ordinary pins of unblamed sites are taken in the same round. The rule
     "a round that grows fallback takes no pins" (`fallback_grows`) is
     removed.
3. **Unattributed diagnostic** (a reader has a diagnostic at unchanged
   bytes, not in an edit and not in a forwarder; `yaml` at
   YAMLParser.cpp:608): first the existing repairs get their turn (they
   never ran in -208). If a full round changes no state and the diagnostic
   persists, reinstate the bridges with a statement or a bridged site in
   the diagnosed file; if there are none, all bridges whose statements the
   diagnosed reader reads; if there are none, the lift stops with
   `lift_blocked`.
4. **No unattempted mass reinstatement.** `pending_pairs()` as refusals
   (rounds 12-13 of -208) is removed. A statement that no pass has judged
   is judged by the final verification, which always runs on the exact
   final image.
5. **Final verification refutes a statement**: reinstate, re-fold, verify
   again. Each iteration removes at least one bridge.

### 3.4 Judge budgets

- F and L each get the full `--judge-rounds` (default 4) for D-1 ladder
  passes. They no longer share one run-wide counter (`driver.next_round -
  FIRST_JUDGE_ROUND`).
- A lift pass that refutes at least one statement is charged to
  `--forwarder-rounds` (default 6) instead of `--judge-rounds`: such a
  pass changes the basis, so charging it to the ladder is what starved D-1
  in -208 (4 passes, 0 certificates). Its ordinary verdicts are a bonus.
- When `--forwarder-rounds` is exhausted and a pass still refutes: the
  refuted bridges are reinstated, and so is every bridge with a statement
  that has never been Proved in any pass. Proved statements stay.
- Final verification is not a judge pass and is never skipped.

Expected use: with A-next and K-1 the refutations are the residual classes
(conflicts, POI gap), a few statements; with K-2 they should be zero. -208
used four failing passes with three systematic error classes in play.

### 3.5 Termination and the monotonicity argument

- **Termination of L**: the state (pins, reinstated bridges, directive
  fallbacks, rungs) is finite and every round that does not accept grows
  it or advances a rung (bounded per site). `--max-rounds` still caps it;
  at the cap L ends without an image.
- **ON >= OFF**: the result is the maximum by movers over the accepted
  images of the run, and I_F is one of them whenever OFF converges. If L
  fails in any way (cap, `lift_blocked`, kill line), the result is I_F,
  byte-identical to a forwarders-off run.
- **`wrong` stays 0**: only accepted images are candidates; I_L is
  accepted by the same final verification as I_F, plus Proved in every
  reader for every statement. Selection adds no unverified bytes.
- **Degenerate case**: all bridges reinstated makes L an OFF loop on its
  own pin path; if that path ends lower than F, F wins.

## 4. Kiln requests

Priority order: K-1, K-4, K-3, K-2. K-1 blocks package 2. K-4 is a
confirmation with a test. K-3 completes the advertisement. K-2 is the only
novel design and blocks only package 4 and 6. Each brief below is
self-contained for the Kiln side.

### K-1 Introduction rows (not novel: packaging of existing facts)

Per unit, for every function or function template E that is a member of a
named namespace N (and, with `kind: Using`, every using-declaration in N),
one row per redeclaration:

```
Introduction {
  entity: DeclId,            // E (canonical)
  decl: DeclId,              // this redeclaration
  namespace: DeclId, name: DeclName,
  file, begin, end,          // spelling extent; None when macro-spelled
  visible: Visible,          // Member | FriendOnly | BlockScope | MacroSpelled
  first_in_unit: bool,       // no earlier Member redeclaration of E in this unit
  name_kinds: NameKinds,     // what else the name denotes in N at `end`
}
```

`visible == Member` must mean: Kiln's own positional qualified lookup of
`::...::N::name` at `end` (`NamespaceLookupAt::lookup(at, opening, path,
rooted = true, name, ..)` with `NsCounterfactual::NONE`) finds this
declaration. Slip aggregates `first_in_unit` over readers.

Repro (Error.h `wrap`, Alignment.h `operator<`):

```cpp
namespace llvm {
struct Error { friend int wrap(Error); };            // row: FriendOnly
struct Align { friend bool operator<(Align, Align); };// row: FriendOnly
// here ::llvm::wrap and ::llvm::operator< name nothing
template <class T> int holder(T t) { return 0; }
int wrap(Error);                                     // row: Member, first_in_unit
bool operator<(Align, Align);                        // row: Member, first_in_unit
int wrap(Error) { return 0; }                        // row: Member, not first
}
```

Returns for `wrap`: three rows with the `visible` values above. Slip writes
a forwarder only after a `Member` row.

### K-4 A using-declaration that names, through a shadow, a function of its own namespace (confirmation; novel only if Kiln rejects it today)

```cpp
namespace llvm { namespace support { namespace endian {
template <class T> T byte_swap(T v, int e);          // stays
}}}
namespace mason { namespace support { namespace endian {
using ::llvm::support::endian::byte_swap;            // (1)
template <class T> T byte_swap(T v);                 // moved
}}}
namespace llvm { namespace support { namespace endian {
using ::mason::support::endian::byte_swap;           // (2)
inline int f() { return byte_swap<int>(1, 0) + byte_swap<int>(1); }
}}}
```

Expected: no diagnostic. (2) has a shadow for the moved template and a
shadow whose `shadow_named` is (1)'s shadow and whose terminal
`using_target` is llvm's own `byte_swap`; the latter adds no binding and
is not a conflict. Both calls in `f` resolve. Same shape for
`cast_if_present` (Casting.h@27686 and @28285). Asked: confirm, state it in
`spec/ast.md`, add the test, and give a terminal-target accessor so Slip
does not walk chains by hand (`using_terminal(shadow) -> (DeclId, steps:
Vec<DeclId>)`).

### K-3 Routes through forwarder shadows are complete

`using_declaration_routes` / `spec_using_declaration_routes` answer
`Unknown(NoBinding | MissingOrigin | Unkeyable)` or omit a shadow at sites
whose binding goes through a using-declaration. Three repros:

```cpp
// (a) dependent call, definition-time set through a shadow: map_iterator
//     (STLExtras.h@13292), checkedAdd / checkedMul (CheckedArithmetic.h@2640)
namespace mason { template <class I, class F> int map_iterator(I, F); }
namespace llvm {
using ::mason::map_iterator;
template <class R, class F> int map_range(R r, F f) { return map_iterator(r, f); }
inline int g() { return map_range(1, 2); }
}
// expected at the call inside map_range<int,int>:
//   Definition{candidates: [Ok(binding via the shadow)], open: false}; today Unknown

// (b) overload set: every shadow listed: getSwappedBytes (SwapByteOrder.h@2205)
namespace mason { namespace sys {
inline unsigned char getSwappedBytes(unsigned char c) { return c; }
inline short getSwappedBytes(short c) { return c; }
}}
namespace llvm { namespace sys {
using ::mason::sys::getSwappedBytes;
template <class T> void swapByteOrder(T &v) { v = getSwappedBytes(v); }
inline void h() { short s = 0; swapByteOrder(s); }
}}
// expected: Definition{candidates: 2 bindings}; today one shadow is missing

// (c) operator, ordinary route through a shadow plus ADL: operator* (APInt.h@73572)
namespace llvm { struct APInt {}; APInt operator*(APInt, unsigned long); }
namespace mason {
using ::llvm::operator*;
template <class T> T twice(T a) { return a * 2ul; }
inline ::llvm::APInt k(::llvm::APInt a) { return twice(a); }
}
// expected: the shadow listed as a definition-time candidate and
// adl: AdlUsingRoutes::Known (found directly in llvm); one candidate, two routes
```

Also asked: a diagnostic whose candidate notes include a declaration found
through a shadow names the using-declaration (`DeclId`), so blame (3.3)
rests on a record.

### K-2 Synthetic using-declarations in the namespace counterfactual (novel design for Kiln)

Today `using_decl_admissible(fe, file, offset, path, entity)` (WP-5215)
certifies one using-declaration for one entity against the unit as it is
(`NsCounterfactual::NONE`), excludes operator names, and refuses when the
name occurs later (`UnprovedLookup`). `RequalSession::with_split_segments`
(WP-4710) projects the split but knows no statement that is not in the
unit. Asked:

- `NsCounterfactual` gains `synthetic: Vec<SyntheticUsing { file, offset,
  scope: NsPath, qualifier: NsPath, name: DeclName }>`; every positional
  lookup of the session (`NamespaceLookupAt::lookup`,
  `lookup_operator_unqualified`, `adl_lookup`) sees the shadows such a
  statement would introduce at its offset, in the split view (so
  `::mason::N` is the moved segment's namespace).
  `RequalSession::with_forwarders(&[SyntheticUsing])` passes them in.
- `forwarder_admissible(session, &SyntheticUsing) ->
  Result<ForwarderPreview { placement: Placement, brought:
  Vec<(DeclId, steps)> }, ForwarderReason>` with `ForwarderReason`:
  `Placement(PlacementReason)`, `NamesNothing`, `Conflict { with: DeclId }`,
  `NotFunction { decl: DeclId }`, `MacroSpelling`, `Unproved(..)`.
  Operator-function-ids and overload sets are in scope.

Repro (the largest slice root, `hash_combine_range_impl`, 324 keys
downstream):

```cpp
namespace llvm {
template <class T> int hash_combine_range_impl(T, T);            // Moved segment
template <class T> int hash_combine_range(T a, T b) {            // Retained segment
  return hash_combine_range_impl(a, b);
}
}
```

With segments `Moved [impl]`, `Retained [hash_combine_range]` and one
synthetic `{offset: between them, scope: llvm, qualifier: ::mason, name:
hash_combine_range_impl}`: `forwarder_admissible` returns `brought:
[impl]`; the positional lookup at the call finds `impl` through the
synthetic shadow. With the offset moved before `impl`: `NamesNothing`.

What it buys: refusal at fold time instead of in a judge pass;
`admit_moved` and the spelling ladder see the image they will get;
per-reader certificates for holder-side anchors (package 6). It does not
replace C-post.

## 5. Estimates

### 5.1 Per target

| After | Slice (2837) | SupportTests (3889) | Basis |
|---|---|---|---|
| today, OFF | 49.9% | 36.2% | measured |
| package 1 (loop only, -208 placement) | 52-57% | 37-40% | -208's round 5-6 level (59% / 41% planned) less genuine refutations; floor guaranteed |
| package 2 (A-next, K-1, verify rules) | **76-84%**, bar 72% | **48-56%**, bar 46% | census B1 89.3% / 56.8% is the lift's first fold with OFF's pins if all bridges place; minus limits (`ThroughUsing` already held in B1), new boundary pins, POI gap |
| package 3 (S4 demands, using routes) | **84-90%**, bar 82% | **62-72%**, bar 60% | census B2/B3: 90.1% and 71.6-74.0%; slice ON final still had 295 `S4:adl:h_reach` stayers |
| package 4 (K-2 adopted) | same, fewer rounds | same, fewer rounds | no new movers expected; removes judge refutations |

Reasons for the discount against the census: its pins were OFF's (A7);
every new boundary creates crossing sites. The discount is modest because
D-1 certifies those sites when it runs (OFF: 632/632 and 857/857 offered
sites certified post-image, 0 refuted), and because a pin in a bridged
world costs about one entity plus its S4/S7 closure instead of 14.1.

Forwarder volume: slice 104-189 entities (3.7-6.7% of owned), SupportTests
67-264 (1.7-6.8%). Under the 10% kill line, far above the 1% proof line.
Statements are about 1.0-1.5 per entity. The kill line is measured on
distinct forwarded entities over owned, with statements reported beside
it; the earlier plan took the larger of the two, which A-next's one
statement per introduction would trip without any more residue. This
reading of the operator's 10% is a decision for the coordinator to
confirm.

### 5.2 What keeps the slice below the 90s after D-2

- Pins that remain in a bridged world. OFF ends with 202 pinned keys:
  `declarator_placement_unknown` 61, `spell_rejected:admit_image_lookup_failed`
  68, `macro_body` 20, `directive_visibility_unknown` 19, `anchor_unnamed`
  21, `stay_not_honoured` 14. Round 1 has only 42. Lever: none new; the
  lift starts fresh, and what is left is the declarator and directive
  classes, already Kiln-record work.
- `ThroughUsing` rows not covered by 2.5 (using-directives: 2 keys), and
  `PhysicalFriend` 117-126 keys. Lever: physical friend ties are a
  separate design (friend declarations requalified), not D-2.
- S7 primary/dependent ties (195 keys at OFF). They follow their seeds; no
  own lever needed if the seeds move.

### 5.3 What keeps SupportTests below the 90s after D-2 (it will)

SupportTests takes 613 pins from OFF's first plan (2492 movers, the S2
root `llvm::Value` already holding the rest) and 643 from ON's first plan
(2861 movers): a smaller split did not mean fewer pins. OFF ends with 824
(21.2% of owned). D-2 with every bridge placed and OFF's pins reaches
74.0% (B3). The next levers, by pinned keys at OFF's end:

| Class | Pinned keys | Next lever |
|---|---|---|
| `spell_rejected:admit_image_lookup_failed` | 344 (+13 mixed) | triage by Kiln refusal; K-2 for those where the projection lacks the forwarder; the rest are projection gaps to file at Kiln with repros |
| `macro_body` | 229 (+5) | 32 sites pin 234 entities: macro-body edit tiers (T1/T2) and rule M of -177 (about +4.7 points measured) |
| `declarator_placement_unknown`, `directive_visibility_unknown` | 65 + 29 both + 6 mixed; directive alone 18 | Kiln declarator placement records (existing requests) |
| `stay_not_honoured` | 47 (+6) | rule H-F roots: fewer mixed roots once bridges cut the component; re-measure after package 3 |
| `rebuilt` | 29 | generated or rebuilt text; D-3 residue or D-2c |
| `anchor_unnamed`, `unnamed_view` | 25 + 7 | unnamed-namespace views; separate |
| S2 root `llvm::Value` | 1 root; 1,468 of 1,477 round-1 stay keys downstream through kind-35 rows | the bridges cut its closure (that is the census gain); the root itself stays, a forwarder for a type is out of D-2's scope |

So: SupportTests in the 90s is D-2 (about +30 points) plus the pin classes
(about +15 to +20), in that order of certainty. The report must say so
every time; D-2 succeeding does not mean SupportTests is met.

## 6. Package plan (one implementer, in order)

All bars are on accepted images, measured on the hub, with `wrong` 0,
forwarder entities at or under 10% of owned, and both numbers reported
(floor, lift). Forwarders stay behind `--forwarders` (default off) until
package 2's bar is met.

| # | Package | Depends on | Content | Bar |
|---|---|---|---|---|
| 0 | Checkpoint: Kiln requests out, compiler probes | - | Send K-1, K-4, K-3, K-2 (section 4). Run the K-4 repro and the ADL-through-forwarder repro under clang 19 and GCC | both compilers accept, or the name-tie fallback is switched on in package 2 |
| 1 | D-2r-1 loop: floor and lift (on -208's branch, its placement unchanged) | - | 3.2-3.4: stages, committed floor, result selection, separate budgets, `--forwarder-rounds`, pass keeps ordinary verdicts and repairs, pins in the same round, blame rule, unattributed rule, no mass reinstatement; summary fields. Spec `migrate.md` | both targets: run ends accepted; result >= OFF exactly when lift fails; lift expected 52-57% / 37-40%; report `--lift-from floor` once |
| 2 | D-2r-2 placement: A-next | 1, Kiln pin with K-1 (own pin-move package), 0 | 2.1-2.4: name bridges, introduction rows, seams and forwarder segments, static limits, verify rules (chains V1, subset, routes as metric, typed blame), `forwarders.tsv`. Remove A-lead, `NotDeclaredBefore`, reader-coverage witness. Each readback example of section 1 lands as a permanent test | slice >= 72%, SupportTests >= 46%; "no member named" 0; fold-time refusals under 10% of requested bridges; lift accepted on both |
| 3 | D-2r-3 demands: S4 and using routes | 2, K-4 | S4 (kind 7) rows demand bridges; `ThroughUsing` lifted with V2 (2.5); `poi_before_seam` counter | slice >= 82%, SupportTests >= 60% |
| 4 | D-2r-4 plan-time certificate | 3, Kiln pin with K-2 | `forwarder_admissible` at fold time; session `with_forwarders` for `admit_moved` and the ladder | judge-refuted statements <= 2 per target; lift rounds <= floor rounds + 3; moved not below package 3 |
| 5 | D-2r-5 advertisement complete | 2, Kiln pin with K-3 | routes for every bridged site; `sites_unlisted` 0; `--forwarders off|on` and `--max-forwarder-pct` in the residue config | `sites_unlisted` 0 on both targets; numbers unchanged |
| 6 | D-2r-6 fixed endpoints (was D-2d) | 4 | read-only candidate: holder-side anchor with a K-2 certificate per reader, on the real-shape (partial move) target | real-shape moved % up by the bridged share; wrong 0 |

Packages 2 and 5 can overlap in time only through Kiln (K-1 and K-3 are
independent); the implementer works them in the order given. -208 does not
land by itself: package 1 is its fix round and lands with it.

### Stop rules

Kill D-2 entirely (forwarders off, back to the direction document's other
levers) when any of these holds:

1. After package 2, with the lift accepted, the slice gains less than 10
   points over OFF (below 60%) **and** SupportTests less than 5 (below
   41%). Placement is then right by construction and the loop cannot lose,
   so a small gain means ties are not the binding constraint.
2. The lift produces no accepted image on either target after package 2
   and one fix round. That triggers a design revisit, not a third round.
3. A `wrong` traced to a certified forwarder that is not a Kiln defect
   with a repro, or a Kiln defect not fixed in one Kiln round.
4. Forwarded entities above 10% of owned on any target at any package's
   measurement.
5. After package 3 the slice is below 80%: stop D-2 work at that point,
   keep what is landed (it cannot lose), and move the seat to the pin
   levers of 5.3.

Continue signal: package 2 at or above its bars means the model holds;
package 3 is then the largest single step left for SupportTests.

## 7. Open points for the coordinator

- The 10% kill line read on entities, not on the larger of statements and
  entities (5.1).
- Two-direction forwarders for one name are in the design; GCC is the
  production compiler and is probed in package 0 before any code depends
  on it.
- The run costs one extra loop. Concurrent F and L is a later option.
- Not verified here: that `placement_admissible` answers at the offset
  after an opening's last member (the forwarder segment). If it refuses,
  that is a small Kiln request (K-5) and package 2 keeps cut seams only.
