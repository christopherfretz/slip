# Map row G: the predicting planner, with `slip migrate survey` retired

Read at Slip main `6fea94458e13`. Reading only: nothing built, no test run, no source changed.
Paths are relative to the Slip repository. `MR` = `crates/slip_cli/src/migrate_run.rs`,
`FOLD` = `crates/slip_reduce/src/fold.rs`, `HARNESS` = `crates/slip_refactor/src/relocate/harness.rs`.
Seconds are CPU seconds of `bench/ci-shards.toml` unless marked "map" (the figures of `map.md`).

## SUMMARY

1. Dead source lines: about 770 with the command alone (G1), about 6,500 more with the report library and
2. the nine fact kinds only the report reads (G2, needs a word), about 550 in the fold and harness (G7): ~7,800.
3. Dead tests: G1 25 tests + 23 trees (48 s); G2 45 tests (5 s); G7 942 tests, ~41,900 lines (1,213 s; map: 856 s).
4. Of that, ONLY G1 is released by retiring survey. The 797 s binary does not test survey: it tests the predicting
5. fold and a pin loop inside a test driver, whose second production caller is the old loop of `migrate run`.
6. Units: 7 (G1 to G7), two of them measuring only (G3, G4). G6 runs in batches.
7. First unit: G1, remove the command `slip migrate survey` and its callers in `xtask`. It can run today.
8. `relocate/holds.rs` is NOT dead: it writes fact kind 7 in every run's round 0, and `slip verify` calls it.
9. The pin collectors of `HARNESS` die with the old loop (their callers are `MR` 1780-1815), not with survey.
10. Main risk: `relocate_render_verify` holds ~1,081 small programs that trap a namespace move; none is known to
11. run on the one pass. Porting all of them saves no time (one `slip migrate run` per program costs about what
12. a case costs now); deleting all of them loses reproductions. G4 measures, then a selection is chosen.

## 1. Callers

Constructions of `FoldOptions` in production code: two.
- `crates/slip_cli/src/migrate_survey.rs:113` (`FoldOptions::new`, `physical_only` left false), folded at 121.
- `MR:753` inside the `options` closure 752-770; `MR:757` sets `physical_only = a.site_ladders`. Folds at
  `MR:774`, `MR:890` (reach trial), `MR:1287`. `--judged-control` implies `site_ladders`
  (`crates/slip_cli/src/args.rs:1836`), so the one pass always folds with `physical_only` true.
All other constructions are test code: `crates/slip_cli/src/migrate_run/issues.rs:489`,
`migrate_run/sweep/census.rs:402`, `crates/slip_refactor/src/relocate/requalify/claims.rs:4960` (test module
from 4187), `crates/slip_reduce/src/fold/body.rs:213`, `fold/physical.rs:845`, and the integration tests of
section 3. `FoldOptions::new` defaults `physical_only: false` (`FOLD:319`). So `physical_only` false is reached
by `migrate survey` and by `migrate run` without `--site-ladders` (the old loop), and by nothing else in
production: yes to the question, with that one caveat.
Other entries into predicting code:
- `FOLD:2455-2470`: `if !options.physical_only { rule.step_stay(..) }`. Only `S4Adl::step_stay`
  (`FOLD:4703-4732`) predicts; `U1Directives` (`crates/slip_reduce/src/directives.rs:420`) and `U3Aliases`
  (`aliases.rs:105`) have empty `step_stay` and decide in `finish_file`: shared, living.
- `FOLD:2545-2547` `check_holds` (4853-4867, raises `FoldError::AdlHold`); `FOLD:1886-1899` `ordinary_edges`
  and `ordinary_seeds` (used 2383-2390, 2441-2451); `FOLD:3213-3231` the `to_ambiguous` block refusal;
  `FOLD:3774-3778` `collect_reach` instead of the table's `reach_lost`.
- `slip rename`: `crates/slip_refactor/src/rename*` imports nothing of `relocate`. Does not reach it.
- `slip verify`: reaches `relocate/holds.rs` through `image_lookups_are_whole` (`holds.rs:190`, called at
  `crates/slip_cli/src/verify_job.rs:469`) and `requalify::with_judged_move`
  (`verify_job/outcome_digest.rs:17`). No fold, no `S4Adl`, no pins. `slip plan`, `slip parse`,
  `slip transform`: no use of `slip_reduce::fold` or `relocate`.
