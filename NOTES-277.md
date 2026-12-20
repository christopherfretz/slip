# WP-277 measurement branch notes

This file belongs to the measurement branch only. The branch never lands.

## Must reach main on its own

- **`Offers::withhold` (commit e904711f2b).** This fix is not specific to
  forced proposals. When the publication gate freezes a reader
  (`verify_rejected` or `no_pre_image`), the judge drops that reader from its
  readers, its sites and its shards. Without the fix, the judge builds an
  alternative for a reader with no checked map shard and crashes with "a judge
  alternative has no checked map shard". After the experiment, send it to main
  as its own small PR, together with its unit test
  `judge_sites::tests::a_withheld_reader_neither_reads_nor_offers`.

## Switch-only reporting on this branch

These additions apply only under `SLIP_FORCE_PROPOSE`:

- per-site outcomes (`forced.sites[].outcome` / `blamed_by`, `site_outcomes`);
- the gate's `overlay`;
- the rejected readers' audit fields (`shard`, `message`, `error_points`,
  `findings`).

`cargo xtask shard-dump` and `Shard::audit_json` are read-only tools. Whether
they go to main is a separate decision.

## Error 0 and the undo ladder

Kiln is pinned at the diagnostic attribution records: every diagnostic
record carries its caret's provenance (`caret.loc`, `caret.spelling`,
`caret.expansions`).

- **Kiln check (the `YAMLTraits.h` shape).** A macro whose body opens
  `namespace llvm { namespace yaml {` and specializes a template that moved.
  Error 0's caret is the expansion, and its spelling falls in the
  `#define` body at the template's name. Kiln behaves as described.
  Test: `wp277_a_macro_body_error_carries_its_spelling_and_index`.
- **The index.** Each error point carries its index, its position among the
  parse's errors in emission order, counted before any caret is dropped. The
  verify sidecar carries the index and the spelling in a trailer after the
  diagnostics. An older sidecar has no trailer: its points have no index
  (unknown) and their spelling is their caret.
- **Blame by error 0 only.** Under forcing the gate blames by error 0's place
  only. It looks first at where the token is spelled (a macro body's
  `#define`), then at the caret (the expansion). Later errors never blame,
  and the file fallback (J2) and the ordinary repair do not read them either.
  Blame by findings is unchanged. Without forcing the gate reads every
  written caret, as before. The judge and D-1 read written carets only, as
  before.
- **Error 0 with no place** (no index, or a caret with no file place) blames
  nothing by points. The reader is recorded as `first_error_unplaced`.
