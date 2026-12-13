# Slip direction decision (2026-12-12, 22:40 ET)

Design and plan. It withdraws the percentages of
`research/designs/fable-completeness-2026-12-12.md` (its class list stays a
valid description). Every number below is marked **measured** (a judged hub
run or a kept run's records) or **inferred** (my arithmetic on those records).

## 0. The decision in eight lines

1. A credible path to the 90s exists on both lib/Support and the real shape,
   but **not** by clearing stayer classes one at a time. Class work is a
   cliff: measured three times today, removing one or two of the three
   things that hold the giant component ends within 1 point of main (915 to
   927 movers against 915 to 938).
2. The cell that matters has never been run: seeds removed **and** plan-time
   refusals removed together. That run is step 1 and is the go/no-go (one
   hub run, a measurement-only patch, about a day).
3. Three structural changes, in this order: **D-1 judge by re-parse** (a
   refused spelling is written and judged by Kiln's parse of the post-image;
   a pin only after the ladder is exhausted), **D-3 no whole-plan refusal**
   (a site with no cure is listed residue, the run completes), **D-2
   boundary forwarders** (a stay is cured by a using-declaration across the
   root boundary instead of by dragging its lookup peers along).
4. -187 (class A) is the same lever as -167, which measured 0 gain alone. Its
   hub result should land within 1 point of main; do not use it as a gate.
5. Kiln's certifier rows (g13 WP-5187, g1 WP-5160, g6 WP-5168, r4, q2 to q7,
   g14, WP-5209) leave the critical path. They stay filed.
6. Confidence that lib/Support reaches 90% or more: about 65% after D-1,
   about 80 to 85% after D-2. Real shape (TargetParser): about 60%, then 75
   to 80%. Reasons in section 3.4.
7. If step 1 fails its kill criterion, say not viable for full migration and
   fall back to the product in section 6.

## 1. What was measured

All rows: target `lib-support-slice`, closed world, 2842 owned entities, 151
units. "A" = ordinary-lookup seeds from fixed holders through paired
directives (class A; -167 removes them). "C" = S2 declared-only/member seeds
(class C; -171 removes them). "P" = pins from refused sites.

| Run (origin `probes/...`) | A | C | P | R1 movers | Final movers | moved % | pins | judges |
|---|---|---|---|---:|---:|---:|---:|---|
| main control (`168-slice`) | in | in | in | 1675 | 938 (R6) | 33.0 | 567 | wrong 0 |
| -167 alone (`167-slice`) | out | in | in | 1664 | 915 (R6) | 32.2 | 573 | wrong 0 |
| -171 alone (`171-early`) | in | out | in | 1690 | 927 (R6) | 32.6 | 584 | wrong 0 |
| -167 + -171 (`167-171-combined-measure`) | out | out | in | **2839** | 926 (R7) | 32.6 | 637 | wrong 0 |
| forced admit, 2 view errors (`cf-c1-judged`) | in | in | 842 R1 sites forced | 1664 | 1399 (R3) | 49.2 | 211 | clang_rejected 0, verify_rejected 2, wrong 0 |
| C-1 + O1 + -185 (`185-c1-o1-evidence`) | in | in | in (Kiln reasons) | 1672 | 744, unfinished at R8, 0 files | 26.2 | 797 | none |
| A out, C out, refusals forced | out | out | forced | | **never run** | | | = step 1 |

### 1.1 The three holders are interchangeable (measured)

Round-1 stay roots (single-parent attribution, `stay_roots.py` from
`probes/185-c1-attribution`):

| Run | R1 stayers | Roots |
|---|---:|---|
| control | 1167 | S6 ordinary 850, S2 member 256, S4 h_imp 71, S2 declared-only 26 |
| -167 alone | 1178 | S2 member 1050, S2 declared-only 164, **S6 ordinary 0** |
| -171 alone | 1152 | S6 ordinary 1112, S4 h_imp 75, **S2 1** |
| both | 3 | S1g 2, S2 1 |

