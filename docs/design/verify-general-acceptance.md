# Verify as a property of verify: one result, three general rules

Design pass of 2026-12-19. Slip read at `origin/main` 4d2f26e44, Kiln at Slip's pin
4b1053ef5. Nothing was built or run. Evidence comes from the specs, the code, and three
kept stores:

- migration: the kept SupportTests+IR closure run at main 4d2f26e44 (398 commands)
- run A (a rename, declared as a rule): the `rename_member` script run of WP-092 on the same closure, at 7705acd25
- run B (a script that swaps arguments, declared as exemptions): the `swap_arguments` script run of WP-092 on the same closure, at 7705acd25

In this document "A" and "B" always mean these two script runs.

The full-closure per-cause table (PR #306) was not available. Section 9 says which rows of
it decide which open choices. Where a number below is a bound or an estimate, it says so.

## 0. The answer in one page

Verify's accept rules are sound, and they are general in what they prove. They are
reachable only from the migration because of five places in the code, not because of any
argument that needs a namespace rule:

| # | Where the rule is wired to the migration | What the rule really depends on |
|---|---|---|
| 1 | `edits.md` §8.2: with a rule table every observer gets a job, and the job's comparison decides its verdict | Nothing. An observer whose image is byte-identical is unchanged (`verify.md` §5.5 says so itself) |
| 2 | `conclude.rs::permits` reads only `RunVerdict::Verified` and `t.mismatch == 0`; only `run/migration.rs::migration_verdicts` reads the tier; `run.rs::outcome_verdict` needs `closed_world_complete()` | The tier is a per-observer claim (Claim T). Only pattern residue needs the closed world |
| 3 | G-str (stringized arguments): `verify_job.rs::overlay_markable_edits`, `relaxed_active_for`, `compare.rs::site_passes` (string arm), the relaxed fold check in `run.rs` all need `has_namespace_rule` | A claim on the edited name and Kiln's stringize provenance. No rule is used |
| 4 | WP-345 (a failed attempt on one side, compared through the selection it fed) needs `RelaxedContext`, which exists only under a namespace rule | The equality of the attempt's holders. No rule is used |
| 5 | `ownership_pending` makes any run with a rule not verified | Only a namespace rule's mapping depends on which part a file belongs to |

The design is three general rules and one result:

- **Rule U (identical image).** An observer that read no file of the overlay, and in which
  no rule matched a key, is `unchanged`, with or without rules. Its job still runs, for agreement only.
- **Rule P (evidence follows its selection).** A substitution unit (key kind 34) is evidence
  for the selections made at its places. Its difference is accepted exactly when every
  selection it fed is accounted for: equal, accepted by a relaxed pair, or declared changed
  at that site. This is WP-345's rule, stated without the namespace rule, and extended to
  string-accepted holders and to exempt sites.
- **Rule S (a declared change is a site).** A declared behaviour change is the bytes the
  edit owns, never an entity as a whole. Design 08 §9.2 has this rule and WP-185 built its
  library (`slip_digest::tree::edit_verdict`). It is connected to nothing. Connecting it is
  the answer to derived keys under an exemption.
- **One result.** `Report::acceptance()` in `slip_verify`: per observer a tier (strict, by
  outcome, not accepted) with reasons from a closed list, and one run tier. Every consumer
  reads it. The migration adds its own reasons on top and computes none of the tier itself.

What does not change: `wrong` stays 0 by the same arguments as today. No rule here accepts
an indeterminate program unit, no key-level exemption reaches a derived key, G-pat and
G-dep stay behind the namespace rule, and no plan-time refusal, gate or certificate is
added.

Expected effect, before the per-cause table (details in section 10):

| Run | Today | After U + one result + G-str | Still open |
|---|---|---|---|
| A (rename) | verified 30, mismatch 368, ownership pending 9 | unchanged 395, by outcome up to 3 | ownership pending 9 (owner decision O1) |
| B (script) | unchanged 393, mismatch 5 | unchanged 393, by outcome up to 4 | 1 command: `derived_changed` under a declared site (Rule S) |
| migration | strict 30, by outcome 269, not accepted 99 | same | 14 need the spelling reader fix; up to 71 need Rule P's remainder; 13 are the planner's |

"Up to" means: if R1 to R5 hold in those observers. That is not printed by `slip script
check` today, so it could not be read from the stores.

## 1. What the three stores say

### 1.1 Experiment A: 365 of 368 mismatches are observers whose image did not change

`check.log`: "declared ...: rules 1, exempt 0", "edit 23 in 4 file(s); shared 1; most
observers 3", "verify: verified 30, unchanged 0, mismatch 368", "ownership pending: 9
observer(s)", "spellings: passed 22, failed 0". `apply.log`: "its state `not_verified`
(mismatch 368, ownership pending 9) does not permit `--patch` with the options given;
nothing was written".

The four edited files are `KnownBits.h` and the three files that include it
(`lib/Support/KnownBits.cpp`, `lib/IR/ConstantRange.cpp`, `unittests/Support/KnownBitsTest.cpp`).
"most observers 3" is the edit set's own count, and a textual check of the include closure
agrees: three commands reach `KnownBits.h`. So 395 of 398 observers read no overlay file
(V0 prints the exact number from the shards' `inputs`). Their post-image is their pre-image. They are `mismatch` because their job compares
the image with itself and every indeterminate key is a finding (`verify.md` §4 step 3:
"Every key that has a unit with the indeterminate flag in `Vp` or in `Vq` is one finding
`derived_indeterminate`").

`edits.md` §8.2 already says what should happen: "The post-image of an observer that read
no overlay file is its pre-image, and its own verdict is not in doubt; the job is there for
the agreement check". The code does not do what the sentence says.

The three real observers: `ConstantRange.cpp` "331 finding(s), 331 indeterminate",
`KnownBits.cpp` "24 finding(s), 24 indeterminate", and `KnownBitsTest.cpp` with the one
determinate finding of the run: "finding changed (anonymous
namespace)::KnownBitsTest_GetMinMaxVal_Test::TestBody() ... KnownBitsTest.cpp:668:7". That
is a renamed name inside a stringized macro argument. G-str would accept it, and G-str is
off without a namespace rule.

### 1.2 Experiment B: the tier is never read, and a declared site has no derived form

`check.log`: "declared ...: rules 0, exempt 21", "verify: verified 0, unchanged 393,
mismatch 5". With no rule the 393 unchanged observers get no job, which is Rule U already.
Four of the five mismatches have indeterminate findings only (`ErrorTest.cpp` 1088 of 1088,
`raw_ostream.cpp` 249 of 249, `Parallel.cpp` 428 of 428,
`PerThreadBumpPtrAllocatorTest.cpp` 545 of 545). The fifth, `ParallelTest.cpp`, has one
determinate finding:

```
finding derived_changed llvm::parallelForEachError<int (&)[6], (lambda)>(int (&)[6], (lambda))::<definition>
  ... Parallel.h:285:39
```

The edit is at `Parallel.h:285`, `joinErrors(unwrap(Lhs), unwrap(Rhs))`, inside a lambda
inside the function template. The transform called `expect_changed` 17 times, on the
pattern and on each closure's `operator()` it saw (13 distinct keys at `Parallel.h:285:21`).
The specialisation's `<definition>` is a derived unit, and "No exemption applies to a
derived key" (`verify.md` §4 step 3). So any behaviour-changing edit inside a template that
some observer instantiates cannot verify today, whatever the transform declares.

No patch was written, so build and tests never judged the candidate. A consumer other than
the migration has no way to produce a candidate that verify did not accept.

### 1.3 The migration: 99 not accepted, in six classes

`.build/verify-split.py`: "commands 398: strict 30, by outcome 269, NOT accepted 99
(only-indeterminate 14, with determinate differences 85)". Finding groups 26,735:
`derived_indeterminate` 26,618 (26,600 of them with pre digest equal to post digest),
`derived_changed` 113, `removed` 2, `added` 2. Migration verdicts: 269 by outcome, 99
unverified (mismatch), 21 verified, 9 unverified (ownership): nine strict-verified C files
held by `ownership_pending`, openers in `/usr/include/stdlib.h:327`, `:1149`,
`string.h:428`.

The 113 `derived_changed` groups, read one by one:

| Class | Groups | Observers | What it is | A finding read |
|---|---|---|---|---|
| a | 7 | 51 to 54 each | A failed candidate lost: `BitmaskEnum.h:189` expands `LLVM_ENABLE_BITMASK_ENUMS_IN_NAMESPACE()` to using-declarations inside `llvm`. The header stays, the enumerations moved, so ADL from `mason` no longer reaches the operator templates. All pre-only | "bindings in deduction of ... `llvm::BitmaskEnumDetail::operator|(E, E)<llvm::GEPNoWrapFlags::(anonymous enum for InBoundsFlag)>`" at `BitmaskEnum.h:151`; "bindings in the match of `llvm::is_bitmask_enum<..., enable_if<sizeof(E::LLVM_BITMASK_LARGEST_ENUMERATOR) >= 0>>`" at `:102` |
| b | about 30 | 21 each for the Dwarf ones, else 1 | A failed candidate lost: the template `llvm::operator<<(OStream &&, const T &)` at `raw_ostream.h:426` stays in `llvm` (the patch closes and reopens the namespace around it); argument types moved. The followers in `<type_traits>` (`std::enable_if_t<false, const llvm::dwarf::GDBIndexEntryKind &>` at `:2711`, `__or_fn`, `__and_fn`) are the same lost attempts' inner substitutions | "`<const llvm::dwarf::GDBIndexEntryKind &, ...KIND_OFFSET>`" (first `Verifier.cpp`); "`<std::basic_ostream<char>&, llvm::AddressRange>`" |
| c | about 22 | 1 each | G-str fallout: a stringized argument changed a literal's length, so the same failed deduction is keyed by another array bound. Pre-only `<llvm::raw_svector_ostream &, char[N]>`, post-only `<mason::raw_svector_ostream &, char[M]>`, equal digests (`0041e6fd...`, `781f4382...`), plus 18 unnamed groups from `Path.cpp` (10 pre, 8 post) | LLVM's `ASSERT_NO_ERROR(x)`: `Message << #x ": did not return errc::success.\n"` |
| d | 4 | 1 (`YAMLIOTest.cpp`) | A successful match whose digest differs on both sides: "bindings in the match of `llvm_gtest::StreamSwitch<T, decltype((void)(std::declval<llvm::raw_ostream &>() << ConvertibleTo<const T &>()))>` for `<llvm::yaml::Hex16, void>`" at gtest `internal/custom/raw-ostream.h:66`. The patch edits line 55 of that file | pre `8c720712...`, post `fe5725f3...`. Which field differs is not in the report |
| e | 4 | 1 (`JSONTest.cpp`) | Three pre-only deductions of `llvm::json::Value::Value(T)` at `JSON.h:355/362/370` and one operand unit changed on both sides (`std::__remove_cv_t`, `type_traits:311`) | |
| f | 4 (2 removed, 2 added) | 12 and 1 | Dropped nominations: a global `using namespace llvm;` whose post reading "does not name `mason`" (first `CommandLine.cpp:47`), and `KnownBitsTest.h:20`. The planner did split the next line, `using namespace cl;` | "added `<using_directive llvm (the part the rule moves)>`" |

Two facts about these that the report cannot give, and that decide packages:

- **Why WP-345 did not accept classes a, b and e.** The rule exists
  (`spec/landed/verify/WP-345.md`): a one-sided failed attempt is no finding when its places
  prove and every holder is equal or accepted by step 2r. Each of these attempts reached
  `verify.relaxed.attempts_unproven`. The reason (`place/none`, `place/incomplete`,
  `place/unswept`, `place/no-construct`, `place/no-selection`, `place/no-holder-unit`,
  `place/no-outer-unit`, `place/not-selection`, a holder that differs, a holder that is
  indeterminate) is in memory during the job and in no report.
- **Which commands hold which classes.** A finding group carries a count and a first
  observer, not the observers. Class a alone is in at most 54 of the 85 commands. An exact
  cover is not computable from the store.

Class c has its reason in the spec. `verify.md` §4 ("A failed substitution attempt"): "A
changed string site needs a link from the attempt's deduced argument to that literal
operand before it can discharge the attempt. A selection place alone does not supply that
link." The code is `compare.rs` ~1313: `settled` keeps only accepted pairs with
`strings == 0`.

## 2. A. The result model

### 2.1 What exists

- Per observer, the tier is already computed in trusted code in every job:
  `slip_verify::outcome::by_outcome(findings, pre, post, relaxed)`, called from
  `slip_cli/src/verify_job.rs` (~1505, ~1649), written to shard section 49. That part is
  general.
- Per run, three readers disagree. `run.rs::verdict()` is strict.
  `run.rs::outcome_verdict()` (~2738) returns `verified_by_outcome` only when
  `closed_world_complete()`, which is false for every run that did not request the pattern
  premise. `run/migration.rs::migration_verdicts` (~560) is the only code that turns the
  tier into a per-observer answer with reasons.
- `slip_verify::conclude::{state_with, permits}` never read the tier. `permits` needs
  `result.verdict == Some(RunVerdict::Verified)` and `t.mismatch == 0`. So `slip rename` and
  `slip script` can only ever write at strict.

### 2.2 The result

One function in the trusted base, in a new `crates/slip_verify/src/run/acceptance.rs`:

```
Report::acceptance(&self) -> Acceptance

Acceptance := run:       Tier
              observers: list<ObserverAcceptance>       plan order
              reasons:   list<RunReason>                run-wide, closed list
              limits:    list<Limit>                    reported, never a tier

ObserverAcceptance := observer: digest, tier: Tier, reasons: list<Reason>

Tier   := strict | by_outcome | not_accepted

Reason := finding(kind, n)                 a determinate finding; kind is §6's
        | tier_rule(rule, cause, n)        R1..R5 refused: the `not_waived` row of PR #306
        | attempt(why, n)                  an unproven attempt and its reason (section 7)
        | consequence(site, n)             a derived finding under a declared site (section 5)
        | coverage(state)                  not_parsed, unverifiable, never_parsed, failed
        | stale(rule) | spelling(obligation)

RunReason := no_observer | partial | ownership_conflict | ownership_pending
           | pattern_premise_incomplete | pattern_residue
```

Rules, all computed from fields the `Report` already holds:

- An observer is `strict` when its state is `verified` or `unchanged`; `by_outcome` when
  its state is `mismatch` and it is in `outcome_observers()`; else `not_accepted`.
- The run is `strict` when `verdict()` is `Verified`. It is `by_outcome` when no observer is
  `not_accepted`, there is no run-wide failure, no stale observer, every obligation passed,
  and no `RunReason` applies. Else `not_accepted`.
- `pattern_premise_incomplete` applies **only when some shard's relaxed section has a
  changed set site** (the fold already knows: `any_changed`). The closed-world premise backs
  G-pat's main-file and unwitnessed-pattern arguments (`m4-trusted-base-gaps.md` §3.4) and
  nothing else in the tier. Today `outcome_verdict()` demands it of every run. A run with no
  accepted set site has nothing for the closed world to back.
- `ownership_pending` applies as section 2.6 decides.

`run.rs::outcome_verdict()` and `outcome_observers()` become thin readers of this. The
strict `verdict()` is untouched (but for O1, section 2.6), and so is every observer state of `verify.md` §7. The tier
stays a projection: "The verdict stays `mismatch`, the observer's state and the run's
verdict do not change" (step 5) remains true.

**Corrections and the owner's amendment (WP-284). They win over the text of sections 2.2 to
2.4; `spec/verify.md` §7.4 and `spec/edits.md` §8.5 are the rules as built.**

- Amendment: strict verification is retired as a goal. Accepted by outcome is *the*
  acceptance for every consumer. There is no `--require strict` option and no policy
  parameter in `permits`; nothing is stored about a requirement. The strict and by-outcome
  counts stay in reports and the tier line as labels only.
- C1: strict is not "verified or unchanged". A verified observer with an unwitnessed pattern
  site is `by_outcome` when the closed world waives the site, else `not_accepted` with
  `pattern_residue`, as `migration_verdicts` said. A comparison that did not request the
  closed world does not attribute its sites to observers, so any unwitnessed site there is
  the run reason `pattern_residue`.
- C2: `permits` stays fail closed. `verdict == Verified` used to stand in for blockers the
  stored result does not hold (pending ownership, ownership conflicts, rejected kept keys,
  pattern residue, a set refusal, failed runs, unparsed observers). So: `RSLT` version 5
  stores the run's `RunReason` list and `permits` needs it empty; `VerifiedByOutcome` is
  derived from `acceptance().run` after the unparsed row (a by-outcome run with an unparsed
  observer and no `--allow-unparsed` is `not_verified`), and residue, refusals, failed runs
  and error reports need `--allow-residue` and `--allow-errors` as for
  `verified_with_residue`; `Tally.by_outcome` counts the observers that are `mismatch` and
  in the tier, and the reader enforces `by_outcome <= mismatch`.
- C3: the closed world is needed only beside a changed set site with `CHANGED_OWNED` or a
  site the closed world waives (the comparison requested it); a transform passes
  `requested = false`. `any_changed` above reads `any_owned`.
- C4: a run whose every observer is by outcome (none strict, none unchanged) is permitted:
  "at least one verified or unchanged" becomes "at least one observer in an accepted tier".
- As built, the reason list is: per observer `finding`, `notes`, `tier_rule` (the rule of
  the refusal counter; the shard records no cause), `coverage`, `residue`,
  `pattern_residue`, and, without changing the tier, `stale`, `spelling` and
  `ownership_pending`; run-wide `no_observer`, `partial`, `stale`, `spelling`,
  `kept_rejected`, `ownership_conflict`, `ownership_pending`, `pattern_premise_incomplete`,
  `pattern_residue`. `attempt` and `consequence` read facts of sections 5 and 7, and
  `limits` is section 2.6's: none is in WP-284.

### 2.3 Where the by-outcome conclusion moves

| Conclusion | Today | After |
|---|---|---|
| Observer passes R1 to R5 | `outcome::by_outcome`, every job | same |
| Observer's tier and reasons | `run/migration.rs::migration_verdicts` | `run/acceptance.rs::Report::acceptance` |
| Run's tier | `run.rs::outcome_verdict`, closed world required | `acceptance().run`, closed world required only beside accepted set sites |
| May a consumer write | `conclude.rs::permits`, strict only | `permits(result, set, allow)`: `VerifiedByOutcome` is accepted (amendment: no `accept` parameter) |
| Stored result | `State` has no by-outcome value | `State::VerifiedByOutcome`, `Tally.by_outcome`, `run_reasons` |

`edits.md` §8.5: container `RSLT` version 5 adds `State verified_by_outcome = 5`,
`Tally.by_outcome: uv` and `run_reasons: list<RunReason>` (C2). A writer writes version 5
only when the state is `verified_by_outcome`, so every existing result keeps its bytes and
content id (the pattern versions 3 and 4 used). For `VerifiedByOutcome`, `permits` replaces
`t.mismatch == 0` with `t.mismatch == t.by_outcome` and needs `run_reasons` empty; every
other condition (not partial, no stale, spellings, residue) is unchanged.

### 2.4 Each consumer's policy

The trusted base decides the tier. By the owner's amendment (section 2.2) no consumer
chooses a tier: accepted by outcome is the acceptance of every consumer.

| Consumer | Writes a patch or tree when | Prints |
|---|---|---|
| `slip migrate` | as today: its ladder and publication gate (`migrate.md`), reading `acceptance()` plus its own reasons | moved %, strict, by outcome, not accepted |
| `slip rename` | the run is accepted (strict or by outcome) and `permits` | the tier line: strict, by outcome, not accepted |
| `slip check` (the script form), `apply` | the same | the same |
| any later transform | the same | the same |

By outcome is the acceptance because that is the project's verify target (decision of
2026-12-07: what counts is that everything still resolves to the same entities), and the
strict number is printed beside it everywhere, as a label.

One export for all consumers (not in WP-284): `--candidate-patch <path>`. It writes the patch of the edit
set when the result does **not** permit a write, with a first line that says it is not
verified, and changes no state. It is the non-migration form of what the migration's forced
image already is. It is needed for "propose, then judge": without it build and tests cannot
judge a candidate that verify did not accept, and neither `wrong` nor false refusals can be
measured on rename and script runs. It is not a gate and adds no acceptance.

### 2.5 What stays migration-specific, and why

| Stays with the namespace rule | Why it cannot be general |
|---|---|
| G-pat set sites, G-dep (`compare.rs::site_passes`, set arm; `relax.rs`) | Their soundness classes lost and gained candidates by the rule's mapping (mover, stayer) and need `namespace_rule_used`. Without a rule there is no class. `m4-trusted-base-gaps.md` §5.1: "G-dep's (N1) and G-pat's never" |
| Closed world, pattern residue, unwitnessed patterns | They back G-pat only |
| Nomination counters and the publication gate (`verify.findings.nominations*`, `migrate.md`) | A nomination's part reading exists only under a namespace rule |
| Ownership fold (conflict, unkeyable entry, §9.6) | It decides which part of a namespace a file's entities belong to |
| The site judge (`MigrationReason::SiteRefuted`, `Blinded`, `Unobserved`) and the pin loop | The planner's proposals and their causes |

General, and to be reachable by every consumer: steps 1 to 4, the tier (step 5), G-str,
WP-345's attempt rule, spelled obligations (§10), agreement and stale (§9.2, for any rule),
`unchanged` (§5.5).

### 2.6 Ownership pending without a namespace rule

What it is: `verify.md` §2.1 rule (2) and §9.3. A read-only file skipped a conditional
group that holds an inclusion. Another build (the dependency's own) may enter the group.
The walk holds the cause pending in a translation unit where no rule matched a key, and the
job writes shard section 44. "Its verdict is unchanged: a `verified` verdict with the
section stays `verified` for the observer, and the run is not verified by the section." A
run with no rule refuses the section (`run.rs` ~1732), so it arises only with rules.
Experiment A shows it for a rename: 9 observers, all C files, openers
`/usr/include/stdio.h:941:1`, `llvm/Support/Compiler.h:117:1` and Kiln's own `stddef.h:38:1`.

What it means there: nothing about any comparison this run made. It is a statement about a
configuration that is not in the compile database. The same class of fact is already
reported and not refused: "note: verify.ownership.predefine_skipped_includes 21841 (...;
not refused, a lower bound until Kiln WP-3865, limit (iii))" (since WP-242 by
what the inclusion names, `spec/landed/verify/WP-242.md`).

