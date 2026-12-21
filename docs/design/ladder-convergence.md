# Ladder convergence under step-backs: diagnosis and design

Date: 2026-12-20. Code read at `087c73c91` (the combined ladder head).
Status: design revisit of the step-back layer (WP-489); this is the design.

Labels: **[measured]** = counted from a run store, a diagnostic sidecar or a
file named beside the figure. **[code]** = read in the source at
`087c73c91`, path and lines given. **[inferred]** = a reading, not proven by
a record.

The two facts this answers:

- **FACT 1** (review of WP-489, x86_64 lib-support slice, 157 units, 3,090
  owned entities, no closed-world assumptions): with ladders on the run
  publishes 0 of 3,090, with 3 and with 10 judge rounds; every pin replans,
  every fresh map starts its ladders at the first rung, and the shared
  choice budget is spent re-learning spellings. Its base, without the
  replan, published 138.
- **FACT 2** (aarch64, closed world, the 398-command SupportTests + IR
  closure, 7,697 owned entities): the pinned set grows every pass and no pin
  ever leaves; the run heads for about 71% moved against a bar of 85%. The
  157-unit slice at the same head reaches 99.9% with 0 pins.

Data: run T = the closure run at `087c73c91` (`--site-ladders
--judge-rounds 10`, closed world), read while it was still running (map 8);
its final summary did not exist yet, so there are no `site_ladders.blame[]`
rows behind the diagnosis. What stands in for them: the per-pass
`stay-explain.N` files, the 398 map shards of map 1, the verify shards of
judges 1 to 7 and the judge's diagnostic sidecars. Run S = an earlier,
stopped run of the same series at `f8189aec7`.

---

## A. Diagnosis

### A.1 Verdict

**The 73% -> 85% gap is a handful of general causes, not a long tail.**

- The first judged image (nothing pinned, 7,666 of 7,697 planned to move)
  is nearly right: **33 of 398 readers** are rejected, with **15 distinct
  first errors** that fall into **6 cause classes** (A.3). [measured]
