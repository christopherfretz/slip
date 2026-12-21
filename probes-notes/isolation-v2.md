# Site ladders: isolation and attribution, second design

Written 2026-12-21 13:40 ET. A design, not code. It replaces sections B.3
and B.4 of the first ladder convergence design (the cascade
control); B.1 (the ledger identities) stays.

Code read at d2da211b3. Paths below are relative
to `crates/slip_cli/src/migrate_run/` unless they start with `crates/`.
Evidence read: the aarch64 closure run at that head, its per-judgment
ladder evidence file (12 judgments, J0..J11).

Labels: **[measured]** read from that evidence by me; **[reported]** told to
me (x86 host, newer head 1e5d16322, the include-only
fixture); **[code]** read in the source, with file:line; **[inferred]** my
conclusion, not checked by a run.

## 0. The answer in one page

1. The mechanism fails as a mechanism, not in three places. It keeps two
   state machines (site cursors, repair elements) and joins their evidence
   through proxies: "shares a reader with an edited file", "the first
   diagnostic's participants", "the same name", "more votes than before".
   None of these says which image a fact was observed in. Every one of the
   three defects is a fact taken in one image and applied in another.
2. The replacement has one object (a **delta**: a content-identified change
   to the image), one image that is always a judged image (the **control**),
   and one test: *does the control plus this set of deltas reject a reader
   the control accepts?* Proposals are computed only from the control's own
   judgment. Evidence from a rejected trial image is discarded, except by
   one exact reuse rule (same bytes in every file the reader reads).
   Attribution is by image difference first: a reader can only be broken by
   a delta that wrote a file it reads; when exactly one did, that delta is
   charged with no further judgment; otherwise the suspects are bisected.
3. Judgments: `1 + d + 2(1+R)·H·ceil(log2 N) + retreat`, where `d` is the
   longest repair chain of a site, `H` the number of harmful deltas, `N` the
   largest suspect set of one trial, `R` the retry allowance (1). No
   singletons, no control re-judgments, no fresh turns.
4. A delta that makes an already-rejected reader fail differently (defect 3)
   is kept and repaired on top. A delta that breaks an accepted reader is
   refuted; if it also fixed something, it comes back once as one compound
   unit with the repairs its own breakage asks for.
5. Hard pins leave the forward search. They are retreat units, closed over
   their ADL and overload family before any trial, tried after the forward
   fixed point, never in a bundle with other kinds.
6. The end state is a three-tier retreat (site keeps the old spelling behind
   a listed import; a family-closed entity stays; the reader's files are
   withdrawn), built from the rows of the readers still rejected, at most
   three judgments plus one bounded isolation, always ending on an image
   that was judged whole.
7. Of the three patches, 1 (bisecting split) lands as it is.
   Patch 3 (an exhausted site takes its next repair) lands for soft repairs
   only: a hard pin is never the immediate next repair (B.6, rule P0).
   Patch 2 moves the hole and is replaced.
8. **[inferred]** The ladder approach can reach the bar on this closure. At
   J11 the control has 8 rejected readers of 398 with 0 pins, and all 8
   trace to the three protocol defects or to two forward-repair gaps, not to
   something a ladder cannot express. What would refute this is stated in
   D.4.

## A. Diagnosis of the mechanism

### A.1 What the aarch64 run shows [measured]

Twelve judgments, about 75 minutes, never published.

- J0 first image: 8 rejected readers, 144 refuted sites, 576 rows (564 of
  them in one reader, `lib/IR/Function.cpp`).
- J1 bundle of 7 elements: 16 newly rejected readers, none charged.
  J2 control. J3 element 0 alone, accepted. J4, J5 element 3 (the
  `StringLiteral` import, 20 requesters) with 16 "dependents", refuted with
  helped 1, harmed 2. J6 "restored" (reused).
- J7 bundle of 26 elements, 22 of them hard pins: 360 newly rejected
  readers, 1,122 rows; 357 rows are `invalid operands to binary expression
  ('StringRef' and 'StringRef')` in 357 readers, the rest `hash_value`,
  `get_hashable_data`, `std::less<void>`: an ADL family split. Element 52,
  one hard pin of 315 keys requested by the single site
  `using namespace llvm;` in `unittests/Support/KnownBitsTest.h`, carries
  harmed 362. Queue after J7: 27 singletons.
- J8 control. J9 element 4 alone, accepted (refuted sites rose 142 to 201 in
  readers that were already rejected). J10 a new bundle of that one element.
  J11 control: 8 rejected readers, 27 refuted sites, 77 rows.
- J2, J8 and J11 were control judgments and J6 a reused one: three judge
  passes in twelve spent on no new delta.
- `ledger.best` is still J0 (8 rejected, 144 refuted) although J11 is 8
  rejected, 27 refuted.