Why a namespace rule is different: under a namespace rule a key's mapping depends on the
part its file belongs to, so hidden content can change which entities the rule moves
("Both causes depend on the table", §2.1). A rule that is not a namespace rule maps by key
alone. No digest and no mapping of this run depends on the hidden group.

Proposal (owner decision **O1**, because it changes the claim in `verify.md` §9.3):

- The trusted base decides from `Declared`, not from a consumer flag: with a namespace rule
  in the table, `ownership_pending` is a `RunReason` and blocks, as today (`run.rs::combine`
  gets the sections only then; this is the one place where the strict verdict's inputs
  change). Without one it is
  a `Limit` (`open_configuration`, each opener located), printed by every consumer, and it
  blocks neither tier. `--require closed-configurations` makes it block.
- The counterexample it then no longer stops: a read-only dependency header that holds
  `#ifdef OWNED_FEATURE` / `#include "owned/api.h"` / `owned::f();` in a group this compile
  command skips. Rename `owned::f` and the dependency's own build, which defines the macro,
  breaks. No command in the database compiles that group, so neither verify's per-command
  claim nor the build judge can see it. It cannot become a measured `wrong`. It can become a
  broken dependency build, and the limit line is what tells the user where to look.
- Test: the fixtures `ownership_observers.rs::wp180_fr4_*` as twins. With a namespace rule
  the run stays not verified. With a rename rule only, the run is accepted and the report
  lists the opener. Must-fail mutants: the limit is dropped from the report; the policy is
  read from a consumer flag instead of `Declared`; a namespace rule beside a rename rule
  stops blocking.