- The one pass: reaches `holds.rs` (`relocate/mod.rs:264`, inside `extract_with_declarations` 221-392, called
  by every round-0 worker; also `keyless.rs:350,1649,1852`, `survey_directives.rs:691`). Its kind-7 rows feed
  `fold/physical.rs`, which also calls `choose_row_repair`, `row_is_alive`, `route_is_alive`, `collect_reach`
  of `FOLD` 4410-4610. It does not reach `S4Adl::step_stay`, `check_holds` or `route_repair`.
- Shared types: `StayReason::S4Adl` (wire value 4, `crates/slip_model/src/migrate.rs:4124,4147`; printed "S4"
  at `MR:4031`), `FoldError::AdlHold` (`FOLD:450,650`; printed at `MR:4281`). No conflict-list kind names them
  (none in `migrate_run/issues.rs`, `one_pass.rs`, `steps.rs`, `sweep/`).

## 2. The code that dies

DEAD once survey is gone (G1):
- `crates/slip_cli/src/migrate_survey.rs`: `main` 39-157, `is_cpp_source_extension` 408,
  `find_unread_owned_files` 437, `walk_owned_dir` 455: about 205 of 533 lines. The rest of the file is SHARED
  with `migrate run` (`MR:60`, `migrate_run/placement/excluded.rs:21`): `WorkerPeaks` 160, `round0_shards` 176,
  `run_survey_map` 210, `run_survey_pool` 232, `selected_indices` 287, `remove_survey_meta` 319,
  `write_store_file_atomic` 331, `write_store_file_streamed` 351, `StoreFactBlobs` 384, `DiskFileSource` 392.
- `crates/slip_cli/src/args.rs`: `Invocation::MigrateSurvey` 157, `SurveyFormat` 513-518, `MigrateSurveyArgs`
  521-535, the `"survey"` arm 1726, `parse_migrate_survey` 2023-2082: about 90. `commands.rs` 57, 95.
- `xtask/src/corpus/survey.rs` (388; it runs `slip migrate survey`, argv at 240), `xtask/src/corpus.rs` 43, 819.
- `xtask/src/transform/test_file.rs` 38, 205-207, 362-; `xtask/src/transform/run.rs` 61, 66, 1062: about 80.

DEAD after G1, but removing it changes what a living run writes (G2, needs a word):
- `crates/slip_reduce/src/survey.rs` (2,260): `SurveyCollector`, `collect_census`, `build_report`. After G1 its
  only users are tests (`crates/slip_reduce/tests/survey.rs`, `crates/slip_refactor/tests/relocate_survey.rs:42`).
- Fact kinds whose only reader is that file: signatures 16, adl_uses 17, shadows 20, directive_table 22,
  macro_names 23, uncovered 25, strings_rtti 26, readonly_refs 27, generated 28
  (`crates/slip_model/src/migrate_survey.rs:15-40`). Their writers run in every living round 0
  (`collect_survey_rows`, `relocate/mod.rs:511`, called at 347): `relocate/survey_adl.rs` (1,200),
  `survey_pp.rs` (944), parts of `survey_names.rs` (811) and `survey_directives.rs` (1,425), and their row types
  in the model file (2,841). Kinds that stay (read by `fold.rs`, `directives.rs`, `aliases.rs`, `keyless.rs`,
  `migrate_run/blame.rs`, `renames.rs`, `xtask/src/corpus/generated.rs`): 7, 18, 19, 21, 24, 29. Estimate 6,000
  to 7,000 lines; the split inside the two partly shared writer files and the model file is not established.

DEAD only after survey AND the old loop are gone (G7):
- `FOLD`: the field `physical_only` (241, 292, 319) and every false branch (1687, 1776, 1882-1899, 2050, 2076,
  2138, 2333, 2370, 2455-2470, 2545-2547, 3213-3231, 3774-3778); `S4Adl` with its `FoldRule` impl 4652-4782;
  `route_repair` (~4458-4510), `route_kind_rank`, `S4AdlWitness` 4611, `check_holds` 4853-4867;
  `FoldRule::step_stay` (trait 145-200) with its two empty impls; `FoldError::AdlHold`. About 400 lines.