- 20 of the 21 single-key hard pins queued after J7 (elements 27..46) have
  the **same key**. The same import text exists under 2 or 3 element ids for
  nine entities (`Attribute` 5/55, `MemoryEffects` 6/56/98, `StringRef`
  25/51/96, `LLVMContext` 48/53/93, and five more).
- Elements 57..90 carry birth contexts of 21 to 26 ids: the whole J7 bundle.
- `ledger_skips` names four sites: `Testing/Support/Error.h` 5538,
  `lib/IR/Function.cpp` 31610, one in `lib/Support`, one more. Both sites of
  defect 2 are back at rung 0 of 2 candidates.
- Hard pins 27..46 list `old_spelling_alias: already_tried`; element 52
  lists `namespace_anchor: enclosing_scope`.

**[reported]** The x86 run at the same head shows the same shape: pass 7
wrote 318 pins in a 26-element bundle, broke the same `StringRef` operators
in 357 readers, reverted all, and scheduled 27 singletons out to pass 49 of
a 40-pass budget. Job 13 ended unpublished at 0 of 7,698 after 39 passes.
The stopped x86 run at the head read here had rejected readers
8/21/7/6/7/7/6/366/8/8/8 over its eleven passes and 26 singletons scheduled
to pass 51: the count returns to 8 three times and the control never keeps
a gain. Under V4 below that sequence cannot rise.

**[reported]** The central-type pin cycle is reduced to a fixture and
repeats on both heads: a using-directive's two-key pin separates a type
from its namespace-scope `operator==`, all three readers reject, the pin is
deferred and its forwarder reverted, a new element id takes the identical
retarget, and the same four judgments repeat through a budget of 18. The
twin with the operator as a hidden friend publishes in four judgments.

### A.2 The state variables today [code]

| Variable | Where | What it claims |
|---|---|---|
| Site cursor (rung) | `sweep/cursor.rs` `Memory`, `Ladders` | the write this site uses now |
| `Trace.required`, `.predecessors`, `.context` | `sweep.rs` `step_sites` 739-791 | the rung is valid only while these elements are present |
| `Audit.contexts[(round, origin)]` | `sweep/evidence/birth.rs` 83-191 | the elements "visible" when this site failed |
| `Element.state`, `.birth`, `.requesters` | `sweep/evidence.rs` | trial, accepted, refuted, reverted, withdrawn, unattributed, unavailable, covered |
| `Element.signals.helped`, `.harmed`, `.grew`, `.progress` | `sweep/evidence/own.rs`, `evidence.rs` 593-685 | a vote on the element |
| `Dependent{before, after, parents}` | `sweep/evidence/isolation/dependents.rs` | a site step parked until its parents return |
| `Isolation`, `Frame`, `Control`, `Frozen` | `sweep/evidence/isolation.rs` | stage of the isolation and what to restore |
| `Schedule` | `sweep/evidence/schedule.rs` (`BURST` line 7) | FIFO of groups with deadlines |
| Ledger `Choice{site, write, ctx}`, `Refutation` | `sweep/ledger.rs` 160-192, 491-596 | this write was refuted in this context |
| `Saved` best image | `sweep/baseline.rs` 49, 200, 267 | the image to fall back to |
| Pin schedule, deferrals | `evidence.rs` `decide` 734-782 | when a pin may be tried |

Eleven variables, four of which (`required`/`predecessors`/`context`,
`Audit.contexts`, `Element.birth`, `Dependent`) exist only to say "this fact
was observed in another image".

### A.3 The invariants the protocol needs

- **V1, evidence belongs to an image.** A verdict or a row is a fact about
  one reader in one judged image. It may be used to compare that image with
  the control it was built on, and to propose changes if that image *is* the
  control. It may be carried to another image only when the reader would
  read the same bytes there (B.5, rule E2).
- **V2, attribution is by difference, then by judgment.** A reader's
  regression is charged to a delta only because (necessary) the delta wrote
  a file that reader reads and (sufficient) an image differing from the
  control by exactly that unit was judged, or the reader reads no other
  delta of the trial. Votes, diagnostic participants and names may order a
  search. They never charge.
- **V3, one object, decided once.** Every change to the image is a delta
  with a content identity. One identity has one instance. Its outcome is
  recorded against the control it was judged on.
- **V4, the control never gets worse.** The set of rejected readers of the
  control only shrinks. So the control is always the best image, and there
  is no separate "best".
- **V5, the search is bounded.** A trial of `n` units with `k` harmful ones
  costs at most `1 + 2k·ceil(log2 n)` judgments, never more than `2n - 1`.
- **V6, publication is of a judged image.** Whatever is published was
  judged whole, as that exact image, with every reader accepted.

### A.4 Where today's code breaks them