- **Error 0's record.** Each verify parse also records its error 0 as Kiln
  gives it, placed or not (`FirstErrorRecord`): `diag_id` (Kiln's
  `DiagId::name`), `caret` (`file`, `line`, `col`: the record location
  Kiln prints, presumed file and line, byte column), `physical` (`file`,
  `offset`: Kiln's `Physical::Known`, unaffected by `#line`) and `spelling`
  (`file`, `offset`: `TokenSite::spelling` when it is a source file). Error
  0 is the first error or fatal record in emission order, the one index 0
  counts. The sidecar carries it in a second trailer; a sidecar with the
  record and no point is written, so an unplaced error 0 with no other
  placed error still reaches the summary. A sidecar without the trailer
  reads as no record (unknown). The message stays text: nothing reads a
  place out of it. The one reader that did (`slip_reduce` fold's
  `observer_error_file`, a file out of a map shard's message when the
  shard had no inputs) now falls back to the observer digest.
- **The undo ladder, per site** (keyed by path, lo and hi; every reader of
  the site sees the same rung):
  - **Step 1.** A refuted candidate keeps its reference as written, with no
    pins.
  - **Step 2.** Refuted again, the site is planned as without forcing: its
    own refusal, with its own pins. A pair or a site kept as written goes
    straight to step 2.
  - **Step 3.** Blamed again at step 2, the reader gets the gate's ordinary
    repair, by error 0's caret.
- **How the ladder reaches the planner.** The coordinator sets the ladder in
  its own process before each round's plan. The map workers read it from
  `--migrate-force-ladder`.
- **A reader no site takes.** Its forced sites step down together to step 2:
  by file (J2) when error 0 is placed, as `collateral_reverted` when it is
  not. The reader is frozen only when nothing is left to revert.
- **Invariant.** A forced run in which every site is at step 2 plans as the
  unforced run. `force::rung` gives a ladder site at step 2 the same answer
  as a site listed in `SLIP_FORCE_REFUTED` and as the switch off: every
  forcing point (requalify claims, directive pairs, the reducer's sites)
  reads only that rung. The test `wp277_every_site_at_step_2_plans_as_unforced`
  lists every forced site as refuted and compares the final patch and the
  stayers pinned by class with the unforced run.
- **Mismatch messages.** A `mismatch` reader's message is its first finding:
  its kind and its key. This changes the verify report's `not_verified`
  message (`spec/verify.md` §7.1 is updated, and so are two goldens). The
  standard-error line is unchanged.
- **Census.** In the judged-rejected path the census reads the judge's
  winner, the set the verdicts and repairs read. Every forced site gets an
  outcome; `no_verdict`, `refuted_unrepaired` or `unchecked` are used where
  neither the gate nor confirmation gave one. The census fix alone does not
  remove every null outcome: without these fallbacks the admission and
  shadow-declined fixtures still end with null outcomes.
- **Post-image parse completeness** (`post_image_parses`). Each round, and
  the total, sort the post-images into four groups: `cut_by_fatal`,
  `cut_by_error_limit`, `complete_with_errors` and `clean`. A round counts
  its judge passes' verify parses and its gate's; each gate and each pass
  also carries its own counts.
  - **Source.** What Kiln reports per unit. A verify parse shard carries
    `kiln.fatal` (Kiln's `FrontEndReport::fatal`) and `kiln.error_limit`
    (Kiln's fatal record `diag_too_many_errors`, matched by its diagnostic
    id, never by its text). `Shard::completeness` reads them with the
    outcome:
    - error limit: `cut_by_error_limit`;
    - another fatal: `cut_by_fatal`;
    - errors and no fatal: `complete_with_errors`;
    - no error: `clean`.
  - **Not counted.** A reader with no parse shard (unchanged, refused or
    failed).
  - **The error limit applies** (J1 dropped, see below): the command's own
    `-ferror-limit=`, else Kiln's default of 19, so `cut_by_error_limit`
    counts the broken post-images Kiln cut, under forcing too.
- **Summary.** Each round and the total carry:
  - `ladder` (sites at step 1, step 2 and step 3);
  - `site_outcomes.collateral_reverted`;
  - `frozen_readers` (each with its reason);
  - `readers_blamed_from_first_error` and `readers_first_error_unplaced`.

  Each rejected reader carries `first_error` (its place in the image `at`
  when placed, Kiln's record as fields `diag_id`, `caret`, `physical` and
  `spelling`, null when not known, and the message as text) and
  `blamed_from` (`first_error`, `finding`, `file` or `none`), plus
  `unattributed` and `frozen`.

## J1 dropped: who reads errors past error 0

The branch's first commit made every forced post-image parse run with
`-ferror-limit=0` (J1), so that the judge and the gate saw every error.
With blame from error 0 only, the readers of a post-image's errors are:

- **Gate blame, J2 and step 3** (`migrate_run/blame.rs` `first_places`;
  `publication.rs` `Rejection::gate_points` under forcing, `repairs`):
  error 0 only. Any limit of 1 or more keeps error 0, so the limit changes
  nothing here.
- **The gate's ordinary repair** (`edits_at` over `gate_points(true)`):
  error 0's caret only under forcing.
- **Findings**: only a post-image that parsed has them. No error, no limit.
- **Completeness** (`post_image_parses`): counts only. A unit the limit
  cut is now `cut_by_error_limit`, not `complete_with_errors`.
- **Verify's `errors != total` check** (`slip_kiln` parse.rs,
  `append_diagnostics`): it compares the job engine's error count with the
  report's total (driver plus job). The limit's fatal record is counted by
  the same engine on both sides (`kiln_diag` engine test: 20 records, 20
  errors), so the check does not change.
- **D-1 and the judge** (`slip_verify` run/migration.rs): they read EVERY
  written caret, not only error 0:
  - `AttributedErrors::match_points` (a caret in a site's slots refutes
    it; `site_answer` and the extra readers in `CheckedSites::add`);
  - `AttributedErrors::covers` (every error attributed);
  - `ambiguity_candidates` (pair repairs, `judge_pairs::repairs`).

  None of them needs errors past the limit. Without forcing, they have
  always run under the limit, and the invariant "every site at step 2 plans
  as unforced" needs the forced judge to read what the unforced one reads.
  With J1, a forced judge saw more carets than an unforced one. Dropping J1
  restores that. What the limit changes in them:
  - A site whose only error comes after the cut is no longer `Refuted` by a
    point. A reader that did not parse makes it `Blinded`. A blinded site
    keeps its candidate, and a pass with a blinded site is never accepted
    (`judge.rs` `Pass::accepted`). The cost is more passes, never a wrong
    answer.
  - **`covers` never holds for a cut unit.** Kiln's limit fatal
    (`diag_too_many_errors`) has no location (`kiln_diag` engine.rs,
    `Physical::NoLocation`), so it never becomes a point, yet it counts in
    `total`. Such a reader is always in the judge's `unattributed`. That
    set feeds `judge_unattributed` in the summary, and `check_stringized`,
    which reads only `mismatch` readers (parsed post-images, no errors). The
    "all errors covered" logic therefore decides nothing differently. Only
    the reported count can grow.
  - An ambiguity error past the cut gives no pair repair on that pass.
- **The files a cut unit read.** A fatal error stops preprocessing (Kiln
  `kiln_parse` tokens.rs: "the rest of the input is never preprocessed"),
  so a cut post-image reads fewer files. Its `post_files` shrink. These read
  them:
  - J4's `forced_verdicts`: a forced site in a file the cut reader never
    reached gets no refutation from that reader. It is confirmed only if
    another reader verified the file.
  - J2's file fallback (`blame::reader`): unaffected for the files the
    reader's pre-image read, because those are added from its inputs. Only
    files the post-image alone would have reached are lost.
  - D-1's `read_file`: conservative (Blinded or Unobserved, never
    Confirmed).
- **Cost**: a broken post-image stops after the limit instead of parsing
  every cascade error.

Nothing needs errors past the first, so J1 is dropped (`image.rs`
`parse_unit` again parses the post-image with the command as given).

### Mutant evidence

Each mutant was applied by hand, run, seen to fail the named test, and
reverted.

| Mutant | Test that fails |
| --- | --- |
| index counted after dropping locationless errors | `wp277_the_index_counts_errors_before_any_caret_is_dropped` |
| blame from any error point (the old behaviour) | `wp277_only_error_0_blames_by_its_place`, `wp277_an_unplaced_first_error_reverts_its_sites_before_freezing` |
| gate reads every caret under forcing | `wp277_an_unplaced_first_error_reverts_its_sites_before_freezing` |
| no step 1 (always step 2) | `wp277_a_refuted_site_steps_down_the_ladder` |
| caret before spelling | `wp277_error_0_blames_at_its_spelling_first` |
| unplaced reader frozen first | `wp277_an_unplaced_first_error_reverts_its_sites_before_freezing` |
| a site at step 2 never reaches step 3 | `wp277_a_refuted_site_steps_down_the_ladder` |
| sidecar trailer ignored | `wp277_the_sidecar_carries_the_index_and_reads_old_sidecars` |
| mismatch message left empty | `wp277_a_mismatch_message_names_its_first_finding` |
| census outcome left null | `wp277_forces_a_refused_admission_until_refuted`, `wp277_counts_shadow_declined_names_on_a_forced_using` |
| ladder ignored by the planner | `wp277_forces_a_dvu_pair_until_verify_refutes_it` |
| error-limit record not read | `wp277_a_verify_parse_records_how_complete_it_was` |
| error 0's record not taken from Kiln's records | `wp277_a_macro_body_error_carries_its_spelling_and_index` |
| sidecar's second trailer (error 0's record) ignored | `wp277_the_sidecar_carries_error_0s_record_and_reads_without_it`, `wp277_the_sidecar_carries_the_index_and_reads_old_sidecars` |
| summary's `first_error.diag_id` left null | `wp277_an_unplaced_first_error_carries_its_id_and_caret_as_fields` |

