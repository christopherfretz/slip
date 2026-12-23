# Design: unmapped observers (the freeze rule, plan state, `broken`)

Date: 2026-12-06. Status: decided.

Trigger: review of WP-321 (PR #142, head 3eff339e0). An observer whose final
map fails keeps its text while other observers' plans move and respell what it
uses. `classify_unit` returns `refused:map_incomplete` before reading clang, so
the break is invisible (CommandLine.cpp on #142, 20 errors; DynamicAPInt.cpp on
main 698574d2e, 10 errors).

Ruling taken as given: no accepted edit set may break any observer, and the
harness never hides one.

## 0. What was read, and the three facts the design stands on

1. **Planning rounds never apply anything.** Every round is fold (round-0
   survey facts + pins) -> basis -> map -> reduce, all on the pre-image
   (`crates/slip_cli/src/migrate_run.rs`, the loop from "Phase 2"). So "a map
   fails in round k after earlier rounds moved things" needs no undo: round
   k+1 is planned from scratch with one more input.
2. **A map-failed observer still has its round-0 survey facts.** The fold reads
   only `survey_shards` (round 0). `round0_status == ok` and `final_map_failed`
   together mean Kiln parsed it and Slip's fact extraction worked; only the
   round-k planner stopped (a guard). Its `inputs` are known from the survey
   shard, so the harness already compiles it (`edited` = inputs meet
   `changed_files`); only the classification hides it.
3. **The stay machinery already handles "text nobody may edit".** Read-only
   files are exactly that: S1 keeps what they declare, R1 pins what they
   reference (`09` §6.2 R1, pin set `{E}`), kind 7 `lookup_holds` + S4 keep
   lookups that cannot be respelled, kind 27 `readonly_refs` records the units
   a read-only file's tokens name. An unmapped observer's own files are, for
   this run, text nobody may edit. The design reuses that model; it adds no new
   semantics.

Also read: `spec/edits.md` §5.1 ("an unparsed observer contributes nothing" -
the root of the hole), §8.5 (the product result already says `incomplete` when
`unparsed != 0`; the harness-only `migrate run` bypasses conclude and prints
reduce's `SetState::Accepted`, which was never a soundness statement).

## 1. The planner rule: freeze (S8)

### 1.1 Rule

Terms, per run:

- **Frozen set `F`**: the selected observers whose map failed in some earlier
  round of this run (status not `ok`, or no shard). `F` only grows. It is an
  input of the fold (`FoldOptions::frozen`), like `pins`.
- **Unvouched file** (given `F`): an owned file that at least one selected
  observer reads and that every selected reader of is in `F`. Readers come from
  the survey shards' `inputs` (the fold already holds each observer's owned
  inputs). Typically: the frozen observer's main file and headers only it
  includes.
- **S8 (`S8Frozen`)**, a stay rule seeded before the fixed point, never
  overridden by policy `moves`:
  - **S8a (declares):** every unit with an ownership entry (kind 1, `entities`
    or `local`, through `unit` for a member) in a frozen reader's blob of an
    unvouched file stays.
  - **S8b (names):** every unit in a frozen reader's `owned_refs` blob (new
    fact kind 29, §1.3) of an unvouched file stays.
  - S7 (ties) and S4 (kind 7 hold rows; ADL bringers) then run as for any
    stayer. Nothing else is new.

In words: **a unit that unedited text declares or names does not move.** The
frozen observer's own text ends up wholly in the stay world: its contexts stay,
its referents stay, qualified and unqualified spellings keep their meaning,
removing non-selected overloads from the old root cannot change a selection,
and nothing arrives in the old root. Shared headers stay vouched by their
mapped readers, exactly as today.

Loop changes (`migrate_run.rs`):

- After a round's map, `newly_failed = failed_this_round \ F`.
- `next_step`: if `newly_failed` is non-empty and a round remains, **continue**
  (`F += newly_failed`), whether or not there are new pins. Pins and freezes
  join in the same round.
- A round may stop `refusal_free` with failed maps **iff every failed observer
  was already in `F` when that round's fold ran** (its constraints are in the
  basis the other observers planned against).
- `map_incomplete` remains only for: the last allowed round has a failed
  observer not in that round's `F`.