- Those 33 readers produced **302 judge pins** at the next map. **53** of
  the 302 are subjects of a site that could have asked for them; **249
  are same-side closure** of those. **30 of the 53** come from one ladder
  policy alone (a stringized macro argument starts at its original bytes
  and never tries the planner's write). [measured, A.3]
- The second judged image, with those 302 pins, rejects **361 of 398
  readers**; **323** of them stop at one header line
  (`ADT/StringRef.h:920`, `LHS == RHS` on a pinned `StringRef` whose
  `operator==` moved) and 35 at another (`ADT/APInt.h:1755`). [measured]
- From then on every pass rejects 238 to 365 readers, pins whole families
  (699 of 801 new pins of pass 5 are operators; 161 of 444 of pass 4 are
  template specializations) and **no pin ever leaves** (0 in every pass).
  [measured, A.4]

So FACT 2's growth is a pin-induced cascade in the half-moved state, started
by a few seed pins that were mostly avoidable, and FACT 1's mechanism is
what keeps it from ever being corrected: the only state a replan carries
forward is the pins (A.2).

### A.2 What happens to ladder state across a step-back and replan [code]

All paths under `crates/slip_cli/src/`; the code pointers were
checked against the source and are correct.

| State | Across a replan at `087c73c91` |
| --- | --- |
| Settled pins | Kept. `migrate_run.rs:1062-1076` inserts them into `pins.adopted` and loops back to map again. A pin is never removed (`re-pinned a staying unit` is an error). |
| Rung positions | Lost. `migrate_run.rs:812` makes a new `Sweep`; `sweep.rs:214-235` reduces fresh proposals; `slip_reduce/src/ladder.rs:284-311` starts every ladder at its first candidate (displayed rung 1). |
| Refuted (site, write) | Lost as a choice input. `trace.history` and `trace.refutations` are carried (`sweep.rs:1034-1042`) as audit only. `resume()` (`sweep.rs:763-781`) re-applies only `terminal_resets`, only for a non-unit site whose fresh chosen write is byte-identical. |
| Repairs in trial (wraps) | Lost. `sweep.rs:1030-1032` removes every `trials.pending` pin before returning; `Trials` (`exhausted`, `attempted`, `origins`) is not in `Replan`. `trials.records` survives as audit. |
| Forwarders, co-location choices | Lost with `Trials` and the ladders. |
| Rollback baseline (`Transition`, `Progress`) | Lost. Both are `default()` at `sweep.rs:1017-1018` on every `run`. |
| Shared writes, nomination records | Rederived from the new map (WP-489 by design). |
| Choice budget | The **spent** part survives: `trace.counts.passes` is carried, `choosing = passes.len() < J` (`sweep.rs:1015-1023`), and the last map goes straight to the terminal comparison (`sweep.rs:1181-1190`). |

Two consequences matter more than the rung-0 restart itself:

1. **Replan fires at the top of the loop as soon as one pin is settled**
   (`sweep.rs:1027-1047`). On the closure every judgment settles a pin, so
   there is exactly **one judge pass per map**: run S has maps 1 to 6 and
   exactly 6 verify rounds; run T has 7 overlays for maps 1 to 7.
   [measured: `shards/*/verify.*`, `overlays/`] No ladder ever has a
   second rung judged. Every rung advance decided in a pass that also pins
   is thrown away before it is judged.
2. **WP-471's rollback is unreachable.** `Transition::compare`
   (`sweep/transition.rs`) undoes a repair when a site confirmed in the
   preceding image is newly refuted and its participants meet the repair's
   keys. It needs the preceding image's snapshot. After a settled pin the
   run returns to the planner before the next judgment, and the new
   `Projection` has an empty `Transition`. The one existing mechanism that
   blames a refutation on the pin that caused it never runs across a hard
   pin. This is why no pin ever leaves.

Also [code]: `step()` (`sweep.rs:612-719`) sends a site refuted at rung 0,
and every refuted unit member, straight to repair
(`l.unit.is_some() || number == 0`). `Sweep::finish` starts a stringized
site at base (`start: self.stringized.contains(at)`, `sweep.rs:228-233`),
and base is ranked last, so `advance()` has nowhere to go. A stringized
site therefore never tries its write: its first refutation is at rung 0
and goes to wrap, forwarder, co-location, hard pin.

The forwarder repair (`repairs.rs:427-501`) is offered only for a broken
lookup row with a keyed holder or ADL bringer on the other side
(`stays(h) != stays(&found)`). A qualified reference to the old root in
text that cannot be edited has no such row, so for it the order collapses
to "pin the referent". [code; that this is what happened at each seed
site is inferred, the repair records are in the missing summary]

### A.3 The first-pass refutations (judge 1, run T) [measured]

Source: verify shards `verify.9223372036854775808`, sidecars
`verify-diagnostics-0` (33 files, 1,167 diagnostics, 57 distinct
messages, 768 distinct (message, place) pairs), map shards `map.1`.

Reader outcomes: 33 diagnosed, 336 ok with every finding waived by
outcome, 29 ok verified.

First errors of the 33 rejected readers:

| Readers | First error | Class |
| --- | --- | --- |
| 19 | `Testing/Support/SupportHelpers.h:142` `no member named 'sys' in namespace 'llvm'` (`EXPECT_FALSE(llvm::sys::fs::remove_directories(...))`) | C1 |
| 6 | `llvm::endianness`, `llvm::is_sorted`, `llvm::alignTo`, `llvm::StringRef` (2), `llvm::crc32` inside `EXPECT_*`/`ASSERT_*` arguments of test files | C1 |
| 2 | `IntrinsicImpl.inc:74` `llvm::StringLiteral`; `AArch64TargetParserDef.inc:317` `llvm::AArch64::FMVInfo` (generated text) | C2 |
| 1 | `PrintPasses.cpp:64` -> `CommandLine.h` macro body `llvm::cl::OptionEnumValue` | C3 |
| 3 | `expected namespace name` at a using-directive (`KnownBitsTest.h:20`, `YAMLTraits.cpp:32` written `::llvm::yaml`, `MicrosoftDemangleNodes.cpp:19`) | C4 |
| 1 | `Verifier.cpp:3548` `reference to 'Intrinsic' is ambiguous` (153 diagnostics in that reader) | C5 |
| 1 | `GenericConvergenceVerifierImpl.h:151` `llvm::is_contained` | C6 (single) |

The classes:

- **C1. Stringized macro argument held at base.** Map 1 has **130 sites**
  whose claim is `replace` with a `stringized ...` note (43 `EXPECT_TRUE`,
  38 `EXPECT_EQ`, 23 `EXPECT_NE`, 14 `EXPECT_FALSE`, 11 `ASSERT_*`,
  1 `clEnumValN`). The planner offered the right write at each (example:
  `CRCTest.cpp` 718..729 `llvm::crc32` -> `mason::crc32`, note
  `stringized GTEST_PRED_FORMAT2_`). The image kept the original bytes,
  the judge said `no member named 'crc32' in namespace 'llvm'`, and both
  `crc32` overloads are pinned at map 2. The 130 sites have **30 distinct
  subject entities; all 30 are pinned at map 2**, among them
  `llvm::StringRef` (26 stringized sites, 23 in `YAMLIOTest.cpp`),
  `llvm::ArrayRef`, 6 `alignTo` overloads, `nulls()`, `endianness`,
  `errc`. Verify already has the rule that accepts the changed literal
  (`spec/landed/verify/WP-365.md`, `crates/slip_verify/src/run/acceptance.rs:96`),
  and renaming inside a stringized argument is allowed. The ladder policy
  predates both.
- **C2. Old-root qualified names in generated text** (`rebuilt` refusals:
  9,197 sites, 12 subjects, 4 pinned). One reader (`Function.cpp`
  including `IntrinsicImpl.inc`) carries 564 of the 1,167 diagnostics.
- **C3. Old-root qualified names in macro bodies** not rewritten
  (`llvm::detail::TakeError` in `Testing/Support/Error.h`, 189
  diagnostics; `llvm::cl::OptionEnumValue`, 44).
- **C4. A using-directive whose written namespace does not exist on that
  side.** One of the three is a wrong first rung (`::llvm::yaml`), which a
  second rung would fix if the map lived for a second judgment.
- **C5. Two-sided nested namespace** (`Intrinsic`), already known from
  the E0 result of 2026-12-19.
- **C6.** One single: a `Check(llvm::is_contained(...))` macro argument
  whose write the planner refused (`spell_rejected`).

All six test-file first errors of C1 were checked against their map-1
claims: each is a `replace` claim with a `stringized` note and the right
spelling (`mason::StringRef` at `YAMLIOTest.cpp:832` and
`HashBuilderTest.cpp:274`).

How 33 readers became 302 pins (key match between `stay-explain.2` and
the subjects of map-1 sites):

| Pins at map 2 | Count |
| --- | --- |
| Subject of a stringized `replace` site only | 20 |
| Subject of a stringized site and of a refused site | 10 |
| Subject of a refused site only (`spell_rejected`, `shadow_declined`, `rebuilt`, `linkage_identity`, `declarator_placement_unknown`, `directive_visibility_unknown`) | 23 |
| **Direct candidates** | **53** |
| Subject of no stringized or refused site: same-side closure | **249** |
| Total S6 | 302 |

The 249 are families: 48 `DenseMapInfo` specializations, 10 deduction
guides for `ArrayRef`, about 165 IR classes (`Value`, `User`, every
`*Inst`, the `Constant*` and `DI*` nodes, `Function`, `Module`,
`LLVMContext`), 27 operators. [measured] The IR set is exactly the
classes named by `Instruction.def`, `Value.def` and `Metadata.def`; that
the tie runs through their shared X-macro text is [inferred].

Not established: which diagnostic pinned which entity, which repairs were
tried before each hard pin, and the edge kind of each closure pin. Only
`site_ladders.blame[]` has that.

The 41,832 failed kept-spelling obligations of judge 1 (263 distinct, all
`<unresolved name: dependent>` at `std::swap(`, `std::move(`,
`std::get<` in 18 ADT/Support headers; run S, `spellings.failed`) are in
335 readers. Whether any of them counted as a refutation is **not
established**; the same headers publish at 99.9% in the 157-unit slice.

### A.4 How later pins relate to earlier pins [measured unless marked]

Run T, per map (`frozen-explain.N`, `stay-explain.N`), and per judgment
(verify shards, sidecars):

| Pass | Movers | S6 total | New S6 | Left | Rejected readers at that image | Diagnostics | Distinct first errors |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 1 | 7,666 | 0 | - | - | 33 | 1,167 | 15 |
| 2 | 7,364 | 302 | 302 | 0 | 361 | 12,318 | 5 |
| 3 | 7,017 | 649 | 347 | 0 | 365 | 34,427 | 17 |
| 4 | 6,573 | 1,093 | 444 | 0 | 319 | 5,528 | 36 |
| 5 | 5,772 | 1,894 | 801 | 0 | 238 | 4,990 | 47 |
| 6 | 5,663 | 2,003 | 109 | 0 | 321 | 10,586 | 15 |
| 7 | 5,612 | 2,054 | 51 | 0 | 263 | 8,318 | 47 |
| 8 | 5,447 (70.8%) | 2,219 | 165 | 0 | (running) | | |

New pins by kind of entity (name shape in `stay-explain.N`):

| Pass | Types, variables, templates | Specializations and guides | Operators | Other functions |
| --- | --- | --- | --- | --- |
| 2 | 186 | 57 | 27 | 32 |
| 3 | 181 | 55 | 22 | 89 |
| 4 | 190 | 161 | 24 | 69 |
| 5 | 43 | 25 | 699 | 34 |
| 6 | 80 | 15 | 12 | 2 |
| 7 | 33 | 3 | 9 | 6 |

What the judge saw after the first pins (judge 2, 12,318 diagnostics in
361 readers, top classes):

- 5,580 (45%): a moved primary with a specialization or definition left in
  a staying opening (`class template specialization of 'isa_impl' not in a
  namespace enclosing 'mason'` 2,304; `no template named 'isa_impl'; did
  you mean 'mason::isa_impl'` 2,304; `cannot define or redeclare ... because
  namespace 'llvm' does not enclose namespace 'mason'` 470).
- 2,406 (20%): a split operator or overload set, or lost ADL reach
  (`invalid operands to binary expression` 1,544; `neither visible in the
  template definition nor found by argument-dependent lookup` 349;
  `invalid argument type ... to unary expression` 320; `no matching
  function` 193).
- 2,350 (19%): a name not found or ambiguous across the two roots.

Pass 3 then pins `isa_impl` (54) and `unwrap` (31); pass 4 the YAML trait
specializations (114), `simplify_type` (25), `CastInfo` (9); pass 5 the
operators (`operator==` 306, `!=` 215, `+` 124, `<` 31). [measured, run S
family counts] Each pass answers the previous pass's cascade by holding
the family the diagnostics landed on. `APSInt.h:272` (`APInt` against
`APSInt`) is a first error in judges 3, 4, 5, 6 and 7 (8, 77, 77, 13, 71
readers): five passes of pins never cleared it.

Classification asked for:

- **Cascade through a split set (overloads, ADL reach, primary with
  specializations, definitions stranded in a staying opening):** the
  dominant relation. At least 358 of 361 rejected readers of judge 2 stop
  at a split created by a pass-2 pin. By diagnostics, 84% of judge 2 is in
  the three split classes above.
- **Rung-0 restarts:** they do not add pins directly on the closure,
  because no map lives long enough for a second rung (A.2). Their cost is
  different: nothing but pins is ever learned, and the only reaction left
  to any refutation is a pin. On the review's x86_64 slice the same
  mechanism shows as map 2 refuting 849 sites of which 88 were seen
  before.
- **Independent causes:** the six classes of A.3. Later passes show new
  first errors (36 to 47 distinct in judges 4, 5, 7), but in readers that
  were clean at judge 1; they are products of the pins. How many of them
  would survive a run without the seed pins is **not established**.

### A.5 Does FACT 1's mechanism drive FACT 2's growth?

Yes, in three steps. (1) The seeds are few and mostly policy (C1) or
missing cheap repairs (C2, C3). (2) Every diagnostic of an already
rejected reader can name a site or unit (`blame.rs`, one row per
diagnostic), so 1,167 diagnostics, not 15 roots, feed the repair order,
and the closure turns 53 subjects into 302 pins. (3) The replan then
discards the rung advances, the trials and the rollback baseline, so the
jump from 33 to 361 rejected readers is never traced to the pins that
caused it, and the next pass can only pin again. [(1) measured; (2) code
plus measured counts; (3) code]

---

## B. The design

Name: **judged pins over a persistent ledger**. It stays inside
propose-then-judge: nothing here refuses at plan time, certifies a write
or predicts a lookup. Everything it adds is either memory of what the
judge said, or one more proposal for the judge.

### B.0 Four rules

- **R1. One coordinate system.** Every map of a run plans from the same
  survey and pre-image, so a site is identified by pre-image place and a
  proposal by its content. Rung numbers and unit ids are map-local and
  never identify anything across maps (`resume()` already does this for
  `terminal_resets`).
- **R2. The ledger is run-long; ladders are views.** What the judge said
  about a (site, write) is kept for the whole sweep. The ladders of any
  map are the map's proposals read through the ledger.
- **R3. A pin is a proposal.** It is adopted on trial, judged in the next
  image, kept only if it cleared its origin, and deferred when it costs
  more readers than it helps.
- **R4. The terminal image is the best judged image**, never "the last
  map, judged with no choice left".

### B.1 What persists across a replan, and how it is keyed

`Replan` carries a `Ledger` in place of the audit-only parts of `Trace`
(the report is produced from the ledger).

Identities:

- `SiteId`: `Range{path, lo, hi}` in pre-image bytes, or
  `Insert{path, at, side, text digest}`. The insertion `rank` is an
  allocation order and is not part of the identity.
- `WriteId`: digest of the rung's pieces and token range (base has its own
  id). A unit is the sorted set of its members' (`SiteId`, `WriteId`).