- `HARNESS`, about 150 lines: `plan_unit_for_harness` 89 and `collect_refusal_pins` 291 (test callers only);
  `plan_unit_with_judge_sites` 116, `collect_refusal_pins_except` 426, `pins_by_class` 608,
  `pins_by_class_except` 614, `visibility_arms` 761, `visibility_class` 776 (no caller found in any `src`).

DEAD with the old loop, not with survey (the old-loop unit's; a dependency only): the pin collectors of
`HARNESS` 273-1060 called from `MR` 1780-1815 and 2143 (`pins_by_class_deferring` 642, `spell_rejected_codes`
790, `spell_class` 917 are also called from `migrate_run/judge.rs` 476, 994, 1001); the non-ladder mode of the
map (`relocate/blocks.rs` 219, 256, 309, 558, 1149; `requalify/claims.rs` 1068, 1131, 1265, 1859), which
`discover_round_placements` (`HARNESS:241`, `crates/slip_cli/src/worker.rs:1441`) still uses.

SHARED, stays: `relocate/holds.rs` (2,494), `fold/physical.rs` (1,002), `directives.rs`, `aliases.rs`,
`plan_unit_with_census` (`HARNESS:148`, `worker.rs:1589`), `survey_key.rs` (955), the P0 spelling of `requalify/`.
Totals: G1 ~770; G2 ~6,500; G7 ~550. About 7,800 source lines, 770 of them without any further decision.

## 3. The tests

`relocate_render_verify` (`crates/slip_cli/tests/relocate_render_verify.rs`, 2,004 lines, 39 hook tests) is
`crates/slip_refactor/tests/relocate_render.rs` (19,470 lines, 421 tests) included as a module, with 16 case
directories it includes (11,408 lines, 301 tests) and `pb224_review/probes.rs`: 768 tests, about 1,081 tagged
cases (the file's own count), 1,134.8 s (map: 797 s). `slip_refactor`'s own `relocate_render` is not in the
gate (`xtask/src/ci.rs:88`).
What a case does (`run`, 1275; `converge_fx`, 1378-1450; `check_images`, 1453): builds a fixture from inline
C++ with `$(spelling|name)` marks; folds IN PROCESS with default options (predicting) up to 4 rounds, feeding
each round's block-refusal pins back as stays (a small old loop written in the test); plans with the non-ladder
map; renders a reference image from the marks; has clang compile pre and post; runs the product map + reduce +
apply in process (the "engine" image) and links and runs it where a `main` exists; then, in the `slip_cli`
target only, runs `slip verify` on the image through child processes (`tests/common/verify_cli.rs`: `slip
parse` 685, `slip units` 433 per policy target, `slip declare` 768 until it takes every line, `slip verify`
824). A rejected image must match one of 488 pins in `relocate_render.p1`; 435 of them say "the records judge
cannot decide" (`I_*` classes), bookkeeping of a judge that is no longer the gate.
It is not a generated matrix: no generator, no data table, but 722 hand-written test functions, many of which
loop over small tables (policies, forms, positions: `mff1_variants`, `KL_POLS`, `rq_variants`).

Sorting. I read 40 cases (17 spread over `relocate_render.rs`, 8 over the case directories, 15 over
`relocate_refusals.rs`) and ran one text count over all 722 (which assertion helpers a test body names):
- 264 name only planner bookkeeping (`stays`, `reasons`, `rounds`, `dispositions`, hold rows, refusal kinds);
- 126 name only behaviour (link, run, equal exit status, `static_assert`, a verified image);
- 125 name both; 207 name neither (their assertions sit in a shared helper; not sorted).
Every case that goes through `run` also has the implicit image check above, so the PROGRAM of nearly every
case is a reproduction (b) while about two thirds of the written assertions are bookkeeping (a) whose expected
values (who stays, for which reason, in which round) are the predicting planner's and mean nothing on the one
pass, where nothing stays unless declared. In my 25 render cases: 9 pure bookkeeping, 16 with an outcome that
does not depend on the mode.

`relocate_refusals` (`crates/slip_refactor/tests/relocate_refusals.rs`, 8,154 lines, 174 tests, 78.6 s; map:
59 s): every sampled case (15 of 15) runs the pin loop of `--on-refusal pin` in process and asserts the text
`refuse(<kind>) <site> pin <names>`, the round count and the end state; 6 of 15 also name a wrong program (the
renamed image fails to compile or picks another overload: `inline_mismatch`, `to_ambiguous`, a reopening as
non-inline, a macro-written opening). Bookkeeping of the pin loop about 60 %, programs worth keeping about 40 %.
Does the one pass already hold these programs: I cannot tell. `crates/slip_cli/tests/migrate_run/` has 216
files and 2,351 tests and `crates/slip_cli/tests/wrong-images/` 26 units; no tag or name links them to these
cases, and I did not trace what the one pass does with a block refusal (`include_split`, `inline_mismatch`).

Smallest honest way to keep the value: keep the fixtures, replace the driver. All cases enter through
`converge_fx` and `check_images`, so one new driver (write the tree and a compilation database; one
`slip migrate run` with the kit's flags; then either a published tree that clang compiles and whose programs
exit as before, or `conflicts` and no patch) replaces the fold loop, the marks' renderer, the engine oracle and
the verify hook; every assertion on the stay set is deleted. Cost: today a case is 3 to 6 `slip` processes
(each with a worker) plus 2 clang runs per observer, about 1.05 s per case. Then: one `slip` top process with
its worker pools (round 0, map, apply, judge, digest) plus the same clang runs. The tests of
`slip_cli::test::migrate_run` average 1.4 s (3,241 s over 2,351 tests), so I expect 1 to 3 s per program: all
1,081 would cost 1,100 to 3,300 s, no saving. Programs cannot share one run (they all move `legacy` to `acme`;
one plan would read them as one program). The saving comes only from a selection of about 60 to 150 programs
(one per family: 16 case directories, about 55 name families, the pins that are not `I_*`, the 6-of-15 share
of `relocate_refusals`), 150 to 400 s. A selection drops reproductions: it needs the owner's word (rule 2).

Other binaries fold with default (predicting) options but test SHARED code: `slip_refactor`'s `relocate_fold`
(158 tests, 49.9 s), `relocate_requalify` (232, 6.2), `relocate_blocks` (28, 8.3), `wp222_*` (46, 5.0),
`relocate_wraps/` (149, run from `slip_cli`, 114 s); `slip_reduce`'s `fold` (122 tests, 167 constructions,
1.4 s), `fold_runs` (19). How many change outcome with `physical_only` true cannot be read: G3 measures it.

## 4. Units, in landing order

| unit | what | needs | today | source | tests | seconds |
|---|---|---|---|---|---|---|
| G1 | the command and its `xtask` callers | nothing | yes | ~770 | 25 tests, 23 trees | ~40 |
| G2 | report library + report-only fact kinds | G1, a word | no | ~6,500 | 45 tests | ~5 |
| G3 | MEASURE: default `physical_only` true, count failures | nothing | yes | 0 | 0 | 0 |
| G4 | MEASURE: 40 render programs on the one pass | a one-pass test driver | yes | 0 | 0 | 0 |
| G5 | in-process tests of shared code fold as the living path does | G3 | yes | 0 | size from G3 | 0 |
| G6 | move the chosen programs to the one pass, in batches of 60 | G4, a word | no | 0 | adds | adds |
| G7 | predicting fold, `S4Adl`, render and refusals binaries | G1, old loop, G5, G6 | no | ~550 | 942 tests | ~1,213 |

Parallel today with the units that delete the old loop's body (`MR` 1672-2250), the open world's flags and
`--rebuilt`: G1, G3, G4, G5. Textual contact:
- `args.rs`: G1 touches 157, 513-535, 1726, 2023-2082 only, none of the flags of `parse_migrate_run`. The
  `--rebuilt` unit edits 2031, 2041, 2057 inside `parse_migrate_survey`: the second to land deletes the function.
- `crates/slip_cli/tests/migrate_run.rs`: G1 does not touch it (re-homed tests go in a new file).
- `migrate_survey.rs` 97 and 111 (`closed_world`) are inside `main`, which G1 deletes: deletion wins.
- `FOLD`: G1, G2, G3, G5 do not touch it. G7 must land after the old-loop, open-world and `--rebuilt` units
  (pins 2370-2390, `closed_world`, `Derived::Unwired` 2186-2230 and 2354); `HARNESS` 273-1060 likewise.
- `MR:757`: G7 deletes the line; the later unit that removes `--site-ladders` edits the same line.
- `bench/ci-shards.toml`: G1 (34, 144, 359), G7 (35, 81-98, 152, 300), and any other unit that drops tests.

## 5. Texts

`git grep -c 'migrate survey'`: `spec/` 7 files, 17 hits (`spec/migrate.md` 5, `spec/model.md` 3,
`spec/harness.md` 2, `spec/exec.md` 1, three files of `spec/landed/` 6); `docs/` 18 files, 27 hits
(`docs/design/09-namespace-migration.md` 3, `docs/requests/kiln-workarounds.md` 1, the design notes
`295-convergence-plan.md` 1 and `254r-own-g-spelling-and-kept.md` 1, 14 files of `docs/wp/` 21); `xtask/` 2
files, 4 hits; `bench/`, `scripts/`, `onboarding/`, `README.md` 0; `tests/transform/` 24 files (23 trees).
`corpus survey`: `xtask/src/corpus/survey.rs` 15, `spec/harness.md` 2, `spec/migrate.md` 1, three `xtask` files 1.
`S4Adl|adl_hold|check_holds|physical_only` outside `docs/wp` and `spec/landed`: `spec/migrate.md` 11, the
design notes `f1-adl-lookup-holds.md` 10, `227r-lookup-holds-from-routes.md` 8,
`195k-requalify-propose-then-judge.md` 4, `195r-requalify-on-kiln.md` 1, `docs/requests/kiln-workarounds.md` 1.
Who calls the command: `cargo xtask corpus survey` (`xtask/src/corpus.rs:819`, argv at
`xtask/src/corpus/survey.rs:240`) and the transform test runner for trees with `run: migrate survey`. `cargo
xtask corpus migrate` and the corpus runner do not: their `survey` is the phase name of round 0 in summaries
(`xtask/src/corpus/migrate.rs` 2218, 4149; `targets.rs` 1475). No script and no bench file calls it.

## 6. Not established

- How many in-process tests change outcome when the fold runs as the living path does (G3).
- The cost of one program on the one pass, and how many render programs publish, end in `conflicts` or fail (G4).
- Whether a one-pass test already holds any given render or refusals program; what a block refusal becomes there.
- The exact dead lines inside `survey_names.rs`, `survey_directives.rs` and `slip_model/src/migrate_survey.rs`.
- Whether `migrate_run/judge.rs` 476 and 994-1001 run on the one pass; the seconds of the 23 transform trees.
- Texts outside the Slip repository (the review recipe, the kit) were not read.

## Unit blocks

UNIT G1: THIS UNIT. Remove the command `slip migrate survey`. Delete in `crates/slip_cli/src/args.rs` the
variant `Invocation::MigrateSurvey` (157), `SurveyFormat` (513-518), `MigrateSurveyArgs` (521-535), the
`"survey"` arm of `parse_migrate` (1726) and `parse_migrate_survey` (2023-2082), with every usage text that
names it; in `commands.rs` lines 57 and 95; in `migrate_survey.rs` the function `main` (39-157) and
`is_cpp_source_extension` (408), `find_unread_owned_files` (437), `walk_owned_dir` (455) with the imports only
they need. KEEP everything else in that file (it is the round 0 of `migrate run`) and do not rename the file.
Delete `xtask/src/corpus/survey.rs`, its `mod` line (`xtask/src/corpus.rs:43`), its dispatch (819) and usage
line, and `xtask/tests/corpus_survey.rs`. In the transform runner delete the state `survey`
(`xtask/src/transform/test_file.rs` 38, 205-207 and the branch at 362; `xtask/src/transform/run.rs` 61, 66,
1062) and the 23 trees of `tests/transform/migrate/` whose `test.txt` says `run: migrate survey`
(`nested-survey-readers` and `survey-*`). Delete `crates/slip_cli/tests/migrate_survey.rs` and the survey cases
of `crates/slip_cli/tests/args.rs` (1072, 1113, 1135, 1141) and `cli.rs` (1330); take the binary out of
`bench/ci-shards.toml` (34, 144, 359). Rule 1 and 2 work, by test of `tests/migrate_survey.rs`: the tests at
1038, 1056, 1075, 1096, 1612-1771 (the round-0 reuse key) and 2063, 2109 (hash once; another worker binary is
refused) test code that STAYS (`survey_key.rs`, `round0_shards`): move them to a new file
`crates/slip_cli/tests/round0_key.rs`, driven by `slip migrate run` with the kit's flags, observing the number
of `map.0.*` run records (`map_runs`, 1011) in place of the report's counts. The tests at 431, 492, 559 (an
unlisted file declaring under the root; a listed read-only file) test the fold's input checks: name the test of
`crates/slip_reduce/tests/fold.rs` that holds each, or move it likewise. The tests at 612, 717, 789 need
`--rebuilt`: delete them here if that flag is already gone on main, else move them with the others and say so.
The tests at 65, 127, 1848, 2149 assert the report: they go. Do NOT touch `crates/slip_reduce/src/survey.rs`,
`crates/slip_reduce/tests/survey.rs`, `crates/slip_refactor/tests/relocate_survey.rs`, any fact writer,
`fold.rs`, or the flags of `migrate run`. Texts: `spec/migrate.md` (section 10 and 4 more hits), `spec/model.md`
3, `spec/harness.md` 4, `spec/exec.md` 1, `docs/design/09-namespace-migration.md` 3,
`docs/requests/kiln-workarounds.md` 1, two design notes; leave `docs/wp/` and `spec/landed/` (records of past
units) and give their count. No line of a living run changes: the slice must be byte-equal. If the moved key
tests do not fit the two hours, land the rest with those tests kept in a file that compiles, and name them.

