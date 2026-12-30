# One unparsed unit ends the whole run: code read for the brief

Read at Slip `66bf1bec963d` through git only. Nothing was built or run. READ = seen in the code; INFERRED = concluded from it; NOT CHECKED = open.
Short names: `MR` = `crates/slip_cli/src/migrate_run.rs`, `mr/` = `crates/slip_cli/src/migrate_run/`, `T/` = `crates/slip_cli/tests/migrate_run/`, `PG` = `crates/slip_reduce/src/fold/plan_gaps.rs`, `FOLD` = `crates/slip_reduce/src/fold.rs`, `CF` = `mr/sweep/control/conflicts.rs`.

**In one line:** the mechanism exists (WP-992, WP-1007: "plan gap"), and its predicate leaves out exactly the unit with front-end errors. The unit of work is to widen the predicate and name the new kind.

## 1. Where the unit ends the run

1. READ. The survey worker walks a unit only if `unit.errors() == 0` (`crates/slip_cli/src/worker.rs` 1026-1074). Otherwise `finish_survey` (1121-1133) returns the plain shard: status `Diagnosed`, `errors > 0`, `message` = the first error as `file:line:col: text`, no `facts`.
2. READ. `inputs` are in that shard only if the parse reached the end of the unit. If the front end cut it short, `parsed` is `None` and there are none (`crates/slip_kiln/src/parse.rs` `finish_parse`, `unpack_report`). INFERRED: a missing include or the error limit is such a cut.
3. READ. The survey pool prints the unit and goes on (`crates/slip_cli/src/migrate_survey.rs` 236-300). The survey itself does not end the run.
4. READ. The fold ends it. `fold` pass 1 (`FOLD` ~1077-1190) first asks `PlanGap::of_observer` (~1123), then puts each shard with `status != Ok || errors > 0` in `errored_observers` (1129), and returns `FoldError::ObserverErrors` (1176).
5. READ. `MR` ~870-950 turns every fold error but one into stop reason `fold_error`, refuses every track and breaks. The kind is `observer_errors` (`fold_kind`, `MR` 4359). Exit status 1. No list is written.
6. READ. With a `rename` line the run ends even earlier, with exit 3: `declared.check(&renames, (selected.len(), unread), ..)` counts the unit neither as read nor as `unread` (`MR` 555; `mr/renames.rs` ~143-175, "no declaration of N reader(s) is recorded").
7. READ. `verify_basis_with_surveys` (`FOLD` 5516-5705) has the same test a second time. It also asks `of_observer` first (just before 5618).

Other shards that end a run in the same way (READ): `Rejected` (the front end refuses the command line) and `Failed` without the refusal mark (crash, time-out, killed for memory).

## 2. The mechanism that exists

- READ. `lists_plan_gaps = judged_control && !back_out && passes <= 1` (`MR` 528) covers our one mode. It sets `fold_opts.list_plan_gaps` (837).
- READ. `refusal(shard)` (`PG` 47-52) demands `Status::Failed` and the mark of `slip_model::refused_unit`. Its comment says: "a source that does not parse, [is] no refusal of it". This is the hole.
- READ. A gap of kind `Observer` then does all that is wanted:
  - the fold leaves the unit out and returns the gap (`FOLD` 1123, 1190);
  - run.log gets `plan gap: <words>`, and the unit goes into `refused_surveys` (`MR` 958-968);
  - its own edits are not used (`MR` 1090-1096; `mr/sweep/image.rs` 51-66);
  - `complete_map` lets it through (`mr/sweep.rs` 1946-1954);
  - the list has a row of class `plan` (`CF` 1459-1475);
  - `may_write` is false (`MR` 2461, 2955), stop reason `conflicts`, exit 1, `summary.json` `plan_gaps` (2783), and the stdout line "plan gaps N: nothing can be published: N unit(s) could not be planned" (2810-2816).
- READ. **A unit that fails in the PLAN map only** does not end the run. Its track gets `map_failed`, the basis check falls back to its survey shard, and it is a refused reader with a row `map_failed` (`MR` 1060-1175; `mr/sweep/control/compare.rs` 616-621).
- READ. **A unit whose IMAGE does not parse in the VERIFY map** is already an item: its diagnostics become rows (`compare.rs` 586-603) of class `spelling`, `collision/declaration` or `collision/binding`, with `blocks: not_parsed`.
- READ. Item classes today: `spelling`, `collision/declaration`, `collision/binding`, `proof`, `change/name_text`, `unattributed` (kinds `definition_recheck`, `no_answer`, `not_publishable`), `plan`. Label of `plan`: gap.