## Known debt

- `slip_kiln` session.rs `stack_exhausted_in` classifies Kiln's stack
  guard fatal by its rendered message text (a `file:line:col: fatal error:
  kiln: stack exhausted during <phase>` line). The Kiln record that would
  replace it is the fatal's diagnostic id. Not fixed here.

## STATUS (round-1 freeze fix)

Base 68724192f9 (not run on the hub). Hub result at 314d2e4e6 (error limit 0):
bar not met, round 1 froze three readers (`first_error_outside_forced_sites`).
Fix done: code, tests and mutants below; the frozen head is in "STATUS (next
head)".

### The read, checked against the code

The coordinator's read ("the blame matcher counts only forced sites that carry
an edit") is NOT what the code does; the effect (a same-round freeze) is right,
the cause is different:

- `blame::reader` builds its sites from `forced_classes(set)`: every
  `forced <class>` report, with or without an edit. A kept no-candidate site
  (`outcome.rs` `site`: `kept_by_force(macro_body)` -> `Outcome::Kept`, note at
  the site's range) is a site there, with its own range. `holds` and
  `at_point` match error 0's spelling against it. So the first reader's error
  0 (spelling in the `#define` body) DOES blame the kept macro_body site: it is
  `refuted` and steps to 2 (hub round 1: refuted 1, step2 1).
- The gate (`publication::repairs`) walks the rejected readers one by one, in
  digest order, and `step()` reads the rung from `out.steps` (this gate's own
  steps) before `given.ladder`. The other three readers have the SAME error 0:
  their blame hits the same site, now at `Refuse` in `out.steps`, so `step()`
  returns false, `blamed_pins` returns None, the site goes to `step3` (hub:
  step3 1), and the reader falls to the ordinary repair: `edits_at` over error
  0's caret (the expansion at 2144:1) finds no edit, so `unattributed` and the
  reader is frozen with `first_error_outside_forced_sites` (points non-empty).
  Hub: frozen_added 3, unattributed 3, and those three readers' records carry
  `blamed_from: first_error` AND `frozen: first_error_outside_forced_sites`
  (that pair is the signature; `readers_blamed_from_first_error` should be 4).
- `collateral_reverted` is 0 because the revert path (`revert_pins`) is never
  reached: the readers were blamed (path (a)), and in path (b) the same
  `out.steps` problem would also count a site another reader already reverted
  as nothing left to revert (`reverted == 0` -> freeze).
- So: the gate treats "stepped down by an earlier reader in THIS gate" as
  "already at its own refusal before this round" (step 3). The fix: the step-3
  test and the "nothing left" test read the ladder as it was before the gate.

The ask stands as written (the behaviour it asks for is the fix); only the
location differs. The miniature fixture (`SEQ_HEADER`, three readers)
reproduced it on 68724192f9: round 1 refuted the kept `#define` site
(blamed at its spelling), then took the second reader to step 3 and froze
two readers with `first_error_outside_forced_sites`.

### What changed

- **(a) Blame reads every site the reader reads, by every place of error 0.**
  Error 0's places are its spelling, then its macro expansion sites (Kiln's
  `MacroChain::expansions`, innermost first, now carried end to end:
  `MigrationDiagnostic::expansions`, the verify sidecar's third trailer,
  `ErrorCaret::expansions`, an `expansion: true` point in the reader's
  audit), then its caret. The first place a site holds blames it. Sites:
  forced sites with an edit, forced sites kept as written (no candidate),
  and now ordinary planned edits (`ReaderBlame::ordinary`; a hit pins the
  edit's subjects, cause `verify_point`). The gate steps a blamed forced
  site once per gate, from its rung BEFORE the gate (`publication::before`),
  whichever readers blame it; a blamed site already at step 2 before the
  gate is at step 3 and pins its edits' subjects.
- **(b) No hit:** every forced site of the reader's files still above step 2
  before the gate steps to 2 together (also when another reader of the same
  gate stepped it first), with no freeze. A reader is frozen only with
  nothing forced left in what it read: the unforced planner's own freeze.
  A freeze while a forced site was left is counted in
  `frozen_with_forced_left` (per round; should be 0).
- **(c) Invariant, per round:** after the forced fold, the run folds again
  with forcing off (`FoldOptions::forcing`, new; default the switch) at the
  same pins, fallback set and holders, and the frozen readers less those
  frozen with a forced site left. Printed per round as `unforced_plan
  {stayers, s8_units}` (round record and `forced.rounds[]`, beside the
  round's `stayers` and `s8_units`). When the forced plan's stayers or S8
  units exceed it, the run stops before planning: stop reason
  `forced_above_unforced`, a stderr line `round N: forced_above_unforced:
  stayers A s8_units B (unforced C D)`, exit status FINDINGS,
  `rounds_to_quiescence` null. Cost: one more fold per forced round.
- **(d) field:** `forced.rounds[].refusals_by_rung`: the round's blocking
  refusals (not `no_edit`) by `<rung>:<class>`, rung `at_step_2` (a site the
  ladder holds at its own refusal: the unforced refusal), `at_step_1`,
  `not_forced` (any other site: a class forcing never takes, or one it left
  to the planner), `set_level` (a refusal of no site).
- **Error-limit switch:** `SLIP_FORCE_ERROR_LIMIT=N` adds
  `-ferror-limit=N` to every post-image parse of a forced run (`0`: no
  limit, the 314d2e4e6 arm). Unset or empty: the command's own limit. No
  effect without `SLIP_FORCE_PROPOSE`. A non-number panics (setup error).

### (d) Why the set is REFUSED from round 2 on

From code: the migration edit set is indivisible, so ANY blocking refusal
refuses it, and a refused set takes refusal pins (`next_step`); the gate runs
only on an accepted set at a stop. Round 1 was accepted with 0 refusals
(every refusing site forced or kept). Between round 1 and round 2 the only
inputs that changed were the ladder (1 site at step 2) and the 3 frozen
readers: hub round 1 `pins_total`, `fallback_total` and the gate's
`holders_added` were 0, `frozen_added` 3. So round 2's refusals are:

- `macro_body` 1: the step-2 site's own refusal. That is the unforced
  planner's behaviour at that site: the still-refusing floor (the class has
  no candidate).
- everything else (`shadow_declined` 45, `spell_rejected` 19, `found_split`
  4, `stay_not_honoured` 2, `rq_unemitted` 128, `t2.declarative` 18,
  `rq_contested` 1): artefacts of the freeze, by elimination. The 3 frozen
  readers made their units S8 stayers (`s8_units` 120, stayers 487), and
  requalification around those stayers refuses.

The fixture shows the fixed shape: no freeze, and round 2 refused only by
`at_step_2:macro_body` (asserted). On the hub, the next run decides it from
`refusals_by_rung` (each class split `at_step_2:` / `not_forced:`), with
`frozen_with_forced_left` 0 and `unforced_plan` per round; the per-round
store files `pins-explain.<round>` and `stay-explain.<round>` name the sites
and stayers.

### Tests and mutants (this fix)

New tests:

- `publication::tests::wp277_readers_sharing_error_0_step_its_site_once_and_none_freezes`
- `publication::tests::wp277_readers_with_no_hit_step_their_sites_together_without_a_freeze`
- `publication::tests::wp277_error_0_in_an_ordinary_edit_pins_its_subjects`
- `blame::tests::wp277_error_0_blames_at_an_expansion_site`
- `blame::tests::wp277_error_0_in_an_ordinary_edit_blames_it`
- `migrate_run::tests::wp277_a_forced_plan_above_the_unforced_plan_stops_the_run`
- `verify_diagnostics::tests::wp277_the_sidecar_carries_the_expansions_and_reads_without_them`
- slip_kiln `parse::tests::wp277_a_nested_macro_error_carries_its_expansion_sites`
- slip_verify `run::migration::wp277_an_errors_expansion_sites_are_placed_with_it`
- migrate_run `wp277_forced::wp277_readers_sharing_error_0_at_a_kept_macro_body_site_are_not_frozen`
  (the round-1 fixture: no freeze in any round, the kept site refuted
  once at step 2 and no step 3, all 3 readers `blamed_from: first_error`,
  stayers and S8 units never above `unforced_plan`, round 2 refused only
  `at_step_2:`)
- migrate_run `wp277_forced::wp277_the_error_limit_switch_lifts_the_limit`
  (`=0`: `cut_by_error_limit` 0 on the 24-pair fixture that the default
  limit cuts; no effect without the switch)

| Mutant | Test that fails |
| --- | --- |
| (a) `step` reads this gate's own steps first (the 314d2e4e6 gate) | `wp277_readers_sharing_error_0_step_its_site_once_and_none_freezes`, `wp277_readers_sharing_error_0_at_a_kept_macro_body_site_are_not_frozen` |
| (a) ordinary edits not blamed | `wp277_error_0_in_an_ordinary_edit_blames_it`, `wp277_error_0_in_an_ordinary_edit_pins_its_subjects` |
| (a) expansions left out of error 0's places | `wp277_error_0_blames_at_an_expansion_site` |
| (a) Kiln's expansions not read | `wp277_a_nested_macro_error_carries_its_expansion_sites` |
| (a) verify drops the expansions | `wp277_an_errors_expansion_sites_are_placed_with_it` |
| (a) sidecar's third trailer not read | `wp277_the_sidecar_carries_the_expansions_and_reads_without_them`, `wp277_the_sidecar_carries_the_index_and_reads_old_sidecars` |
| (b) revert counts only sites not yet stepped in this gate | `wp277_readers_with_no_hit_step_their_sites_together_without_a_freeze` |
| (c) invariant never breaks | `wp277_a_forced_plan_above_the_unforced_plan_stops_the_run` |

End to end, the old gate (both (a) and (b) mutants above) on the round-1
fixture now stops in round 2: `round 2: forced_above_unforced: stayers 2
s8_units 1 (unforced 0 0)`, one reader frozen. That is the (c) stop path
in the run loop; it is shown by mutant, not by a permanent test (no correct
gate breaks the invariant on a fixture).

Behaviour change to note: a site blamed by several readers in one gate now
steps once (one rung), not once per reader.

## STATUS (head after b073d1d95: obligation feedback, keyless using anchor)

RESUMED (permanent stream). Order: (1c), (1b), (4), (2), (3), then the
two items the coordinator added after the closure run: (5) a refusal with
no pin candidate must not end the run with nothing; (6) one line per
not_forced class.

- Done: (1c)(1b)(4)(2)(3) code, unit and integration tests, mutants
  (below). fmt, lint and clippy were clean at 99ddc80c36.
- The suites found one regression of (1b), now fixed at 99ddc80c36: a
  macro body's using anchor keeps its key. Its landings combine by key
  into one edit of the body. Unkeyed, the body was refused `macro_body`
  and its uses became `shadow_declined`. Evidence: without the tier check,
  `m4_identifier_using_overlay_verifies_every_landing` ("no image") and
  `s2_linkage_defined_provider_in_closed_world_moves_both_and_links` fail;
  with it, both pass.
- Done: (5) code (step back) and (6) code (contested and the
  judge-decidable kept classes forced), pushed as WIP. Fixtures: see "(5)"
  and "(6)" below.
- Done: the (5)/(6) permanent tests and call-site mutants (below), and
  the (6) analysis.
- FROZEN at the commit that adds this line (the branch head; besides this
  section it only refines the (6) root statement below). Code head
  d301cb8cf4. Checked: fmt, lint, clippy `-D warnings` clean; suites
  slip_verify (330 passed), slip_kiln (550), slip_model (508), slip_reduce
  (298), slip_refactor (1614), slip_digest (1730), 0 failed. slip_cli (all
  binaries) was still running at the freeze: its first 12 binaries 363
  passed, 0 failed; migrate_run and the rest unfinished. The `wp277_a_`
  group passed on the test file before its last two test-only edits (an
  extra assertion in the step-back test, a clippy rewrite of the refuted
  list).

### (5) a refusal with no pin candidate steps back

- The closure run's r5 stop: one `contested` site, pins=0, the type name
  inside `return operator ArrayRef<EltTy>();` in a member template of a
  moved class template (TinyPtrVector.h:159), with `ArrayRef` staying.
  Local fixture inv5 reproduces it (`pin_none` in round 1, nothing
  published). It is `set.rs` `geometry`, not `outcome::site`: the inner
  edit lies in the conversion-function-id the observers keep (blocking),
  and that rejection has no pins.
- Rule (general): `Rung::Back` (3) on the force ladder. When a forced run
  would stop `pin_none`, every pin-none refusal site
  (`RefusalPins::pin_none_sites`) goes to `Back`, and the run continues
  (a gate round). At `Back`, `outcome::site`/`insert_site` turn any live or
  rejected outcome into `Kept` (no edits), and the site's observers keep.
  The site's subject is remembered (`back_subjects`). If a reader's error 0
  then falls on a stepped-back site and the ordinary repair finds no edit
  there, the gate pins that subject (cause `stepped_back`).
- Reported: round file `forced.stepped_back` (class, path, lo, hi);
  summary `forced.stepped_back` (class -> sites);
  `refutation_pins.stepped_back`; `refusals_by_rung` `stepped_back`;
  publication `blamed_from: stepped_back`.
- inv5 forced: r1 contested forced and refuted (below), r2
  `at_step_2:contested` refused with no pin, so it steps back; r3 the readers
  fail `no template named 'ArrayRef'` under the stepped-back site and
  TinyPtrVector is pinned (`stepped_back`); r4 refusal_free; `Other`
  moved; final verify 3/3. Unforced: unchanged (`pin_none`, nothing).

### (6) the not_forced classes

The rule (general, no per-shape case): a class is forced when the
post-image judge decides it. Either the kept bytes still find what they
found, or a reader fails to parse or verifies `changed`. A class is not
forced when the evidence that would refute it lies outside every image the
run builds, or when forcing would break a rule no image can show
(slip_reduce outcome.rs `kept_by_force`, set.rs `forces_past_contest`).
Origin columns come from the closure store (hub queries 1 to 5, round 1 vs
round 2). "Pins" means r1's pins: between r1 and r2 only pins changed
(fallback_added 0, frozen_added 0, pins 94; stayers 32 -> 1724).

- contested: FORCED (judge-decidable). Both forms:
  - claim form (one replacement, some observers keep: outcome.rs `site`)
    writes the candidate;
  - geometry form (a live edit inside a kept range: set.rs `geometry`)
    writes the inner edit past the blocking range.
  An insertion inside a replaced range (`contested_inserts`) stays
  refused: two edits on one byte span is a physical limit, like overlap.
  Origin: none in r1. r2 has 187, all new: 1 geometry (the TinyPtrVector
  conversion-function-id) and 186 claim form, 185 of them kept by every
  observer in r1. Subjects are movers, never stayers; nothing declared in
  APFloat.h or IR/Type.h stays in r1 or r2. So these appear only after
  pins. Mechanism: in r2 both forward declarations `struct fltSemantics;`
  (APFloat.h:36, obs 20; IR/Type.h:30, obs 27) get a p0 tag_declares
  chain, and the plain uses in `struct APFloatBase` are kept by 32
  observers and replaced by the rest.
  Root (hub query 5, confirmed by a local fixture): r1's pins make
  `llvm::unwrap` (the C-API conversion functions) an S6:pin stayer. Its
  macro `DEFINE_ISA_CONVERSION_FUNCTIONS` defines the staying `unwrap` and
  the moving `wrap` in one invocation, so no stayer run can split them,
  and IR/Type.h's `namespace llvm {` is refused stay_not_honoured (as are
  10 IR headers). The block's forward declaration `struct fltSemantics;`
  can then only be respelled in place (tag_declares), and the uses of
  fltSemantics split by observer, by which declarations of it each one
  reads: claim-form contested. APFloat.h has no refusal of its own; its
  sites follow through the observers that also read Type.h.
  The local fixture (inv9) has two headers each forward-declaring a mover
  `Sem`. One of them holds `DEFINE_CONV(Ty, TyRef)`, which expands to
  `unwrap` and `wrap`, with `stay legacy::unwrap` in the policy. It gives,
  in its first round:
  - stay_not_honoured at that header's `namespace` (subject `wrap`);
  - tag_declares at its `struct Sem;`;
  - claim-form contested at `const Sem &sem()` (1 keeper of 2 readers).
  The next round pins and is refusal_free.
  General statement: a block holding a stayer it cannot split from its
  movers (stay_not_honoured; here one macro invocation defines both) is
  the root of r2's tag_declares and claim-form contested. A stayer that a
  stayer run can wrap (a plain declaration, or a macro holding only
  stayers) splits cleanly and does not trigger it.