1. **V1, `capture_birth`** (`birth.rs` 139-145) [code]. For a failed site it
   unions the "visible" elements of *every* reader whose inputs contain the
   site's file. A reader that merely includes the import's header makes the
   import a parent of the site's refutation. This is defect 2. **[reported]**
   The fixture shows it with nothing but an added `#include`.
2. **V1, `project_dependents`** (`dependents.rs` 71-119, the retry at 95-96)
   [code]. When the parents are present again it applies the successor rung
   derived from the bundle image: it replays a refutation in an image where
   it was never observed. `skip_known` (`cursor.rs` 363-409) does the same
   through the ledger; the four `ledger_skips` sites are the result
   [measured].
3. **V2, `judge_subset`** (`isolation.rs` 752-756) [code]. A group that is
   the only root is charged with all harm of the image
   (`inseparable && !harm.is_empty()`), whatever caused it. With (1) and (2)
   this refuted the `StringLiteral` import for an edit the driver itself had
   withdrawn.
4. **V2, `Audit::measure`** (`evidence.rs` 593-685) [code]. Harm is linked
   through the first diagnostic's participants met with the element's keys.
   `own.rs` 91-92 and 111 join by `(scope, name)`. That is a join on a name,
   which the project forbids.
5. **V2, any growth is harm** (`own.rs` 137-140, used at `isolation.rs` 625)
   [code]. One new row at an own site sets `grew`, clears `progress`, and
   `begin_isolation` rejects at once ("direct_or_excess_harm"). 564 rows to
   10 with 8 new ones is "harm". This is defect 3.
6. **V3, `propose_write`** (`evidence.rs` 265-349) [code]. A proposal gets a
   new id unless an import with the same site key has a live owner. A
   refuted, reverted or withdrawn proposal comes back under a new id with a
   clean record. Hence 20 copies of one pin and nine duplicated imports
   [measured], and the four-judgment cycle of the pin fixture [reported]:
   a refutation is remembered by element id, so the identical proposal is
   new every time.
7. **V4, `save_best` is skipped during isolation** (`sweep.rs` 1785-1802
   `continue`s before `save_best` at 1813) [code]. So `best` stayed at J0
   [measured], and a budget that ends inside an isolation has nothing better
   to fall back to. **[inferred]** This is why job 13 published nothing.