## 3. Is judging the others sound?

What the absence of U (the bad unit) can do to the others, all INFERRED:
- An entity that only U defines or declares may have no members fact. It becomes a `Stayer` or `Mover` gap, thus a further item that is only a consequence.
- Uses that only U has are not edited. U's image may be broken. No other reader sees that.
- A declaration in U that would collide, hide or win a lookup is not known. A hold that only U's facts give is not made, so an entity can move that would stay.
- A header that only U reads is not planned. An owned file that only U reads looks unread; `closure_gap` is printed, and does not end the run if `unread != 0` (`MR` 600-637, READ).
- With an overlapping header, the edits are those the good readers claim. U is not asked.

Why this is acceptable: the verdict on each other reader is a true comparison of its own source and image. Only the claim "the whole move is right" lacks U, and that claim is not made, because `may_write` is false while the gap stands. The next run surveys U and folds again. A few items may appear or vanish then. WP-992 already accepts this for refused units.

Later steps:
- READ. The plan map and the verify map take their units from the plan (`selected`), not from the fold. U is therefore parsed again in both, and fails again. This costs time and does no harm.
- READ. In verify, U has a failed pre-image and a failed post-image: state `NeverParsed` (`crates/slip_verify/src/run.rs` 610-625). `migration_definite_rejections` takes only `NotParsed` and `Mismatch` (`run/migration.rs` 602-623), so U is not in `rejected`, and **its diagnostics do not become rows**. It is in `missing` (991-1013), so it counts as refused and is the item's reader. Its one row is `map_failed`, which `add_plan_gaps` drops. INFERRED: exactly one item, as for WP-1007.
- READ. If ALL units are bad there is no image; `judged.unjudged()` lists the gaps (`mr/sweep/control.rs` 257-285). NOT CHECKED: that a fold of zero facts succeeds for this kind; `wp1007_a_lookup_that_is_not_whole_…` covers it for a refused unit alone.
- READ. No use of `round0_status` misbehaves in our mode: `MR` 1747 only gates the older judge rounds, 2662 only counts for `plan_state`; `mr/placement.rs` 798-862 records `round0_failed` and turns the placement assumptions off. INFERRED: **this last one is a real effect on the others**: with `--placement-assumptions` one bad unit can add refusals elsewhere. NOT CHECKED whether a WP-1007 unit does the same; it should, since its status is not `Ok` either.
- READ. `survey_key::valid` (`crates/slip_cli/src/survey_key.rs` 319) answers `NotOk` for such a shard, and one stale shard makes the survey map run again for all selected units. So each restart on the same store surveys everything again. This is so today for WP-1007 too. At thousands of units it is worth its own unit; it is not part of this one.

## 4. The smallest change

| # | Where | Edit |
|---|---|---|
| 1 | `PG` 20-28 | New kind `PlanGapKind::Unparsed`. A new kind is safer than a word in the text, since `first_word` of a diagnostic would give `extract_refused`. |
| 2 | `PG` 47-73 | One public predicate `left_out(shard)`: a marked refusal, or `Status::Diagnosed`. `of_observer` uses it. Words: `this unit did not parse: <first diagnostic>`. |
| 3 | `PG` 76-81 | `word()` gives `unit_not_parsed`. |
| 4 | `FOLD` 51 | Export it. No other edit in the fold: both callers ask `of_observer` first. |
| 5 | `MR` 555 | `unread` counts with the same predicate. This also lifts the exit 3 of the `rename` lines and the `closure_gap` end. |
| 6 | `MR` 962, 966; `CF` 1467 | Accept both reader kinds, best by a method `PlanGap::is_reader()`. |
| 7 | `CF` 54-61, 2421-2423 | A `no_step` text of its own: "no step lifts a plan gap: fix the source by hand, or take the unit out of the compile database, then run again; if the code's own compiler accepts the unit, report it with the item's words". The present text calls every gap a defect of the tool. |
| 8 | `MR` 5272 | The unit test that lists all kinds. |

- Place: `PlanGap.place` is a byte offset. The survey shard has only the text `file:line:col`. First version: leave `place` empty; the item then points at the main file and its message has the line. Do not parse the text for it.
- `summary.json`: `plan_gaps` stays the total. Add `units_not_parsed` (a count), absent when 0. The run.log note and the exit status need no change.
- `Rejected`: include it in the same kind if the text says so ("the front end refused the command"). It costs one match arm. My recommendation is yes.
- `Failed` without the mark: leave as it is. A crash or a kill for memory is not a property of the source, and a list would hide a sick machine.