- pasted: FORCED by keeping (a name no text spells; the judge reads the
  kept bytes). r2 54/54 name a new r2 stayer: a consequence of pins.
- tag_declares: FORCED by keeping (a qualified `class T` declares
  nothing, so the only candidate is the bytes as written; the judge
  decides). r1: 2, both naming a new stayer. r2: 31, no subject a stayer
  in either round (the fltSemantics forward declarations above, and
  DbgVariableRecord's). These appear only after pins, as forward
  declarations in a block refused stay_not_honoured (see contested).
- unnamed_view: FORCED by keeping (no spelling can write an unnamed
  namespace; the kept name is judged). r2: 2, PassTimingInfo.cpp
  `legacy::PassTimingInfo` in an anonymous namespace (obs 1), subject not
  a stayer. Appears only after pins; mechanism not traced (2 sites).
- uses_disagree: FORCED by keeping. r2 67/67 name a new r2 stayer: a
  consequence of pins.
- found_split: FORCED by keeping. r2 20/20 name a new r2 stayer: a
  consequence of pins (the inv2 shape: a set split by a staying overload).
- shadow_declined: FORCED by keeping (a name trusted through a declined
  using-declaration; the judge reads it). r1: 113, so it exists with zero
  pins.
- linkage_identity: NOT forced. Hard limit: the broken link is against an
  unseen provider (a declared-only staying entity whose mangled name
  changes), outside every image the run builds, so no judge here can
  refute it. r1: 29 (28 of their site units pinned in r1); exists with
  zero pins.
- stay_not_honoured: NOT forced. Hard limit: renaming the root opening
  would move a stayer no stayer run covers, and one opening cannot both
  move and keep the block. The judge would not see a stay rule broken,
  since the stay comes from policy or rules, not from the image. r1: 1.
  r2: 10, at `namespace` tokens of openings (BitmaskEnum.h, Comdat.h,
  LLVMContext.h, Metadata.h, Module.h, Operator.h), subjects movers
  (`unwrap(...)`, `llvm::any`, `AShrOperator`), none a stayer. They
  appear only after pins: an opening whose block gained a stayer from
  r1's pins (PhysicalFriend 778, S4 ADL 352+80, S7 415, S6 pin 94 are the
  new r2 stayers) that no stayer run covers.

