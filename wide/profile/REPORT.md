pass time: units 16; phases 10, maps 8; CPU s per unit: all 521.7, first source map 26.8, edited image map 238.6 (ratio 8.9); the image map's time: front end reading 4 %, records 2 %, digest 0 %, Slip 95 %, store 0 %, waiting 1 %; image equal to the source: 21.4 s per unit; digest off: 23.9 (against 23.5 on the same units); all of clang owned: at least 335 (stopped); heavier units (ast-sema): not measured / not measured; reference units (Basic): 6.6 / 27.4; maps that repeat an earlier answer: 4 of 8; largest cause: for every cut of every wrap Slip writes the same waived findings again and walks over all files of the unit for each file name in them (49 % of the plan step); top process: not measured

"Edited image map" in this line means the plan step. The plan step reads the source, not an edited image, and it is the slow phase. "Units" are the 16 of the main sample. "Slip 95 %" holds 42 % in which the front end answers questions of Slip about the loaded tree.

**Labels of every figure below**, unless a line says otherwise: x86_64 (AMD EPYC 9555P 64-Core Processor), 8 CPUs, 12 GiB; `-std=gnu++23`; GCC 13.3.0 with its libstdc++ 13; sources LLVM and clang 19.1.7, read at clang level 22; `clang` -> `llvm`, where the destination `llvm` is already full; closed world; `--judged-control`; `--outcome-digest only`; tool `8df2bd2738fa7e6e7c4be27016f537af93e6ec90`, its front end `60cbf58e9be4cb9ad4a82b07219b06ce325ab222`, profile `release` with `CARGO_PROFILE_RELEASE_DEBUG=1`. All times are CPU seconds unless they say wall. A profiler was attached to workers in every run (one worker at a time, 25 samples a second; all workers in the plan step, 8 a second).

**Samples.** `checkers`: 8 units of `clang/lib/StaticAnalyzer/Checkers`, with `MallocChecker.cpp`, and 8 of `clang/lib/Analysis` (`checkers8-analysis8.txt`), with the ownership of the section `clang-analysis`. It is the main sample. `analysis`: the first 16 units of that section, all of `clang/lib/Analysis`. It was measured first and is kept for comparison.

## The questions first

**What does one tried and rejected spelling cost?** Almost nothing: about 1 ms at most. In the plan step of `MallocChecker.cpp` (606 s, 1,024 rejected spellings) 1 of 4,887 samples lies in the code that spells a name (`relocate::requalify::spell`). In the 7 other checkers it is 13 of 23,766. All of the pass that writes the claims, without the linkage search below, is 0.1 % and 0.3 % of the step, so 0.6 ms and 1.3 ms for each rejected spelling are upper limits. The work is a query to the front end's requalification session over the tree that is already loaded (`kiln_driver::requal::RequalSession`). Nothing is parsed again.

**Which of sites, rejected spellings and wraps carries the time?** The wraps, in these units; the sites and the rejected spellings only grow together with them. In `clang/lib/Basic` and with all of clang owned it is the linkage search, the second cost below (experiments (c) and (d)).

| Part of the plan step, s | `MallocChecker.cpp` | 7 other checkers, mean | 8 of `lib/Analysis`, mean |
|---|---|---|---|
| all | 605.9 | 420.5 | 33.5 |
| certifying the cuts of the wraps (`wrap::certify_run`) | 422 | 232 | 12.4 |
| of it: writing the waived findings down (`placement_checks::record_hazard`) | 408 | 198 | 9.1 |
| search for the names that change a linkage name (`s2_linkage::check`) | 102 | 143 | 2 |
| everything else, with reading the unit | 82 | 46 | 19 |
| wraps | 114 | 103 | 6.5 |
| sites | 9,443 | 7,400 | 971 |
| rejected spellings | 1,024 | 939 | 0 |

`CFG.cpp` shows that the sites are not it: 2,846 sites, 7 wraps, 38 s. One wrap costs 3.7 s in `MallocChecker.cpp`, 2.3 s in the other checkers and 1.9 s in `lib/Analysis`.