- `Ctx(site)`: digest of two physical facts under the current stay set:
  (a) the stays-or-moves bit of each **participant** of the site:
  its subjects, its unit peers' subjects, and holder, found declaration and
  ADL bringers of the lookup rows recorded inside its range (the set
  `Transition` joins today; all from the survey); (b) the chosen state
  (renamed, base, cut) of the root opening that encloses the site
  (`Physical::roots`, by byte range). No name, file or macro is consulted.

Entries:

1. `Refuted{site, write, ctx, verify_round, quality}`.
   `quality` is `vote` (a binding slot in a reader that parsed), `root`
   (the diagnostic is the first of its reader, in the sidecar's emission
   order; measured: the first sidecar diagnostic equals the shard's
   `outcome.message` in all 33 readers of judge 1), or `follow` (any later
   diagnostic of a reader that already had one). A `follow` entry becomes
   `root` when another reader reports the same (site, write) first.
2. `Confirmed{site, write, ctx, verify_round}` for the latest image only.
   It is the baseline for tracing, never a verdict: WP-489's "an earlier
   confirmation gives no credit on a later image" stays.
3. `Repair{origin site, kind, keys or text, state}` with `state` in
   `trial, accepted, refuted, reverted, deferred, unavailable`. This is
   `Trials` (`exhausted`, `attempted`, `origins`, `records`, `pending`)
   carried instead of dropped. A wrap in trial when another site's pin
   forces a replan is proposed again in the new map if its slots exist.
