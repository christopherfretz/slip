# Convergence plan after #116 (LLVM lib/Support, llvm -> mason)

Inputs: main `74eec3a88` (worktree `run-272`), Kiln pin `07530ba1e`, Kiln main
`7b78a6365`. Results (coordinator workspace `.build/conv-74e`, after #116, and `.build/conv-5e2b`)
(before). One rerun was made with `--keep`; it reproduced the result bit for
bit (edit set `8b4979f4…`). All site-level numbers below come from that kept
store (`/build/slip-helper/corpus/llvm/migrate/llvm-mason-3073376/`), decoded
with the scripts in this directory.

## Summary

- The brief's premise is wrong in one respect. Every refusal class has pins
  except `contested`. The 274 `contested` sites are the only `pin none`
  refusals, and they alone set `has_pin_none`. That is a defect (D-A), not a
  missing feature.
- The classes are almost all secondary. The first cause is a false stay set:
  141 of the 153 S2 seeds are class templates and classes that are fully
  defined in owned headers (StringRef, Twine, ArrayRef, SmallVector, APInt,
  Expected, DenseMap, cl::opt, ...). They are held by the member rule's
  `incomplete` blanket (D-B). That makes 130 of 444 root openings mixed, 94 of
  them refused `stay_not_honoured`, and every reference to a "stayer" is then
  requalified (7,211 replace sites), which is where spell_rejected,
  contested, macro_body, tag_declares, crossing and found_split come from.
- The loop rule's conclusion (never apply a set with an uncured site, never
  keep a unit by itself) is right. Its position in the loop is wrong: it
  should stop only when a round adds no new pin.

## Loop rule

### Decision

Keep "a set with any blocking refusal is never applied". Reject "keep the
unit and let the rest proceed". Change the stop: a `pin none` refusal ends the
run only in a round that contributes no new pin.

### Why a unit cannot be kept

1. The unit of an edit is a file range, not a translation unit. A kept unit
   includes headers that the other units' edits change. After the apply it
   compiles against moved declarations whatever we decide about its main
   file, so "kept" does not mean "resolves as before". spec/edits.md §5.4
   makes the set one indivisible group for this reason.
2. The only keep the correctness argument supports is a declaration-unit
   stay: the entity keeps the old root and every reference to it from moved
   code is requalified (spec/migrate.md §8, §11; design 09 §3.2). That is a
   pin. Dependencies that keep using the old root are served by exactly this
   mechanism, so there is no second kind of keep to add.
3. A `pin none` site is by definition (WD4, the empty-pin invariant) one that
   no stay set cures. Keeping the units that see it does not cure it either:
   the site is in a shared file, and the units that are not kept still need
   an edit there.

So the unit-level report stays as it is: a unit whose inputs hold a refused
site is `refused`, and the accepted set is all or nothing.

### What changes

`migrate_run.rs` (about line 545) today:

    blocking refusal and has_pin_none          -> stop "pin_none"
    blocking refusal and new pins              -> continue
    blocking refusal and no new pins           -> "stuck"

New rule (R-loop):

    blocking refusal and new pins              -> continue (join pins, next round)
    blocking refusal, no new pins, pin none    -> stop "pin_none"
    blocking refusal, no new pins, no pin none -> stop "stuck"

Reason: a pin-none site in round N can disappear in round N+1 because other
sites' pins changed the stay set (a contested site is contested only under
the current stay set; SF-E1 already says round 1 cannot tell). Stopping at
the first one throws away the 767 sites in the same round that did offer
pins. With D-A fixed the expected number of pin-none sites is 0, but the rule
must not depend on that.

Two additions, both needed so that "the loop converged" cannot hide "the loop
pinned everything":

- `--max-pins` (design 09 §11.3, 2% of movers) is not enforced by the corpus
  harness. Before #116 the loop pinned 1,919 units (stay set 539 -> 2,484 of
  about 2,420 units, i.e. nearly all) to accept 90 edits. The harness should
  keep going past the budget (it is a measurement), but record
  `pins_over_budget: true`. `slip migrate` itself enforces the budget as
  designed and stops with `max_pins`.