What a wrap costs is this. Each wrap has two cuts. For a cut that holds only for the observed units (A8), the front end answers with every conditional or include in the unit that the cut could affect and that this assumption waives. Slip writes each of these findings as a line of text (`hazard_record`). For every file name in such a line it walks over **all** files of the unit and compares names, to find the one file with that name (the closure `path` in `crates/slip_kiln/src/placement_checks.rs`). This walk alone is 66 % of the plan step of `MallocChecker.cpp` and 46 % of that of the other checkers. The lines are nearly the same for every cut. `MallocChecker.cpp` has 1,644 different lines and wrote them at least 293,056 times, so each about 180 times, 1.3 ms each (`hazards.py`). By reading, only the report of the run uses these lines (`placement-hazards.N` in the store and the `records` in the summary); no decision reads them.

The second cost is the linkage search. For a function that stays because it is only declared, `find_culprits` halves the list of moving names again and again until it has the names that change the function's linkage name. Each step builds a `DeclIdentityMove` in the front end, and that checks every declaration of the unit anew (`validate_destinations`). `MallocChecker.cpp` ends with 273 such refusals, 0.37 s each. The same search runs a second time in the plan's `placements: discover` phase, where it is 91 % of the time.

**Why does a plan under `--judged-control` still hold names by `adl_reach_lost`?** It does not. These rows are a report and hold nothing (`fold.rs::collect_reach`; the spec text says "It cannot trigger a repair"). A row says that a function and a type that finds it by argument-dependent lookup end on different sides. The first plan of `checkers` has 425 such rows for 415 functions. All but one of these functions **move**, and the type stays. 397 rows are functions that take `clang::ento::CheckerManager &` (the `registerXChecker` and `shouldRegisterXChecker` functions). `CheckerManager` stays by S2: 22 of its members are used and are declared in owned code, but no unit of the sample defines them (its source file is not one of the 16). So the rows come from cutting a section short, and `--judged-control` changes nothing about them, because they start in the survey and the fold, before any judge. That the 397 rows of the 150-unit run have the same cause is likely; I did not check it.

**Why does it hold names by `S6 pin`?** Not by a judgment: no judgment had run. `sweep/unwritten.rs::keep_unwritten` looks at the first image before it is judged. If a name moves in one namespace opening and stays in another, because the planner refused that other opening, the name is pinned and the run plans again. A name that no edit of the plan writes is treated the same way (`hold_names`). In the 150-unit run this held two names. In `checkers` it held none: the fold before the plan has no S6 row, and the run ended after its first plan round.

**What does a second plan round do again?** By reading `migrate_run.rs`: the fold, then for **all** units the three phases `placements: discover`, `placements: check` and the plan step. Nothing asks which units read an opening of the pinned names. Only the survey's shards and the plain map are used again. On this sample such a round costs 324.5 s per unit.

## Table A: the phases, in the order the tool records them (`checkers`, 16 units)

| Phase | Units | Wall, s | CPU, s | CPU per unit, s | To the first map |
|---|---|---|---|---|---|
| 1 survey (round 0) | 16 | 63.5 | 428.8 | 26.8 | 1.00 |
| 2 survey, placements: discover | 16 | 16.7 | 121.2 | 7.6 | 0.28 |
| 3 survey, placements: check | 16 | 15.8 | 113.0 | 7.1 | 0.26 |
| 4 qualified survey | 16 | 71.3 | 449.5 | 28.1 | 1.05 |
| 5 plan, placements: discover | 16 | 177.0 | 1260.9 | 78.8 | 2.94 |
| 6 plan, placements: check | 16 | 15.8 | 113.3 | 7.1 | 0.26 |
| **7 plan step** | 16 | 609.8 | 3817.3 | 238.6 | 8.90 |
| 8 plain map | 16 | 46.0 | 290.0 | 18.1 | 0.68 |
| judgment 1 | 16 | 165.4 | 982.1 | 61.4 | 2.29 |
| judgment 2 | 16 | 203.5 | 771.0 | 48.2 | 1.80 |
| **all** | 16 | 1384.8 | 8347.2 | **521.7** | |