8. **V5, `Audit::split`** (`birth.rs` 319-338) [code]. Every "useful" group
   is enqueued alone and only the rest is halved. WP-534's spec text asks
   for exactly this ("enqueue each helpful group first and bisect the
   rest"). The controller bound in `sweep/evidence/bound.rs` (test at 226)
   is `(L+2)(1+changes)+rechecks+1` with `changes <= 6·units+1`: linear in
   the number of elements with a factor of the ladder length. For 27
   elements that is over a hundred passes. This is defect 1.
9. **V5, `try_fresh`** (`isolation.rs` 394-449) [code] removes parked sites
   from the fresh batch, and `remove_failed_children` (`dependents.rs`
   121-168) only sees dependents that made proposals. Parked steps without
   proposals can stay parked for the whole run.

### A.5 The three patches

| Patch | Verdict | Why |
|---|---|---|
| 1. Bisect all groups, no singletons for "useful" ones | **Lands as is** | Restores V5 for independent elements (fixture 28 judgments to 14 [reported]). It is the search of section B with the old oracle. |
| 2. Before charging a sole root, restore the dependents' cursors and judge again; charge the withdrawn edit first | **Replaced** | Both rules are special cases of V1 and V2, bought with one more judgment per sole root. The replay through birth contexts stays, so the next shape (two roots, a dependent without a proposal, a ledger skip) fails the same way. |
| 3. An exhausted site takes its next repair in the same step | **Lands for soft repairs only** | It is rule G3 of section B. Taken whole it offers a hard pin at once, which forces a replan before unrelated spellings have settled; an existing two-reader macro fixture drops from accepted to base_verified [reported]. Rule P0 of B.6 gives the order. |

### A.6 The newer head's `spelling_step` elements [reported]

Head 1e5d16322 turns four rung advances into elements, for exactly the four
`ledger_skips` sites. That is the right object, applied to four sites. It
adds a third representation of a rung beside the cursor and the birth
context, and those elements still enter the FIFO as singletons and pairs.
The design below makes it total: every rung change is a delta, and the
cursor is derived from the control.

## B. The protocol

### B.1 Objects

- **Reader**: one compile command. `inputs(r, I)` is the set of files the
  reader opens when image `I` is judged. `migrate_run.rs` 427-429 already
  collects a reader's inputs from its shards [code]; whether the judge's own
  run records them per image is not verified (package C).
- **Delta**: one content-identified change. Three kinds, one identity rule:
  - `step(site, write)`: the site uses this write. Identity `(SiteId,
    WriteId)` as the ledger already computes them (`ledger.rs` 160-192),
    without the birth ids at 180-185. Rung 0 (no edit) is a write.
  - `insert(anchor, text)`: an import, forwarder, old-spelling alias,
    directive retarget or pair, namespace anchor, wrap. Identity `(kind,
    anchor SiteId, digest of the text)`.
  - `pin(keys)`: entities that stay. Identity: the key set. Only in B.6.
  A second request for an existing identity adds a requester. It never makes
  a second instance.
- **Unit**: the deltas that only make sense together and are never split:
  an old-spelling alias with the step of its site back to the old spelling;
  a directive pair; a pin with its family (B.6). Units are what trials
  contain.
- **Image**: a pin set (which fixes the plan) and a set of units. Its
  identity is the overlay digest with the declared-set digest, as
  `judge.rs` 541 `compare` already takes them [code].
- **Control `C`**: an image with its judgment: per reader the verdict, the
  rows and the inputs. A reader without a verdict counts as rejected.

There are no birth contexts, no parents, no votes. A site's rung is the
`step` the control holds for it.

### B.2 The oracle

For a set of units `T` on control `C`, judge `C+T` and compare per reader:

- **regressed**: accepted in `C`, rejected in `C+T`;
- **improved**: rejected in `C`, accepted in `C+T`;
- **changed**: rejected in both, with different rows.

`PASS(T)` means: no reader regressed. Nothing else enters the verdict.
"Changed" readers are not harm: they could not be published before and
cannot be published now, and their new rows are what the next generation
repairs. This is the answer to defect 3 for a reader that was already
rejected.

Comparing rejected-reader **sets** replaces "helped/harmed per reader".
Row comparison survives in one place only (G4 below: is an insert still
earning its residue).

### B.3 One generation

```
propose(C)            every delta the control's own rows ask for
trial(C, T)           judge C+T
  PASS                C := C+T, and its judgment is the one just taken
  regressed           charge(C, T), then isolate(C, T)
```

Rules of `propose`:

- **G1.** Proposals are a function of the control's judgment and the ledger,
  nothing else. All of them go into one bundle (pins excepted, B.6).
- **G2.** A refuted site gets the next write of its ladder as a `step`.
- **G3.** A site whose ladder is exhausted gets its next **soft** repair
  unit in the same generation (patch 3, without pins; the order of soft
  repairs and pins is rule P0 of B.6). It never drops to "no edit" while
  its subject moves, unless that drop is the old-spelling-alias unit.
- **G4.** An insert whose requesters' rows did not clear when it entered the
  control gets a withdrawal delta in the next bundle. A withdrawal is a
  delta like any other and is judged with the rest.
- **G5.** Refutation memory is keyed by the delta's content (kind, anchor,
  text or keys), never by an element id. A delta refuted against a control
  is proposed again only if the control has since changed in a file read
  by a reader that regressed for it, and at most `R` times (default 1). A
  pin unit is never proposed again: E2 says nothing across plans, so there
  is no condition under which its refutation could have lapsed. Only a
  different key set is a new proposal (P5).

`charge(C, T)`, attribution by difference, costs no judgment:

- For each regressed reader `r`, `S(r)` is the set of units of `T` that
  wrote a file in `inputs(r, C+T)`.
- `S(r)` empty is an error of the run (`regression_without_difference`):
  the reader is run again once; a second regression stops the run. It means
  a premise of E2 is false, and nothing may be published on it.
- `S(r) = {u}`: `u` is refuted, exactly. The reader sees no other change.
- Units in no `S(r)` are not suspects.

`isolate(C, T)`:

```
T := T minus the exactly charged units
if any unit was charged: judge C+T; PASS -> done        (1 judgment)
order the suspects by the number of regressed readers that read them
split the suspects in halves A, B; non-suspects go with A
judge C+A
  PASS      C := C+A; then isolate(C, B) without judging C+B first:
            C+A+B is the image already known to regress
  regressed C := result of isolate(C, A); judge C+B;
            PASS -> C := C+B, else isolate(C, B)
a single unit that regresses is refuted against the control it was judged on
```

Every accepted half is judged as an image, so it becomes the control with
its own judgment. The stages `control`, `restored`, `fresh_turn`,
`dependent_refuted` and `harm` disappear; so do the three judge passes in
twelve spent on controls [measured].

Why two deltas that need each other are safe: the second half is always
judged on top of the accepted first half, and proposals wait for the end of
the generation. A step that needs an import ends in the same control as the
import, whatever the split.

### B.4 A useful delta that breaks an accepted reader

It is refuted: the control must not get worse (V4), or nothing can be
published at the end. If the same judgment shows it improved a reader, the
rows of the readers it broke are requests like any other. The next
generation proposes **one compound unit**: the delta with the repairs those
rows ask for. It passes or fails as a whole. Compounding stops at depth 2.
The rows are valid for this purpose by E2 or because the delta was judged
alone.