If the owner says no, experiment A stays not accepted on 9 C files, and the only other way
out is a Kiln record that narrows the cause (the file a skipped inclusion would resolve to,
so that a group that can reach no file with a matched key is not held). That is section 8's
K5. I would not start there.

## 3. Rule U: an identical image is unchanged, whatever the rules are

`verify.md` §5.5: "Its post-image is its pre-image byte for byte; it gets no job and the
verdict `unchanged`, whatever the rules are: rules are a device for comparing, not a
property of a program that did not change." Then the limit: with a rule table "an observer
that would be unchanged gets a verify job all the same ... Its post-image is its pre-image;
the job is there for its `rule_use`." And §6: "only in a run whose rules are empty can an
observer be `unchanged`".

**The rule.** In a run with rules, an observer for which the trusted identity check of
`edits.md` §8.2 holds (no input of its map shard is an overlay file, by identity, and the
overlay creates no file), whose job's shard is `ok`, and in whose job's `rule_use` no `Use`
has `via` other than 0 (no rule matched a key of the observer) has the state `unchanged`.
(The last condition is a correction made while the rule was built; see case 2 below.) Its job
still runs and its `rule_use`, `binding`, `spellings` and ownership sections are read and
folded exactly as today. Only the comparison's verdict is replaced. A job that ends
`unverifiable`, `failed` or `not_parsed` keeps that state.