Judgment 1 has two workers more: the tool ended two at its own memory limit (`--memory 9G`) and ran them again. The record gives 0 s of CPU for a worker that was ended, so the time of these two is missing here. The run took 23 min 29 s and ended with a list of 6 causes: 2 of the 16 edited units did not parse (`MallocChecker.cpp`, "reference to 'ento' is ambiguous", and `CloneDetection.cpp`). It wrote no patch. That is a result, so I did not run it again. There was one plan round.

The same table for `analysis`, CPU per unit in the same order: 18.5, 5.1, 4.9, 15.6, 8.1, 4.9, **23.5**, 12.1, 38.9, 44.3; all 175.9. There the plan step is 1.27 times the first map.

What each phase is for, and what starts it (`crates/slip_cli/src`):

| Phase | For | Started by |
|---|---|---|
| survey (round 0) | names, uses and covered text of each source, for the fold | `migrate_run.rs::round0_shards` -> `run_survey_map` (worker `map_shard_survey`) |
| survey, placements: discover | which places the survey may cut at, and what each file's conditionals and skipped includes say there | `placement.rs::Report::prepare` (worker `map_survey_discover`) |
| survey, placements: check | asks every unit about the places that any unit found | `Report::prepare` (worker `map_placement_check`) |
| qualified survey | the survey again, with the accepted places in force | `migrate_run.rs::round0_shards`, round `1<<61` |
| plan, placements: discover | plans each unit without its edits, to find the cuts of the plan | `Report::prepare` (worker `map_migrate_plan_discover`) |
| plan, placements: check | asks every unit about those cuts | `Report::prepare` (worker `map_placement_check`) |
| **plan step** | the plan itself: wraps, claims and refusals of each unit | `migrate_run.rs::run_plan_map` (worker `map_shard_migrate_plan` -> `plan_unit_with_census`) |
| plain map | the digest of the unedited source, for the judge to compare with | `migrate_run/judge.rs::pre_image_gaps` (worker `map_shard_with_reach_net`) |
| judgment | reads the edited image and the source of each unit and compares | `judge.rs::compare` -> `verify_cmd.rs::verify_pass` |

**Do the ratios match the 150-unit run?** (`wide/REPORT.md`, "Speed"; tool `0ef546038`.) To the first map (29.1 s there):

| Phase | 150 units | `checkers` |
|---|---|---|
| survey placements, all | 0.55 | 0.55 |
| qualified survey | 1.05 | 1.05 |
| plan, placements: discover | 1.70 | 2.94 |
| plan, placements: check | 0.28 | 0.26 |
| plan step | 6.2 | 8.9 |
| plain map | 0.66 | 0.68 |

Yes for every phase but the two slow ones, which are slower here. A unit of `lib/StaticAnalyzer/Checkers` had 73 wraps there (median) and has 99 to 114 here; the tool is newer and the sample is another one, so I cannot say which of the two it is. The time still goes with the kind of unit and not with the number of units: the same 16 units of `analysis` cost 23.5 s each in the plan step of a run over 16 units and 24.7 s in one over 48.

## Why eight maps

Eight times each unit is mapped before the first judgment. No map keeps the parsed unit for the next, so each one reads it again. This table is from reading the code; nothing was changed to try it.

| Map | What it asks that the one before did not | Could an earlier map have stored the answer? |
|---|---|---|
| 1 survey | the first question: lookups, written names, preprocessing record, definitions used, covered text | - |
| 2 survey discover | the same source; adds placement evidence at the cuts (skipped includes, extents of declarations) | **yes**, map 1: it depends on no other unit |
| 3 survey check | only the preprocessing record and skipped includes, for the names, arms and cuts of **all** units | **yes**, from a preprocessing record stored by map 2. The question comes from all units, the answer from this one |
| 4 qualified survey | map 1's question, with the accepted places in force | partly: what does not depend on the places is the same |
| 5 plan discover | needs the fold's result (who moves), which did not exist before | no |
| 6 plan check | like map 3, for the plan's cuts | **yes**, from a stored preprocessing record |
| 7 plan step | needs the tree and the fold's result; now with accepted cuts | no, but it repeats the claims of map 5 (the linkage search) and the tree walk of map 1 |
| 8 plain map | the digest of the same source without any rule | **yes**, map 1: it depends on no other unit |