So: *keep and repair on top* when the reader was already rejected; *refute,
then offer once with its repairs* when it broke an accepted reader.

### B.5 What evidence may cross images

- **E1, whole image.** Same overlay, declared set and plan: the judgment is
  reused (WP-529, kept).
- **E2, one reader.** Same plan, and every file in `inputs(r, I)` has the
  same bytes in `I'`, and `I'` creates no file: the reader's verdict and
  rows in `I` hold in `I'`. This is the build-system argument (same command,
  same bytes in every file opened), and it is the only way a row leaves the
  image it was taken in. Premises to verify in package C: the judge records
  inputs per judged image; overlays only modify existing files; a reader's
  expected outcomes do not depend on a delta in a file it does not read.
  The `regression_without_difference` check enforces them at run time.
- **E3, exact charge.** A consequence of E2 (B.3).
- **E4, ledger outcomes.** `(delta, control)`: accepted, refuted with the
  regressed readers, or declined (not available on this map). An outcome
  holds on another control only through E2 on those readers; otherwise G5.

Nothing else crosses. In particular a row seen in a rejected bundle is not
evidence about the control or about any sub-image, except through E2.

### B.6 Pins

Three facts decide this. A pin changes the plan, so E2 and the charge by
difference say nothing about it. Pins interact: an entity pinned without
the operators found through it by ADL breaks every use (357 readers on both
hosts [measured], [reported]). And every pin lowers the moved figure.

- **P0, soft before hard.** A repair is *soft* if it only writes text
  under the same plan (a step, an old-spelling alias, a forwarder, a
  directive retarget or pair, a namespace anchor, a wrap). It is *hard* if
  it changes the pin set and so the plan (`hard_pin`, and `co_location`
  where it adds keys [inferred from `physical.rs` 331-341]). The order:
  1. every soft repair that applies to a site is offered as soon as the
     site needs it (G3), all sites in the same generation;
  2. a hard repair is offered for a site only when all three hold: each
     soft repair of that site is decided against the current control
     (refuted, declined or withdrawn as ineffective, by content); the
     site's **old spelling was observed failing in a judged control** (the
     reported "observed base failure"); and no soft proposal is open
     anywhere, because a replan unsettles spellings that have nothing to do
     with the pin;
  3. hard repairs are then tried together, as P3 to P5 say.
  On today's driver the third condition of step 2 reads: no soft element
  in trial or queued.
- **P1.** A pin is never in a forward bundle. `hard_pin` leaves the repair
  order of the forward ladder. Pins are tier 2 of the retreat (section C),
  after the forward search has stopped.
- **P2.** Content identity. Twenty requests for one key are one unit with
  twenty requesters.
- **P3, family closure before any trial.** The unit is the requested keys
  closed under the recorded ties that would split if the keys stayed: the
  rows `Physical::broken` returns under "stays plus this unit" that were
  alive without it, the families `smallest_tie` and `co_location` already
  compute (`crates/slip_reduce/src/fold/physical.rs` 316-341, 345 on)
  [code], and the declarations `close_writes` closes over
  (`sweep/withdraw.rs` 275-345). Iterate to a fixed point. This shapes a
  proposal, as the `co_location` repair does today. It refuses nothing: the
  judge still decides.
- **P4, a size cap.** A unit whose closure is larger than
  `--retreat-pin-cap` (default 1% of owned, 77 entities here) is listed as
  `declined: closure_over_cap` with its size, and its readers go to tier 3.
  Element 52 (315 keys for one using-directive) is such a unit.
- **P5, trial.** All pin units of the retreat form one image, judged whole
  after one replan. If it regresses, units are bisected as in B.3, each
  step with its replan. A unit that regresses alone is grown once by the
  subjects of its own regression rows; the grown key set is a new identity
  and is tried once; then the request is declined. The refuted key sets
  stay in the ledger, so the fixture's cycle ends after at most two pin
  trials per request.

**Can a pin of an entity that shares operators or ADL with unpinned ones be
tried alone, soundly?** The judgment is always sound: it is of an exact
image. What is unsound is concluding anything about another set. Pins are
not monotone: the entity alone fails, its operators alone fail, both
together pass. So an open pin is never tried, a refuted unit says nothing
about a larger one (a different identity with its own verdict), and no
"harmful alone, therefore drop" is ever applied to a member of a family.
When the family of a requested entity is that of a central type, the unit
exceeds the cap and the retreat is by site or by reader instead.

**[reported]** The fixture is this case in the small: the
type pinned without its namespace-scope `operator==` (or the reverse)
rejects every reader, and the hidden-friend twin, where the operator
travels with the type by construction, publishes. P3 makes the first
behave like the second, either by closing the unit over the operator or,
where the record is missing, by the growth step of P5 from the regression
rows. G5 ends the repetition in both cases.