4. `Pin{key, element, direct or closure(edge kind), generation, cause}`,
   where an *element* is one repair choice (origin site, kind, key set
   with closure) and `cause` names the element whose trace produced it.
5. `Baseline{pins, chosen WriteId per site, rejected readers, refuted
   sites, overlay id}` for the best image so far and for the preceding
   image.

Reading a new map through the ledger: a site starts at its first rung
`w` such that no `Refuted{site, w, Ctx_now(site)}` exists. Shared writes,
nomination records, requalification offers, kept spellings and atomic
groups are still rederived by the planner; only judge-learned facts
persist.

**Soundness of reusing a refutation learned under pins P when the pins
are P' ⊇ P.** The ledger never authorizes publication; every image that
can be published is judged whole, as today. So reuse cannot produce a
wrong image. It can only cost a spelling (a skipped rung that would pass
now) or a needless repair. The rule that bounds that cost:

- An entry is reused only under an **equal `Ctx`**. A pin that changes
  the side of any participant, or the state of the enclosing opening,
  makes the entry inapplicable and the rung is tried again. (This is
  exactly the case where the same bytes can mean something else.)
- **No pin-kind repair without current evidence.** A site may go to
  co-location or a hard pin only if every rung above base has a `vote` or
  `root` refutation under `Ctx_now`. `follow` entries are provisional:
  they move the cursor, but before the site reaches a pin-kind repair its
  provisionally refuted rungs are judged once more, all such sites in one
  shared pass.