- The history line gets `movers`, `stayers`, `stay_seeds_by_rule` and
  `pins_added`. A run is "real" only if movers stay near the survey estimate
  (2,083 movers / 337 stayers now; about 2,400 / 20 after D-B).

### Spec text

- design 09 §11.3, replace "`pin none` stops the run after its round, as
  `report` does" with: "A round with blocking refusals joins every pin set its
  refusals offer and runs again. The run stops with `pin_none` when a round's
  refusals include a `pin none` site and the round offers no pin that is not
  already in the stay set. It stops with `stuck` when no refusal is `pin
  none` and no pin is new. A set with a blocking refusal is never applied."
- spec/harness.md §6.5 (stop reasons): the same three lines, plus
  `pins_over_budget` and the four history fields.
- spec/migrate.md §8.3: add the note "A `pin none` site does not end the pin
  loop while other sites of the round still offer new pins."

### Tests (permanent, non-`zz`)

- `loop_pin_none_with_new_pins_continues`: fixture with one contested
  pin-none site and one `stay_not_honoured` site whose pin removes the
  contest; expect 2 rounds, `refusal_free`.
- `loop_pin_none_without_new_pins_stops`: the pin-none site alone; expect
  `pin_none` in round 1 and no edit applied.
- `loop_never_applies_refused_set`: after either stop, the tree's digest is
  unchanged.
- `history_records_movers_and_budget`: over-budget run sets
  `pins_over_budget` and the fields.

## Census

140 refused units, 11 unchanged (ABIBreak, AutoConvert, 4 BLAKE3 `.c`, 5
`reg*.c`). A unit carries a class when a refused site of that class is in a
file among its inputs. "Alone" is the number of units that carry only that
class.