UNIT G2: THIS UNIT. (Only after G1, and only with the owner's word that round-0 shards may lose nine fact
kinds.) Remove the survey report and the facts nobody else reads. Delete `crates/slip_reduce/src/survey.rs`
and `pub mod survey` (`crates/slip_reduce/src/lib.rs:33`), `crates/slip_reduce/tests/survey.rs`, and stop
writing fact kinds 16, 17, 20, 22, 23, 25, 26, 27, 28 (`crates/slip_model/src/migrate_survey.rs:15-40`): in
`crates/slip_refactor/src/relocate/mod.rs` cut them out of `collect_survey_rows` (511, called at 347), delete
`relocate/survey_adl.rs` and `survey_pp.rs`, and in `survey_names.rs` and `survey_directives.rs` delete only
what writes those kinds. KEEP kinds 7, 18, 19, 21, 24, 29 with their writers and readers. Delete the row types
of the removed kinds from the model file when nothing else names them. In
`crates/slip_refactor/tests/relocate_survey.rs` delete the tests of removed kinds; a test of a kept kind that
read it through `build_report` is rewritten to read the fact rows; `relocate_survey/owned_refs.rs` stays. Do
NOT touch `fold.rs`, `relocate/holds.rs`, the store key. Check: the slice's patch is byte-equal; the summary's
count of survey fact bytes WILL fall, so list every summary field that differs. Say whether a store written by
main is still reused. If two hours do not suffice, land one writer file at a time, `survey_adl.rs` first.