- A frozen observer is **still mapped every round**. Under the S8 basis its
  plan is nearly empty and often succeeds (the guard that stopped it compared a
  mover with a stayer); if so its claims on shared headers count again. Its S8
  seeds stay for the rest of the run (sticky: no oscillation). It is reported
  frozen either way (§3).
- `verify_basis`: run over the observers with an `ok` shard; a failed observer
  is represented by its survey shard. `basis_verified` means that.
- Guard (internal error, exit 2): the final edit set holds an edit in an
  unvouched file whose readers all failed their final map.

Termination: `F` and pins are monotone and bounded; each continuing round adds
at least one of either.

### 1.2 Why this and not the others

| Candidate | Sound? | Cost | Verdict |
|---|---|---|---|
| (c) whole run refuses | yes | at 10M+ lines some observer is always unmapped: the tool never produces anything | rejected |
| (b) hold every file the unmapped observer reads | yes | one TU that includes ADT freezes every unit those headers declare, i.e. most of the root | kept only as the fallback for an observer with **no** facts (§1.5) |
| (a) "its USED declarations stay" | depends on what USED means | odr-use is the wrong set: unedited text depends on the names it **writes** (and the lookups it performs), not on what it odr-uses; TU-wide it equals (b) | reshaped into S8 |
| a frozen-mode map (treat its files as read-only, let R1 pin) | yes, minimal pins | reruns the planner that just failed; per-observer ownership would reach `Keys::owned` and verify's trusted base | rejected |
| compatibility declarations in the old root (`using mason::X;`) | no | changes what lookup finds (a shadow, not the entity); verify would reject, rightly | rejected |
| **S8: per-file freeze from round-0 facts** | yes for the frozen text; shared headers judged | exactly the units the unedited text names or declares | **chosen** |

S8 is a set union over Kiln-derived records. It emulates no lookup. The subtle
part (ADL, operators, implicit lookups) is the existing kind 7 / S4 path.

### 1.3 The fact: kind 29 `owned_refs`

The survey already walks the written-reference rows of read-only files for
kind 27 (`relocate/survey_names.rs`). Kind 29 is the same walk over owned
files, reduced to what the fold needs:

```
OwnedRefsFact := incomplete: bool         a row of this file is a Kiln spec miss, REF_INEXACT, or has a faulty range
                 units:      list<digest> strictly ascending unit keys under `from`
                                          (program-wide KeyId, or local_unit_key for a TU-local unit)
```

- Rows: every row of Kiln's written-reference table (not the
  per-specialisation tables; those are kind 7's), every role, every `how`,
  classed by an exhaustive match. A resolved row gives its entity's unit and,
  when `found` differs, the found declaration's unit (a using-declaration's
  shadow). A dependent row gives the units of its found set. A row whose
  entity is not under `from`, or is keyless, gives nothing (keyless units stay
  already).
- A row naming a **namespace** under `from` by a using-directive or a namespace
  alias gives one **witness**: the first unit, in Kiln's declaration order, of
  that namespace declared before the row. (The old namespace must still exist
  at that point; one stayer keeps it.)
- Filing: a row is filed under the file of its expansion location and under
  the file of each of its tokens' spelling locations (Kiln's `spelling_loc`
  and expansion file, as kind 1 bit 5 already reads them). No Slip code decides
  a token boundary.
- No positions and no names: sets dedupe across observers (one blob per header
  in the common case). Report text takes names from ownership entries.
- At least one of `units` non-empty or `incomplete`. An `incomplete` blob in an
  unvouched file does not fail the fold: it is printed in the freeze report and
  the judges decide.