**Cap (decided as proposed).** If more than half of the selected units, and at least 10, did not parse, stop before the fold with the present `fold_error` end, and print the counts and the five most frequent first diagnostics. Such a run is a wrong set-up (missing include path, wrong standard), and judging the rest costs hours. The count is known at `MR` ~560, after the survey is read. The minimum of 10 keeps small tests and small databases on the list path.

**One broken shared header** gives one item per unit, since the item's id has the reader in it (`CF` 549-567, READ). 300 units give 300 items with one text. First version: accept it, and let the cap catch the extreme. Grouping by the diagnostic is a later improvement.

## 5. Tests

Put them in a new `T/unparsed_units.rs`, modelled on `T/refused_units.rs`, with the helpers of `T/plan_gaps.rs` (`run`, `writes_nothing(n)`, `count`, `items`, `what`, `FINE`, `TAKEN`).
1. Three units: bad, `FINE`, `TAKEN`. Exactly one `plan` / `unit_not_parsed` / gap item and the `sema_redefinition` item of `TAKEN`; 3 total, 1 accepted; no patch. Assert that the bad unit has no second item.
2. The same with the bad unit fixed (and without `TAKEN`): it publishes, with no `plan_gaps`. Model: `wp1007_the_hand_edit_that_the_item_names_lifts_it`.
3. The bad unit includes an owned header that a good unit reads too. The good unit is accepted and its header is in the judged image; no file is written.
4. All units bad (one, then three): only the items, no panic.
5. A missing include, so that the shard has no inputs, beside an owned `.cc` that only the bad unit reads: `closure_gap` is said and the run goes on.
6. `rename`, `stay` and `waive` lines about what only the bad unit has: the item says the lines were not checked.
7. The cap: above it `fold_error` with the counts; just below it a list.
8. The ordinary run, `--site-ladders` and `--back-out` end as today (model: `wp1007_a_run_without_a_list_ends_as_before`).
9. In `crates/slip_reduce/tests/fold_cases/plan_gaps.rs`, beside line 176: the plan with a `Diagnosed` shard left out has the root digest of the plan without it.

Existing tests that will or may turn:
- WILL (READ): row `diagnosed` of `wp952_a_declaration_without_a_record_is_not_checkable` (`T/steps_file.rs` 734) expects exit 3.
- MAY (NOT CHECKED one by one; only those that use the judged mode turn): `T/derived_rows.rs` 991-1080, `T/wp989_literal_then_macro.rs` 86, `T/wp256_observed_unit.rs` 313, `T/wp217_placement.rs` 699 and 892, `T/pin_adoption.rs` 230.
- `crates/slip_reduce/tests/fold.rs` 2977 and 4090 run without the option and stay.

## 6. Statements in `spec/` to change

- `spec/migrate.md` 1819-1829 (§4.1 item 1): "Any observer with error diagnostics fails the fold". Add: except in a run that lists plan gaps.
- `spec/migrate.md` ~4297: "a unit with errors fails its parse, `ObserverErrors`, before any survey". The argument there still holds, since such a unit gives no rows; only the words need a touch.
- `spec/landed/migrate/WP-1007.md` §1, last paragraph ("Neither is a unit with errors of the front end. They end the run as before") and the end of §4 ("A reader without a record for another reason than a refusal does too").
- `spec/landed/migrate/WP-992.md` §4 ("So does a run for every other error of the fold").
- `spec/landed/migrate/WP-945.md` 130 (the row of class `plan`), `WP-952.md` ~64 (not checkable), `WP-827.md` 71-74 (`observer_errors`).
- INFERRED: the landed files are records, so the new text belongs in the new unit's own file, which names the sentences it replaces.

## Open

1. Decided: the cap as in section 4, and `Rejected` is included.
2. How much `placement_assumptions` turned off for one bad unit adds to the list on real code. The implementer should measure test 1 with and without the bad unit and compare the other items. If they differ, the population should leave out the readers in `refused_surveys`; that is unsafe for a published image and harmless while the gap blocks it.
3. The survey made again on every restart (section 3): a separate unit.
4. Whether the digest judge says anything more about a `NeverParsed` reader. Test 1 asserts that it does not.
5. Size: S, one pass. Production code about 60 to 100 lines, most of the work is tests and the turned tests. WP-1007 was S for a wider change.