UNIT G3: THIS UNIT. MEASURE ONLY, nothing lands. On a scratch branch change `physical_only: false` to `true`
in `FoldOptions::new` (`crates/slip_reduce/src/fold.rs:319`). Run these test binaries and report, per binary,
tests run, tests failed and the first ten failing names: `slip_reduce` `fold`, `fold_runs`; `slip_refactor`
`relocate_fold`, `relocate_requalify`, `relocate_blocks`, `relocate_survey`, `wp222_hidden_friend_templates`,
`wp222_ownership_oracle`, `relocate_refusals`; `slip_cli` `relocate_wraps_plain`, `relocate_wraps_raw`,
`relocate_wraps_disk`, `relocate_wraps_w1`, `relocate_render_verify`. For twenty failures spread over the
binaries say in one line each whether the test asserts a prediction (a stay for reason S4, a refusal kind, a
round count) or a property of shared code that now reads differently.

UNIT G4: THIS UNIT. MEASURE ONLY, nothing lands. Take 40 cases of
`crates/slip_refactor/tests/relocate_render.rs` and its case directories that link or run a program (they call
`link`, `link_run`, `rq_same_exit` or `case_exits`), spread over at least 15 name families. For each, write
its files without the `$( | )` marks (the first spelling), a compilation database from its observers, and run
one `slip migrate run` with the kit's flags from `legacy` to `acme` with the case's policy lines as steps
where they translate (`stay`), using the one-pass test driver of the tests-by-digest pilot if it is on main.
Report per case: published, `conflicts` or failed; whether the published tree compiles and its programs exit
as before; wall and CPU seconds; the totals; and what a block refusal becomes on the one pass.