The same roughly 1170 entities are held in all three rows. Attribution gave
class A 850 of them in the control; with A removed they did not move, they
were re-rooted to class C (1214). A single-parent attribution is a tie-break
order, not a causal share.

### 1.2 Where the seedless run went (measured)

Round 1 of -167 + -171: 3 stayers, **191 refused sites, 93 pins**.

| Class | Sites | Pins | What they are | Obvious text |
|---|---:|---:|---|---|
| `declarator_placement_unknown` | 135 | 23 | 134 in YAMLTraits.cpp: out-of-line member definitions at global scope under `using namespace llvm; using namespace yaml;` | keep as written |
| `spell_rejected` | 44 | 59 | 26 `anchor_unnamed`: `llvm::`-qualified dependent calls in hub headers (bit.h, STLExtras.h, Hashing.h, GraphWriter.h, Parallel.h, BitmaskEnum.h); 18 `admit_image_lookup_failed` (Path.cpp `Style` x5, YAMLTraits.cpp) | replace the written root token; admit the computed spelling |
| `macro_body` | 9 | 16 | BitmaskEnum.h and YAMLTraits.h macros that name or open `llvm` | edit the macro body |
| `directive_visibility_unknown` | 2 | 4 | Atomic.cpp, AMDGPUMetadata.cpp | |
| `divergent` | 1 | 0 (`pin none`) | Hashing.h | keep |

Round 2's fold: 1320 stay seeds, **1311 rooted in the 93 pins: 14.1 stayers
per pin**. By rule: S6 ordinary lookup 524, S4 `adl:h_op` 362, S7 193,
physical friend 114. Largest roots:

| Root (pinned entity) | Stayers | Refused sites behind it |
|---|---:|---|
| `hashing::detail::hash_combine_range_impl` | 275 | 1 (Hashing.h) |
| `support::endian::read` | 186 | 1 (BinaryStreamReader.h) |
| `make_second_range` | 161 | 1 (STLExtras.h) |
| `lower_bound` | 106 | 1 (SourceMgr.cpp) |
| `yaml::IO` | 105 | 5 (YAMLTraits.cpp declarators) |
| `parallel::detail::parallel_quick_sort` | 84 | 1 (Parallel.h) |
| `rotr` | 55 | 2 (bit.h) |
| `sys::path::Style` | 42 | 5 (Path.cpp) |
| `WriteGraph` | 40 | 2 (GraphWriter.h) |

**19 sites hold 1054 entities, 37.1 points.** One site in Hashing.h is worth
9.7 points. Round 2 then has 1275 stayers and about 950 refused sites
(`spell_rejected` 789, `contested` 96, placement 35), adds 337 pins, and the
run ends at 1916 stayers. Every accepted non-forced run ends between 1904
and 1927 stayers whatever started it.

### 1.3 Forced spellings were judged once already (measured)

`cf-c1-judged` admitted every spelling the plan-time view refused with
`NotPlainText` or `MacroStateDiffers` (a 17-line patch). Round-1
`spell_rejected` fell from 871 (control) to 29: about 840 sites were written
instead of refused. Judged result on the slice: verified 10, by outcome 122,
unchanged 11, indeterminate 6, **verify_rejected 2 (main: 0),
clang_rejected 0, wrong 0**. On SupportTests: verify_rejected 18 (main 12),
clang_rejected 0, wrong 0. The run did not record how many forced spellings
survived into the accepted round-3 image, so the per-site rate is unknown;
what is measured is that forcing a class of about 840 refusals produced no
clang rejection, and that where the image was bad (2 units) Kiln's re-parse
said so. Phase cost of that 31-minute run: survey 219 s, plan 552 s (3
rounds), apply 11 s, clang 95 s, verify 537 s.

### 1.4 Real shape (measured)