| class | sites | pin state | units touched | alone | where the sites are | root cause | owner |
|---|---|---|---|---|---|---|---|
| stay_not_honoured | 94 | pins | 139 | 11 | 94 mixed root openings | block has movers and stayers, wraps are not wired (`Wraps::Unwired`); 130 of 444 openings are mixed because of D-B | D-B (Slip, S2), then WP-194 wraps (PR #98) |
| route_unseen | 37 | pins | 125 | 0 | 35 file scope, 2 refused root | P0 cannot see the route: specifier 250, route_incomplete 28, placement 7 (per observer) | Kiln record (KR-spec, below); shrinks with D-B |
| spell_rejected (= `rq_unemitted` 960 per observer) | 501 | pins | 108 | 0 (1 with rq_unemitted only) | 301 file scope, 192 refused root, 8 all_movers | a name in a nested namespace (`llvm::detail::SlowDynamicAPInt` 145, `sys::path::Style`, `vfs::FileSystem`) or an unqualified redeclaration inside `namespace llvm::sys::path` must be respelled because its root "stays" or because `using namespace llvm;` is not retargeted | D-B, then WP-245 (U1), then a Slip package for the tail |
| contested / `rq_contested` | 274 / 299 | **none** | 104 | 0 | 171 refused root, 103 all_movers | replace in one observer, keep in another; the replace claim has no subjects, so the site pins nothing | D-A (Slip, S) |
| found_split | 1 | pins | 104 | 0 | refused root, in a widely included header | one name finds a mover and a stayer | D-B |
| tag_declares | 24 | pins | 101 | 0 | 15 refused root, 9 all_movers | elaborated specifier that declares; cannot be qualified | D-B; tail: Slip, S |
| crossing | 12 | pins | 29 | 0 | 8 file scope, 2, 2 | edit range crosses a macro boundary | D-B / WP-245; tail: Kiln macro partial rows (batch53, in main, not in pin) |
| macro_body | 98 | pins | 14 | 0 | 53 file scope, 45 all_movers | site is in a macro body | WP-245 for the 53; tail: design 10 macro path |

Unit sets (the 140): 49 {contested, found_split, route_unseen, spell,
SNH, tag_declares}; 24 the same plus crossing; 16 {found_split, route_unseen,
spell, SNH}; 11 {SNH}; 10 {contested, route_unseen, SNH, tag_declares};
8 and 4 with macro_body; 7 {route_unseen, SNH}; the rest 11 in six small sets.

What would verify if only one class were cured: nothing for any class except
`stay_not_honoured` (11 units: BuryPointer, COM, DeltaAlgorithm, Errno,
ExtensibleRTTI, MathExtras, MemAlloc, Signposts,
UnicodeNameToCodepointGenerated, Valgrind, Watchdog). `stay_not_honoured`
plus `route_unseen` gives 18. No pair that leaves out `stay_not_honoured`
gives more than 1. The per-class counterfactual is the wrong question for
this run: 139 of 140 units carry `stay_not_honoured`, and the other classes
are produced by the same false stay set.

`rq_contested` 299 is the survey tally of contested requalification choices
(the same number as before #116); `contested` 274 is the reduce's count of
refused sites. They measure different things and neither is a fold error.

Stay set at the basis: 539 units. Seeds: S2 153, S7 358 (+12), S4 26, S1g 2.
Of the S2 seeds 12 are namespace-scope declarations with no definition in
the owned set and are genuine (`demangle`, `itaniumDemangle`,
`microsoftDemangle`, `nonMicrosoftDemangle`, `rustDemangle`, `dlangDemangle`,
`getArm64ECInsertionPointInMangledName`, `mapWindowsError`,
`mapLastWindowsError`, `cl::expandResponseFiles(int, …)`,
`sys::fs::status_known(const Twine&, bool&)`, `operator<<(raw_ostream&,
time_point<UtcClock>)`). 141 come from the member rule: 59 by `incomplete`
only, 81 by `incomplete` and `used`, 1 with `virtual`. S4 and S7 are
consequences of those.

## Plan

Ordered by verified units gained per effort. Curves are estimates; the runs
decide. `wrong` must stay 0 at every step.

| # | package | size | trusted base | expected curve (verified / refused / unchanged) |
|---|---|---|---|---|
| now | | | | 0 / 140 / 11 |
| 1 | P1: requalifier replace subjects (D-A) + loop rule R-loop + history fields | S | no (requalify, CLI loop); spec §8.3/§11.8 text is | 4-10 / 130-136 / 11, `pins_over_budget` true. Restores the loop and the pin feedback; not a real run yet |
| 2 | P2: S2 member rule uses Kiln's emission query (D-B) | M | **yes** (changes the stay set; spec §2.2, §4.3) | stay set 539 -> about 20; mixed openings 130 -> under 10; replace sites 7,211 -> hundreds. First real run: 40-90 verified |
| 3 | WP-194 wraps (PR #98, at FR6: apply the Fable revisit trigger (d) before another round) | M | **yes** | removes `stay_not_honoured` for the genuine mixed blocks (Demangle.h, CommandLine.h, FileSystem.h, Chrono.h, WindowsError.h): +10-30 |
| 4 | WP-245 U1: retarget `using namespace llvm;` and friends | L | **yes** | removes the file-scope rung-3 edits (1,652 `::mason::X` replaces, 301 spell_rejected, 53 macro_body, 35 route_unseen at file scope): 100-125 verified |
| 5 | WP-291 pin move to Kiln main, then tail packages: `tag_declares` (S), nested-view spelling (S/M, after a census on the step-4 run), macro_body via design 10 | S each | no | 125-140 |
| K | Kiln: KR20 (use record), KR-spec (specifier route). In parallel from step 1 | | Kiln | lets step 2's remaining scan and `route_unseen` be deleted rather than tuned |

Notes on order:

- P1 first because it is small and without it no later run reaches the
  judge. Do not spend review rounds on the pinned-everything result.
- P2 is the step that moves the first real run. It needs no new Kiln work:
  WP-3867's `fn_emission` is in the pin already and answers the case
  ("An unused member of an implicit instantiation is never `Unknown`.
  Without a body it answers `OnUse(ImplicitInstantiation)` from its
  pattern"). `defined.rs` still carries the predicate that ledger row 43
  says `fn_emission` replaces.
- Steps 3 and 4 are independent of each other and of the tail; run them in
  parallel with P2's review. Do not start the spell_rejected tail before the
  step-2 run: most of the 501 sites should not exist.
- Run `corpus migrate` after each merge and record movers and stay seeds with
  the curve.

### P1 in detail (S)

- `requalify/claims.rs`, `Stance::Replace`: subjects are the §11.9(1) movers
  (holder and found units), the same set `resolve_pins` gives the site's
  refusals. Spec §11.8 gets the sentence; §8.3 then yields a non-empty joined
  pin set for a contested site.
- R-loop and the history fields as in "Loop rule".
- Tests: the four loop tests; `contested_replace_pins_holder_and_found`
  (D-A's reproduction); the WD4 property over the relocate suites: no
  `contested` refusal has an empty pin set when a replace claim is in it.

### P2 in detail (M, trusted base)

- A member of an implicit instantiation with no body is `defined` when
  `fn_emission` answers `OnUse(ImplicitInstantiation)` and its pattern's body
  is in an owned file; declared-only when the answer is `Elsewhere(…)`;
  `Unknown(…)` stays `unit_unknown`. Delete `class_emission_overpin`'s
  predicate in favour of `vtable_emission` in the same package (ledger rows
  13 and 43).
- `incomplete` is not raised from expressions in uninstantiated template
  patterns (they are not uses; the instantiations are scanned), and when
  raised it applies to members the observer cannot classify, not to every
  declared-only member the observer saw. Until KR20 lands this stays a scan;
  the package must say so in the ledger.
- Tests: D-B's reproduction (S2 = 0 with the `to_address` line); the
  `extern template` variant (S2 = 1, stays); a member declared and never
  defined (stays); a virtual member defined in an unowned file (stays).
- Independent review must probe the unsound direction: a class that does
  need to stay and no longer does. This is the only step that can produce a
  `wrong`.

## Defects

### D-A: contested sites are `pin none` (violates WD4)

`crates/slip_refactor/src/relocate/requalify/claims.rs`,
`write_claims_declining`, `Stance::Replace`: `let subjects = Vec::new();`.
By spec/migrate.md §8.3 a contested site pins the joined subjects of its
rejected replace, so it pins nothing, and `collect_refusal_pins` sets
`has_pin_none`. WD4 allows `pin none` on a contested site only when no stay
set cures it; staying the holder and the found movers does.

Evidence: all 274 `contested` refusals in edit set `8b4979f4…` have a pins
entry with empty pins and empty reasons; every other class has pins;
`m4.rq.pin_none` is 0, so the requalifier itself never meant `pin none`.

Confirmed reproduction: the corpus store (last paragraph). The small fixture
below is a sketch that I did not run; the implementer must make it produce
the contested site before fixing.

Fixture sketch for `contested_replace_pins_holder_and_found`: owned
header `h.h`

    namespace legacy { struct A {}; struct B { A a; }; void dep(A); }

with `dep` declared only (S2 stays it, S4 stays nothing else), `a.cpp` that
includes a second owned header making `A` a stayer in that observer's view
(a declared-only friend of `A`), and `b.cpp` that does not. Round 1 of
`slip migrate plan` gives a `contested` refusal at `A` in `B` with
`pin none`; expected: pins = {A, B}.
On the corpus: `slip dump` of
`/build/slip-helper/corpus/llvm/migrate/llvm-mason-3073376/…/edits/8b4979f4….edts`,
section pins, any site whose refusal is `contested`.

### D-B: S2 holds fully defined class templates (the root cause)

`crates/slip_refactor/src/relocate/defined.rs`. Two parts:

(a) an uninstantiated member of an implicit instantiation is recorded
    declared-only although its pattern has a body in an owned file;
(b) `incomplete` is raised by a dependent member access with a non-identifier
    name in a template pattern (`P.operator->()`,
    `this->MutableArrayRef<T>::operator=(Other)`,
    `static_cast<DerivedT *>(this)->operator+=(1)`), and it then applies to
    every declared-only member the observer saw.

On the corpus 124 of 151 observers have an `incomplete` record, 101 each
from `ADT/STLExtras.h:2544`, `ADT/ArrayRef.h:463`, `ADT/iterator.h:157`.

Reproduction (confirmed with the release `slip`, files in `p1/`):

    // src/h.h (owned)
    namespace legacy {
    template <class T> struct V { void push(T) {} T get() const { return T(); } void never() {} };
    struct S { template <class T> bool as(T &r) const { r = T(); return true; } int n() const { return 0; } };
    struct P { int q; };
    template <class T> void destroy(T *p) { p->~T(); }
    template <class Ptr> auto to_address(const Ptr &P) { return P.operator->(); }
    }
    // a.cpp
    #include "h.h"
    int f() { legacy::V<int> v; v.push(1); legacy::S s; int x; s.as(x); legacy::P p{1}; return x + p.q; }
    // b.cpp
    #include "h.h"
    int g() { legacy::V<int> v; return v.get(); }

`slip migrate survey --db … --owned src --from legacy --to acme` (a command that
WP-1022 removed) reports
`S2 declared_only: 1` (`legacy::V`). Without the `to_address` line it reports
0. `V` is entirely inline in an owned header; the stay is false.

This is also an instance of the finding class "Slip emulates C++ semantics
that Kiln implements" (use and emission), so it goes to Kiln records, not to
a better scan.

### D-C: the pin budget is not enforced or recorded

Before #116 the run "converged" by pinning 1,919 units. Nothing in the result
or the history line shows it. Reproduction: `.build/conv-5e2b` result,
`rounds[*].pins_added` 1,621 + 217 + 81 against about 2,083 movers. Fixed in
P1 (history fields, `pins_over_budget`).

### Not defects

- `rq_contested` 299 against `contested` 274: different measures (above).
- `indeterminate.unaccounted` 1,041 equals the refusal count 1,041 by
  coincidence; it was 1,041 before #116 too (992
  `spelling.converted_argument`, 49 `destructor_name`).
- `rq_unemitted` 960 is `spell_rejected` counted per observer.

## Kiln requests

Checked against Kiln main `7b78a6365`.

1. **None needed for P2.** WP-3867 (`kiln_abi::emission`: `fn_emission`,
   `vtable_emission`) is in Slip's pin. Slip must start using it.
2. **KR20, use record** (drafted in `slip/docs/requests/KR20-use-site-record.md`,
   not sent; nothing on Kiln main: `spec/ast.md` lists `DeclFlags::USED`
   with no contract, no backlog row). Ask for: a specified contract for
   `USED` on functions, variables and members (odr-use at the end of the
   unit, instantiations included), and a per-unit list of entities used but
   not defined in the unit. With it Slip deletes the use scan and the
   `incomplete` flag entirely (ledger rows 13, 43). Priority: high, after
   whatever WP-291 needs. Design part for Kiln: what "used" means for a
   dependent member access that no instantiation resolves.
3. **KR-spec, route of a specifier**: 250 of the per-observer `unseen`
   outcomes are `specifier`: P0 has no lookup record for a name in a
   declaration specifier position. Ask for the same lookup-route record that
   expressions have. Send it after the step-2 run with the residual count and
   two reduced sites; check first whether batch53's rows cover part of it.
4. **Pin move WP-291** before step 5: `crossing` and `macro_body` tails
   depend on batch53's macro partial rows.

## Housekeeping for the coordinator

- The rerun appended one line to
  `bench/history/llvm.migrate.history.jsonl` in `run-272` (the worktree shows
  it modified). It duplicates the `74eec3a88` line.
- Kept store to reap: `/build/slip-helper/corpus/llvm/migrate/llvm-mason-3073376/`
  (115 MB). Scratch here: `sh1/` is 220 MB.