UNIT G5: THIS UNIT. (After G3.) Make the in-process tests of shared code fold as the living path does. In the
test helpers that build `FoldOptions` (`crates/slip_refactor/tests/common/migrate_driver.rs`, the helper at
`relocate_requalify.rs` 1091-1129, `relocate_fold.rs`, `relocate_blocks.rs`, `wp222_*.rs`,
`crates/slip_reduce/tests/fold.rs`, `fold_runs.rs`) set `physical_only = true` wherever G3 showed the test
passes unchanged. For the tests G3 showed failing: where the assertion is a prediction, leave the test on the
old setting and LIST it (it is deleted with the code in G7); where it is a property of shared code, correct
the expectation and say what changed and why it is right. No source file changes. Do not touch
`relocate_render.rs`, its case directories or `relocate_refusals.rs`.

UNIT G6: THIS UNIT. (After G4 and the owner's word on the selection; one batch of at most 60 programs per
pass.) Move the named programs from `relocate_render.rs`, its case directories and `relocate_refusals.rs` to
one-pass tests under `crates/slip_cli/tests/`, each asserting only that the run publishes a tree that
compiles and behaves as before, or ends with `conflicts` and no patch. Keep the old tests in place (their code
is still there until G7). Hand back the list old name -> new test, and the seconds the new tests add.