**Why `wrong` stays 0.** Two cases.

- No rule matches a key of the observer (no `Use` of its `rule_use` has `via` other than 0).
  Its digests are the empty table's (`digest.md` §3.4), the two walks read the same bytes
  with the same command, and Kiln is deterministic. A rule-less run already gives this
  observer `unchanged` with no job at all. Rule U checks strictly more than that. An
  observer that still holds the entity under its old name is in this case: no rule matches
  its key (rules match the post-image's new key and produce the old one, `verify.md` §2.1),
  and it is `stale` by `direct(r)`, which the job still computes and which still makes the
  run not verified.
- A rule matches a key of the observer (`via(r)` is not 0). **Rule U does not apply; the
  comparison's verdict stands.** The first version of this section said such an observer
  is exactly `stale`. It is not: a rule matches the key the edit *produces*, so an
  identical image with `via` not 0 holds an owned entity that already had the new name,
  and `via` alone is not stale (§9.2 counts only `direct` and `kept_via`). Counterexample:
  `h.h` defines `inline int f(int x) { return x + 1; }` and two observers include it;
  `c.cpp` does not include it and defines `inline int renamed(int x) { return x * 2; }`
  and `int c() { return renamed(1); }`. The rename `f` to `renamed` leaves `c.cpp`
  byte-identical, with `via` 1 and `direct` 0, and gives the program two different inline
  definitions of `renamed(int)`: `c()` may now return 3. The comparison sees it (the
  pre-image has the key `renamed`, the post-image the key `f`: `mismatch`); the stale
  check does not. So the rule is narrowed to the first case.

**Tests and mutants.**

- Right twin: a rename whose header two of five observers include. Three observers are
  `unchanged`, the run is accepted.
- Wrong twin: one of the three redeclares the entity itself (`extern int old_name(void);`
  with no include). Its image is identical, its `rule_use` has `direct` 1, the run is not
  verified. Mutant M-U1 (skip the job, or do not fold `rule_use`, for an identical image)
  must fail this.
- M-U2: the overlay creates a file. No observer may be `unchanged` (§5.5 (b)).
- M-U3: an input that is a hard link to an overlay file. Identity, not path, decides (§8.2).
- M-U4: an identical-image observer whose job is `unverifiable` must not read `unchanged`.
- Third twin (from the counterexample above): `c.cpp` already defines an owned entity with
  the new name. Its image is identical, its `rule_use` has `via` 1, the run is not verified.
  Mutant M-U5 (drop the `via` condition) must fail this.
- Invariant for the harness (`harness.md` §9): for an observer Rule U calls unchanged
  (identical, and no `via`), the job's two walks have equal group sums. A counter
  `verify.unchanged.walks_differ` must be 0; not 0 is a determinism defect in Kiln or the
  reader, reported the same hour.

**Where.** `verify.md` §5.5 (second list), §6 (the sentence quoted above), §9.3 ("Which
observers"); `edits.md` §8.2; `slip_cli/src/transform/check.rs` (it calls
`report.add_unchanged_at` only for observers without a job) and `run.rs::add_unchanged_at`
(~2061), which gains a form that takes the job's shard.

**Effect.** Experiment A: 395 observers become `unchanged` (was verified 30, mismatch 365).
The migration: none, nearly every observer reads an edited header. Cost: none saved, the
job still runs. Skipping the job needs the key filter of `verify.md` "Open questions" and
is not part of this.

## 4. B. The stringized-argument rule for any edit

### 4.1 The rule as it stands

`m4-trusted-base-gaps.md` §4 and `slip_digest/src/relax_str.rs` (conditions 1 to 5): a
string site is a string literal that (1) is used by decay only, so its array type reaches
no type, deduction or constant; (2) Kiln records as `Origin::Made { Stringize }` of a macro
parameter, reached through plain `Origin::Arg` hops; (3) is made of literal pieces that
align on both sides; (4, 5) differs only inside runs that come from argument tokens the
overlay marks as edited, each mark carrying a claim of kind 1 (a spelled obligation with
key K). The pair is accepted when the marks are equal on both sides, not empty, and every
claim holds in both parses (`compare.rs::site_passes`, string arm).

### 4.2 Soundness, and why no rule is in it

Take a pair accepted on string sites only. Its relaxed digests are equal, so every node of
the unit outside the candidates is equal: every callee, conversion, type and value. A
candidate replaces one literal token's bytes and its array bound. By (1) the bound feeds
nothing. By (2) and (3) the bytes are a function of the argument's tokens and nothing else:
Kiln made the literal by `#` from those tokens. By (4) and (5) the tokens that differ are
names the edit replaced, and the claim says that the name at that place denotes K before
and the mapped K after. So the only difference between the two programs at the site is the
spelling of a name whose change is declared, inside a string that the source writes as
"the spelling of this argument". It is a declared change of bytes, listed per key
(`strings_changed`, §4.4), and nothing else moves.

No step uses a namespace rule. What the rule supplied in the migration is the claim's
mapping, and a claim has its own key: for a rename the rule maps K; for a requalification
the name denotes the same K. The gaps note already rules it: "the three G-str checks may
later be lifted for a rename (08's `spell`); G-dep's (N1) and G-pat's never" (§5.1, O6).
The owner's ruling of 2026-12-13 (option b) is about the argument, not about migrations.

### 4.3 What changes

Replace "the declaration has a namespace rule" by "the overlay has a markable span with a
claim" in exactly these places, and nowhere in the set-site path:

- `slip_cli/src/verify_job.rs`: `overlay_markable_edits` (returns empty without a
  namespace rule), `relaxed_active_for` (parse options `written` and `pp_record`).
- `slip_verify/src/compare.rs::site_passes`, `SiteKind::String`: drop
  `if !cx.has_namespace_rule { return None; }`. The `SiteKind::Set` arm keeps both of its
  conditions.
- `slip_verify/src/run.rs` (~1817), the relaxed fold check: `strings > 0` without a
  namespace rule is no longer refused; `strings > 0` without overlay spans still is; a
  changed set site without a used namespace rule still is.
- `slip_digest/src/relax_str.rs::markable_edits_from_overlay`: the caller contract.
- Spec: `verify.md` §4 step 2r and §4.4 (`strings_changed`), `m4-trusted-base-gaps.md` §5.1.

A second stage, after Rule S (section 5): a literal made by stringizing tokens that lie
inside a **declared site** is a declared change of bytes by the same argument, with the
site's place in the role of the mark. It needs conditions 1 to 3 and the site's extent; it
needs no claim.

### 4.4 The Kiln provenance it reads

All of it exists at the pin and is read today under the namespace rule:
`PpRecord::made` (`kiln_pp/src/record/stage3.rs:1998`; kind `Stringize`, the parameter, not
`__VA_OPT__`, not invalid), `Origin::Arg` with a plain parameter use, the regrouped flag,
the spelling locations of the argument's tokens and of the literal's pieces,
`PpRecord::expansions_of`, and the written-reference row that decides the claim. Slip lexes
nothing: every boundary is Kiln's. No new record is needed for B.

### 4.5 Trusted base

The string arm of step 2r and `relax_str.rs` (696 lines) become trusted for every
consumer; they were trusted only under a namespace rule. Kiln's `Made` and `Arg` origins
become trusted inputs for every consumer. That is an addition to the S1/S2 list of the
by-outcome design and to `verify.md` §8. The jobs of observers that read a marked overlay
file now parse with `written` and `pp_record` on. With Rule U no other job needs the
comparison, but they keep the options the agreement check needs. The review asks for the
job's CPU, head against main, on `slip rename` over the slice.

### 4.6 The interplay with R2 stage 2

"Stage 2 also needs that step 2r accepted no pair in the observer: step 2r reads rows a
miss may lack." A string pair reads specialisation rows only when a marked name is
dependent. Do not refine this now. If the table's `operands_beside_relaxed` row is not 0
for observers whose accepted pairs are all string pairs, refine `relaxed` in
`outcome::by_outcome` to count pairs with a changed set site or a dependent claim.

### 4.7 Mutants that must be killed

Each is a wrong image with an accepted right twin, under `slip rename` (no namespace rule),
in `crates/slip_cli/tests/wrong-images/gstr-any/`:

| Mutant of the image or of the rule | Must give |
|---|---|
| The literal changes outside the edited run (a second, unedited name in the same argument is altered) | `changed` |
| The mark is wider than the name (the edit also changes an operator inside the argument) | `changed` |
| Whitespace or a comment between the argument's tokens changes the made string, with no marked token there | `changed` |
| A parameter used only as `#x`, never substituted: no claim can hold in a parse | not accepted, fail closed |
| `sizeof(#x)`, `template <size_t N> f(const char (&)[N])` selected, `auto &r = #x`: the bound is used | `changed` (condition 1) |
| The same spelling in another expansion denotes another entity | the claim fails, `changed` |
| A candidate's viability depends on the bound and the selection changes | `changed` on the holder |
| Rule mutant: the set arm loses its namespace-rule condition | an existing G-pat wrong image under `slip rename` must stay `changed` |
| Rule mutant: marks compared as sets, not as sequences | a wrong image with two swapped marked names must stay `changed` |
| Rule mutant: a claim that fails in the pre parse only is taken as holding | `changed` |

### 4.8 Corrections and the owner's amendment (WP-285)

They win over the text of sections 4.1 to 4.7; `spec/verify.md` §4 step 2r, §4.4, §7.4
and §8, and `m4-trusted-base-gaps.md` §5.1, are the rules as built.

- C1: "only the gate sites change" is false. `relaxed_active_for` gates the whole
  `RelaxedContext`, which carried `has_namespace_rule: true` whatever the declaration,
  and with it WP-345's discharge of failed attempts. The context now carries the
  declaration's own `has_namespace_rule`, and the discharge runs only under a namespace
  rule: without one every unmatched attempt stays a `derived_changed` finding, as with no
  context. The set arm's `!has_namespace_rule` check is live again (a context without a
  namespace rule now exists). Must-fail test: a rename, a changed string literal and a
  one-sided failed deduction attempt whose holder is equal in the same observer give
  `derived_changed`.
- C2: without a namespace rule each mark is exactly the name on both sides. The post
  side read the spelling check's `held`, which accepts any answering name that ends at the
  range's end, so a hand-built edit set could put a prefix (a qualifier, `struct`) into
  the literal; the pre side read the whole written range, qualifier included. Both now also
  need every name Kiln records that answers the range to start at its start
  (`spelling::exact_name_claims`). Under a namespace rule nothing changes: the qualifier
  is the rule's mapping.
- C3 (as amended by the owner: strict is retired, there is no `--require strict`):
  without a namespace rule, an observer in which step 2r accepted a changed string literal
  is accepted **by outcome** with the reason `strings_changed` (n: the literals), never
  strict, and the run's strict verdict is not `verified`; the run is accepted by outcome.
  Every changed literal is listed in the report and by `slip rename` and `slip check`. The
  reason: a stringized name can be read at run time
  (`#define REG(fn) (fn, register_fn(#fn, &fn))` and later `lookup("old_name")`), which no
  comparison sees. Under a namespace rule nothing changes: the migration's tiers and
  reports are byte-identical.
- Qualified names (decided for WP-285): a qualified reference (`::f`, `n::f`) inside a
  stringized argument stays refused. `slip rename` edits the name alone, and the pre claim
  of WP-188 needs the reference's whole written range, so the literal stays strict and the
  holder is `changed`. The refusal is counted apart: the job counts the string sites such a
  claim marks (`verify.strings.qualified_name`), and a not accepted observer with any has
  the closed reason `string_qualified_name` (sites). Widening it (a name-exact pre claim
  without a namespace rule) is a change to the trusted base, left to a package of its own.
- Rows 8 and 9 of 4.7 are pinned by unit tests: without a namespace rule the walk records
  no set site, so the set arm is not reached by any image (row 8), and an edit set cannot
  build swapped marks, since an overlay's claim ids follow its spans' order on both sides
  (row 9). The system image of row 8 (`gstr-any/set-site`) is a rename that captures a
  call, which stays `changed`.
- A literal whose stringized tokens come from another macro's body, reached through plain
  argument hops (`CHECK(CALL)` with `#define CALL f(k)==3`), is accepted when a claimed
  edit of the body's name holds in the expansion on both sides: the made string is the
  spelling of the argument's tokens, as 4.2 requires. `slip rename` itself refuses such a
  site (`macro_body`); `gstr-any/nested-body` checks a hand-built set.
- R2 stage 2 (4.6), not refined: the tier's `relaxed` count is every pair step 2r
  accepted, string pairs included, so an operand unit's miss beside a string pair is
  refused at R2 (`operands_beside_relaxed`) with or without a namespace rule. That fails
  closed. The closure run's `not_waived.operands_beside_relaxed` row, for observers whose
  accepted pairs are all string pairs, decides whether to refine it (section 9).

## 5. C. Declared behaviour changes and derived keys

### 5.1 The counterexample the sentence protects against

Fixture `crates/slip_verify/tests/pitfalls/e11-include-removed/`, row `bad-6`. `traits.h`
has `template <class T> long tag(T);` and `struct box { ...; decltype(tag(T())) found; }`.
`tag.h` has `inline int tag(Mine);`. The edit removes the include of `tag.h` and declares
the removal. In `box<Mine>` the call `tag(Mine())` now resolves to the template, and
`found` is `long` where it was `int`. Result: "mismatch derived_changed `box<Mine>::found`
@ traits.h:7". `verify.md` "Open questions": "A declared `changed K` must not exempt a
derived finding of `K` (step 3): exemptions are per run, so a `changed box<Mine>::found`
would make row E11 `bad-6` verify and hide an argument-dependent lookup that resolves
otherwise in that specialisation in every observer."

The general form: a key-level exemption says "anything about this entity may differ". On a
derived key that hides every other difference in the same instantiation, including one the
edit caused somewhere it did not declare. So the sentence stays, and a derived key is never
exempt **by key**.

### 5.2 The condition under which the derived change is accepted

Yes, it should be accepted, and the condition is already designed and half built: design
08 §9.2. A declared change is a **site**, the bytes the edit owns. The entity that holds it
is compared with a **holed digest**: "the same hash with each site replaced by a hole: a
fixed marker, and, for an expression place, the type and value category of the expression
standing there". And for templates: "Version 0 compares each specialisation's derived
`definition` unit in full, so every site in a pattern would fail there. They are compared
**holed, at the same sites**."

A `derived_changed` on key D is accepted when all of these hold, per observer:

1. D is a specialisation's unit, and the pattern it was instantiated from holds a declared
   site (`slip_model::editset::Exempt.place`, which the edit set already carries and verify
   does not read; the trusted base maps it through the overlay's own offset map).
2. `holed(pre D) == holed(post D)`, with holes at the nodes whose written extent is the
   site's (Kiln contract KS9: an instantiated body node has the written extent of the
   pattern node it was made from).
3. D's flat derived units are equal and determinate on both sides, and its own flat unit is
   determinate (08 §9.2: "The holed digest is half of it", WP-185 fix round 5). Under the
   tier, a flat unit that R1 to R5 waive counts as the tier's, not as strict.
4. The site holds nothing instantiation-dependent and does not sit under an
   instantiation-dependent expression up to its full-expression; a site inside a pack
   expansion is `unaligned` (08 §9.2, "Templated entities", "The place", "Hash by
   position").
5. The specialisation exists on both sides. "A specialisation on one side only ... No hole
   excuses it."

**Evidence.** The tree or spine of each side and the flat side of each, through the one
entry point `slip_digest::tree::edit_verdict(pre, post)` (`tree/verdict.rs:500`). It
returns `Aligned`, `DerivedDiffers`, `Mispaired`, or a refusal. Today only
`crates/slip_digest/tests/tree_spine.rs` calls it.

**Why `wrong` stays 0.** Outside the holes every node is compared with its shallow
properties: "an `f(x)` outside the hole that now calls another `f`; a call containing a
hole whose callee changed because an argument's type did; an implicit conversion that
appeared at a hole's edge". `bad-6` stays refused: its difference is in `found`, which
holds no site, so it is compared in full. Inside a hole nothing is claimed. The hole is the
declared change, and it is what a person reviews.

**Experiment B under this rule.** The site is `joinErrors(unwrap(Lhs), unwrap(Rhs))`. It
holds nothing dependent, and its full-expression is the lambda's `return`, which is not
dependent. So conditions 1, 4 and 5 hold on reading the source. Conditions 2 and 3 need
the run. Whether KS9 holds for a lambda body inside an instantiated template is K1 in
section 8.

### 5.3 Until that lands: the state "expected consequence"

A `derived_changed` on key D, where Kiln says D is instantiated from (or is a closure
inside) an entity with an in-force exemption, gets the reason `consequence(site, n)`
instead of `finding(derived_changed, n)`. The observer's tier is still **not accepted**.
The consumer prints the two apart:

```
not accepted: 1 command
  1 with expected consequences of declared changes only (build and tests judge)
  0 with other differences
```

The label reads one Kiln fact (`instantiated_from`, `kiln_ast/src/templates.rs:1452`) and
decides nothing. It is not an acceptance, so it cannot make a `wrong`. With
`--candidate-patch` the build and the tests then judge the candidate. Must-fail mutant: an
observer whose findings are all `consequence` is still `not_accepted`, and `permits` is
false.

### 5.4 Rejected

- Propagating a key-level `changed P` to every specialisation of P. That is `bad-6` with
  the pattern as the key.
- Letting the transform declare the derived keys (experiment B's 13 keys at one place show
  a transform already tries). An exemption is per run and per key, never per site.

## 6. D. `derived_indeterminate` with equal digests

### 6.1 Why it is a finding at all

An indeterminate unit's digest covers what the reader could read. Its cause says what it
could not. Equal digests therefore say "the part that was read is equal". The part that was
not read is by definition outside the digest, and an edit can change it without touching
one byte of what was read. A substitution whose interior lookup Kiln did not record
(`substitution/unaccounted`) can find `mason::swap` where it found `llvm::swap`, with the
same root type. So step 3 is right to report it, and no rule may accept it because the
digests are equal. The question is what else must hold.

There are exactly two things that can hold, and they give two rules.

### 6.2 D1: the image did not change (Rule U)

If the observer read no overlay file, the unread part is equal too, by determinism. This is
section 3. It needs no cause, no kind and no R rule. It decides 365 of experiment A's 368.

### 6.3 D2: the image changed

Then the unread part can differ, and what matters is whether a difference there could
change the program. That depends on the key's kind, and the tier is the rule:

- **Key kind 34 (a substitution).** Claim T of the by-outcome design: a substitution unit
  holds names and evidence, and every result it produces reaches the program through a
  program unit (a type in a declaration, a callee in a definition, an instantiated entity),
  which is compared determinately. So an unread interior cannot change behaviour without a
  program unit changing. R1 to R5 are the conditions under which the tier relies on that:
  R4 (the recorded evidence is equal), R3 (the cause is one Kiln declares it did not
  record, W1), R5 (the tables are whole).
- **Key kind 35 (an operand unit) with `kiln/spec-row-miss`.** R2 stage 2, as specified.
- **Every other kind** (an instantiation's units, `<order>`, a declared unit). Never. These
  are program units. Counterexample: an instantiated definition that is indeterminate
  because the reader does not support one node. That node can be the call whose callee
  changed.

So for a changed image the tier is already the sound general rule, and after section 2
every consumer reads it. What is left is the kind-34 keys R3 refuses: an equal digest and a
cause outside W1.

### 6.4 The residue: three options, in the order I would take them

**N1. Read what Kiln recorded (preferred, per cause, not per shape).** PR #306's first
data: R3 refuses on one key per command, libstdc++'s alias
`std::__detail::__variant::__visit_result_t`, causes `spelling/converted-argument` and
`spelling/decltype`. Kiln records the converted arguments as the key's first run converted
them (`KeySpelling.args`, `kiln_ast/src/written_refs_spelling.rs:27`) and
`TypeContext::alias_converted` (`kiln_ast/src/types/context.rs:1468`). Slip's digest reads
only `KeySpelling::root` (`slip_digest/src/subst.rs::built_root`, ~752) and its table says
`("alias_converted", Decision::Out)` (`slip_digest/src/tables.rs:1103`). Reading the record
makes the unit **determinate**: it leaves the tier and joins strict. No acceptance widens,
so there is no `wrong` argument to make beyond the reader's own tests
(`crates/slip_digest/tests/k6_tu.rs`, `slip_cli/tests/verify/visit_built_root.rs`). It is a
digest scheme change with its baselines.

**N2. A second waivable class, W2: causes that are about a root's spelling only.** If N1
leaves spelling causes that Kiln cannot settle (`order_dependent` records), waive a kind-34
key whose every cause is in W1 or is a spelling cause, under R4 and R5. Argument: the tree
hashes a written type by its canonical form, and a name inside an unevaluated operand of a
written type is in the flat walk's operand unit (08 §9.2), which stays determinate and
equal or the observer is refused. So a root's sugar reaches no program unit. This needs the
audit of `digest-kinds.md` §4.4 ("Spellings") as its obligation, and the wrong image
`w-sugar-operand` (an alias argument that is a `decltype` whose operand rebinds) must stay
refused through its operand unit.

**N3. Scope by what the edit set can reach.** Accept an equal-digest kind-34 key, whatever
its cause, when the names the substitution looked up are disjoint from the names the edit
set changes. Counterexample for doing it without Kiln: implicit lookups have no token
(`begin` and `end` of a range-for, `get` and `tuple_size` of a structured binding,
conversion functions, `operator co_await`), so a rule over the pattern's tokens is wrong,
and a list of implicit names in Slip is C++ semantics emulated. It needs K4 (section 8).
It gives nothing to the migration, where the edit set reaches every name. Take it only if
the table shows a residue on rename and script runs that N1 and N2 leave.

### 6.5 Relation to R1 to R5

Nothing here weakens R1, R2, R4 or R5. N1 removes causes at the reader. N2 adds causes to
R3's waivable set under a stated argument. N3 would replace R3 for one class of run. R3 and
R4 are not what `wrong` 0 rests on. The by-outcome design says so: "the tier's `wrong`
guarantee rests on Claim T, and equality of the recorded substitution evidence is required
in addition, not instead". They are the defence against a hole in Claim T, which is why I
keep them.

## 7. E. The 85 migration commands, and Rule P

### 7.1 Who owns each class

| Class | Owner | What happens |
|---|---|---|
| a, b, e (a failed candidate lost, selection the same) | verify: WP-345's rule should accept them and did not | Measure the reason (package V0), then fix that reason once, at the reader or at Kiln |
| c (attempt re-keyed by a stringized literal's bound) | verify, with a Kiln judge-path record (K2) | The link the spec asks for |
| d (`StreamSwitch`, a completed match differs on both sides) | unknown until V0 names the field | If the rows' candidate routes differ and the root is equal, it is Rule P for a completed match (7.3). If the root differs, it is a real difference and the planner's |
| f (dropped nominations) | the planner, as a **proposal** | Write `using namespace mason;` beside the global `using namespace llvm;`, as it already does for `cl`. Verify judges it (WP-143, the paired directive). R1 never waives a nomination and should not: "what the nomination brings into lookup reaches readers this comparison does not see" |
| a, again | the planner, as a proposal | Expand `LLVM_ENABLE_BITMASK_ENUMS_IN_NAMESPACE();` in the new root. For an enumeration that **is** a bitmask enum the lost candidate is the selected one, so the planner needs this proposal anyway; for the others it removes the lost attempts at the source |
| b, again | the planner, as a proposal | A forwarder or a move for the stayer template that ADL reached (`adl_reach_lost: 41` in `summary.json`), under the forwarder ruling (advertised and proven) |

A planner proposal that verify or the build refutes is pinned by cause, as the direction of
2026-12-18 says. None of these is a plan-time refusal.

Classes a and b are in part products of a half-moved state: this run moved 46.9% of owned
entities. With everything owned moved, `BitmaskEnum.h:189` and `raw_ostream.h:426` move
too. They do not disappear in the owner's real shape, where read-only dependencies keep
templates in the old root. So verify must be able to accept them.

### 7.2 Rule P, stated once

WP-345: "The comparison now carries step 2r's evidence to the attempt." A one-sided failed
attempt is no finding when (1) every unmatched unit of the key is a failed attempt, (2) the
walk proves its places (Kiln §18.14.12, WP-4790: the head row of the construct that
selected, naming the function selected), and (3) "Every holder unit is the same in both
images: no unit of the key is indeterminate and the multisets are equal, or step 2r
accepted the pair, or the key is in no group the comparison is given."

Rule P is this rule with the holder condition completed:

> A unit of key kind 34 that differs (one-sided, or re-keyed) is accepted when every place
> Kiln links it to proves, and every holder at those places is **accounted for**: equal and
> determinate; or accepted by step 2r; or, for a place inside a declared site, aligned by
> Rule S.

Three changes follow, each small:

1. **No namespace rule needed.** "A comparison without it (no namespace rule) keeps every
   unmatched attempt a finding." The feeds (`slip_digest::Output::attempts`) are computed
   by the walk from Kiln's places and read no rule. `RelaxedContext::pre_attempts` and
   `post_attempts` move to a context that exists in every comparison. Under a rename or a
   script the holders can then only be equal or (after Rule S) aligned.
2. **A string-accepted holder, with the link (class c).** Today `settled` drops pairs with
   `strings > 0` (`compare.rs` ~1313), and the spec asks for "a link from the attempt's
   deduced argument to that literal operand". K2 supplies it. The condition: the attempt's
   key differs from its counterpart only in template arguments deduced from call arguments
   that are literals at accepted string sites of the holder; then the holder discharges it.
   I could not find the counterexample that made the reviewers of commit 452c9694e
   (2026-12-13) refuse the plain form "the holder's relaxed digest is equal, so its
   selections are". The package starts by finding it in that review record and lands it as
   a must-fail mutant. If none exists, the plain form is taken and K2 is dropped.
3. **A holder that the tier waives.** If V0 shows `holder indeterminate` as a main reason:
   an unproven attempt whose only failure is a holder key that R2 to R4 waive is waived at
   the tier (a new clause of R1, by outcome only, never strict). Do this only on that
   evidence.

**Why `wrong` stays 0.** The attempt failed, so it selected nothing. Rule P checks, per
attempt, the premise that Claim T only assumes: the selection the attempt competed in is
recorded in a determinate unit, and that unit is equal. If the lost candidate had been the
selected one, the holder's callee differs and the holder is a finding. If a gained
candidate wins or makes the call ambiguous, the same, or the post-image does not parse.
`wp345/w3-operator-callee-changed`, `w5-template-dependent-callee-changed` and
`w6-template-range-for-callee-changed` are the existing wrong images; each must also be
refused through `slip rename` and `slip script check`.

### 7.3 Class d

Do not design for it yet. V0 prints, for a both-sided `derived_changed`, the first field of
the stream that differs (outcome, a slot's root, a row's found declaration, a row's ADL set
or routes, an edge). If the roots are equal and only a row's candidate routes differ, the
unit is a set site inside a substitution, and the general fix is to give kind-34 streams
the relaxed form step 2r gives declared units, behind the namespace rule like every set
site. If a root differs, verify is right.

## 8. F. Kiln asks, judge path only

Standing rules apply: each is a record Kiln makes where it decides the fact, and Slip reads
it. None is an advance proof for the planner.

**K1. The written extent of an instantiated body node is its pattern node's (KS9),
including a lambda body inside an instantiated function template.** For Rule S.

```cpp
int g(int, int);
template <class R> int f(R &&r) {
  return h(r, [](int a, int b) { return g(a, b); });
}
int u(int (&x)[6]) { return f(x); }
```

Query: for the call expression `g(a, b)` in the body of the closure's `operator()` of
`f<int (&)[6]>`, its written extent, and whether the node is shared with the pattern.
Expected: the extent of `g(a, b)` in the pattern; the non-dependent call is the same node.
Why Slip must not derive it: mapping an instantiated node to its pattern node by walking
two trees in step is the substituter's bookkeeping (packs, discarded branches, rebuilt
lambdas) done a second time. Design 08 says review 4 checked the contract at the pin of the
time; the ask is a conformance test in Kiln that keeps it, and the lambda case answered.

**K2. For a `Deduction` key, the call argument each deduced template argument came from.**
For Rule P, class c.

```cpp
struct S {};
S &operator<<(S &, const char *);
template <class O, class T, class = int[sizeof(O) == 0 ? 1 : -1]>
O &&operator<<(O &&, const T &);
#define SHOW(s, x) (s << #x)
void old_name();
void f(S &s) { SHOW(s, old_name); }
```

Query: for the failed deduction of the template at the `<<` in `f`, per deduced parameter,
the argument expression of the place it was deduced from (or "explicit", "default", "from
several"). Expected: `T` from argument 1, the literal `"old_name"`; `O` from argument 0.
After a rename to `newer_name` the key's `T` is `char[11]` where it was `char[9]`, and the
record ties that difference to the literal. Why Slip must not derive it: pairing
parameters with arguments is [temp.deduct.call] (packs, initializer lists, the implicit
object parameter, reversed operator candidates).

**K3. Whatever V0 names as the main `place/*` reason for classes a, b and e.** Filed with
a minimal repro the hour V0's numbers exist, not before. The candidates on reading the
shapes: a `PartialMatch` attempt made inside a deduction whose own place does not prove
(`is_bitmask_enum` inside `operator|`), and an operator in an enumerator's initialiser or a
default member initialiser (holder: `place/no-holder-unit`). I am not asking for a record
on a guess.

**K4. The set of names a substitution looked up, including names with no token.** Only if
section 6's N3 is taken. Query on a range-for inside a function template instantiated with
a type that has free `begin` and `end`: the key's names include `begin` and `end`. Why Slip
must not derive it: the list of implicit lookups is the language.

**K5. The file a skipped inclusion would resolve to.** Only if O1 is answered "no". Query
on `#if 0` / `#include "x.h"` / `#endif`: the resolved file, without entering it. Why Slip
must not derive it: include search is the preprocessor's.

Not asks: `KeySpelling.args` and `alias_converted` exist; N1 is Slip's reader. The
stringize provenance for B exists.

## 9. The per-cause table: which rows decide what

In the terms of PR #306 (`not_waived` rows per rule; causes from `slip_digest::Cause`):

| Row | Decides |
|---|---|
| `not_waived.r3` by cause, key kind 34, pre digest equal to post | N1 against N2 against N3 (section 6.4). If one or two spelling causes hold nearly all of it: N1 only. If a spelling cause survives N1 on `order_dependent` records: N2. If causes of other classes hold many commands on rename or script runs: N3 and K4 |
| `not_waived.r3`, causes `error`, `collision`, `unsupported ...`, `pending ...` | Nothing to accept. Each cause with many sites is one reader or Kiln fix, filed by cause |
| `not_waived.r2` by key kind (35 without the miss, an instantiation, `<order>`, a declared unit) | Nothing to accept (section 6.3). It lists the program-unit causes to fix at the source, largest first |
| `not_waived.operands_beside_relaxed`, split by the kind of the accepted pairs | The R2 stage 2 refinement of section 4.6: do it only if string-only observers are in this row |
| `not_waived.r4` (the 18 groups with differing digests) | They are real differences in evidence. They go to V0's field detail, and to class d's rule if they are route sets |
| `not_waived.r5` by counter and sentinel | Whole-observer refusals. Each is a reader or Kiln table to make whole. No acceptance |
| `not_waived.r1` by finding kind | The determinate findings: the classes of section 1.3 |
| `no_key`, `duplicate_key`, `no_walk`, `no_finding`, `inputs` | Must be 0. Not 0 is a defect, not a design choice |

Three rows the table does not have, which V0 adds:

| Row | Decides |
|---|---|
| observers by "read an overlay file" and state | Rule U's effect, exactly. Any identical-image observer whose walks differ is a determinism defect |
| `attempts_unproven` by reason | K3, and Rule P's change 3 |
| per observer, the set of classes of its determinate findings | The exact effect of each package on the 85 commands |

## 10. G. Packages

Ordered by gain per risk. "TB" marks trusted-base work, which gets the independent review.
None adds a plan-time refusal class, gate or certificate.

| # | Package | Risk | Depends on | Can run beside |
|---|---|---|---|---|
| V0 | Blame detail | none to soundness | PR #306 | everything |
| V1 | Rule U (TB) | low | none | V0, V5 |
| V2 | One acceptance result (TB, small) | low | V1 (same files) | V0, V5 |
| V3 | G-str for any claimed edit (TB) | medium | V2 | V5, V7a |
| V4 | Rule P without the namespace rule; string holders (TB) | medium | V0, V3, K2 | V5, V7 |
| V5 | Spelling reader (N1) (TB, digest) | low | table row r3 | all |
| V6 | Ownership pending by declaration (TB, small) | owner decision O1 | V2 | all |
| V7a | The `consequence` reason and `--candidate-patch` | none to soundness | V2 | all |
| V7b | Rule S: connect `tree::edit_verdict` (TB, large) | high | V7a, K1 | V4, V5 |
| V8 | Planner proposals for classes f, a, b | none to verify | none | all |

**V0. Blame detail.** Extend PR #306's report: for each determinate finding the first
differing field of the two streams; for each unproven attempt its reason; per observer the
classes of its findings; per observer whether it read an overlay file. Print the tier line
from `slip script check` and `slip rename`. Done: the three kept runs re-reported with
these rows; golden reports in `crates/slip_verify/tests/golden/run/`. No acceptance
changes, so no mutants. Effect: none on the numbers; it turns sections 6.4, 7.1 and 7.3
from options into decisions.

**V1. Rule U.** Section 3. Done: the twins and mutants M-U1 to M-U4; the counter
`verify.unchanged.walks_differ` in the harness invariants; spec text in `verify.md` §5.5,
§6, §9.3 and `edits.md` §8.2. Effect: A from mismatch 368 to mismatch 3, unchanged 395.

**V2. One acceptance result.** Section 2. Done: `Report::acceptance()` with golden
reports; `RSLT` version 5 with the byte-identity test for older results;
`migration_verdicts` rebuilt on it with its report unchanged byte for byte on the kept
migration run; `permits` with the policy. Must-fail mutants: the tier read from a consumer
flag; `permits` at by outcome with a `mismatch` observer outside the outcome set; a partial
run; a stale observer; a failed obligation; a requested and incomplete pattern premise; an
accepted set site with no premise; a `derived_changed` present. Wrong images: every
`crates/slip_cli/tests/wrong-images/wp342/` and `wp345/` image run through `slip rename`
and `slip script check` forms as well, refused in each, with its right twin accepted by
outcome in each. Effect: A's `KnownBits.cpp` and `ConstantRange.cpp`, and B's four
indeterminate-only commands, become by outcome if R1 to R5 hold there (V0 prints it). The
migration's numbers do not move.

**V3. G-str for any claimed edit.** Section 4. Done: the gate sites changed and no other;
the ten mutants of 4.7; `strings_changed` reported by `slip rename`; CPU of the job, head
against main. Effect: A's `KnownBitsTest.cpp` loses its one `changed`; A is then accepted by
outcome, apart from O1.

**V4. Rule P.** Section 7.2, changes 1 and 2 (change 3 only on V0's evidence). Done: the
review record of 452c9694e read and its counterexample landed as a mutant;
`crates/slip_verify/tests/attempts.rs` extended (no context, a string holder with and
without the link, a link to another argument, an attempt whose key differs in a second
argument too); wrong images `gstr-attempt/w1-bound-selects` (a candidate constrained on the
bound becomes viable and wins: the holder must differ) and `w2-second-argument` (the key
differs for another reason beside the literal: must stay a finding), each with a right
twin. Effect: class c, about 22 groups. Classes a, b, e follow K3.

**V5. Spelling reader.** Section 6.4 N1. Done: the two causes gone from the slice's
table; a digest scheme bump with baselines; `tables.rs` decision for `alias_converted`
changed with its test (`tests/tables/untested.txt` loses the line); the `order_dependent`
case still indeterminate, with a test. Effect: up to the migration's 14 indeterminate-only
commands (PR #306's first data says one key per command refuses; the full table confirms or
names the others).

**V6. Ownership pending by declaration.** Section 2.6, after O1. Effect: A's 9 observers.

**V7a. The `consequence` reason and the candidate export.** Sections 5.3 and 2.4. Effect: B
reports "1 command with expected consequences only" and produces a candidate the build and
the tests can judge. That is the first measurement of `wrong` and of false refusals on a
script run.

**V7b. Rule S.** Section 5.2. Done means design 08 §9.2's own tests through `slip verify`
(`alignment-dependent-place-unaligned`,
`alignment-templated-unwrap-before-dependent-call-unaligned`), E11 `bad-6` still refused,
the specialisation budget, and experiment B's image accepted with a wrong twin (the same
edit plus an unrelated call in the same body that changes its overload: refused). It is the
largest trusted-base addition here and has never run on a corpus. It goes last, and only
after V7a shows that script transforms are otherwise accepted.

**V8. Planner proposals.** Section 7.1. Each is a proposal judged by verify and the build.
Effect: class f's 13 observers; class a at the source.

## 11. H. What I would not do, and the strongest objection

Not do:

- Accept every `derived_indeterminate` group whose digests are equal. Section 6.1's
  counterexample.
- Accept an indeterminate program unit under any rule. Section 6.3.
- Let a key-level exemption reach a derived key, or let a transform name derived keys.
  Section 5.1.
- Waive one-sided attempts on Claim T alone, without places. It is tempting: the owner
  ruled that lookups inside failed substitutions are evidence, not a gate, and candidate
  sets are not recorded anyway. But the holder proof is what checks, per attempt, that the
  selection it fed is in a determinate unit. Where the place is a type row ("records the
  class", WP-345 §4) that premise is false today, and a blanket waiver would never find out.
- Lift the namespace-rule condition from G-pat, G-dep or the closed world.
- Write a rule for `BitmaskEnum.h`, `raw_ostream.h:426`, `ASSERT_NO_ERROR` or
  `__visit_result_t`. Each is an instance of a class above.
- Derive anything in Slip that Kiln decides: the argument a parameter was deduced from, the
  pattern node of an instantiated node, the implicit names a construct looks up, where a
  skipped inclusion resolves.
- Skip jobs for speed in this pass. Rule U changes a verdict, not the work.
- Demote R3 or R4. They are not what `wrong` 0 rests on, and they are cheap.

The strongest objection. This design makes "by outcome" the default acceptance for every
consumer, and the evidence that the tier is sound in practice (`wrong` 0) comes from one
kind of edit: a namespace migration, which changes names and nothing else, on one corpus.
A script changes calls and types. There an unread substitution interior is far more likely
to be really affected, so the tier leans harder on Claim T exactly where it has been
exercised least. The by-outcome design's own masking audit is the check on Claim T, and I
did not confirm that it was run after stage 2. Two things answer the objection and both are
conditions of this design, not options: the build and the tests judge every consumer's
accepted output in the harness (`cargo xtask corpus rename`, a script run of the same form),
with `wrong` counted per consumer from the first run; and the wrong images of `wp342` and
`wp345` run through every consumer (V2). If either shows one `wrong` on a script run, the
default for transforms with exemptions goes back to strict and the tier stays a printed
number there.

Two smaller ones. Rule U trusts that a shard's `inputs` name every file the unit read; a
file probed and not found is covered only because the overlay creates none (§5.5 (b)), so
the day an overlay creates files Rule U must turn itself off, and M-U2 is the test. And
Rule S adds the tree library to the trusted base on a design whose generality "rests on
designs, not runs" (assessment 2 of 2026-12-18); that is why it is last and why V7a ships
first.

## 12. Decisions needed from the owner

- **O1.** May `ownership_pending` stop blocking a run whose declaration has no namespace
  rule, and become a printed limit (section 2.6)? It blocks nothing in the meantime:
  V0 to V5 do not depend on it.
- **O2.** Is by outcome the default for `slip rename` and `slip script`, with
  `--require strict` (section 2.4)? I assumed yes from the ruling of 2026-12-07.