**[inferred]** Whether the recorded rows predict the J7 break is not
checked. Package H starts with that check on the existing evidence:
evaluate `broken` under element 52's keys and expect rows at the `StringRef`
operator uses. If there are none, the missing fact is a Kiln record (K3),
not something Slip works out.

Two things this run shows about where pins come from [measured]: the 20
`StringLiteral`-site pins exist because the import was falsely refuted
(`old_spelling_alias: already_tried`), and the 315-key pin exists because
the namespace anchor was skipped (`enclosing_scope`). With sound charging
neither is proposed.

### B.7 State machine

```
FIRST        judge the first image                      -> C
GENERATION   propose(C); none left, or reserve reached  -> RETREAT
             trial(C, bundle)                           -> PASS | CHARGE
CHARGE       exact charges, judge the rest              -> PASS | BISECT
BISECT       halves, each judged on the control         -> GENERATION
RETREAT      tier 1, tier 2, tier 3 (section C)         -> PUBLISH
PUBLISH      the last accepted image, judged whole
```

A delta is: proposed, in trial, accepted (in the control), refuted (with
its control and readers), declined, or withdrawn by a later delta.

### B.8 Cost

- First image: 1.
- A generation: `1` if the bundle passes. Otherwise `1 + x + 2k·ceil(log2
  n')` where `x` is the number of rounds that ended in an exact charge
  (each removes at least one harmful unit), `k` the harmful units left to
  bisection and `n'` the suspects.
- Generations: at most `d`, the longest chain of one site (its rungs plus
  the repair kinds that apply to it). All sites move in the same generation.
- Total: `1 + d + 2(1+R)·H·ceil(log2 N) + retreat`, `H` harmful units over
  the run, `N` the largest suspect set. Retreat is in section C.

**[inferred]** For this closure: J1 had 7 elements and 2 or 3 harmful ones,
J7's harm was one pin (out of the forward search by P1). A generation
should cost 1 to 4 judgments, and the forward search 10 to 20.

Today's bound has a term linear in the elements times the ladder length;
this one is logarithmic in the suspects and linear only in what is actually
harmful.

### B.9 What is deleted, what stays

Deleted:

- `sweep/evidence/birth.rs`: `capture_birth`, `exclude_missing`, `groups`,
  `split`, `withdraw_orphans`; `Audit.contexts`, `context_readers`,
  `excluded`; `Element.birth`; `Trace.context`, `required`, `predecessors`;
  the birth ids in the ledger context (`ledger.rs` 180-185).
- `sweep/evidence/isolation/dependents.rs`, whole.
- `sweep/evidence/isolation.rs`: the stages other than a trial; `try_fresh`,
  `Frozen`, `restore_for_fresh`, the vote clause of `judge_subset`.
- `sweep/evidence/schedule.rs`, whole (FIFO, `BURST`, deadlines), and the
  pin schedule.
- `sweep/evidence/own.rs`, whole; `helped`, `harmed`, `grew`, `progress`,
  `useful`, `deferred`; the harm linking in `Audit::measure`; the pin
  deferral in `decide`.
- `sweep/evidence/advance.rs` (provisional advances).
- `sweep/baseline.rs` `save_best`, `select_best`, `select_at_limit`,
  `restore_best`: the control is the best image.
- `cursor.rs` `skip_known`, retries, provisional memory: the cursor is read
  from the control.
- `hard_pin` as a forward repair; `spelling_step` as a special kind.

Kept: the ledger identities; the repair choosers in `repairs.rs` and the
widening of WP-521; the judge boundary `judge.rs` 541; `Frame` restore in
its simple form; WP-529; WP-533 as "re-apply the control's deltas by
identity on the new map, list the ones that have no place"; `withdraw.rs`
as tier 3; the publication gate `publishable` (`sweep.rs` 408-426).

## C. The end state

### C.1 When

The retreat starts when a generation has nothing to propose, or when the
judgments left equal the **reserve** (default 6 of 40). The last judgment
of any budget is always kept for tier 3.

### C.2 What is retreated

Input: the control and its rejected readers `X`. Every candidate comes from
a row of a reader in `X`; nothing else is touched.

- **Tier 1, the site retreats, the entity still moves.** For each row with
  a target site: the site goes back to its old spelling, with one named
  import per subject so that the old spelling resolves (`namespace old {
  using ::new::X; }`, placed by the existing alias chooser). For a row
  without a target site (text nobody edited: a macro body, generated text,
  a using-directive): the same import, or the namespace anchor, for the
  subjects the row's recorded lookup names. Costs no moved entity. Each
  import is listed.