Verdict on the hypothesis "round-2 classes are mostly consequences of
round-1 pins":
- Holds for pasted, uses_disagree and found_split (every site names a new
  stayer).
- Holds in timing for contested, tag_declares, unnamed_view and
  stay_not_honoured: none exists in r1 at those sites, and only pins
  changed. Their sites name no stayer, so the link runs through the
  block: stay_not_honoured at an opening that cannot split, then
  tag_declares, then contested.
- Classes that exist with zero pins: linkage_identity (29),
  shadow_declined (113), spell_rejected (8), stay_not_honoured (1),
  tag_declares (2).

### (5)(6) tests and mutants

Tests (slip_cli tests/migrate_run/wp277_forced.rs, harness-style runs with
the final verify; helper `harness_run_refuting` takes refuted sites and a
policy):
- `wp277_a_refusal_with_no_pin_steps_back_and_the_rest_publishes`: inv5,
  the nested site listed refuted. Checks:
  - `forced.stepped_back` in the round and the summary;
  - not forced after the step back;
  - `refutation_pins.stepped_back` 1 and `blamed_from: stepped_back`;
  - `Other` moved, TinyPtrVector not, final verify;
  - unforced: `pin_none`, nothing.
- `wp277_a_contested_site_is_forced_and_judged`: inv5 with no list. The
  geometry-form contested site is forced in round 1. If refuted (today,
  by the digest finding), it steps back and pins `stepped_back`. Final
  verify.