So 4 of the 8 (2, 3, 6, 8) repeat an answer that an earlier map could have stored, and map 4 does in part. The four cost 39.8 s per unit, 7.6 % of the pass. Each judgment also reads the source again, next to the edited image (1.9 front end runs per unit).

## Table B: where the time of a phase goes

Share of a phase's samples. (a) front end reading: lexing, preprocessing, parsing, instantiating; (b) writing the front end's records; (c) the front end's digest; (d) Slip's work on the tree, in two parts: questions Slip asks the front end, and Slip itself; (e) store. A profile shows only running time, so (f) waiting is worked out from the run record: the wall time of each unit in its worker, less its CPU time.

| Phase | Units profiled | (a) reading | (b) records | (c) digest | (d) asks the front end | (d) Slip itself | (e) store | (f) waiting |
|---|---|---|---|---|---|---|---|---|
| 1 survey | 5 | 11.3 | 6.6 | 0 | 23.4 | 58.1 | 0.4 | 2.6 |
| 2 survey, placements: discover | 4 | 54.1 | 20.9 | 0 | 18.2 | 6.1 | 0 | 0.9 |
| 4 qualified survey | 2 | 11.0 | 5.4 | 0 | 17.2 | 66.3 | 0 | 0.8 |
| 5 plan, placements: discover | 2 | 3.5 | 1.6 | 0 | 93.4 | 1.3 | 0.0 | 0.7 |
| 6 plan, placements: check | 5 | 64.0 | 19.6 | 0 | 7.8 | 7.3 | 0 | 1.0 |
| **7 plan step, all** | 16 | 3.5 | 1.6 | 0 | 41.6 | 53.2 | 0.0 | 0.8 |
| 7 plan step, `MallocChecker.cpp` | 1 | 2.2 | 0.8 | 0 | 27.0 | 70.0 | 0.0 | |
| 8 plain map | 5 | 19.0 | 8.3 | 0 | 35.9 | 36.7 | 0.1 | 11.5 |
| judgments | 17 | 17.9 | 9.7 | 9.5 | 17.9 | 43.5 | 1.0 | 0.3 |

(a) to (e) add up to 100 % with at most 1.3 % that no class took. (f) is a share of the units' wall time and stands beside them. Phases 2 and 6 are nearly all reading, because they ask little; phase 3 was not worked out. The waiting of the judgments is that of judgment 2; in judgment 1 the two ended workers would count as waiting. In (d) of the first map the largest piece is the walk of the tree into keys (60.2 %), then the survey rows (15.3 %). In (d) of the plan step of `MallocChecker.cpp` it is the placement of the cuts (76.9 %), then the requalification (17.0 %).

**First source map, 15 functions with the most inclusive time** (`checkers`, 5 units, 1,547 samples)

| Inclusive | Whose | Function |
|---|---|---|
| 60.2 % | Slip | `slip_digest::walk::run_decided` |
| 43.6 % | Slip | `slip_digest::records::cover_records` |
| 35.2 % | Slip | `slip_digest::walk::write_queue` |
| 21.3 % | Slip | `slip_digest::units::write` |
| 17.3 % | Slip | `slip_refactor::relocate::extract_with_declarations` |
| 13.3 % | front end | `kiln_parse::parse_to_end` |
| 12.4 % | Slip | `slip_digest::decl::<impl slip_digest::walk::Walk>::decl_stream` |
| 11.8 % | Slip | `slip_digest::decl::<impl slip_digest::walk::Walk>::decl_node` |
| 11.4 % | Slip | `slip_refactor::relocate::collect_survey_rows` |
| 10.3 % | front end | `kiln_parse::decl::<impl kiln_parse::parser::Parser>::parse_simple_declaration_delayed` |
| 10.3 % | front end | `kiln_parse::decl::<impl kiln_parse::parser::Parser>::parse_external_declaration_inner` |
| 10.2 % | front end | `kiln_parse::decl::<impl kiln_parse::parser::Parser>::parse_external_declaration_at` |
| 10.0 % | front end | `kiln_parse::decl::<impl kiln_parse::parser::Parser>::parse_translation_unit` |
| 9.3 % | front end | `kiln_parse::decl::<impl kiln_parse::parser::Parser>::parse_namespace` |
| 9.2 % | Slip | `slip_model::hash::tagged_digest` |