UNIT G7: THIS UNIT. (After G1, the old-loop unit, G5 and G6.) Remove the predicting fold. In
`crates/slip_reduce/src/fold.rs` delete the field `physical_only` and keep only the branch taken when it is
true at 1687, 1776, 1882-1899, 2050, 2076, 2138, 2333, 2370, 2455-2470, 2545-2547, 3213-3231, 3774-3778;
delete `S4Adl` and its impl (4652-4782), `S4AdlWitness`, `route_repair`, `route_kind_rank`, `check_holds`
(4853-4867), `FoldRule::step_stay` and its two empty impls (`directives.rs:420`, `aliases.rs:105`), and
`FoldError::AdlHold` with `MR:4281`; delete `MR:757`. KEEP `row_is_alive`, `route_is_alive`,
`choose_row_repair`, `collect_reach`, `check_hold_units`, `unknown_hold_units` (used by `fold/physical.rs`).
`StayReason::S4Adl` is a wire value: leave it and NAME it. In `crates/slip_refactor/src/relocate/harness.rs`
delete the functions with no caller left (`plan_unit_for_harness`, `plan_unit_with_judge_sites`,
`collect_refusal_pins`, `collect_refusal_pins_except`, `pins_by_class`, `pins_by_class_except`,
`visibility_arms`, `visibility_class`). Delete the tests of the
deleted code: `crates/slip_cli/tests/relocate_render_verify.rs`, `crates/slip_refactor/tests/relocate_render.rs`
with its 16 case directories, `pb224_review/`, `relocate_render.p1`, `relocate_refusals.rs`,
`verify_cli_part2.rs`, the tests G5 listed, the entry in `NOT_IN_GATE` (`xtask/src/ci.rs:88`) and the weights
in `bench/ci-shards.toml` (35, 81-98, 152, 300). Every program G6 moved is named in the hand-back with its new
home; a program with no home is NOT deleted: stop and name it. Texts: `spec/migrate.md` (11 hits of the
names), the design notes of section 5. Check: the slice byte-equal. If the fold change and the test deletion
do not fit one pass, the fold change with `slip_reduce`'s tests is the stand-alone part.