- `wp277_a_block_that_cannot_split_respells_its_forward_declaration`: the
  mixed macro invocation shape, forced and unforced. Checks:
  - stay_not_honoured 1 at the opening;
  - unforced: tag_declares 1 and `rq_contested` 1;
  - forced: both are forced sites (no longer block refusals), and
    `not_forced:stay_not_honoured` 1;
  - pins, then final verify.
- slip_reduce outcome.rs unit
  `wp277_the_classes_forcing_keeps_are_the_judge_decidable_ones`; slip_model
  force.rs `wp277_ladder_round_trips` (Back = 3).

Mutants (hand, one at a time, at the call site; tests above):
- M1 KILLED: `step_back` called with no sites (migrate_run.rs) -> both inv5
  tests.
- M2 KILLED: the Back block in `outcome::site` off -> both inv5 tests.
- M3 SURVIVED: `forcing = step != Refuse` in `site`. Equivalent here: at
  Back the Back block clears whatever forcing wrote. It would only show in
  the report, for a pin-none rejected site of a forced class at Back,
  which no fixture has.
- M4 SURVIVED: claims.rs `step != Refuse`. Equivalent for the same reason:
  reduce's Back block keeps the site either way.
- M5 KILLED: harness.rs range `pin_none_sites` not pushed -> both inv5 tests.
- M6 KILLED: set.rs geometry (range) `forces_past_contest` not called ->
  `wp277_a_contested_site_is_forced_and_judged`.
- M7 KILLED: `Cause::Contested` not a forced class in `site` -> the block
  split test.
- M8 KILLED: `kept_by_force` without TagDeclares -> the unit test and the
  block split test. Each other entry is covered by the unit test only.
- M9 KILLED: `repairs` never pins `back_subjects` -> both inv5 tests.
- M10 KILLED: `rung()` returns Refuse for a refuted site (no `max`) ->
  the step-back test.
- Not run, expected SURVIVED (no insertion fixture): the Back block in
  `insert_site`, and the insert call of `forces_past_contest`.

### The digest finding (trusted base; recorded, not fixed here)

Minimal program (inv5, `--from legacy --to acme`, aref.h read-only):

    // aref.h
    namespace legacy {
    template <typename T> class ArrayRef { public: ArrayRef() {}
      template <typename U> ArrayRef(const ArrayRef<U> &) {} };
    }
    // tiny.h
    #include <type_traits>
    #include "aref.h"
    namespace legacy {
    template <typename EltTy> class TinyPtrVector { public:
      operator ArrayRef<EltTy>() const { return ArrayRef<EltTy>(); }
      template <typename U, std::enable_if_t<std::is_convertible<
          ArrayRef<EltTy>, ArrayRef<U>>::value, bool> = false>
      operator ArrayRef<U>() const { return operator ArrayRef<EltTy>(); }
    };
    }
    // a.cpp: legacy::TinyPtrVector<int *> v; legacy::ArrayRef<int *const> r = v;
    // b.cpp: the same with legacy::ArrayRef<int *>

Forced, the inner edit writes `return operator legacy::ArrayRef<EltTy>();`
inside the moved class. Both readers compile. Verify finds `changed` on the
conversion function template. `--locate` puts it at the
`CXXDependentScopeMemberExpr` (tiny.h:13:12).

What differs (instrumented in a scratch build):
- The name word (`expr_dep::decl_name`, `Name::Conversion`) is identical
  before and after. Kiln interns a conversion DeclName by its canonical
  type, so Kiln's row does give the denoted type entity (the ArrayRef
  template and its argument, canonical).
- The written qualifier is carried only by the conversion operand: Kiln's
  `ColdExprData::conv_written_type` (cold flag `COLD_CONV_WRITTEN`),
  hashed by slip_digest `Walk::write_conversion_written_type`
  (types.rs).
  - Before, the written type is `TemplateSpecialization`.
  - After, it is `Elaborated { nns: legacy:: }` around it.
  - The Elaborated arm writes the `ELABORATED` tag and `opt(false)` (a
    namespace qualifier writes no operands). The level writes its own
    qualifier flag word.
- A scratch mutant confirms it: a namespace-qualified (or unqualified)
  Elaborated level made transparent there turns that image's verify into
  3/3 verified with 0 findings.
- Not fixed on this branch, by direction. The run counts it: the site steps
  back (cause `stepped_back`), and the subject is pinned.

### Done (code)