`b2-real-shape-2` (`tp.dependency-stays`, 303 units, 212 owned on current
main): round 1 has 212 movers and **1724 refused sites**: `spell_rejected`
1621 (**1612 in one file**, unittests/TargetParser/TargetParserTest.cpp;
1398 name one enum, `llvm::AArch64::ArchExtKind`), `rebuilt` 79 (generated
AArch64TargetParserDef.inc), placement 23, directive 1. They make 45 pins
in round 1 (by class, overlapping: spelling 35, generated text 19, placement
17, directive 4); the run is accepted in round 4 with 148 movers (69.8%).
Final owned stay seeds: **pin 59**, S4 5, S7 1, S1g 1. Amplification is about 1.1. On this
shape the gap is refused spellings and nothing else. No C-1 or -167 run
exists on this target.

## 2. Answer (a): is there a path, and why did the forecasts miss

### 2.1 Why the cascade keeps re-pinning: three structural reasons

**R-1. The only cure the loop has for a refused site is a stay, and stay is
contagious.** A pin is a whole entity; the fold then closes it under kind-35
pairs, S4 holds, S7 ties and physical friends, monotonically
(`spec/migrate.md` 4.3: the stay set only grows). Measured: 14.1 stayers per
pin on average, 275 for one hub site.

**R-2. Every stayer in a moving world manufactures new refusal chances.**
Its uses from movers and its body's uses of movers become cross-boundary
sites. Measured in the seedless run: 191 refused sites at 3 stayers, about
950 at 1275 stayers. Refusal makes pins, pins make stayers, stayers make
refusals. The loop has two attractors: everything moves (3 stayers), or the
giant component stays (about 1900). Any nonzero refusal rate at a hub tips
it into the second.

**R-3. One site with no pin refuses the whole plan**
(`crates/slip_cli/src/migrate_run.rs:325`, `indivisible: true`). In the C-1
run 11 `pin none` sites, two idioms, gave 0 files for 151 units and a run
that never ends.

There is also a design gap behind R-1. `propose.rs` runs under
`Judge::Deferred` (J0): the plan is declared uncertified and clang plus
`slip verify` judge the applied image. But admission (11.5) still refuses
at plan time, and the judge that was to feed back (K3: 11.9 item 2, 11.10)
never landed. Slip today has a plan-time gate that refuses what it cannot
prove and a post-image judge that cannot say "that spelling was fine". It
pays for both and gets the benefit of neither.

### 2.2 What the two misses say about class forecasts

The component has (at least) three independent holders. Completeness is the
AND of clearing all of them, so:

- A per-class forecast from single-root attribution is wrong by
  construction: the entities it credits to class X are re-rooted to class Y
  when X is cleared (section 1.1).
- The fold-level counterfactuals were right about the fold and silent about
  later rounds. The triage's "no pins, ties on" cell said 1176 stayers;
  round 1 measures 1152 to 1178. The morning forecast said C-2 removes the
  root of about 950 round-1 stayers; it did remove the root (S6 ordinary
  roots 850 to 0) and the stayers stayed. Nothing predicts later rounds, or
  the effect of removing a root, except running it.
- The attribution's "+18 to 28 points for class A on main" repeats the miss.
  -167 removed the whole of class A's roots and measured 915 against 938.
  **Prediction to check this analysis against: the m187 hub run finishes
  within 1 point of main on the slice.** If it does gain 18 points, the
  holder model here is wrong and this document should be re-read.

Rule from now on: no stayer-class estimate is reported as a forecast. A step
is proved by a judged hub run, and a planned step states which cell of the
holder matrix it fills.

### 2.3 Is there a path: yes, and the arithmetic

The bar on lib/Support is at most 284 stayers (90%) or 142 (95%). At 14.1
stayers per pin that is at most 20 pins, or 10. Today's seedless round 1
makes 93.