Cost in spelling quality: the preference order is untouched; a site
publishes its first rung not refuted under the current context. The run
reports `ledger_skips` (sites published below their top rung because of
an entry learned in an earlier image), so the cost is visible.

### B.2 Budget and termination

The shared choice budget is removed. Bounds:

- **Per site:** its ladder. Each (write, ctx) is judged at most once, plus
  one provisional retry.
- **Per origin:** the repair order; each element is decided once
  (accepted, refuted, reverted or deferred then decided).
- **Global:** `--judge-rounds J` remains, as the only global bound and
  only as a wall-clock guard (a pass costs 9 to 21 minutes on the closure;
  overlay times 21:06, 21:27, 21:41, 21:57, 22:06, 22:23, 22:36 [measured]).
  Reaching J is not "judge the last map with no choice left": it selects
  the best baseline (R4), replans its pin set (rule PI-1 makes that the
  same map), resets its remaining refuted sites, and runs WP-463's
  terminal comparison and withdrawal from there.

One pass:

1. Judge the image. Write `Refuted` and `Confirmed` entries.
2. **Decide the trial elements of the preceding step** (B.4): accepted,
   reverted, or deferred.
3. For each refuted site: advance on any direct landing or vote; else, if
   B.1's evidence rule holds, propose the next repair in the order. Wrap,
   forwarder and the old-spelling alias (B.4) are writes and stay in the
   map; co-location and hard pin are pin elements.
4. If the pin set changed (elements adopted on trial or reverted), replan
   through the planner with the ledger; otherwise project and judge again.
5. Stop when nothing is refuted (publish), when no site has a choice and
   no element is undecided (terminal), or at J (terminal).

**Termination.** Let L be the longest ladder including base, and E the
number of pin elements ever proposed (at most 2 per origin site:
co-location and hard pin). The pin set changes only when an element is
adopted or reverted, and each element is adopted at most twice (once
normally, once from the deferred queue) and reverted at most twice, so
there are at most 4E pin-set changes. Between two changes `Ctx` is fixed
for every site, and every pass either records a new `Refuted{site,
write, ctx}` for each still-refuted site that has a rung left (all sites
advance in the same pass) or changes the pin set or stops. So a phase
with a fixed pin set lasts at most L + 2 passes (L rungs, one provisional
retry, one pass that proposes repairs), and

    judge passes <= (L + 2) * (1 + 4E) + R + 1

with R the relaxation passes of B.4 (default 2) and 1 terminal pass. In
batches, which is how it runs: with B pin batches decided,
`passes <= (L + 2) * (1 + B) + R + 1`, and with the ledger a phase after a
replan normally needs one pass, because only sites whose context changed
have anything new to try. J cuts this off without changing its meaning.

### B.3 Path independence, restated

WP-489's property ("the image after stepping back pins P equals the run
that had P pinned from the start") is false as soon as memory survives,
and it should be: the pre-pinned run has not yet learned what the
stepped-back run knows. Three statements replace it. The first two are
invariants with tests; the third is reported, not required.