- **(1c) obligation feedback.** slip_verify
  `Report::migration_spelling_failures` (run/migration.rs): by reader, the
  obligations its accepted `spellings` section failed, each at its place
  (a spelling's `lo`, a head member's carrier end - 1) with its key; every
  failure the fold counts, candidate slot or not (the final verify's
  `run_wide_failure` counts them all). publication.rs `verdict_of`: those
  readers join `rejected` (out of `nomination_only`); `Rejection::spellings`
  holds the places; message `spelling <key> denotes_other` when verify gave
  none. `Rejection::by_spelling` (no error 0, a failed obligation);
  `gate_points` adds the places (forcing: only when no error 0).
  blame.rs: `first_places` returns the obligation places for such a reader;
  new `Blame::Spelling` (summary `blamed_by.by = spelling_obligation`);
  `ReaderRepair::blamed_from = "spelling"` (`publication::SPELLING`);
  new count `readers_blamed_from_spelling` (round file, summary rounds,
  summary total). The judge's accepted image goes through the same
  `verdict_of`, so the unforced path pins too.
- **(1b) keyless anchor.** spell.rs `anchor_piece` + `names_overload_set`:
  a `UsingDecl` row whose enclosing `Using` names more than one target
  (Kiln `Ast::using_named`) or a function / function template target gets
  `Piece::Identifier { key: None }`. The function clause is needed: in the
  Hashing.h shape the reader that does not include the APInt header sees
  ONE target (the template), so a "more than one target" test alone leaves
  that reader keyed and the site still divergent.
- **(4)** `forced_json` (round file): `refusals_by_rung`,
  `frozen_with_forced_left` (also `no_verdict_reasons`,
  `readers_blamed_from_spelling`).
- **(2)** `Verdict::reasons` (unverified, not rejected readers' reason
  names, forcing only); `publication::forced_unverified_reasons` and
  `forced_reading` (verdicts + reasons, type `ForcedReading`); per site
  `unverified_reasons` ({reason: readers, readers: n}, null unless no
  verdict); per round `no_verdict_reasons` (reason -> sites).
- **(3)** `RoundSummary::unforced_error`: round file `unforced_fold_error`
  (present only on error), summary rounds `unforced_fold_error` (null).

### Fixtures (local scratch, not in the repo) and what they showed

- inv1 (using-declaration of an overload set, every overload moves) with
  (1c) only (1b disabled by a temporary switch, since removed): forced, the
  site is refuted `blamed_from: spelling`, steps down and is pinned, the
  final round is accepted and the final verify verifies; unforced, the
  judge's image is rejected by spelling, pinned, then accepted. With (1b):
  one round, `using ::acme::hash_value;` written, final verify verifies.
- inv2 (the twin: the `APInt` overload read-only, so the set splits): with
  (1b) the `found_split` site is still refuted by finding `changed` on the
  unit `legacy::detail::get_hashable_data` (the template holding the
  using-declaration); stepped, refused, pinned, final verify verifies.
- inv3 (no definitions): the overloads stay (`declared_only`), no
  divergence; useless. inv4 = inv3 with the definitions in a.cpp: the
  qualified call `legacy::pick(1)` resolves to `pick(int)` in a.cpp and
  `pick(long)` in b.cpp, both move: (1c) refutes the forced site
  (`spelling_obligation`), steps, refuses, pins, final verify verifies;
  unforced: round 1 rejects both readers and pins, round 2 accepted.

### Tests (all pass)

- slip_verify tests/run/migration.rs
  `wp277_each_reader_lists_the_obligations_it_failed` (accessor).
- slip_cli lib: blame.rs
  `wp277_a_failed_spelling_obligation_blames_the_site_it_falls_in`;
  publication.rs
  `wp277_a_failed_spelling_obligation_steps_its_site_or_pins_its_edit`,
  `wp277_a_no_verdict_site_lists_its_readers_reasons`; migrate_run.rs
  `wp277_the_round_file_carries_the_forced_reading` ((2)(3)(4) fields).
- slip_cli migrate_run (wp277_forced.rs, helper `harness_run`: migrate run
  with `--declared`, then the final verify as the harness runs it):
  `wp277_a_failed_spelling_obligation_refutes_its_forced_site` (inv4
  forced), `wp277_a_failed_spelling_obligation_pins_an_unforced_edit` (inv4
  unforced), `wp277_a_using_declaration_of_an_overload_set_is_spelled_without_a_key`
  (inv1, forced and unforced),
  `wp277_a_using_declaration_whose_set_changed_is_still_refuted` (inv2).
- The whole `wp277_` integration group (15 tests) passes.

### Mutants (hand, one at a time, each at its call site; the test that fails)

(1c), KILLED:
- accessor returns nothing (`migration_spelling_failures`):
  slip_verify `wp277_each_reader_lists_the_obligations_it_failed`, and both
  inv4 integration tests;
- call site in `verdict_of` ignores the accessor: both inv4 tests;
- failing readers not added to `rejected`: both inv4 tests;
- `Rejection::spellings` left empty: both inv4 tests;
- no `spelling <key> denotes_other` message: inv4 forced;
- `gate_points` (unforced) drops the places:
  `wp277_a_failed_spelling_obligation_steps_its_site_or_pins_its_edit`,
  inv4 unforced;
- `first_places` ignores spellings, and `at_point` never builds
  `Blame::Spelling`: the blame and publication unit tests, inv4 forced;
- repairs (a) `blamed_from` not `spelling`: publication unit test, inv4
  forced;
- `by_spelling` ignores error 0: blame unit test;
- `readers_spelling` not counted: inv4 forced;
- outcome `spelling_obligation` renamed: inv4 forced.

(1c), SURVIVED:
- `nomination_only` not cleared of spelling readers. It only feeds a
  count, and no fixture has a nomination reader that also fails an
  obligation.
- `gate_points` forcing branch and the step-3 `blamed_from`. These are
  equivalent mutants under the current flow: under forcing, (a) takes
  every place an edit holds first, and what (a) finds no open subject for,
  `gate_points` cannot pin either.

(1b), KILLED:
- `anchor_piece` call site keeps the key: inv1 test;
- function clause dropped: inv1 test (b.cpp keyed by the template).

(1b), SURVIVED:
- "more than one target" dropped. Several targets imply a function in
  every fixture (only functions overload); the clause covers a class
  hidden by a same-named variable or enumerator, and no fixture has one.