Counter `m4.fold.s8_units` (S8-only stayers) and `m4.survey.owned_refs_bytes`
(tracked with the harness's memory numbers).

### 1.4 Cascade, stated plainly

- One unmapped TU does **not** freeze what its headers mention. It freezes
  what its own unedited text declares or names: on the order of 10^2 units for
  a file like CommandLine.cpp.
- Those units then stay for **every** observer (an entity has one name). If
  the unmapped file names `StringRef`, `StringRef` stays in the old root and
  moved code spells it `llvm::StringRef`. So a few unmapped TUs are enough to
  hold the hottest vocabulary types. This is inherent in the ruling; the only
  other choices are fixing the map, editing that TU by hand, or dropping it
  from the selection.
- It is resumable: a stayer is "not moved yet". When the map gap is fixed a
  second run moves the remainder.
- A guard that fires in a shared header fails every reader, all are frozen,
  the header becomes unvouched and everything in it stays. The blast radius of
  S8 is the blast radius of the failure. An empty edit set with 151 frozen
  observers is the honest output for that case.
- So the report ranks frozen observers by **marginal units** (units only that
  observer pins): that is the priority list for map fixes and Kiln requests.
- Rounds: one extra round per wave of new failures. Scale: S8 is linear in the
  blobs of the frozen observers' unvouched files; per-TU map parallelism is
  untouched; the fold stays a pure function of (survey shards, pins, `F`).

### 1.5 Observers with no facts (round 0 failed)

Nothing is known about what they name. For now: the run's plan state is
`incomplete` (§2), they are compiled by the harness and can be `broken` (§3).
The file-hold fallback (b) (every unit declared in an owned file they read
stays; needs only their include list) is **not** built now: the rehearsal has
no such observer. Build it when one appears on a corpus.

### 1.6 Known limits (each a permanent test, §4)

- **L1, one file read two ways.** A shared header region that only the frozen
  observer compiles (an `#if` arm) has no claims; a reference there to a mover
  is not respelled. Outcome: the observer is `broken`, visibly; the set is not
  accepted. Escalation if the corpus shows it: kind 29 by site, and "vouched"
  per site instead of per file.
- **L2, the frozen observer's silent vote on shared headers.** Mapped readers
  respell a header token for their reading; the frozen reader may resolve it
  differently. Same outcome and same escalation.
- Both are why S8 alone is never called proof: §2.

### 1.7 What the user is told and given

`frozen-explain.<round>` in the store and a "frozen observers" section in the
run report, one entry per frozen observer: main file; round first failed; the
failure cause as the map wrote it; its unvouched files; units it pins (count,
names) and how many only it pins; `incomplete` blobs. Then totals: movers
before and after S8. And the edit set (partial), with the three ways out:
fix the cause and rerun, migrate that file by hand, or drop it from the
selection.

## 2. The state model

Two different things were both called "accepted". They are separated.

- `edit_set_state` (per round, unchanged): reduce's own state. `accepted`
  means "reduce did not refuse the set". It says nothing about any observer.
  Spec text gets that sentence.
- **`plan_state`** (new, top level of the `migrate run` summary), the first
  that applies:

| `plan_state` | When | What is emitted |
|---|---|---|
| `refused` | reduce refused the final set, or `fold_error` | empty patch, empty overlay |
| `incomplete` | any other stop than `refusal_free` (`pin_none`, `stuck`, `max_pins`, `max_rounds`, `rq_unemitted`, `map_incomplete`), or a selected observer with `round0_status != ok` | patch and overlay **for diagnosis only**, marked so in the summary; never offered for writing |
| `partial` | stop `refusal_free` and `F` is not empty (every failed observer was frozen in the final fold) | patch, overlay, the frozen report; a candidate that is sound **if verification passes for every selected observer, frozen ones included** |
| `complete` | stop `refusal_free`, `F` empty | patch, overlay; same verification condition |

- **Accepted** is a word for the result, not the plan: `plan_state` is
  `complete` or `partial` **and** every selected observer that reads a changed
  file is verified (digest comparison) or unchanged. That is `spec/edits.md`
  §8.5 as it stands, with one refinement to carry into the product command
  when it exists: a planner failure in a migration map is a **failed run**
  (§4.6: shard `ok`, digests present, verified like every other), not an
  unparsed observer; `partial` concludes as `verified_with_residue` with
  reason `frozen_observers` and is written only with the flag that permits
  residue. Not built now (no product `slip migrate` yet); recorded so it is
  not redesigned.
- `migrate run` prints
  `migrate run: N round(s) (<stop>), plan <plan_state>, K changed file(s), F frozen, U unfrozen-failed`;
  `, strings changed N` ends the line when a stringized argument changed (`spec/migrate.md` §8.4).
- Summary additions: `plan_state`; per round `frozen_added`, `frozen_total`,
  `s8_units`; per unit `frozen: bool`, `frozen_round: uint|null`.

## 3. Harness accounting

### 3.1 Rules

1. **Every selected observer is judged by clang under the applied overlay**
   unless its inputs are fully known (round 0 `ok`) and none is a changed
   file. An observer with `round0_status != ok` is always compiled (unknown
   inputs are taken as read, as `spec/edits.md` §8.2 does). Map state never
   exempts an observer from clang or from verify.
2. Two new outcomes; nine in total, still mutually exclusive, sum = selected:
   - **`broken`**: the observer's final map failed, or it is frozen, or its
     round-0 parse failed; and a judge **rejects** its post-image. Cause
     `clang:<detail>` when clang rejects, else `verify:<cause>`.
   - **`frozen`**: the observer is in the final `F`, and it reads no changed
     file or both judges accept. Cause: its map failure cause. Sound, and not
     migration progress: kept apart from `verified` so the curve cannot be
     inflated by observers that were held.
3. `broken` is printed on the second line, directly after `wrong`, on every
   run, zero included. The command exits 1 when `broken != 0` and
   `plan_state` is `complete` or `partial` (the plan claimed soundness and a
   judge refuted it). Under `incomplete` nobody claimed anything: it is
   printed and recorded, and does not fail the command.
4. A raw diagnostic count **`clang_failed`** (every unit clang rejected,
   whatever its outcome) is printed with the totals and written to the
   history line. Invariant, checked: under `complete` or `partial`, no unit
   with a clang rejection is classified `refused`.
5. History line and plot: totals gain `broken`, `frozen`; the line gains
   `plan_state`, `clang_failed`, `s8_units`. A line without them reads as 0 /
   absent (older points stay valid); the sum check uses nine terms.

### 3.2 `classify_unit` precedence

`UnitEvidence` gains `frozen: bool`. `unmapped = final_map_failed || frozen ||
round0_status != "ok"`.

```
1. wrong          clang Rejected and verify Accepted                     (any unit; unchanged, first)
2. broken         unmapped and clang Rejected            -> "clang:<detail>"
                  unmapped and verify Rejected           -> "verify:<cause>"
3. frozen         frozen and (no judge ran because it reads no changed file,
                  or clang Accepted and verify Accepted)
4. indeterminate  unmapped, judged, and a verdict is missing or Indeterminate
                  (clang_report / verify_report / verify's cause)
5. refused:map_incomplete   final_map_failed and not frozen (judges accepted or none ran)
6. the existing arms, unchanged, for every other unit
```

Step 5 keeps today's rule for an unfrozen failed map that happens to compile.
Steps 2 to 4 are evaluated before any `refused` arm; that order is the fix.

### 3.3 `spec/harness.md` text (replaces the outcomes list and "Failed planning" lead)

> - **Mutually exclusive outcomes.** Every selected TU receives **exactly
>   one** of nine outcomes (their sum equals the selected TU count). Clang
>   judges the post-image of every selected TU that reads a changed file, and
>   of every TU whose round-0 parse failed; a failed or missing map never
>   exempts a TU from a judge. With **unmapped** meaning "final map failed or
>   missing, or frozen, or round-0 parse failed":
>   - `wrong`: `verify` accepts and `clang` rejects; must be `0`; printed
>     first; fails the command;
>   - `broken`: an unmapped TU whose post-image `clang` rejects (cause
>     `clang:<detail>`) or `verify` rejects (cause `verify:<cause>`). Printed
>     second on every run. Fails the command when the plan state is
>     `complete` or `partial`;
>   - `frozen`: a TU in the run's final frozen set that reads no changed file
>     or that both judges accept; its cause is its map failure;
>   - `verified`: `clang` and `verify` accept, this unit's final map
>     completed, and it is not frozen;
>   - `refused`: planning refused or withheld edits, or a judge rejected an
>     image whose plan had a known gap, for a TU that is not unmapped; and an
>     unfrozen TU with a failed final map that no judge rejected
>     (`map_incomplete`);
>   - `verify_rejected`, `clang_rejected`, `unchanged`, `indeterminate`: as
>     before, for TUs the rows above did not take; an unmapped TU with a
>     missing or indeterminate verdict is `indeterminate`.
>   The diagnostic count `clang_failed` is every TU `clang` rejected,
>   whatever its outcome.
> - **Failed planning.** A missing or failed round map freezes its observer
>   from the next round (`spec/migrate.md` §4.3, S8). A round stops
>   `refusal_free` with failed maps only when each of them was frozen in that
>   round's fold. `map_incomplete` is the stop of a last round with a failed
>   map that was not. `edit_set_state` is reduce's state and says nothing
>   about observers; the summary's `plan_state` (`refused`, `incomplete`,
>   `partial`, `complete`) is the planner's claim, and only `complete` and
>   `partial` claim that no selected observer is broken. (rest of the
>   paragraph unchanged)