**Plan step, 15 functions with the most inclusive time** (`MallocChecker.cpp`, 4,887 samples, 606 s)

| Inclusive | Whose | Function |
|---|---|---|
| 86.6 % | Slip | `slip_refactor::relocate::harness::plan_unit_with_census` |
| 76.5 % | Slip | `slip_kiln::parse::Unit::placement_at` |
| 69.7 % | Slip | `slip_refactor::relocate::wrap::plan_root_wraps` |
| 69.7 % | Slip | `slip_refactor::relocate::wrap::certify_run` |
| 69.7 % | Slip | `slip_refactor::relocate::blocks::plan_blocks` |
| 67.4 % | Slip | `slip_kiln::placement_checks::record_hazard` |
| 66.0 % | Slip | `slip_kiln::placement_checks::hazard_record::{closure}` |
| 16.9 % | Slip | `slip_refactor::relocate::requalify::claims::write_claims_declining` |
| 16.8 % | Slip | `slip_refactor::relocate::requalify::s2_linkage::check` |
| 16.7 % | Slip | `slip_refactor::relocate::requalify::s2_linkage::find_culprits` |
| 16.5 % | front end | `kiln_sema::bmi_ast::inst::identity::movement::DeclIdentityMove::with_stays` |
| 13.5 % | front end | `kiln_sema::bmi_ast::inst::identity::movement::DeclIdentityMove::validate_destinations` |
| 8.6 % | front end | `kiln_driver::placement::placement_hazards_in` |
| 8.5 % | front end | `kiln_driver::placement::config_scope::collect_config_scope_hazards` |
| 7.6 % | Slip | `slip_refactor::relocate::extract_with_declarations` |

Functions of the standard library and the allocator, and the two callers around everything (`run_here`, `survey_walk`), are left out of both lists. By self time the plan step has one function above 6 %: the closure of `hazard_record`, 65.7 %.

## Four experiments

One run at a time, each with `pass.sh` (the command of `wide/run-section.sh`; `$ROOT` is what `wide/make-wide.sh` prepares, `$SLIP` the tool). A run marked "stopped" was interrupted on purpose when the plan step had been recorded, so it has no judgment and no patch.

**(a) A move that edits nothing.** `pass.sh $ROOT clang-analysis 16 OUT $SLIP --perf --units checkers8-analysis8.txt --from no_such_namespace_here`. Only `--from` differs from the main run. It ended with exit 0 and an empty patch.

| CPU per unit, s | `clang` | unused namespace |
|---|---|---|
| first source map | 26.8 | 25.6 |
| plan, placements: discover | 78.8 | 9.3 |
| plan step | 238.6 | 21.4 (0.84 of the first map) |
| plain map | 18.1 | 18.4 |
| judgments | 61.4 + 48.2 | 66.3 (one only) |
| all | 521.7 | 148.3 |

`MallocChecker.cpp`: 33.2 s against 605.9 s, with the same 9,443 sites, no wrap and no rejected spelling. So the plan step is not slow for the source as such. Both placement checks and the qualified survey did not run, because there was no place to ask about. The 148 s per unit are what a pass costs before it moves anything, and 45 % of them are the one judgment.

**(b) `--outcome-digest off` against `only`.** `pass.sh $ROOT clang-analysis 16 OUT $SLIP --perf --digest off`, on the sample `analysis`. This was run before the sample changed and was not run again on `checkers`: by reading, only the judgments use the option.

| CPU per unit, s | `only` | `off` |
|---|---|---|
| plan step | 23.5 | 23.9 |
| plain map | 12.1 | 13.5 |
| judgment 1 | 38.9 | 39.3 |
| judgment 2 | 44.3 | 36.1 |
| all | 175.9 | 170.2 |

The digest costs nothing in the plan step. The 8 s in judgment 2 go with the front end runs: 2.0 per unit with the digest, 1.1 without. Neither run wrote a patch; `off` rejected many more readers (382 causes against 10).

**(c) All of clang owned.** `pass.sh $ROOT clang-analysis 16 OUT $SLIP --perf --units checkers8-analysis8.txt --own src/clang --own build/tools/clang --stop-after-plan`. Two owned paths, with everything of clang below them, instead of the section's 26. I stopped it after 111 minutes, when 15 of 16 units had ended their plan step.