- **PI-1. Planning is a function of the pins.** For the same inputs and
  pin set, the replanned map's proposal inventory (sites, rungs in order,
  units, insertions, obligations) equals that of a run pinned from the
  start. This is WP-489's comparison, moved from the published image to
  the reduced proposals, with the same closed list of excluded fields
  (EDTS `round`, EDTS `basis`, OVLY `edits`).
- **PI-2. Projection is a function of (pins, ledger).** A control run
  started with pins P and the ledger exported at the replan
  (`--ladder-ledger <file>`, a harness input) produces a first image
  byte-equal to the replanned image, with equal overlay, edit set and
  reader verdicts. Corollary used as a receipt: from the final (P*, ledger*)
  the published image is reproduced in one judge pass.
- **PI-3. Ledger dependence is measured.** A fresh run pinned with P* and
  an empty ledger may publish a different spelling at a site that has a
  ledger entry. The run reports those sites (`ledger_skips`). Equality at
  the fixpoint is not promised, because a judge answer at one site can
  depend on bytes at another that `Ctx` does not cover.

With an empty ledger at the replan PI-2 reduces to WP-489's present
property, so its existing twins stay valid.

### B.4 Cascade control

Ordered from the source of the cascade outward.

**1. Fewer seeds.**

- A stringized macro argument is an ordinary site: it starts at the
  planner's write, and verify's stringization rule decides. Base stays
  last. (Removes the policy behind 30 of the 53 direct pins of pass 2.)
- Evidence quality gates pin-kind repairs (B.1). In pass 1 this is the
  difference between 1,167 diagnostics and 15 first errors.

**2. A cheaper last rung for a reference that cannot be rewritten: the
old-spelling alias.** Today's forwarder needs a broken lookup row with a
holder on the other side. Generalize its precondition, not its text: a
site refuted at base by a direct landing, whose recorded qualifier chain
(the WP-471 record) begins with the old root, whose subject moves and is
a declared, named, non-anonymous designator, may propose
` namespace <old path> { using ::<new path>::<name>; } ` after the
subject's root close, exactly as `repairs.rs:forwarder` builds it today.
It is a write: judged in full, shared by all sites that need the same
name, listed in `repairs` with its created keys (a forwarder is
acceptable when advertised and proven). It is one named using-declaration per entity,
not the using-directive bridge. It sits in the order where the forwarder
is (after wrap, before co-location and hard pin). This is the repair for
C2 and C3 and for whatever of C1 verify refuses.

**3. A pin must clear its origin.** At the first judgment after an
element e = (origin o, keys K) is adopted: if o is still refuted with
`vote` or `root` quality under its new context, e is **reverted** (its
keys and closure return to moving, the element is `refuted`) and o goes
to its next repair or is reported `unrepaired`. `APSInt.h:272` surviving
five passes of pins is the case this rule ends.

**4. Blame directed at the pin that caused a refutation.** The preceding
image's `Baseline` is carried across the replan, so `Transition::compare`
runs across maps. A site confirmed there and refuted now (direct landing
or vote), and each reader accepted there and rejected now (through its
first diagnostic), is traced to the trial elements whose keys meet its
participants. This is WP-471's join, unchanged, made reachable.

**5. Neighbours first.** A traced site is a *neighbour*. Its context has
changed, so its ladder in the new map is fresh: the planner's respelled
rungs toward the stayer, wrap, forwarder, alias. It uses them before
anything is pinned for it. Only when it has exhausted them with current
evidence does it propose its own pin element, recorded with
`generation = generation(cause) + 1` and `cause = e`.