- **Tier 2, the entity retreats.** For rows tier 1 did not clear: the
  family-closed pin unit of their subjects (B.6), under the cap. Costs its
  closure in moved entities. Listed.
- **Tier 3, the reader retreats.** For readers still rejected: the existing
  file withdrawal (`withdraw.rs` 157-270). It amplifies (1,415 entities
  when it was last measured). Listed.

### C.3 How it is computed without a search

Each tier is one image for all remaining readers at once, judged whole:

```
R1  C + every tier-1 unit of every reader in X      1 judgment
R2  + every tier-2 unit of the readers still in X   1 replan, 1 judgment
R3  + tier-3 withdrawal of the readers still in X   1 judgment
```

A tier that regresses an accepted reader is isolated by B.3 inside the
reserve; if the reserve runs out, its units are dropped and the next tier
takes those readers. The tiers are ordered by strength, so the sequence
ends after at most `3 + 2k·ceil(log2 n)` judgments, and the image at the
end of each tier is a judged image. The first one with every reader
accepted is publishable. If judgments remain, a **shrink** pass tries to
give back half of the retreat units at a time; each success replaces the
publishable image, each failure costs one judgment and changes nothing.

Minimal here means: only units named by the rows of readers that were still
rejected, lowest tier first, then shrunk as far as the budget allows. A
true minimum is a search this design does not buy.

If tier 3 still leaves a reader rejected, the run ends as today, with the
reason and the reader, and nothing is published. That is the only path to
"nothing".

### C.4 The bar

The run reports, beside moved % and wrong: readers retreated; tier-1 sites
and imports; tier-2 entities; tier-3 files and entities; units declined
with their reason; moved % of the control before the retreat (not
publishable) and of the published image.

The image is published whatever its moved figure. A correct partial image
lets the build, link and test legs run on the closure, which they never
have. The bar is met only if the published figure is 85% or more: the
retreat may cost at most 1,154 of 7,698 entities. Tier 1 is free. Tier 3
alone, at its last measured size, would give 81.6% and miss. So the bar
depends on tiers 1 and 2 taking most readers, and the report must show
which tier each reader needed.

One criterion of the experiment needs restating, and that is a
decision for the project owner: "refuted sites not growing after pass 1". Accepting a
delta that unmasks rows in an already-rejected reader raises that count
(142 to 201 at J9 [measured]) while the image gets better. What this
design guarantees instead is that the rejected readers never grow.

## D. Order of work

### D.1 Two tracks

The experiment has a clock, and the core change is a rewrite of about
3,500 lines. So: a stopgap track that can publish on the closure within a
day on today's driver, and the structural track.