`spec/migrate.md`: kind 29 in §2.2; S8 as item 6 of §4.3 (before the
fixed-point loop), `StayReason::S8Frozen = 9`; the loop text in §8/§9 N-D2;
`09` §4 gets the S8 row and §11.3 one paragraph ("an observer that cannot be
planned is repaired like a read-only user").

## 4. Tests and mutants

Permanent, non-`zz`:

| # | Where | Fixture | Asserts |
|---|---|---|---|
| T1 | `slip_cli/tests/migrate_run.rs` | the reviewer's reduced repro: `declarations.h`, observers `definition.cpp` + `user.cpp`, stays `before`/`Box`/`after` | U1: `plan_state == "incomplete"`, `definition.cpp` post-image fails clang (the defect, pinned). U4 flips it: `plan_state == "partial"`, `definition.cpp` frozen from round 2, `legacy::unrelated` and what `definition.cpp` names are `S8Frozen`, `declarations.h` is split not renamed, **both** post-images compile and run, `user.cpp` still edited |
| T2 | same | the existing `known_limit_wp321_...` test | no longer asserts `edit_set_state == "accepted"` as the verdict; asserts `plan_state` (`incomplete` in U1, `partial` in U4) and that `definition.cpp`, `second.cpp`, `healthy.cpp` all compile post-image |
| T3 | `xtask` classifier unit tests | synthetic evidence | the full precedence table of §3.2: each of the 6 steps, and each pair of adjacent steps in conflict (failed map + clang reject + refusal reasons -> `broken`, not `refused`; frozen + verify reject -> `broken`; frozen + both accept -> `frozen`; frozen + verify accepts + clang rejects -> `wrong`) |
| T4 | `xtask` harness fixture test | a two-TU corpus where one map fails and its post-image breaks | totals `broken 1`, printed second; exit 0 under `incomplete`, exit 1 when the summary says `partial`; `clang_failed` counted; history line carries the nine totals; an old history line still plots |
| T5 | `slip_reduce` fold tests | hand-built shards | S8a, S8b, the namespace witness, vouched vs unvouched (a file with one mapped reader seeds nothing), sticky seeds, `moves` does not override S8, observer-order independence of the basis digest with `F` set |
| T6 | `slip_cli` | round-k failure: an observer maps in round 1 and fails in round 2 after a pin | frozen in round 3, run converges, `rounds_run == 3`, no `map_incomplete` |
| T7 | `slip_cli` | ADL: unvouched file calls `g(x)` found by ADL only, `x`'s class otherwise a mover | the class stays (kind 7 + S4 with `g` S8-held); post-image compiles and runs |
| T8 | `slip_cli`, known limit L1 | shared header with an `#if` arm only the frozen observer compiles, naming a mover | `plan_state == "partial"` and the frozen observer's post-image fails clang: the test states that verification, not the plan, is the gate. Flips when per-site vouching lands |
| T9 | `slip_refactor` survey tests | kind 29 extraction | every `RefRole` arm, dependent found sets, a using-declaration shadow, macro body vs argument filing (spelling and expansion file), `incomplete` on a spec miss, TU-local units |
| T10 | `slip_cli` | a guard in a shared header fails every observer | all frozen, empty edit set, `plan_state == "partial"`, nothing broken |

Mutants that must die (each named in the package's review notes):

- M1: swap steps 2 and 5 of `classify_unit` (today's code). Killed by T3, T4.
- M2: skip clang for `final_map_failed` units. T4.
- M3: `broken` exits 1 never / always. T4.
- M4: `refusal_free` allowed with a failed map not in `F`. T6, T1.
- M5: unvouched computed as "has a frozen reader" (instead of "all readers
  frozen"): over-freeze. T5 (a mapped reader's file seeds nothing).
- M6: unvouched computed with final-round failures only (not sticky). T6.
- M7: S8a dropped (only references seed). T1 (`definition.cpp` defines a
  mover's member). M8: S8b dropped. T1.
- M9: policy `moves` overrides S8. T5.
- M10: kind 29 filed by spelling file only. T9 (macro argument case), T5.
- M11: `plan_state` reports `partial` when the stop is `pin_none`. T-level
  assertion in an existing `pin_none` test.
- M12: plot sums seven outcomes. T4.

## 5. Packages

Sole implementer, so mostly a chain; U2 can be reviewed while U1 lands.

| # | Package | Content | Depends | Size |
|---|---|---|---|---|
| **U1** | **Honest accounting** | `plan_state` in the `migrate run` summary (`refused`/`incomplete`/`complete`; `partial` reserved, never emitted yet); per-unit `frozen: false`; harness: clang for every selected observer per §3.1, outcomes `broken` and `frozen`, precedence §3.2, `clang_failed`, exit rule, history + plot (nine totals, old lines readable); `spec/harness.md` §3.3 text; T1 (defect form), T2, T3, T4; M1-M3, M11, M12 | none | S |
| U2 | Fact kind 29 `owned_refs` | model encoding, survey extraction, `spec/migrate.md` §2.2, T9, M10; `m4.survey.owned_refs_bytes` | none | S-M |
| U3 | Fold rule S8 | `FoldOptions::frozen`, unvouched files, S8a/S8b, `StayReason::S8Frozen`, `frozen-explain`, `m4.fold.s8_units`; `spec/migrate.md` §4.3; T5; M5, M7-M9 | U2 | M |
| U4 | The freeze loop | `F` in `migrate_run.rs`, `next_step`, stop rules, `plan_state: partial`, `verify_basis` over `ok` shards, the unvouched-edit guard, summary fields, the run report section; T1 flipped, T2, T6, T7, T8, T10; M4, M6 | U1, U3 | M |
| U5 | Curve run + report | corpus migrate on lib/Support; report movers before/after S8, frozen observers ranked by marginal units; `09` text | U4 | S |

**#142 is unblocked by U1 alone.** Its rework: merge main after U1, replace
the `edit_set_state == "accepted"` assertion per T2, land the reviewer's repro
as T1 (defect form). The guard (ledger row 120) is a legitimate fail-closed
map failure; with U1 the corpus shows CommandLine.cpp as `broken 1` under
`plan_state incomplete`, which is true and visible. WP-321's operator ties and
the MemInit/Injected reader are untouched. U4 then turns it to `frozen`.

Expected curve:

- After U1 (no planner change): `broken` appears (DynamicAPInt.cpp on main; +
  CommandLine.cpp once #142 lands); `refused` drops by the same count;
  `plan_state incomplete`; exit status unchanged. Any other failed-map TU that
  clang rejects surfaces here too: that number is the size of what was hidden.
- After U4: those TUs become `frozen` (or stay `broken` by L1/L2, visibly);
  `s8_units` > 0 and movers fall; other TUs replan against more stayers, so
  `verify_rejected` may move either way; `wrong` must stay 0, and `broken`
  must be 0 for any run that stops `refusal_free`.
- `verified` cannot rise through this work; it stops being overstated. The
  design's value for viability is that a run with unmapped observers can end
  in a state that is allowed to be called sound.

Follow-ups, not packages now: the file-hold fallback for round-0 failures
(§1.5); per-site vouching (L1/L2) if the corpus shows frozen observers ending
`broken`; `--frozen-from <summary>` to save the discovery round at scale; the
product conclude mapping of §2.

## 6. Kiln

- **Nothing new is required.** S8 reads records Kiln already gives: the
  written-reference table with resolved entities and found sets, spelling and
  expansion locations, `spec_misses()`, declaration order, and the lookup
  routes behind kind 7.
- **Not KR20.** `DeclFlags::USED` is odr-use per translation unit, with no
  place. S8 needs "what does this file's text name", which is the written-ref
  table. KR20 stays what it was: S2's cleanup. Do not tie the two.
- **One contract statement to ask for (small, no code expected):** that for a
  parsed file, every name token Kiln resolved has a written-ref row or a
  `spec_misses()` entry. S8's `incomplete` bit reads it. The judges backstop a
  miss, so this does not block.
- **Already pending and still the real cures:** the written opening of an
  explicit instantiation definition (ledger row 120; CommandLine.cpp) and the
  destructor-name record (at Kiln main, arrives with the pin move;
  DynamicAPInt.cpp). Each cure removes a frozen observer and its `s8_units`;
  U5's ranking is the priority order for such requests from now on.
