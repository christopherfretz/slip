# Removal map: what is retired in Slip, what it costs in the hosted check, what proves a deletion safe

Read from the tool's main branch at commit `5c389bf6f912`. Nothing was built or run: every
"dead" below is a reading of branches, with file and line, and is to be confirmed by the
compiler's unused-code warnings in the unit that removes the branch. Test times are
**estimates**: the run records seconds per test binary only, so a module's cost is
(its tests / the binary's tests) x the binary's seconds, raised where its tests are in the
list of tests over 60 seconds. `slip_cli::test::migrate_run` averages 2.6 s per test
(6,226 s / 2,399 tests). "Minutes" are minutes of the 203 (12,189 s) that the four lanes hold.

Paths are relative to the repository root. `MR` = `crates/slip_cli/src/migrate_run.rs`,
`MR/` = `crates/slip_cli/src/migrate_run/`, `T/` = `crates/slip_cli/tests/migrate_run/`.

## SUMMARY

### The living path, in the code's own words

The kit's command is `slip migrate run --closed-world --placement-assumptions --judged-control
--max-rounds 12 --outcome-digest only --steps <file> ...` (there is no `--up-front` flag: "one
pass" is `--judged-control` without `--back-out`, `MR:2405`). `--judged-control` switches
`--site-ladders` on (`crates/slip_cli/src/args.rs:1833`). That gives three facts the map rests on:

1. The round loop has two bodies. With site ladders the body is `MR:1255-1671` and ends in
   `break` or `continue`; the body after it, `MR:1672-2250`, runs only without `--site-ladders`.
   That second body is the old loop ("ordinary mode").
2. Inside the first body, `MR/sweep.rs:1425` returns into the judged control
   (`control::run`); the rest of that function, `MR/sweep.rs:1429-1741`, is the ladder loop.
3. In the judged control a rejected image makes units stay only with `--back-out`
   (`MR/sweep/control/stay.rs:128`); without it the run ends with the conflict list.

So `migrate run` holds four modes, and the kit uses one. **The three other modes are retired
modes** (decisions 2 and 5), and removing them as modes is the largest cut.

### Table

| Mechanism | Verdict | Code lines (source, without tests) | Tests | Est. minutes | Unit order |
|---|---|---|---|---|---|
| A. Old loop: `migrate run` without `--site-ladders` (pins, publication gate rounds, rollback, residue budget) | DEAD | about 2,200 in `slip_cli`; a second layer in `slip_reduce` / `slip_refactor` not sized | about 370 in `migrate_run` | 10 to 16 | 4, 5, 6 |
| B. Ladder loop: `--site-ladders` without `--judged-control`, and `--passes` over 1 | DEAD | about 3,500 | about 440 in `migrate_run`; `wp463_retirement`, `wp530_driver` binaries | 19 + 2.3 | 7, 8, 9 |
| C. Back-out: `--back-out`, automatic stays, the hold ledger's search, the reach-holds trial | DEAD | 500 to 1,100 | 657 tests switch it on | 28 to 33 run in it; 8 are about it | 1, 2, 3 |
| D. Open world (no `--closed-world`): skipped-include and unobserved-configuration refusals, unsearched places, `--strict-patterns`, `--unobserved` | DEAD (owner's decision) | branches in about 15 files, 7 crates; not sized | about 72 in `migrate_run`, 4 in `verify`, more in `slip_verify` and `slip_digest` tests | about 3 (+ unknown in other binaries) | 10, 11 |
| E. Compiled comparison (the compilers' emitted code as second judge; `--compiler` and five more flags) | DEFAULT-OFF BUT SHARED | about 8,000 | 112 about it; **about 750 living tests use it as their judge**; `emitted_module`, `wp713_missing_row` binaries | 5 + 1.6 about it; about 31 run through it | 12, 13 |
| F. Record rows as acceptance of the move (could-find, derived, differing, equal undecided; `--hold-unseen-rows`, `--records-only`) | DEFAULT-OFF BUT SHARED | about 600 | 163 | about 7 (5 of them counted in C) | 14 |
| G. Predicting planner: the fold without `physical_only`, its lookup holds and plan-time refusal classes | DEFAULT-OFF BUT SHARED (`slip migrate survey` calls it) | not sized (candidates: 2,494 + parts of 48,000) | `relocate_render_verify` 768, `relocate_refusals` 174 | 13.3 + 1 | after the owner's answer |
| H. 'Generated' files: `--rebuilt`, stay reason `S1gGenerated` | DEFAULT-OFF BUT SHARED | not sized | `rebuilt.rs` 40, `wp379_rebuilt_pair` 1 | under 1 | after the owner's answer |
| I. Strict tier | LIVING (a label only: `Tier::Strict`, the count `strict_verified`) | 0 to delete | 0 | 0 | none |

### Totals (estimates)

- **DEAD: about 67 minutes of 203** run only in a retired mode or world (A 13, B 21, C 30, D 3).
- **DEFAULT-OFF BUT SHARED: about 46 minutes** (E 33, G 14; F and H are inside other rows).
- **LIVING: about 90 minutes.**
- What a deletion saves is less than what runs in the mode, because many of those tests are
  the only reproduction of a wrong-program finding and have to be moved onto the living path,
  not deleted (see "Tests that must be kept" in each section). My estimate of the real saving
  of all DEAD units: **40 to 50 minutes**, the lanes then holding about **150 to 160 minutes**
  (about 9,300 s) instead of 203. If every test of a retired mode were simply dropped, they
  would hold about 136. I could not see how binaries are spread over the four lanes, so I give
  no figure per lane; `migrate_run` is one binary and is 51 % of the total, so whichever lane
  runs most of it gains most.
- The largest gain after that is not a deletion: it is row E's 750 living tests that ask a
  compiler to judge. Run with the digest as judge they compile nothing.

### The first three units I would run

1. **Unit 1, the reach-holds trial.** Smallest, behind an environment variable the kit
   already unsets, no flag in any spec. It proves the procedure (delete code and tests in one
   change, read the compiler's unused warnings) at low cost.
2. **Unit 4, the old loop's body and its root-level tests.** The clearest boundary in the code
   (`MR:1672-2250` is unreachable with site ladders) and tests whose subject is the retired
   planner's pins, so few need a new home.
3. **Unit 10, the open world's flag and premise.** Decided by the owner, and it is the one cut
   that changes what the living path's records say (`MR/judge.rs:756`, see D), so it is better
   measured early than late.

### QUESTIONS FOR THE OWNER

(The open world is decided and is not a question: see D.)

- **(b) The compiled comparison: delete now, or keep as the optional cross-check?**
  Recommendation: make the digest the only judge now, which removes `--outcome-digest`
  (its values `off` and `first`), `--records-only`, `--hold-unseen-rows`,
  `--publish-unconfirmed`, `--allow-not-compiled`, `--allow-not-asked`, the summary's
  `decided_by_compiler_*` counts and exit statuses 4 and 5; keep `--cross-check-compiled` with
  `--compiler` and the `emitted_module` binary (78 s) plus about 15 command tests. Deleting the
  comparison whole removes about 8,000 more lines and Step 4's cross-check paragraph of the
  kit, and leaves no second opinion on the digest.
- **(c) Flags the kit passes today that vanish or change.** `--judged-control` (the only mode
  left), `--closed-world`, `--outcome-digest only` (if (b) is taken), the `compilers` array
  (only with the cross-check), `--policy` as a second name of `--steps`
  (`args.rs:1990`), the line `unset SLIP_TRIAL_REACH_HOLDS`. `--max-rounds 12` was the old
  loop's cap and still bounds the loop (`MR:734`); recommendation: keep it until unit 6, then
  decide whether one pass needs it. `--judge-rounds`, `--look-past`,
  `--placement-assumptions`, `--unlisted-readonly` stay.
- **(d1) Is `slip migrate survey` a living command?** It is the only other caller of the
  predicting planner (`crates/slip_cli/src/migrate_survey.rs:113-121` builds `FoldOptions` with
  `physical_only` false). If it is retired, row G becomes DEAD and `relocate_render_verify`
  (13 minutes) goes with it or is rebuilt on the judged pass. Recommendation: retire it; the
  kit's census is `slip parse`.
- **(d2) `--rebuilt`, the third class of file.** Decision 2 says there is no notion of
  generated files, but `--rebuilt` is an argument of `verify`, `rename` and the transform
  commands too (`args.rs:24-70`), and `slip verify` has rules for it (WP-118). Removing it
  changes `slip verify`. Recommendation: remove, as its own unit after G.
- **(d3) `migrate run` is still "hidden, harness only"** (`MR:1-17`: not in `--help`, refuses
  without `SLIP_HARNESS=1`). It is the kit's command. Recommendation: after units 4 to 9 make
  it the product command (help text, no environment gate).
- **(d4) The corpus runner** (`cargo xtask corpus migrate`, `corpus target run`) forwards the
  retired flags (`xtask/src/corpus/migrate.rs:1282-1322`), and `bench/targets.toml` uses
  `--residue-budget`. After the cut it can run only the kit's command, and earlier lines of
  the history files are no longer comparable. Recommendation: accept that, start a new history.
- **(d5) Tests of a retired mode that hold a wrong-program reproduction: move or drop?** The
  standing rule says move. That is why the saving is 40 to 50 minutes and not 67. If the owner
  allows dropping a reproduction where the same program is already judged by a one-pass test,
  the saving rises; that needs a per-module reading I did not do.

### WHAT I COULD NOT ESTABLISH

- No build ran. "Dead" is by reading branches. Functions I list as "not called by the judged
  control" were found by searching for calls, which misses calls through traits and closures.
- The split of `migrate_run`'s 2,399 tests over the four modes is by searching each module for
  the flags and for the helper that switches back-out on. The count 657 for back-out is exact
  (the helper is called once per test); 370 / 440 / 750 / 180 are within about 15 %.
- Which of the about 810 tests of modes A and B hold the **only** reproduction of a finding.
  I read module headers, not tests. Each unit has to answer it for its modules first.
- How much of `slip_refactor::relocate` (48,000 lines) and of `slip_reduce::fold` is reachable
  only without `physical_only`. I found the branches (`crates/slip_reduce/src/fold.rs:2455`,
  `:2545`, `:2138`) but did not follow them into `relocate/holds.rs` and `requalify/`.
- What the records say on the living path once the open-world pattern rules go: today the
  judged pass asks for them on purpose (`MR/judge.rs:756` passes `strict_patterns: true`, which
  turns the closed-world premise off in `crates/slip_cli/src/verify_cmd.rs:295-296`).
- Whether workers still make symbol lists for the compilers when the digest judges
  (`crates/slip_cli/src/worker.rs:864`, `:1611`). If they do, that is living cost with no use.
- `slip rename`, `slip verify`, `slip plan`: I checked that they use none of `MR/sweep`,
  `emitted/`, `passes`, `rollback` (their only uses of `migrate_run::` are `pending`,
  `placement`, `steps`, `command_files`, `observations`, `judge_sites::encode`, `pre_lane`,
  listed with lines in A). I did not trace `slip transform` beyond that search.
- The lanes: which binary runs in which lane, and so what each lane holds afterwards.
- `crates/slip_cli/tests/m4_multipass.rs`, `wp495_status.rs`, `wp477_worker_loss.rs`: not
  classified (each under 30 s).

---

## A. The old loop ("ordinary mode")

**What it is.** `migrate run` without `--site-ladders`: plan with the predicting planner, map,
verify, turn refusals into pins, plan again, up to `--max-rounds`, `--max-pins`,
`--residue-budget`; a publication gate sends an image back for another round; a rollback ends
at the verified source. Retired by decision 2 (the old loop is dead) and decision 1 (it
decides by advance proof).

**Code it owns.**
- `MR:1672-2250`, about 580 lines: the round's reduce, the gate, pins, the stop reasons
  `pin_none`, `stuck`, `max_pins`.
- `MR/rollback.rs` (578), used only at `MR:664` and `MR:1855`. `MR/judge_pairs.rs` (337).
- In `MR`: `RunPins` (`:3207`), `PinBudget` (`:3409`), `pins_explain_text` (`:3778`),
  `pin_sources`, `adopted_lines`, `stay_explain_text` (`:3463`), about 700 lines.
- Flags only for it: `--max-pins`, `--residue-budget`, `--assert-flatten-i4` (to check),
  and `--site-ladders` / `--judged-control` themselves once one mode is left.
- Not its own (shared, stay): `MR/publication.rs` (64 uses in `MR/sweep`), `MR/pending.rs`
  (used by `verify_job.rs:295`, `worker.rs:1128`, `ownership_fold.rs:547`), `MR/placement.rs`
  (`worker.rs:44`, `census.rs:40`), `MR/judge_sites.rs` (`worker.rs:1717`, 12 uses in sweep).
- Second layer, not sized: the fold's lookup predictions run only without `physical_only`
  ("The ladder pass makes no lookup predictions here", `crates/slip_reduce/src/fold.rs:2455`;
  `check_holds`, `:2545`), and `physical_only` is `a.site_ladders` (`MR:756`). See G.

**Dead on the living path?** DEAD. `--judged-control` sets `site_ladders` (`args.rs:1833`);
`sweep` is then `Some` (`MR:1017-1018`) and the body `MR:1255` ends at `MR:1671` with `break`.
`slip rename`, `verify`, `plan` do not enter `migrate_run::main` (`commands.rs:96` is its only
caller).

**Tests it owns** (about 370, 10 to 16 minutes; the low end if they are cheaper than average,
which is likely because this mode asks no compiler).
- About 50 tests at the root of `crates/slip_cli/tests/migrate_run.rs` that use `run_migrate`
  (`:997`), `run_r_loop` (`:1895`) or `wp343_run` (`:2665`): `loop_pin_*`, `migrate_run_*`,
  `wp329_*`, `wp336_*`, `wp343_*`, `wp4721_*`, `design_11_*`, `m4_*`, `p13_*`.
- Modules with no mode flag and those helpers: `wp351_relative_directive` (27),
  `wp361_dir_residue` (34), `wp474_gate` (29), `closure_gap` (21), `wp477_ownership` (15),
  `wp217_placement` (14), `wp526` (14), `wp263_unpaired_directive` (12), `wp499_readers` (10),
  `wp190_old_directive` (9), `split_moving_declarators` (9), `wp396_only` (8),
  `requal_chains` (8), `wp387_head_sites`, `wp256_observed_unit`, `s2_linkage_identity` (7
  each), `pin_adoption`, `pair_presence`, `wp378_namespace_pin` (6 each), and about 25 modules
  of 1 to 5 tests (`wp250_publication`, `wp264`, `wp269_*`, `wp276`, `wp366`, `wp379`, `wp382`,
  `wp388`, `wp390`, `wp391`, `wp397_*`, `wp406`, `wp438_diagnostics`, `wp469`, `wp492_*`,
  `wp511_overloads`, `wp512_created`, `wp547`, `wp630_block_scope`, `residue_budget`).
- **Must be kept or moved:** the directive tests (`wp343_*`, `wp351`, `wp361`, `wp190`,
  `wp263`: how a using-directive is paired, guarded or respelled) are about edits the judged
  pass also writes; `wp477_ownership`, `s2_linkage_identity`, `split_moving_declarators` and
  `p13_*` each name a wrong image. `wp217_placement` tests `--placement-assumptions`, which the
  kit passes. These move to `--judged-control`; the pin and round-count tests go.

**Deletion units.**
- **Unit 4** (after 1 to 3): delete `MR:1672-2250`, `rollback.rs`, `judge_pairs.rs`, the pin
  reporting, `--max-pins`, `--residue-budget`, and the root-level tests and modules whose
  subject is pins, rounds or the gate (about 120 tests). About 4 minutes, about 2,200 lines
  and 6,000 test lines. Risk: a summary field the kit's `counts.py` reads comes from this body.
- **Unit 5**: move the directive modules (about 90 tests) to the judged pass, deleting those
  that only count pins. No lines of source. Saves little; removes the last users of the mode.
- **Unit 6**: move or delete the remaining about 160 tests; then `--site-ladders` and
  `--judged-control` are removed as flags, `MR:423`, `:493`, `:737`, `:756`, `:1017` lose their
  conditions. About 6 minutes. Risk: the kit, `xtask` and specs name both flags (list at the end).

## B. The ladder loop and the banked passes

**What it is.** `--site-ladders` without `--judged-control`: one map, then per-site spelling
ladders tried pass by pass, with withdrawals of writes after the last choice; `--passes n`
banks an accepted partial image and plans again on top of it. Retired by decision 2 ("the old
ladder loop is dead; the judged engine is what ships") and decision 5 (no back-out passes).

**Code it owns.**
- `MR/sweep.rs:1429-1741` (313 lines), the loop after `if basis.args.judged_control { return
  control::run(..) }` (`:1425`).
- Methods of `Projection` in `MR/sweep.rs` with no call from `MR/sweep/control*`:
  `record_pin`, `record_adoption`, `settle_reset`, `body_repair`, `discard_unobserved`,
  `tag_diagnostics`, `hold_ties`, `repair_recheck`, `undo_pinned`, `release_selected`,
  `attribute`, `repair_units`, and `Progress` (`:499`). To confirm by the compiler.
- `MR/sweep/transition.rs` (242; no use in `control`), most of `MR/sweep/withdraw.rs` (795;
  the control keeps one field of its type, `MR/sweep/control.rs:45`).
- `MR/passes.rs` (1,365) and `MR/passes/creations.rs` (375); the branches `MR:731-732`,
  `MR:1294`, `MR:1358-1530`, `MR:2738-2744`, `MR:2799`; `with_pass_default` (`args.rs:1731`).
- The unit tests inside `MR/sweep.rs:2130-3300` named `wp463_*` to `wp496_*` (about 1,170 lines).
- Flags: `--passes`. Summary fields: `site_ladders`, `passes`, `judge_passes`.

**Dead on the living path?** DEAD for the loop (`MR/sweep.rs:1425`) and for the passes
(`--passes` defaults to 1, `args.rs:1924`; the kit does not give it). The per-site ladders
themselves (`slip_reduce::ladder`, `Projection::step`, `write_of`, `openings`, `finish`,
`report`) are LIVING: the judged control calls them.

**Tests it owns** (about 440, about 19 minutes; plus `wp463_retirement` 30 s and
`wp530_driver` 108 s, whose runs are `--site-ladders --judge-rounds 3 --passes 2`,
`crates/slip_cli/tests/wp530_driver.rs:127`).
- `wp463_ladders` (61 with its nested `wp489_stepback`, `wp466_wraps`), `wp569_held_in_a_lambda`
  (31), `wp476_passes` (21), `wp509` (21), `wp468_body` (20), `wp218_split_lookup` (20),
  `wp513` (19), `wp571_judge` (18), `wp532`, `wp567_member_qualifier`, `wp610_keys` (17 each),
  `wp495_census`, `using_enum` (15 each), `wp474_rollback`, `wp511_alias` (11 each),
  `wp463_withdraw`, `wp438_judge`, `wp501_friends`, `wp530_forwarders` (10 each), `wp631_friend`
  (8), `wp465_reselected`, `wp471_convergence`, `wp569_limits`, `unwritten_roots` (7 each), and
  about 12 modules of 2 to 6 tests.
- **Must be kept or moved:** modules whose subject is a spelling at a site, not the loop:
  `wp567_member_qualifier`, `wp569_held_in_a_lambda`, `wp513`, `wp532`, `wp218_split_lookup`,
  `using_enum`, `wp501_friends`, `wp631_friend` (two of these already have an `_engine` twin:
  `wp631_friend_engine`, `wp526_engine`). `wp571_judge` has two tests over 60 s that say a
  standard header "holds back the image": read before deleting.

**Deletion units.**
- **Unit 7**: `--passes`, `passes.rs`, `passes/`, its branches in `MR`, `wp476_passes`,
  `wp530_forwarders`' pass tests, `wp530_driver`. About 3.5 minutes, about 2,000 lines. Risk:
  `passes::Base` is the file source of every fold (`MR:738-739`); it has to be reduced, not
  removed.
- **Unit 8**: move the spelling modules above (about 170 tests) onto `--judged-control`; delete
  the tests that count ladder passes. Saves about 4 minutes.
- **Unit 9**: delete `MR/sweep.rs:1429-1741`, the unused methods, `transition.rs`, the
  withdrawal phase, the remaining about 270 tests, `wp463_retirement`. About 11 minutes, about
  1,500 lines. Risk: a method I list as unused is called through `control`.

## C. Back-out: automatic stays and the search over holds

**What it is.** After the judged search ends on a rejected image, `--back-out` pins what the
rejected readers read as staying and plans again; the ledger of holds decides what the next
plan keeps back; a trial (`SLIP_TRIAL_REACH_HOLDS`) adds stays found by reach. Retired by
decision 5.

**Code it owns.**
- `MR/sweep/control/stay.rs:119-366`: `back_out` and `stay` (about 250 lines).
- `MR/reach.rs` (52), its uses at `MR:875-900`, `stay.rs:308`, `stay.rs:344`.
- The part of `MR/sweep/holds.rs` (560) that feeds the next plan. Its reading of rows
  (`read_holds`, `stay.rs:370`) is still called without back-out (`MR/sweep/control.rs:342`):
  that part is separable only after reading who uses `trace.run` in the conflict list.
- `MR/steps.rs:43` (a `waive` with back-out), `args.rs:1834-1842`, `args.rs:1982`.
- Flag: `--back-out`. Environment: `SLIP_TRIAL_REACH_HOLDS`. Summary: `judged_control.stays`,
  census classes `hold:<word>`.

**Dead on the living path?** DEAD. `stay.rs:128` returns `None` without the flag; the flag is
"for comparisons, so no usage text names it" (`args.rs:603-606`); `reach::enabled()` is read
only inside `stay` and at `MR:875`, and the kit unsets the variable.

**Tests it owns.** 657 tests switch it on (the helper `T/back_out.rs`, called once per test),
28 minutes at the average and about 33 with the slow ones: most of `migrate_run`'s 66 tests
over 60 seconds are among them.
- About 160 are about the mechanism (what stays, how many plans): `reach_holds` (38),
  `alias_holds` (25), `refuted_name_holds` (25), `wp636_rejected_readers` (17), `wp636_stays`
  (14), `wp636_local_comparisons` (12), `wp820_holds` (10), `wp636_library` (7),
  `refused_openings_reach` (5), `wp636_found_apart`, `wp636_mixed` (3 each), `wp636_programs`
  (2). About 8 minutes; five `alias_holds` tests and three `refused_openings_reach` tests are
  over 60 s.
- About 500 switch it on to reach an end state and are about something else: `derived_rows`
  (31), `could_find_rows` (33), `kept_callee` (25), `differing_rows`, `unplanned_reader` (19
  each), `wp603_proposals` (17), `wp584_control`, `skipped_includes` (16 each),
  `equal_undecided` (15), `no_moved_name`, `reexported_destination_name`, `failed_lookup`,
  `emitted_images` (13 each), and 60 more modules.
- **Must be kept or moved:** in the second group every test named `..._is_refused`,
  `..._rejects`, `..._is_never_published`, `known_wrong_...`, `known_loss_...` is a
  wrong-program reproduction. On the one pass the same program has to end with `conflicts` and
  no patch; that assertion is the new home. In the first group, `alias_holds` and
  `refuted_name_holds` name programs where a specialization or a refuted name must not move
  alone: keep one one-pass test each that the list names the conflict.

**Deletion units.**
- **Unit 1**: the reach-holds trial: `reach.rs`, its three branches, `reach_holds`,
  `refused_openings_reach` (43 tests). About 2.5 minutes, about 150 lines and 1,600 test lines.
  Risk: `reach_holds` has its own command builder (`T/reach_holds.rs:177`); none else.
- **Unit 2a to 2d** (four units, each about 125 tests): in the second group remove the
  switch and assert the one-pass end. No source removed. A one-pass run makes one plan where a
  back-out run makes several, so I expect about 10 minutes saved in all; not measured.
- **Unit 3** (after 1 and 2): delete `--back-out`, `back_out`, `stay`, the planning part of
  the hold ledger, `T/back_out.rs`, and the remaining about 115 tests of the first group.
  About 6 minutes, 500 to 1,000 lines. Risk: the conflict list reads the ledger.

## D. The open world

**What it is.** A plan made without `--closed-world` says that builds exist which the
database does not show; Slip then refuses or holds for what such a build could do: an include
that a reader skipped, a configuration nobody observed, a place no reader searched, and the
strict pattern comparison. Decided by the owner: nothing that exists only for the open world
is kept; it is a hard limit of the tool. On this branch the open world is still the
**default** and `--closed-world` the option; there is no `--open-world` flag.

**What goes** (flags are removed, not refused and not kept as no-ops):
- `--closed-world` of `plan`, `migrate run`, `verify`, the worker's `--closed-world` and
  `--closed-world-declared`; `--strict-patterns` of `verify`; `--unobserved`.
- The plan's section `closed_world` (`crates/slip_model/src/formats/plan.rs:216`, `:265-275`,
  `:299`, `:360`, `:420-430`): a change of the plan format, so stores made before are refused.
- The premise and its loss in verify: `crates/slip_cli/src/verify_cmd.rs:295-306`, `:437`,
  `:465`; `crates/slip_verify/src/run.rs:1952-1976`, `:2434`, `:3890`, `:3993`, `:4116`,
  `:4207-4209`; `crates/slip_verify/src/run/migration.rs:531`, `:568`, `:884-927` (reason
  `OpenWorldEvidenceMissing`).
- The skipped-include policy's refusing side: `crates/slip_cli/src/skipped_includes.rs:24-80`,
  `crates/slip_digest/src/owned.rs:1916` (`refused: !policy.closed_world`), `:2128`;
  `crates/slip_verify/src/run/skipped_includes.rs` (245 lines, to read).
- The else-branches of: `crates/slip_reduce/src/fold.rs:1604`,
  `crates/slip_refactor/src/relocate/moved_places.rs:227`,
  `crates/slip_digest/src/macro_walk.rs:554`, `crates/slip_verify/src/compare.rs:1511`, `:1580`,
  `MR/placement.rs:805-808` (`not_closed_world`), `MR/second.rs:413-414` (the digest judges
  only in a closed world), `:1366`, `:1385`, `MR/sweep/control/conflicts.rs:2028`, `:2174`.
- **One branch on the living path changes meaning, not only disappears:** the judged pass
  asks verify for the open-world pattern rules on purpose (`MR/judge.rs:756` and
  `MR/publication.rs:300` pass `strict_patterns: true`). With the rules gone its records
  accept more. The digest is the gate, so no result should change, but the counts
  `decided_by_records` and `decided_by_digest_over_records` will. Measure before and after.

**Tests.** `skipped_includes` (41), `unsearched_places` (25), `computed_include` (6) in
`migrate_run`, about 3 minutes; `wp420_closed_world` (4) in `verify`; `slip_verify/tests` name
the premise 92 times and `slip_digest/tests` 26 times: not counted. **Must be kept:** every
test that says a closed-world run publishes or refuses (`closed_world_limits`, 7 tests; three
`skipped_includes` tests over 60 s say what a skipped include does in a release build): they
stay, without the flag.

**Deletion units.**
- **Unit 10**: the flags, the plan section, the premise in `verify_cmd` and `slip_verify`
  (`closed_world_complete` becomes always true), `--strict-patterns`. Risk: the change at
  `MR/judge.rs:756` above. About 1 minute; lines not sized.
- **Unit 11**: the skipped-include refusals, unsearched places, `--unobserved`, the
  else-branches in `fold`, `moved_places`, `macro_walk`, `compare`, with their tests. About 2
  minutes. Risk: a test fixture that relied on the open default now passes for another reason.
- Spec texts that must state the limit: `spec/migrate.md`, `spec/verify.md`, `spec/exec.md`,
  `spec/edits.md`, `spec/harness.md`, and a line in the kit's known limits.

## E. The compiled comparison

**What it is.** The "second judge": both sides of each reader are compiled by the build's
compiler (through a wrapper, `onboarding/gxx-wrapper.sh`) and the emitted code, texts and
symbols are compared. Decision 6: it stays only until the digest is in, then is an optional
cross-check; decision 7 forbids deepening it.

**Code it owns.** `crates/slip_cli/src/emitted/` (4,805 lines of source, 3,607 of unit tests),
`crates/slip_cli/src/symbols.rs` (166), `MR/outside.rs` (423), `crates/slip_digest/src/symbols*`
(679), `crates/slip_kiln/src/unit_symbols.rs` (183), `crates/slip_model/src/migrate/symbols.rs`
(171), the comparison half of `MR/second.rs` (2,754) with `second/rows.rs`, `decides.rs`,
`over.rs`; `scripts/census-objects.py` (427). Flags: `--compiler`, `--allow-not-compiled`,
`--allow-not-asked`, `--publish-unconfirmed`, `--cross-check-compiled`, `--records-only`,
`--outcome-digest off|first`, the worker's `--symbols-from`, `--symbols-to`,
`--symbols-compilers`. Summary: `decided_by_compiler_equal_rows`,
`decided_by_compiler_differing_rows`, `unconfirmed`, kinds `compiled`, `compiled/...`,
`cross_check_...`; exit statuses 4 and 5.

**Dead on the living path?** DEFAULT-OFF BUT SHARED. With `--outcome-digest only` in a closed
world no compiler is asked (`MR/second/digests.rs:226-232`; the judge is built idle,
`MR/second.rs:770-773`). But the judge object is still built for every ladder run
(`MR:423-425`), and **the digest's own judging lives in the same module** (`MR/second.rs:413`,
`:952-1080`, `second/digests.rs`). The separable part is everything behind
`Use::asks_compiler`; the module needs a split before a deletion.

**Tests.** About it: `emitted_texts` (33), `emitted_images` (28), `emitted_outside` (10),
`emitted_unlisted` (8), `emitted_rows` (7), `emitted_proposals`, `unreached_asm`,
`static_init_5584` (5 each), `wp584_compilers` (4), `emitted_owners`, `item_symbols` (3 each),
`static_texts_5584` (1): 112 tests, about 5 minutes; binaries `emitted_module` (78 s),
`wp713_missing_row` (16 s). **Through it:** every `migrate_run` test with site ladders and no
`--outcome-digest` has the compiler as its judge; that is about 750 of the tests on the living
one pass (and the tests of B and C). Only about 180 tests name `--outcome-digest`.
**Must be kept or moved:** `static_init_5584`, `static_texts_5584`, `unreached_asm`,
`emitted_images::wp713_*` hold programs where the emitted code differs and the records agree;
each needs a twin that shows what the digest says of the same program.

**Deletion units** (after the owner's answer to (b)).
- **Unit 12a to 12e**: give the about 750 living one-pass tests `--outcome-digest only
  --closed-world` (a change in the shared helpers plus the assertions that name `unconfirmed`
  or a compiler's reason). No source removed; this is where the minutes are: no test compiles
  twice any more. Saving not estimated; it is part of the 31 minutes these tests take.
- **Unit 13**: split `second.rs`, remove the judging by compiler (`off`, `first`,
  `--records-only`, `--publish-unconfirmed`, `--allow-*`, statuses 4 and 5), keep or remove the
  cross-check as decided. About 5 minutes and 3,000 to 8,000 lines. Risk: the digest's
  acceptance of a changed text consults the compiled answer (`by_texts`, `MR/second.rs:464-476`).

## F. Record rows as the acceptance of the move

**What it is.** Rules that let a reader pass or hold by rows of verify's records: rows on what
a lookup could find, derived rows, differing rows, equal rows that are undecided, and
`--hold-unseen-rows`. Decision 6: for the move the digest is the gate and the records explain
and attribute. A rename is still judged by the records.

**Code.** `MR/second/rows.rs` (298), `MR/second/decides.rs` (133), `hold` in `MR/second.rs`
(`:698`, `:952`, `:1381-1385`), `--hold-unseen-rows` (`args.rs:1871`), `--records-only`
(`MR/judge.rs:123-139`, `MR/second.rs:1857-1861`).

**Dead?** DEFAULT-OFF BUT SHARED. With the digest as judge the counts
`decided_by_compiler_*` are 0 and a refusing row is overruled (`over_records`,
`MR/second.rs:1008`); the same rows are what the conflict list prints as kind and place. Only
the flags and the "holds the reader" branches go; `slip verify` and `slip rename` keep the rows.

**Tests.** `could_find_rows` (43), `derived_rows` (41), `equal_undecided` (26),
`differing_rows` (19), `no_moved_name` (17), `guide_constraint_rows`, `tried_candidates` (6
each), `list_equal_rows` (5): 163 tests, about 7 minutes at the average and more in fact (22 of
them are over 60 s); about 115 are also counted in C. **Must be kept or moved:** nearly all are
programs where another function or operator would be selected; they are the core list of
wrong-program reproductions and move to "the digest differs, the list names the place".

**Deletion unit.** **Unit 14** (after 3 and 13): remove the two flags and the holding
branches; the tests were moved in units 2 and 12. Under 1 minute, about 400 lines.

## G. The predicting planner (after the owner's answer to (d1))

The fold without `physical_only` computes stays from predictions about lookups
(`crates/slip_reduce/src/fold.rs:2455-2470`, `check_holds` at `:2545`) and the map's plan
refuses by class. `migrate run` on the living path sets `physical_only` (`MR:756`). STILL
CALLED by `slip migrate survey` (`crates/slip_cli/src/migrate_survey.rs:113-121`). Its tests:
`relocate_render_verify` (768 tests, 797 s: every case folds with the default options,
`crates/slip_refactor/tests/relocate_render.rs:1384`, and then asks `slip verify` to accept
the image), `relocate_refusals` (174 tests, 59 s). Candidates for the code:
`crates/slip_refactor/src/relocate/holds.rs` (2,494) and the pin collectors of
`relocate/harness.rs`. Not sized, not ordered: it needs its own one-hour reading first.

## H. 'Generated' files (after the owner's answer to (d2))

`--rebuilt` names files that the build makes again; the fold keeps their entities with the
reason `S1gGenerated` (`crates/slip_reduce/src/fold.rs:2187-2215`) and verify has a third
class of file (WP-118). The kit does not pass it. Tests: `crates/slip_cli/tests/rebuilt.rs`
(40), `T/wp379_rebuilt_pair.rs` (1). Shared with `verify`, `rename` and the transform commands.

## Large living costs that look reducible (not designed here)

| Name | Seconds | The idea |
|---|---|---|
| `migrate_run`: one-pass tests judged by a compiler (about 750) | about 1,900 | judge by the digest: no compilation (unit 12) |
| `relocate_render_verify`, 720 cases | 797 | each case runs `slip verify` in a process of its own; eight variant tests are over 60 s |
| `rename`: `wp998_dependent` (24), `wp957` (14) | part of 738 | twelve tests over 60 s each parse a standard header (`<string>`, `<format>`, `<chrono>`, ...) for one rename |
| `slip_kiln::test::ranges` | 609 | eight property tests, each over the large pair tests and each over 60 s |
| `slip_digest`: `records`, `trace`, `rule_use`, `determinism`, `inert`; `slip_script::subject_references` | 121 + 79 + 65 + 90 + 96 + 155 | each walks every pair test again; one walk could serve several |
| `slip_digest` library tests | 305 | three tests over 60 s (`local`, `own_spelling`, `wp208_tests`) |
| `verify_wrong_images` | 203 | 482 fixtures, one `slip verify` each |
| `outcome_digest` (109 tests) | about 280 | many small programs, one full run each |

The constexpr transform API (not proposed for removal): `slip_script` tests 757 s and
`transform_map` 155 s, about 15 minutes.

## Where the removed flags are named (to change in the same unit)

- `onboarding/first-look.md`: `--closed-world`, `--compiler`, `--allow-not-compiled`,
  `--publish-unconfirmed`, `--unobserved`, `SLIP_TRIAL_REACH_HOLDS`; its Parts B and C are runs
  of a retired mode and need rewriting. `onboarding/README.md`: `--compiler`,
  `--publish-unconfirmed`. The newest kit text also names `--judged-control`,
  `--outcome-digest only`, `--cross-check-compiled`, `--policy`, statuses 4 and 5, the counts
  `decided_by_compiler_*` and the kinds `compiled`, `cross_check_...`.
- `spec/migrate.md`: `--closed-world`, `--site-ladders`, `--passes`, `--residue-budget`,
  `--rebuilt`, `--unobserved`. `spec/verify.md`: `--back-out`, `--site-ladders`,
  `--strict-patterns`, `--rebuilt`, `--unobserved`. `spec/harness.md`: `--back-out`,
  `--site-ladders`, `--max-pins`, `--residue-budget`, `--rebuilt`, `--unobserved`.
  `spec/exec.md`: `--closed-world`, `--allow-not-compiled`, `--allow-not-asked`,
  `--publish-unconfirmed`, `--strict-patterns`, `--rebuilt`. `spec/edits.md`: `--closed-world`,
  `--rebuilt`.
- `spec/landed/`: 54 files name at least one of them (`--site-ladders` 26, `--back-out` 14,
  `--closed-world` 9, `--records-only` 8, `--hold-unseen-rows` 7). They are records of landed
  units; whether they are edited or get one note is a convention to settle once.
- `xtask/src/corpus/migrate.rs`, `xtask/src/corpus/targets.rs`, `xtask/src/corpus.rs`,
  `xtask/src/main.rs`, five files in `xtask/tests`, `bench/targets.toml`,
  `scripts/mover_writes.py`; `docs/wp` (89 files) and `docs/design` (8 files).