**Stopgap track (today's driver)**

| Pkg | Change | Fixtures and twins | Number it moves |
|---|---|---|---|
| S1 | Patch 1 as is | the 26-import fixture; twin: one harmful import among them is still found and refuted | judgments on the fixture 28 to 14; closure queue after pass 7 no longer all singletons |
| S2 | Patch 3 for soft repairs; a hard pin only under P0 (soft repairs of the site decided, old spelling seen failing, no soft element open) | exhausted ladder takes its soft repair in the same step; the two-reader macro fixture stays accepted; twin: a site whose subject does not move still drops to no edit; twin: a site with no soft repair left and a failing old spelling does get its pin | passes to first repair, minus 1 per exhausted site; no replan before the soft repairs settle |
| S3 | One instance per delta identity (`propose_write`), and refutation memory by content (kind, anchor, text or keys): a refuted proposal is not made again under a new id | 20 sites asking for one pin make one element; the central-type pin fixture stops instead of repeating four judgments; twin: the same text at two anchors stays two; twin: the hidden-friend fixture still publishes in four | closure queue after pass 7: 27 to about 8; the pin fixture ends inside its budget |
| S4 | Pins leave mixed bundles: tried after the other kinds settle, deduplicated | bundle of imports and pins: imports judged first; twin: a pin that is the only repair is still tried | no 357-reader regression at pass 7 |
| S5 | `save_best` on isolation controls, and the last two judgments reserved for `select_best` and the existing withdrawal | budget ends inside an isolation and still publishes; twin: the withdrawal image rejects a reader and nothing is published | closure: published yes, with a moved figure (expected under the bar) |

Patch 2 is not landed. If the structural track takes more than two days it
may be measured on the integration branch, to see whether keeping the
`StringLiteral` import removes the pins.

**Structural track**

| Pkg | Change | Fixtures and twins | Number it moves |
|---|---|---|---|
| C | Evidence only: per judgment, each reader's inputs and regressed, improved, changed against the control; per unit the files it wrote; the suspect sets `S(r)`; count of `S(r)` empty | report schema test; twin: a reader that reads no written file and regresses is reported as an error | on one closure run: share of regressions with one suspect, largest suspect set, premises of E2 hold (zero empty sets) |
| E | The protocol of B.1 to B.5, B.7 as a new driver mode beside the old one: uniform deltas, control as judged image, `PASS`, charge by difference, bisection, proposals from the control only | (1) the include-only fixture publishes with the import kept and no pin; twin: the import really breaks a reader that includes its header, is refuted for that reader only, and the image still publishes. (2) 26 independent imports: 2 judgments; one harmful: at most 4; twin: two imports harmful only together, one is refuted against the control holding the other. (3) a directive pair that clears rows in a rejected reader and adds new ones is kept; twin: it breaks an accepted reader and is refuted. (4) property test of the bound in B.8, replacing `bound.rs` | closure: judgments to forward fixed point 20 or fewer; rejected readers at fixed point 3 or fewer; pins proposed in the forward search 0; slice stays 99.9%, wrong 0 |
| G | Retreat tiers 1 and 3, reserve, shrink, the report of C.4 | a reader no forward repair fixes publishes with a listed site retreat; twin: the tier-1 image breaks another reader and tier 3 takes it; twin: an image changed after its judgment is refused | closure: published, moved % reported, readers per tier |
| H | Pins as retreat tier 2: identity, family closure, cap, grow once. Starts with the replay check of B.6 on the existing evidence | the central-type fixture publishes with type and operator pinned as one unit; an open pin regresses and the closed unit passes; twin: hidden friend, unchanged at four judgments; twin: closure over the cap is declined and listed, reader goes to tier 3 | tier-3 entities fall; moved % of the published image |
| F | Compound unit of B.4 | useful delta that breaks an accepted reader returns with its repair and passes; twin: the compound fails and both are refuted, depth stops at 2 | only if E's report shows refuted units that improved a reader |
| D | Delete the old mode and everything in B.9 | the old fixtures run on the new mode | lines removed; CI cost |
| I | Reader-level reuse (E2) in the judge: run only readers whose input bytes changed | reuse and re-run give the same verdicts; twin: one changed byte in a deep header re-runs every reader of it | wall time of an isolation judgment |

Order: S1, S2, S3 now. C beside them. S4, S5. Then E, G, H; F and I by
their measurements; D last. E, G and H depend on C. G and H depend on E.

Forward-repair gaps this run shows, outside the protocol, to file
separately: the namespace anchor skipped as `enclosing_scope` at a
using-directive (two of the eight readers, "expected namespace name"), and
the stringization record already in flight.

Kiln requests, each only if its check fails: **K1** the files a reader
opened, and probed without finding, per judged image; **K2** a flag that a
reader's diagnostics are complete (no stop at a fatal error), without which
"rows cleared" in G4 can be an early stop; **K3** the ADL family of an
entity as a record, if `broken` does not predict the J7 break.

### D.2 What to measure first

Before any new code, package C on one closure run answers whether B.3 is
cheap here: the share of regressed readers with exactly one suspect, and
the largest suspect set. If most regressions have one suspect, a
generation costs two judgments.

On the first closure run of E, per generation: units, suspects, exact
charges, judgments, rejected readers after. The protocol converges if:

1. rejected readers never grow (by construction; a violation is a bug);
2. a generation costs 4 judgments or fewer on average;
3. the forward search reaches "nothing to propose" within 20 judgments;
4. 3 or fewer readers are rejected at that point;
5. the retreat publishes inside its reserve.

### D.3 What survives

Patch 1: as it is. Patch 3: for soft repairs, with P0 for pins. Patch 2:
replaced by E. The `spelling_step`
kind of the newer head: absorbed into `step`. WP-522 (turns), WP-523's
stages, WP-528 (birth), WP-534 (own-site votes): superseded; their specs
need a note when D lands. WP-509/510 (ledger), WP-521 (widening), WP-529,
WP-533, WP-463: kept.

### D.4 Can the ladder reach the bar here

**[inferred]** Yes, with two conditions. At J11 the eight rejected readers
are: `Function.cpp` (the `StringLiteral` import falsely refuted; the
directive pair for the nested namespace refuted by defect 3); three readers
on the macro body in `Testing/Support/Error.h` (the edit lost by defect 2);
two readers with `using namespace` naming a namespace that no longer exists
in that file (the anchor repair skipped); one on a generated `.inc` whose
import passed alone at J9 and was queued again instead of kept; one on an
old spelling whose import exists under three ids. None needs a pin.

It fails if either of these shows in the measurements:

- tier 1 does not clear most of the readers left at the forward fixed
  point, and the tier-2 units they need are over the cap. Then tier 3
  carries them and the last measurement of tier 3 (18.4% of owned) is under
  the bar;
- condition 3 of D.2 fails: the forward search is still proposing at 30
  judgments. Then ladders do not converge at this depth on this closure,
  and that is the result to report.