**6. Expensive pins last.** For each trial element the judge has measured
two reader counts: `helped` (readers in which its origin was refuted
before) and `harmed` (readers accepted before and rejected now whose
first diagnostic traces to it). If `harmed > helped`, the element is
**deferred**: reverted now, queued, its origin left refuted. The queue is
applied when nothing else can change, in ascending order of `harmed`, one
element per step, and then the cascade it needs is allowed (the pin is by
then the only way left). In pass 2 of run T the `StringRef` pin had
`helped` 2 or 3 readers and `harmed` 323. If more than half of the newly
rejected readers trace to no element, the whole batch is reverted and
re-applied in halves (at most log2 of the batch's elements extra passes).

**7. Relaxation.** When the run is otherwise converged, pins whose origin
site has an untried rung or repair under the final context (the ledger
has no entry for it) are released together and the image is judged. Kept
only if nothing is newly refuted and the pin count fell; otherwise
reverted (halving once). At most R passes. This is how a pin whose cause
disappeared leaves.

**8. Closure stays physical but is itemized.** Every closure pin records
its edge kind (primary and specialization, guide, friend-first, shared
text, block scope). No change of rule until the first run shows which
edges carry the 249.

Ordering inside a pass: sites in physical order as today; elements with
smaller closure before larger when two origins compete for one judgment.

### B.5 A Kiln record that would speed this up (optional)

Without it, discovery of roots is one per reader per pass, which is
sound but can take several passes when one header error hides another.
The record: on each diagnostic, `after_invalid: bool`, true when a
declaration, type or operand consulted to produce it had already been
marked invalid by an earlier diagnostic of the same translation unit.
A diagnostic with `after_invalid = false` then counts as `root` whatever
its position. Any judged transformation wants this, not only migration.

```cpp
namespace nu { struct S { int v; }; }
namespace old { }
struct T { old::S s; };            // E1: no type named 'S' in namespace 'old'
int g(T t) { return t.s.v; }       // E2: depends on the member E1 invalidated
namespace nu { int h(S x) { return x.w; } }  // E3: independent of E1
```

Wanted: E1 false, E2 true, E3 false. Slip must not decide this itself.
I did not check whether Kiln already records an equivalent; ask before
filing.

---

## C. Packages

Smallest ordered set, on the existing ladder stack. Every package keeps
`wrong` 0 by construction (nothing bypasses the whole-image judge) and
reports moved % of owned beside it. Base figures for the briefs: closure
run T at `087c73c91`, movers 5,447 of 7,697 planned at map 8 (70.8%), S6
2,219, never published; slice 3,087 of 3,089 (99.9%), pins 0.

### L1 (first). Stringized sites start at their write; cause chains; ledger recorded

The package that teaches the most from one closure run, because it
removes the largest measured seed and makes the next run explain itself.

- Build: (a) drop the base start for stringized sites in `Sweep::finish`;
  amend WP-463 ("only stringized independent data starts there") and the
  WP-471 table row. (b) Write the `Ledger` of B.1 and carry it in
  `Replan`, **without reading it for choices yet**; report per map
  `ledger_would_skip` (rungs judged again that an equal-context entry
  already refuted). (c) Evidence: for every pin its element, origin site,
  whether the origin diagnostic was its reader's first, the repairs tried
  and why each was unavailable, direct or closure with edge kind; for
  every judgment the newly rejected readers and the trial elements their
  first diagnostics trace to (`helped`, `harmed`). (d) Flush
  `site_ladders` evidence to the rounds directory after every judgment,
  so a run that is stopped or still running can be read.
- Oracle and fixtures: a two-file fixture with `EXPECT_EQ(old::f(1), 2)`
  through a stringizing macro: expected image writes `nu::f`, verdict
  verified with one stringization note, pins 0. Wrong twin: the macro
  also pastes the argument (`x ## _n`), so verify must refuse the literal
  change; expected: the site returns to base and the run reports the
  refutation at the write, not a silent keep. Second twin: a stringized
  site inside an atomic unit keeps WP-462 group withdrawal.
- Mutants: restore `start: stringized` (the first fixture must pin `f`);
  drop the first-diagnostic bit (evidence test fails); key the ledger by
  rung number (a two-map fixture where the rung order changes must fail).
- Done: fixtures green; slice unchanged (3,087/3,089, pins 0); one
  closure run posted with the cause-chain table.
- Figure it should move: pins at map 2 from 302, and rejected readers at
  judge 2 from 361. If judge 2 still rejects more than about 100 readers,
  read the `harmed` table before building L2 (D.1).

### L2. The ledger drives the ladders; pins are judged

- Build: B.1 (cursor from the ledger, `Ctx`, evidence rule for pin-kind
  repairs, provisional retry), B.2 (no shared budget, J as guard, best
  baseline at terminal), B.4 rules 3 to 6 (carry `Baseline` and `Trials`
  across the replan; clear-origin test; trace; neighbours first; deferral
  and halving). Replan stays through the planner.
- Oracle and fixtures: WP-489's twins re-pointed at PI-1; new PI-2 twin
  (ledger replay equals the replanned image byte for byte). A cascade
  fixture: type `T` referenced by an unrewritable old-root name in one
  reader, `operator==(T, T)` used in three others; expected: the pin of
  `T` is deferred (`helped` 1, `harmed` 3) and the three readers stay
  accepted. Wrong twin: the same with the operator declared as a hidden
  friend (it moves with `T`), where the pin harms nobody and must be
  accepted. A useless-pin fixture: the refutation at the origin does not
  depend on the pinned key; expected: reverted, origin `unrepaired`.
  A two-pin fixture at the old choice limit: the terminal image is the
  best baseline, not the last map.
- Mutants: reuse a refutation under a changed `Ctx` (a fixture where the
  top rung is valid only after the pin must then publish the worse rung);
  skip the clear-origin test; trace by file instead of participants;
  count `follow` as `root`.
- Done: the bound of B.2 holds in a property test over generated ladders
  (random refutation tables, assert pass count and that each (site,
  write, ctx) is judged once); slice unchanged; closure run posted.
- Figure: S6 at the end of the run and the count of pins that left
  (today 0); rejected readers must never exceed twice the best baseline
  after a decided step.

### L3. The old-spelling alias (B.4 rule 2)

- Build: generalize the forwarder precondition as specified; share one
  insertion per name; created keys into the declared changes.
- Fixtures: a generated include and a macro body, each naming
  `old::Name` qualified; expected: `Name` moves, one alias, both readers
  verified, alias listed. Wrong twin: an `old::Name` overload that stays
  exists as well, so the alias changes the overload set seen in `old`;
  verify must reject and the site falls through to the pin.
- Mutants: emit the alias for an anonymous or non-declared designator;
  emit it without the created keys.
- Done: fixtures; slice unchanged. Figure: the pins whose origin is a
  `rebuilt` or macro-body site in L1's cause table (C2 and C3) go to 0.

### L4. Relaxation and itemized closure (B.4 rules 7 and 8)

- Fixture: a pin whose origin later gets an alias from another site;
  expected: released in the relaxation pass. Wrong twin: releasing it
  breaks a third reader; expected: kept.
- Figure: S6 after relaxation against before.

### L5 (only if L1's table shows it). Movers stranded in a staying opening

45% of judge 2's diagnostics are a specialization or definition left in a
staying opening. If L1's run still shows that class as a first error after
the seeds are gone, the proposal side needs the symmetric cut (close the
old root, open the new one around a run of movers; WP-500's cut is the
leading-transition case). It is a proposal for the judge, not a rule.
Not sized here: the evidence for it is one run old.

### L6 (optional, Kiln). `after_invalid` (B.5)

File only if L2's closure run needs more than about 12 passes and the
distinct first errors per pass do not fall.

### WP-489 as it stands

**Change it; do not back out the replan through the planner, and do not
land it as written.** The replan itself is right (PI-1: a pin changes the
movers, and the review's base without it goes 420 -> 2,052 refuted
sites on stale proposals). What has to change before it lands is what it
carries and promises: the carried state (L1, L2), "the choice limit
applies to the whole sweep, across all maps" (replaced by B.2), the
terminal rule (R4), "begin the new ladders with the choices the planner
offers" (now: read through the ledger) and the comparison with a
pre-pinned run (PI-1 and PI-2). L1 and L2 are that change; WP-489's
tests carry over as PI-1 tests. Until L2, ladders ON should not be the
measured configuration on a selection that pins.

---

## D. Risk

1. **A necessary pin of a central family.** If, after L1 and L3, some
   reference still forces a central entity to stay (the candidates are the
   names generated text uses unqualified, and the roughly 165 IR classes
   that came in as one closure), the cascade is then required, and
   convergence is limited by the planner's quality in mixed openings, not
   by the ladder. Earliest measurement: L1's closure run, **rejected
   readers at judge 2 and the classes of their first errors**. Fewer than
   about 100, with no "not in a namespace enclosing" first error: the
   design is on track. Otherwise L5 and L3 become the critical path and
   L2 alone will not reach 85%.
2. **Roots hidden behind roots.** With first-diagnostic evidence, each
   reader shows one root per pass; 19 readers of judge 1 stop at the same
   line and hide their own. Measurement: distinct first errors per pass in
   L2's run must fall pass over pass; if not, file L6.
3. **`Ctx` too coarse or too fine.** Too coarse reuses a stale refutation
   (worse spelling, visible as `ledger_skips`); too fine reuses nothing
   (visible as `ledger_would_skip` staying near 0 in L1's run, and as
   passes per phase near L in L2's).
4. **Verify may refuse the stringized writes in ladder mode.** Then C1's
   130 sites fall to base again. Measurement: judge 1 of L1's run, those
   130 sites confirmed or not; L3 is the fallback.
5. **Withdrawal amplifies.** A reader that cannot parse at base against
   moved headers drags its shared inputs into the withdrawal (FACT 1:
   1,415 entities). This design reduces how often the terminal path is
   taken and starts it from the best image; it does not change
   withdrawal. Measurement: `withdrawal.entities` at terminal in L2's run.
6. **Trace misses.** A regression that lands on no recorded site is
   untraced; halving bounds it but costs passes. Measurement: the share of
   newly rejected readers with no traced element in L1's table.

## What could not be established

- The per-pin cause of the 302 (which diagnostic, which repair order,
  which closure edge): `summary.json` did not exist. The 53/249 split is
  a key match against map-1 site subjects, not blame rows.
- Why no forwarder was chosen at the seed sites: read from the code
  (no cross-side lookup row), not from a repair record.
- Whether the 263 failed kept-spelling obligations act as refutations.
- How many pins remain once the seeds are removed. No run was allowed;
  every expected figure in section C is a target to measure, not a result.
- The x86 slice of FACT 1 was not re-examined beyond the review's
  numbers; the code reading of A.2 explains them.