| CPU per unit, s | Section's ownership | All of clang owned |
|---|---|---|
| first source map | 26.8 | 31.6 |
| qualified survey | 28.1 | 267.5 |
| plan, placements: discover | 78.8 | 213.5 recorded, and two units ended by the tool after 3,600 s each |
| plan, placements: discover again | - | 155.0 (6 units) |
| plan step | 238.6 | at least 335 |
| patch | none, the run ended with a list | none, stopped |

So the edit's size matters, by the same two causes. In the qualified survey the waived findings take 84 % (3 units profiled; three units need more than 1,000 s each). In the discover phase the linkage search takes 99.6 %, nearly all in its slow form (see (d)). The two units that hit the tool's limit of 3,600 s for a unit are `MallocChecker.cpp` (176 s there with the section's ownership) and `BlockInCriticalSectionChecker.cpp`; a profile shows one of them computing the whole hour. The record gives 0 s of CPU for a worker that was ended, so 213.5 is far too low. The last unit of the plan step had run for 1,408 s of CPU when I stopped it, and a sample of 25 s was all linkage search. "At least 335" is that unit plus the samples of the other 15 (8 a second), over 16 units; the stopped phase has no record. The patch's size is unknown for both.

**(d) Heavier units and reference units.** `pass.sh $ROOT clang-ast-sema 16 OUT $SLIP --perf --stop-after-plan`, and the same with `--main-prefix src/clang/lib/Basic/`. Both stopped. CPU per unit, s:

| Sample | First source map | Plan step | Ratio | Plan, placements: discover |
|---|---|---|---|---|
| `checkers` | 26.8 | 238.6 | 8.9 | 78.8 |
| `analysis` | 18.5 | 23.5 | 1.27 | 8.1 |
| first 16 of `clang/lib/Basic` | 6.6 | 27.4 | 4.2 | 22.0 |
| first 16 of `clang-ast-sema` | not measured | not measured | | |

`clang/lib/Basic` is no fast reference. Four of its 16 units make its ratio:

| Unit | First map | Discover | Plan step | Ratio | Rejected spellings | Wraps | Linkage refusals |
|---|---|---|---|---|---|---|---|
| `Diagnostic.cpp` | 12.7 | 175.8 | 186.7 | 14.8 | 109 | 25 | 23 |
| `Attributes.cpp` | 7.7 | 89.1 | 94.5 | 12.3 | 15 | 24 | 12 |
| `Builtins.cpp` | 7.4 | 42.8 | 56.4 | 7.6 | 18 | 17 | 12 |
| `IdentifierTable.cpp` | 8.8 | 4.4 | 25.1 | 2.9 | 42 | 23 | 4 |
| `DiagnosticIDs.cpp` | 21.0 | 16.6 | 27.7 | 1.3 | **8,682** | 17 | 20 |

In the first three the linkage search takes 82 to 93 % of the plan step. It runs in its slow form there: `find_culprits_individually`. When the front end refuses the whole move because of a collision somewhere in the unit, Slip does not halve the list but tries every moving name alone, one `DeclIdentityMove` each, for each function in question. That is about 7.6 s per refusal in `Diagnostic.cpp`, against 0.37 s in `MallocChecker.cpp`. In `IdentifierTable.cpp` it is the waived findings again (55 %). `DiagnosticIDs.cpp` confirms the answer above: 8,682 rejected spellings, and hardly slower than its first map.

## Memory

Peaks of the resident memory, MiB, one sample every 5 s, 8 workers (`memory.py`). Sample `checkers`:

| Phase | Coordinating process | Largest worker | All together |
|---|---|---|---|
| 1 survey | 15 | 1,019 | 4,878 |
| 2 survey, placements: discover | 72 | 337 | 1,588 |
| 3 survey, placements: check | 73 | 262 | 1,296 |
| 4 qualified survey | 73 | 902 | 4,382 |
| 5 plan, placements: discover | 238 | 660 | 4,360 |
| 6 plan, placements: check | 238 | 273 | 1,463 |
| 7 plan step | 239 | 915 | 5,900 |
| 8 plain map | 498 | 695 | 3,217 |
| judgments | 539 | 1,807 | 9,401 |
| between and after the phases | 671 | - | 671 |

The slow phase is not a memory problem. The judgments are: they reached the tool's own limit of 9 GiB (`--memory 9G`), and the tool ended two workers there and ran them again, in the main run and in run (a). In run (a) the largest worker had 2,084 MiB. "All together" adds resident sizes, so shared pages count more than once.

## The coordinating process alone

**Not measured:** its CPU time, its threads, a profile of it, and any growth up to 150 units: the 150-unit run left only its report on the branch, no records, and it never reached a judgment. What the run records do give is the wall time between the worker phases, when this process works alone (`between.py`). Which step a gap belongs to is from the order of the calls in `migrate_run.rs`.

| Between | What it does there | `analysis` 16 units, s | `analysis` 48 units, s | `checkers` 16 units, s |
|---|---|---|---|---|
| survey -> its placements | reads the surveys | 0.8 | 2.0 | 0.9 |
| qualified survey -> plan discover | the first fold, writes the basis | 1.0 | 2.0 | 1.1 |
| plan step -> plain map | reads the units' plans | 1.3 | - | 2.6 |
| plain map -> judgment 1 | builds the first image | 1.6 | - | 2.8 |
| judgment 1 -> judgment 2 | attributes the findings, builds the next image | **4.5** | - | **8.5** |
| start, and after the last judgment | list and report | 3.7 | - | 8.1 |
| all | | 12.9 of 452 s | | 24.1 of 1,409 s |

From 16 to 48 units (3 times) the two steps that both runs have grow 2.5 and 2.0 times, so not faster than the units. The slowest steps come after the plan step, and there I have 16 units only: these figures neither show nor exclude a step that grows faster. A run of 48 units to its end would.

## What would make it faster

Shares are of the main run's 8,347 s of CPU, for `checkers`; they would be smaller for units without many wraps.

1. **Plan step; every waived finding is written again for every cut, with a walk over all files for each name in it** (`placement_checks::hazard_record`): Slip. 49 % of the plan step, **22 %** of the pass, and 63 % of the qualified survey of one large unit on top. With all of clang owned it is 84 % of the qualified survey.
2. **Plan discover and plan step; the linkage search checks the whole unit again for every step and is done twice** (`s2_linkage::find_culprits`, `find_culprits_individually`): Slip asks, the front end (`DeclIdentityMove`) does the work. **27 %** of the pass, half of it in each phase. In three units of `clang/lib/Basic` it is over 80 % of the plan step, and with all of clang owned two units do not end within an hour because of it.
3. **A second plan round plans all units again for a few pinned names**: Slip. Nothing here, because no second round ran; where one runs it adds 324.5 s per unit, **62 %** on top of this pass.
4. **Judgments; each reads the unedited source again beside the edited image**: Slip. The judgments are 21 % of the pass, and nearly half of their front end runs are of the source. The share saved was not measured; it is at most about **10 %**.
5. **Maps 2, 3, 6 and 8 answer what an earlier map could have stored**: Slip. **7.6 %** of the pass at most.

## Not done

- The first 16 units of `clang-ast-sema`: the run was not started; run (c) took its time.
- The patch sizes in (c): no run wrote a patch.
- (c) to its end: 1 of 16 plan steps was cut off.
- (b) on the main sample.
- The first source map of `MallocChecker.cpp` on its own: the profile of the first map is of 5 units of the 16.
- The coordinating process beyond the table above.

No option of the tool was missing for an experiment.

## Scripts

In `wide/profile/`, after `source` of the recipe's environment: `pass.sh` runs one pass and calls `watch.py` (memory samples, profiler) and `phases.py` (Table A). `profile.py NAME PERF_FILES...` gives Table B, `plan-cost.py SLIP STORE SECTION.json` the plan step by unit, `hazards.py STORE` the waived findings, `memory.py SAMPLES.tsv` the memory table, `between.py SLIP STORE TIME_FILE` the table of the coordinating process. The main run: `pass.sh $ROOT clang-analysis 16 OUT $SLIP --perf --units wide/profile/checkers8-analysis8.txt`.