Of those 93 pins, the classes with an obvious candidate text
(`declarator_placement_unknown`, `spell_rejected`, `divergent`) cover 180 of
191 sites and 75 pins (67 of them pinned by no other class). The residue is
`macro_body` 16 pins and `directive_visibility_unknown` 2 to 4: about 20
pins (BitmaskEnumDetail operators, `SequenceElementTraits` specializations).

- At the average amplification: 20 x 14.1 = 282 stayers, 90.1%.
- By the root table these roots hold 1 to 5 entities each, about 35 in all:
  98.7%. This figure is a single-root attribution and has the weakness of
  section 1.1: with the large roots gone, the operator pins may re-root
  part of the component through S4 operator holds (362 in round 2).
- **Inferred: 90 to 98% on lib/Support if the 180 candidates are confirmed
  and the 20 residual pins stay leaves; well below 90% if they do not.**
  Unmeasured: whether keep-as-written and the root-token replacement are
  confirmed (only the admit class has been judged, section 1.3), and what
  the fold does with the residual pins. Step 1 measures both.

Real shape: at most 21 stayers of 212 for 90%. If the spelling and
placement candidates are confirmed, the residue is the generated-text pins
(19, of which 18 are also pinned by another class today) and the directive
pins (4): at worst 23 pins x 1.1 = 25 stayers (88%), at best 4 to 5 (97%).
The generated-text sites decide it; they are what D-2 is for.

So the path exists, and its shape is: stop refusing what a re-parse would
confirm (D-1), stop one residual site from costing 14 to 275 entities (D-2),
stop one incurable site from costing the run (D-3).

## 3. Answer (b): the structural changes

### 3.1 D-1. Judge by re-parse (lands design 195-K's K3, with feedback)

Principle: **two certifiers, either suffices.** A site's text is accepted
when (C-plan) the plan-time certifier accepts it, as today, or (C-post)
Kiln's parse of the post-image answers the site's verify obligation with the
expected key in every observer that reads the site, and at least one does.
Nothing is ever accepted with neither.

Per site, a ladder of candidates built only from Kiln's written-name pieces
and path records (11.5 RQ-6), no text scanning:

| Rung | Text |
|---|---|
| 0 | keep as written |
| 1 | reroot: the written root component replaced (today's `Rung::Reroot`) |
| 2 | relative (today's `Rung::Written`) |
| 3 | full path (today's `Rung::Full`) |
| 4 | full path with a leading `::` |

Rules:

1. The start rung is P0's proposal, unchanged. If C-plan certifies it, done.
2. If C-plan refuses for a **semantic** reason (cannot prove the lookup),
   the candidate is written anyway, flagged uncertified, with a spelling
   obligation: post-image range, expected entity key or expected
   definition-time found set, observers. A **lexical** refusal from Kiln
   (`splice_keeps_tokens` false, `qualifier_glues`) skips the rung; it is
   never forced.
3. The judge pass is the existing verify parse of the overlay plus the
   obligation table. Per site: `confirmed`, `refuted` (another entity or
   set, or a diagnostic whose range meets the site), `unobserved`.
4. `refuted`, or `unobserved` without C-plan: next admissible rung. One
   text per site: a header site takes the highest rung any observer needs
   (rungs 3 and 4 are observer-independent, which also settles `contested`,
   `uses_disagree` and `divergent` sites).
5. Judge passes repeat without re-folding until no site is refuted. Each
   pass lifts every refuted site at least one rung, so at most 4 passes;
   `--judge-rounds` bounds it. A pass costs one verify (537 s on the slice).
6. Ladder exhausted: D-2 forwarder, else a pin (as today), else D-3 residue.
   Only a pin re-folds.
7. A unit whose post-image fails for a reason no site explains is
   `judge_unattributed`; the count is reported and is the kill metric of
   this design.

Counters: `m4.rq.cert.plan`, `m4.rq.cert.post`, `m4.rq.judge.refuted`,
`m4.rq.judge.unobserved`, `m4.rq.judge.passes`.

This does not emulate Kiln in Slip. It removes a partial model of
post-move lookup (the plan-time projection) from the critical path and
uses the complete one (the parser). C-1 (-166) stays worth landing as a
better C-plan, after D-1, when its refusals cost nothing.

C-13 (verify-fed pins) was cancelled at zero gain. That is consistent: in
the pessimistic regime a verify rejection could only become one more pin.
D-1 feeds the judge into the spelling, before any pin exists.

Kiln records. KJ-1: at a post-image range of a dependent name, the
definition-time found set with stable keys, so a rerooted `mason::sort(R)`
inside a template is confirmable without an instantiation (check whether
WP-5132's rows already give it; file if not). KJ-2, with -166: the session
returns its candidate pieces together with the refusal and marks the
refusal lexical or semantic. Neither blocks D-1 on main's writer, which
computes the pieces before it asks for admission.

### 3.2 D-3. No whole-plan refusal

The move itself stays consistent (`indivisible` stays). What changes: a site
with no certificate after ladder, forwarder and pin (today's `pin none`) no
longer refuses the plan. It is emitted at its best uncertified candidate or
kept, and listed in `residue` with file, range, expected entity and reason.
Units that observe it are reported `unverified: residue`, never verified.
`--residue-budget N` bounds it (0 in CI; a migration run sets it). Eleven
sites must not zero 151 units.

### 3.3 D-2. Boundary forwarders (a stay that is not contagious)

A forwarder is a namespace-scope using-declaration in owned text that makes
a name reachable from the other root without changing the entity it names:

- old-root: `namespace llvm { using ::mason::N; }`. N moved; some text that
  cannot be respelled (generated or read-only text, a macro body, an
  exhausted ladder) still says or finds the old path.
- new-root: `namespace mason { using ::llvm::N; }`. N stays (a read-only
  dependency, or held by S7); a moved template's unqualified dependent call,
  or ADL through a moved type's namespace, must still find it.

Nested paths map component by component (`llvm::a::N` and `mason::a::N`).

Rules:

1. Placement: immediately after the forwarded declaration when that
   declaration is owned (inside its wrap, one per redeclaration that adds an
   overload, because a using-declaration brings only what is declared before
   it). Otherwise in the owned file, at namespace scope of the image
   namespace, before the first owned declaration that needs it. Kiln's
   `placement_admissible` is asked (11.10 anticipated it).
2. Certification is C-post only. The post-image parse must show: each
   dependent site resolves to the same entity key (a using-declaration
   introduces no entity); for every dependent name whose pre-image
   definition-time found set held N, the post-image set is the image of the
   pre-image set; no new ambiguity or hiding diagnostic. Refuted: today's
   tie, or a pin.
3. Fold (4.3): a kind-35 pair or an S4 hold with exactly one endpoint
   staying no longer makes the peer stay when a forwarder is admissible. A
   pin no longer propagates through kind 35 or S4. S1, S1g, S2, S3 and S7
   are unchanged: those are ownership and language, not precaution.
4. Limits, each falling back to the tie: class members; a name that collides
   with a different non-function entity in the target namespace; explicit
   and partial specializations (S7); names in unnamed namespaces. A
   namespace with members on both sides is forwarded per entity, never by a
   namespace alias.
5. Reporting: every forwarder is listed. An entity counts as moved when its
   declaration moved. Sites still on the old path are listed as `bridged`.

Why this and not evidence-based ties (-170 C-6, Kiln WP-5165): evidence
shrinks the closure by proving which pairs matter; a forwarder removes the
need for the pair, and it is the only cure for generated and read-only text
that names a moved entity. C-6 stays useful to avoid forwarders nobody
needs; it is off the critical path. Forwarders are also the operator's D4
("likely need this").

Kiln records. KF-1: lookup rows say "found through using-declaration U,
naming entity E", so verify compares modulo forwarders and the report can
list which sites lean on which forwarder. KF-2: `placement_admissible` for a
namespace-scope using-declaration at an offset. KF-3 = KJ-1.

### 3.4 Why this beats class-by-class fixing

1. **Coverage is by construction.** Each open certifier row is one C++ shape
   the plan-time projection cannot model: a dozen or more are open, several
   "design first", and the C-1 run surfaced more (`divergent` at 21 sites,
   `projection_directive_edit` at 192 in its round 1). Under D-1 they are
   all one case: write, parse, compare. The list cannot grow on the next
   codebase.
2. **An unknown idiom degrades by one site, not by a cliff.** Today one
   unknown idiom in one hub header costs up to 275 entities (9.7 points) or
   the whole run. Under D-1 to D-3 it costs one forwarder or one listed
   site. On tens of millions of lines there will be unknown idioms; the
   90s cannot be held there without this property.
3. **It can be forecast.** Site-level residue is additive; holder classes
   are not.
4. **It is cheaper for the one implementer.** D-1 productionizes a patch
   that already exists in 17 lines for one class.

Confidence and what limits it. About 65% for lib/Support at 90% or more
after D-1 alone: the admit class is judged (842 sites, 0 clang rejections),
keep-as-written for declarators and root-token replacement are not, and
round 2's behaviour with about 20 leaf pins is not. About 80 to 85% after
D-2. Real shape about 60% after D-1, 75 to 80% after D-2: the generated-text
sites and the absence of any template-heavy real-shape target are the
unknowns. Step 1 removes most of this uncertainty in a day.

## 4. Answer (c): the ordered plan

Targets: T-S = `lib-support-slice` (2842 owned, 151 units). T-ST =
SupportTests closure (3895). T-R = `tp.dependency-stays` (212). T-R2 = a
template-heavy real shape, to be defined in step 1b.

### Step 0. Today, coordinator, no code

- Read m187 against the prediction in 2.2. Either way, -187 does not gate
  anything; its lever ships as -167.
- Park -166 (C-1) at its head: no further rounds toward "the C-1 run is
  accepted". It lands after step 3.
- Tell kiln-helper: g13, g1, g6, r4, q2 to q7, g14 and WP-5209 drop from the
  top of the list to normal rank. New at the top: KJ-1 (answer whether
  WP-5132's rows cover it), then KF-1 and KF-2. WP-5193 and the pin move
  -183 continue.
- -170, -173, -180 wait: they only matter once stayers exist under the new
  loop.

### Step 1. The go/no-go: M1, the missing cell (Slip, gpt, plus one hub run; about a day)

Branch, never landed: current main + the -167 head + the -171 head (the
pair measured in `167-171-combined-measure`, re-merged on main) + a switch
`SLIP_CF_FORCE`:

- F1: every refusal of `admit_moved` admits the spelling already computed
  (the 17-line patch of `completeness-evidence-2026-12-12/spell-cf-admit.patch`,
  widened from two error kinds to all).
- F2: `declarator_placement_unknown` keeps the declarator as written: no
  edit, no pin.
- F3: a name written with the root whose anchor has no entity
  (`spell.rs:538`, `anchor_unnamed`): rung-1 reroot of the written root
  component, anchor carried as written (`Piece::Dependent`). This is the
  one part that is not trivial. Do not run M1 without it: the nine hub
  roots of 1.2 are mostly this class.
- F4: `divergent` keeps as written; on T-R, `rebuilt` keeps as written.
- F5, off in the gate run: `macro_body` and
  `directive_visibility_unknown` keep as written, no pin.
- Everything else as on main: other classes still pin, normal rounds
  (`max_rounds` 8), normal apply, verify and clang.
- The run records, by class, how many forced sites the accepted plan holds
  (the denominator section 1.3 lacks).

**The measurement: T-S with F1 to F4, final moved % of owned, with the
judges' counts.** Report rounds, pins, round-1 refused sites by class,
verified / by outcome / unchanged / indeterminate / verify_rejected /
clang_rejected / wrong, and for each rejected unit the forced site it traces
to. Rejections are counted in distinct sites, not units: one bad site in a
hub header rejects every unit.

- **GO:** accepted (or at least 85% movers at round 8 with only unforced
  `pin none` sites blocking, which D-3 cures), moved 85% or more, wrong 0,
  rejections tracing to at most 10 distinct forced sites (those are what
  the next rung is for).
- **GO, slower** (tell the operator three weeks; D-2 moves ahead of D-1's
  refinements): moved 60 to 85%, or 11 to 30 refuted sites.
- **Under 60%:** run it once more with F5 on (30 minutes, same build). With
  F5 nothing pins but stray classes, so the run sits in the all-moves world
  and the judges' verdict is the whole result. If that image is good (at
  most 30 refuted sites, at most 5 unexplained units, wrong 0), the residual
  pins are the fourth holder: GO, slower, with D-2 first, and say so to the
  operator.
- **NOT VIABLE call:** under 60% and the F5 image is also bad; or, in either
  run, rejections tracing to more than 30 distinct forced sites of about
  190 (the obvious candidates are wrong one time in six: the all-moves
  image is not close to a renaming); or more than 5 units rejected with no
  forced site to blame; or wrong above 0 from more than one cause (a single
  Kiln accepts-invalid defect is filed with its repro and the run repeated;
  a pattern means the judge this direction leans on is unsound).

Same day, same patch, not gating: (1b) M1 on T-R; expectation 85% or more
from 69.8%, and the `rebuilt` sites' verdict sizes D-2. (1c) no code: define
T-R2, an upward-closed owned slice with at least 100 owned function
templates whose dependent calls find dependency functions (candidates:
ObjectYAML with its tools and tests; DebugInfo CodeView/PDB with their
users), and run main's round 1 on it. Read the owned stayers held by S6 and
S4 from fixed S1 endpoints: that number says how much of the operator's
shape needs new-root forwarders.

### Step 2. Land the seedless base (Slip, gpt; 1 to 2 days, beside step 3)

-167 and -171 land as one unit or one stack. Neither is judged on its own
gain (measured alone: 915 and 927 movers, main then 915).

- Proof: T-S round-1 movers at least 2830 of 2842 on main (measured on the
  branch: 2839), wrong 0.
- Kill: none of its own; if round 1 on main is under 2700, something landed
  since the measurement re-seeded the fold: find it before step 3.

### Step 3. D-1, the judge loop (Slip, gpt; Kiln KJ-1 if missing; about a week)

Sections 3.1 and 3.2 in one unit if small enough, else D-3 first (it is the
smaller). Spec change in `spec/migrate.md` 11.4, 11.5, 11.9, 11.10 and
`spec/verify.md` 10.2.

- Proof: T-S accepted, **moved 90% or more**, wrong 0, clang_rejected 0,
  verify_rejected no higher than main's, at most 4 judge passes, wall at
  most twice main's run. T-R 85% or more. T-ST reported.
- Kill: T-S under 80% with the loop landed; or more than 5 units
  `judge_unattributed`; or wrong above 0 from a confirmed obligation.

### Step 4. D-2, boundary forwarders (Slip, gpt; Kiln KF-1, KF-2; one to two weeks)

Old-root forwarders for exhausted ladders and generated text first, then the
fold change, then new-root forwarders for fixed endpoints. Needs the
operator's yes (section 5, O-1).

- Proof: T-S 97% or more; T-ST 90% or more; T-R 95% or more; T-R2 90% or
  more; forwarders at most 1% of owned entities on T-S; wrong 0.
- Kill: forwarders needed for more than 10% of owned entities on any target
  (the result is then a bridge farm; report it as "viable only with bridges
  at scale" and let the operator decide), or wrong above 0 traced to a
  forwarder.

### Step 5. Breadth (after step 3's proof; the operator's breadth matrix)

SupportTests, lib/IR, T-R2 and one more real shape; the GCC judge (-178),
since production is GCC with libstdc++.

- Proof: each new target reaches 90% or more on its first judged run, or
  its residue traces to at most 3 site classes.
- Kill: a new target's first run under 70% with residue spread over more
  than 10 classes. That would falsify 3.4 point 2.

Calendar, if step 1 says GO: the 90s on lib/Support in about a week, on the
real shape and held across targets in two to three.

## 5. Operator decisions this plan needs

- **O-1. Forwarders in the output.** May the migrated tree contain listed
  `using` forwarders across the root boundary (D4 in fine grain)? Without
  them D-2 is unavailable and a template-heavy real shape is at risk.
  Recommended: yes, listed and counted.
- **O-2. Residue budget.** May a run complete with a short list of sites it
  could not cure (files that need a hand edit), instead of refusing?
  Recommended: yes, bounded, default 0 in CI.
- **O-3. The denominator.** Explicit specializations of read-only primaries
  and generated openings must stay in the old root by language or ownership.
  Report "moved % of movable owned" beside moved % of owned; the bar should
  read the first. T-R2 will show how large the difference is.
- The stringized macro argument question (-180) stands as asked.

## 6. Answer (d): if the kill fires

Say it plainly: on this architecture a full migration is not reachable in
weeks, and the evidence is the M1 row (seeds out, refusals forced, still
under 60%, or the judge unsound).

What remains useful, in order of value:

1. **`slip verify` as a standalone equivalence checker.** It compares every
   type, callee, chosen specialization and value before and after any
   change, ADL included, and has held wrong 0 against clang in every run
   here. That is the validation the operator asked for, and it works on a
   migration done by any means, a scripted rename included.
2. **A verified whole-root rename for closed worlds**: the all-moves plan
   with keep and reroot only, judged by (1), with a per-site worklist for
   what the judges refute.
3. The partial mover as it is (30 to 70%), with a precise worklist. The
   operator has already said this is not usable alone.

## 7. Risks of the new direction

- **The judge is only as complete as verify's observations.** 6 to 7 of 151
  units are indeterminate on T-S, 6 of 18 on T-R. A site read only by such
  units gets no C-post and falls back to C-plan, then to a forwarder or
  residue. Track `m4.rq.judge.unobserved`.
- **Kiln and the production compiler may disagree on a novel spelling**,
  which is exactly `wrong`. The ladder writes only qualified-name forms; the
  clang judge stays; add the GCC judge before the operator's run.
- **Parse cost.** Each judge pass is one verify. Bounded at 4; at tens of
  millions of lines only units that observe an escalated site need a second
  pass.
- **Forwarders change what the output looks like.** O-1.
- **This document's own estimates** are inferences from six runs on one
  target. Step 1 exists to replace them with a measurement within a day.

## 8. Evidence

- Kept runs and result JSONs: Slip origin branches `probes/168-slice`,
  `probes/167-slice`, `probes/171-early`, `probes/167-171-combined-measure`,
  `probes/cf-c1-judged`, `probes/185-c1-o1-evidence`,
  `probes/b2-real-shape-2`, under `evidence/<name>/` (`rounds/round-N.json`,
  `explain/stay-explain.N`, `explain/pins-explain.N`).
- Attribution and repros r1 to r4: `probes/185-c1-attribution` at c32f94f8e
  (`NOTE.md`, `tools/stay_roots.py`). Class A probe: `probes/187-class-a`.
- Triage counterfactuals: `research/completeness-triage-2026-12-11/`.
- Landmines: `research/landmines-2026-12-12.md` (items 3 and 7 are R-3 and
  section 2.2).
- Code read at Slip origin/main e52715749:
  `crates/slip_refactor/src/relocate/requalify/propose.rs` (`Judge::Deferred`),
  `.../requalify/spell.rs` (`admit_moved`, lines 282, 328, 538),
  `crates/slip_cli/src/migrate_run.rs:325`. Spec: `spec/migrate.md` 4.3,
  11.4, 11.5, 11.9, 11.10.