- role check dropped, and `Using` kind check dropped. Each is redundant
  given the other in the fixtures: only a using-declarator row has a
  `Using` as `enclosing`, and `using_named` is empty for other
  declarations. The kind check keeps `using enum` keyed (its targets are
  enumerators); no test reads obligation keys.

(2)(3)(4), KILLED (`wp277_the_round_file_carries_the_forced_reading`):
- `Forced::with` drops the reasons or the per-round counts;
- `forced_json` drops `refusals_by_rung`, `frozen_with_forced_left`,
  `no_verdict_reasons` or `readers_blamed_from_spelling` (the last also
  fails inv4 forced and inv2);
- the round file drops `unforced_fold_error`.

(2)(3), SURVIVED or not run, with no end-to-end fixture:
- `unforced_error` not set at its call site (the unforced fold's `Err`
  arm). No fixture fails only the unforced fold.
- the three `forced_reading` call sites and `verdict_of`'s `reasons`. After
  (1c), no fixture leaves a forced site with no verdict (the hub run does).
  These were not run as mutants because no test reaches them; the helpers
  are unit-tested.

### Open point: (1c) also rejects on candidate-only slots

`verdict_of` rejects every reader whose section failed any obligation, as
the final verify's `run_wide_failure` counts them all. Unforced numbers
move in two cases: (i) a failed obligation in an ordinary slot (before:
the reader was unverified with reason `spelling`, no repair; now rejected
and pinned); (ii) a divergent site where readers bind the written name to
different declarations: each reader's obligation is keyed by what it saw,
so each fails the other reader's candidate-only slot even when D-1
confirms the site (before: accepted in the loop, then failed by the final
verify; now rejected and pinned until the name stays). Case (ii) pins
correct edits (inv4: both overloads move and `acme::pick(1)` resolves per
reader as before). Consistent with the acceptance as it stands; the
better fix is in what the obligation keys (an overload-set name keyless,
as (1b) does for using-declarations) or in the final verify reading D-1's
answer for candidate-only slots: a coordinator decision.

## STATUS (previous head, b073d1d95)

FROZEN at the commit that adds this line (the branch head; it changes
nothing but this section). Code head 7f5e1d867d (the round-1 freeze fix).
Checked on it: fmt, lint, clippy `-D warnings`, and the slice suite
(slip_cli all binaries, slip_verify, slip_kiln, slip_model, slip_reduce,
slip_refactor): 136 test binaries, 5906 passed, 0 failed, 50 ignored. Not
run on the hub. For the error-limit-0 arm of 314d2e4e6 set
`SLIP_FORCE_ERROR_LIMIT=0`; unset is the default limit.

## Where the counts are (summary JSON, forced runs only)

Per round: `forced.rounds[]`. Over the run: the same names on `forced`.

- **(a) Units cut, by cause:** `post_image_parses.cut_by_error_limit` and
  `post_image_parses.cut_by_fatal` (with `complete_with_errors` and
  `clean`). A round counts its judge passes' verify parses and its gate's.
- **(b) Sites blinded because of a cut:** `judge_blinded_by_cut`, beside
  `judge_blinded` (every blinded site) and `judge_blinded_other`
  (`judge_blinded - judge_blinded_by_cut`). A site counts when the judge
  answered `Blinded` and one of its readers' post-image parse was cut
  (fatal or error limit). Counted per judge pass: a site blinded in two
  passes counts twice, as `m4.rq.judge.blinded` does.
- **(c) Files not read because of a cut:** `cut_unread_files` (for each cut
  reader, the files its pre-image read, from its map shards' inputs, that
  its cut post-image parse did not read) and `cut_units_with_unread_files`
  (the cut readers with at least one). A round sums its judge passes and its
  gate.
- **Judge unattributed:** `judge_unattributed` (per round: the last pass's
  unattributed readers; over the run: the sum of the rounds).
- **Rounds to quiescence:** `forced.rounds_to_quiescence`: the round count
  when the last round stopped with nothing left to re-plan (`refusal_free`,
  `rq_unemitted`, `pin_none`, `stuck`, `residue`, `verify_rejected`); null
  when a limit or a failure stopped it (`max_rounds`, `max_pins`,
  `forced_cap`, `map_incomplete`, `fold_error`, `forced_above_unforced`). A run capped by
  `SLIP_FORCE_REPIN_ROUNDS` reports null.
- Also per verify run: each `judge_passes[]` entry carries
  `m4.rq.judge.blinded_by_cut`, `cut_unread_files` and
  `cut_units_with_unread_files`; each round's `publication` carries
  `cut_unread_files` and `cut_units_with_unread_files` (forced runs only).
- **Source:** `slip_verify` `ObserverRow::cut_inputs` (the cut parse
  shard's inputs) and `Report::migration_cut_inputs`; slip_cli
  `cut_unread` and `judge::blinded_by_cut`. Kiln's facts only: the
  completeness counters and the shard's inputs.

### Tests

- `wp277_a_cut_reader_keeps_the_files_its_parse_read` (slip_verify unit).
- `wp277_a_site_is_blinded_by_a_cut_only_with_a_cut_reader` (slip_cli unit).
- `wp277_counts_the_files_a_cut_parse_did_not_read` (slip_cli unit).
- `wp277_rounds_to_quiescence_only_for_a_run_that_stopped_on_its_own`.
- `wp277_every_site_at_step_2_plans_as_unforced_past_the_error_limit`: the
  DVU pair shape with 24 directive pairs in one header (no fold check is
  forced: fold checks read `force::propose()`, not the rung). Forced, the
  unit's post-image is cut by the error limit before `dep/late.h`; every
  forced site listed as refuted, the run plans as unforced. Seen in its
  forced run: 24 `directive_visibility_unknown` sites forced, round 1's gate
  parse `cut_by_error_limit` 1, `cut_unread_files` 1 (`dep/late.h`),
  `rounds_to_quiescence` 3. It runs no judge pass, so `judge_blinded_by_cut`
  is covered by the unit test only.
- Mutant: `ObserverRow::cut_inputs` never set fails the test above
  (`cut_unread_files`).
- J1 mutant not run: the all-refuted run's image is the unforced, clean
  one, so the limit cannot change it.
