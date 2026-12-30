top process: units 48 / 96 / 192; alone, s: 15.8 / 27.8 / 65.8 (of wall 270 / 530 / 1391); slowest step: build the next image between two judgments, each time 3.0 / 5.5 / 12.8, growth n^1.04; second: read the plan of every unit 1.1 / 2.1 / 5.1, n^1.11; function that carries the slowest: slip_cli::declare::cover_records::kept 28 % of the process's samples at 192; memory MiB per unit: 16.1 / 11.6 / 12.3; at 7,600 units by these exponents: alone about 0.8 hours, memory about 45 GiB; cure in one sentence: read the cover records of the units once in a run and keep them, instead of once for every image.

**The 0.8 hours are too low: an extra run of 384 units shows it.** There the process was alone for 199.6 s, 3.0 times as long as at 192 units, and one stretch of building the next image took 40.9 s, 3.2 times as long. The main reason is the size of the units, not their count: these steps grow with the **data** of the units, and the units 193 to 384 of the section are bigger than the first 192. See "The extra size" below. From 384 units on, it is 1.1 hours at 7,600 units if the units stay as big as these are on average, 2.1 hours by the growth from 48 to 384, and 6.6 hours by the last doubling alone. For the memory it is 100 GiB in proportion to the units, and 144 GiB by the last doubling.

**The step that was seen for hours in a real run, `recheck_definitions`, did not run once here,** also not with a `stay` line. It costs one front-end parse per reader and per image, one after the other. If every unit is read again, that is about 6 hours per image at 7,600 units. See "The `stay` line" below: this number is an estimate, not a measurement.

**Labels of every figure below**, unless a line says otherwise: x86_64 (AMD EPYC 9555P 64-Core Processor), 8 CPUs, 12 GiB; `-std=gnu++23`; GCC 13 with its libstdc++ 13; sources LLVM and clang 19.1.7; section `llvm-support`, `llvm` -> `mason`, where the destination `mason` is **empty** (not `clang` -> `llvm`, whose destination is full); closed world; `--judged-control --outcome-digest only`, with the section's ownership; tool `98a38d5286b629f29b5422343f88bca2423ac189` (tip of `origin/main`, holds `07599f362f88`), its front end `60cbf58e9be4cb9ad4a82b07219b06ce325ab222`, profile `release` with `CARGO_PROFILE_RELEASE_DEBUG=1`. The units are the first 48, 96 and 192 (and 384 for the extra size) of the 459 of the section. One run at a time. Profiler: `perf` of the package `linux-perf` 6.12.122-1, installed for this measurement, 50 samples/s on the coordinating process, not on the workers. CPU, threads and memory were read every 0.5 s.

**How the runs ended.** The three runs ran to their end with exit 1 and a list of causes instead of a patch. They had 4, 4 and 5 judgments. Each built 8 images.

"Alone" is every stretch in which no phase of the worker pool runs. A worker process is still ending in some of them, so the wall time without any worker process is a little less: 11.5 / 23.0 / 61.5 s.

## (a) The steps

The functions are in `crates/slip_cli/src/migrate_run.rs` or below `crates/slip_cli/src/migrate_run/`. The exponent is log(time at 192 / time at 48) / log 4, of the wall time. "Last" is the same from 96 to 192.

| Step without workers | Started by | Wall, s | CPU, s | n^ | last | Single-threaded |
|---|---|---|---|---|---|---|
| start: read the database, hash the tool's own file | `main` (`survey_key::require_running_image`) | 0.9 / 1.0 / 1.0 | 0.8 / 0.9 / 1.0 | 0.1 | 0.0 | y |
| after the survey: read its shards | `main` | 0.3 / 0.5 / 1.2 | 0.2 / 0.5 / 1.0 | 1.0 | 1.3 | y |
| after the qualified survey: fold, publish the basis | `main` | 0.2 / 0.4 / 0.9 | 0.1 / 0.3 / 0.8 | 1.1 | 1.2 | y |
| **read the plan of every unit** (shard, sites, offers), reduce | the loop over `selected` in `main`, then `sweep::project` | 1.1 / 2.1 / 5.1 | 0.9 / 1.9 / 5.0 | 1.11 | 1.28 | y |
| build the first image, look for missing plain maps | `Engine::start` -> `prepare`; `Basis::pre_image_gaps` | 1.5 / 2.6 / 5.1 | 1.1 / 1.9 / 4.0 | 0.9 | 1.0 | y |
| **build the next image**, judgment 1 to 2 | `Search::forward` -> `next_units` and `project` | 2.9 / 5.4 / 12.4 | 2.7 / 5.3 / 12.3 | 1.05 | 1.20 | y |
| the same, judgment 2 to 3 | the same | 3.1 / 5.5 / 13.0 | 2.9 / 5.3 / 12.7 | 1.03 | 1.24 | y |
| the same, judgment 3 to 4 | the same | 3.1 / 5.6 / 13.0 | 2.9 / 5.3 / 12.7 | 1.03 | 1.22 | y |
| the same, judgment 4 to 5 (one image, not two) | the same | - / - / 7.8 | - / - / 7.6 | | | y |
| after the last judgment: the list of causes, the summary | `Search::forward`, `conflicts::Judged`, `main` | 2.6 / 4.6 / 6.1 | 2.5 / 4.5 / 5.5 | see below | | y |
| all, with the short gaps between the placement phases | | 15.8 / 27.8 / 65.8 | 14.1 / 25.9 / 62.8 | 1.03 | 1.24 | y |

All images between judgments together: 9.1 / 16.5 / 46.2 s, more than half of the time alone. The run of 192 units had one judgment more than the others, which is 7.8 s of it.

The step after the last judgment holds one more image at 48 and 96, but none at 192. Without that image it is about 1.2 / 2.2 / 5.5 s of CPU, n^1.1. Making the list itself (`conflicts`) is a small part of it: 0.2 / 0.4 / 0.9 s.

"Single-threaded: y" is measured: in every step above, the main thread has all of the CPU time of the process, to 0.1 s.

What the time between two judgments goes to, in CPU seconds for one such stretch (judgment 2 to 3):

| Part | 48 | 96 | 192 | n^ |
|---|---|---|---|---|
| `cover_records::kept`, two images | 1.2 | 2.4 | 5.8 | 1.14 |
| `Projection::edits` (reduce), two images | 0.5 | 1.1 | 2.6 | 1.14 |
| the rest of `Projection::build`, two images | 0.7 | 1.1 | 2.1 | 0.8 |
| read and compare the answers of the judgment (`evaluate` with `verify_pass`) | 0.4 | 0.6 | 1.7 | 1.1 |

**While the workers run**, the top process needs little: 1 to 2 % of one core in each phase, 4.2 / 7.5 / 20.7 s of CPU in all. This part grows faster than the units: `slip_exec::pool::Coordinator::check_shard`, which reads every finished shard and decodes it twice, needs 1.3 / 2.8 / 10.3 s, n^1.48. A part of that growth is the fifth judgment of the largest run. It does not hold up the workers at these sizes.

## The extra size: 384 units

One run, 4,407 s of wall time, exit 1 with a list of causes, 5 judgments and the same steps as at 192 units. All other tables of this report are of the three sizes 48, 96 and 192.

| | 192 | 384 | n^ |
|---|---|---|---|
| alone, wall s | 65.8 | 199.6 | 1.60 |
| alone, CPU s | 62.8 | 170.8 | 1.44 |
| build the next image, two images, wall s (mean of three) | 12.8 | 40.9 | 1.68 |
| the same, CPU s | 12.6 | 35.3 | 1.49 |
| of it `cover_records::kept` | 5.8 | 15.2 | 1.4 |
| of it `Projection::edits` | 2.6 | 5.5 | 1.1 |
| of it the rest of `Projection::build` | 2.1 | 3.4 | 0.7 |
| of it `evaluate` with `verify_pass` | 1.7 | 5.3 | 1.6 |
| read the plan of every unit, wall s | 5.1 | 10.3 | 1.0 |
| after the last judgment, wall s | 6.1 | 19.7 | 1.7 |
| the top process while the workers run, CPU s | 20.7 | 78.4 | 1.9 |
| of the whole run `Coordinator::check_shard`, CPU s | 10.3 | 48.4 | 2.2 |
| highest memory, MiB (per unit) | 2,369 (12.3) | 5,158 (13.4) | 1.12 |

The parts of a stretch are of one stretch each (judgment 2 to 3 at 192, 3 to 4 at 384), from the samples.

*Why it is more than twice as much.* The shard of a unit from the plain map has the same size in both runs (0.089 MiB on average for the first 192), so it does not depend on the size of the run. The 192 units that were added have 35 % more (0.120 MiB). The blobs of the store, which include the cover records that `kept` reads, grew from 741 to 1,844 MiB, 2.5 times, and `kept` became 2.6 times as slow. The verdict shards, which `check_shard` and `verify_pass` decode, grew 5 times, from 51 to 258 MiB per judgment. Two things add up there: the added units have 0.97 MiB each, and the first 192 grew from 0.27 to 0.38 MiB, because a bigger plan has more to judge in the same unit. That second part is real growth with the size of the run.

*Differences in how it ran.* In the stretches between judgments 5 to 6 of 41 s are not CPU time. The process read 4.6 GiB in each, and it was not measured whether that came from the disk. About 3 s of the CPU time are on a second thread there; which one was not looked up.

`cover_records::kept` is still the function that carries the slowest step: 27 % of all samples, and 47 % of the samples between two judgments. The cure in the first line stays the same.

## (b) The functions (192 units, 4,120 samples)

Inclusive. A stack deeper than the profiler's copy of it loses its outermost callers, so `main` has less than 100 % and is left out here.

| % | Function | Whose |
|---|---|---|
| 63.5 | `slip_cli::migrate_run::sweep::control::run` | Slip |
| 56.7 | `slip_cli::migrate_run::protocol::search::Search::forward` | Slip |
| 49.5 | `slip_cli::migrate_run::sweep::control::prepare::Engine::prepare` | Slip |
| 37.7 | `slip_cli::migrate_run::sweep::image::Projection::build` | Slip |
| 27.9 | `slip_cli::declare::cover_records::kept` (and `build_declared_with_repairs`, which only calls it) | Slip |
| 24.3 | `slip_cli::migrate_run::sweep::control::compare::Engine::evaluate` | Slip |
| 24.2 | `<Engine as protocol::Driver>::project` | Slip |
| 21.9 | `slip_model::hash::Hasher::update` | Slip |
| 21.6 | `slip_model::formats::shard::decode` | Slip |
| 21.4 | `slip_exec::pool::run_with` | Slip |
| 21.3 | `slip_cli::migrate_run::sweep::control::proposals::Engine::next_units` | Slip |
| 19.9 | `slip_model::hash::content_digest` | Slip |
| 19.6 | `slip_cli::migrate_run::sweep::control::proposals::fit` | Slip |
| 17.5 | `slip_cli::verify_cmd::verify_pass` | Slip |
| 14.8 | `malloc` | allocator (glibc) |

Self:

| % | Function | Whose |
|---|---|---|
| 21.0 | `slip_model::hash::round_with` | Slip |
| 14.4 | `malloc` | allocator |
| 13.0 | `slip_cli::declare::cover_records::kept`, with the hash maps compiled into it | Slip |
| 9.6 | `free` | allocator |
| 9.4 | the kernel (reads, page faults) | kernel |

No function of the front end is in the profile: the top process did not parse anything in these runs.

## (c) Why the two slowest grow, by reading the code

**Build the next image.** `Engine::prepare` runs twice between two judgments: `proposals::fit` builds an image to ask whether the steps fit together and throws it away, then `project` builds the same kind of image to be judged. Each image calls `cover_records::kept`, which opens the round-0 shard and the cover-records blob of **every** unit again, checks the hash of the whole blob (37 % of its time), and puts all its records into new hash maps (most of the rest). One call needs 0.60 / 1.2 / 2.9 s. So the time is images x units, and every further judgment adds two images, and if a set of steps does not fit, `fit` halves it and builds images for the halves.
*Smallest change:* read these records once, before the search, and keep the merged map of keys and unit ids; for each image only the loop over the staying entities is left. It does not depend on the image, because the round-0 shards do not change in a plan.

**Read the plan of every unit.** One loop in `main` goes over the units one after the other. For each it reads the map shard, decodes it once for its id (`content_id` validates and decodes the whole file) and once more for its contents, reads up to five side files, and merges offers, sites and inputs into maps that hold those of all units. Work per unit is constant, apart from the maps, which get deeper and no longer fit the caches; that is the small excess over n^1.
*Smallest change:* take the id and the contents from one decode, and decode the shards and side files on several threads, with the merge left in the order of the units. The same double decode is in `Coordinator::check_shard`.

## (d) Memory

Resident size of the top process at the end of each step, MiB, and per unit at 192:

| After | 48 | 96 | 192 | per unit |
|---|---|---|---|---|
| the survey | 21 | 15 | 23 | 0.1 |
| the qualified survey and the fold | 48 | 67 | 126 | 0.7 |
| the plan phase | 115 | 126 | 168 | 0.9 |
| reading the plans | 248 | 362 | 727 | 3.8 |
| the first image | 330 | 521 | 991 | 5.2 |
| the image before judgment 2 | 459 | 681 | 1,340 | 7.0 |
| the image before judgment 3 | 552 | 805 | 1,606 | 8.4 |
| the image before judgment 4 | 642 | 973 | 1,912 | 10.0 |
| the image before judgment 5 | - | - | 2,157 | 11.2 |
| the end | 691 | 1,052 | 2,058 | 10.7 |
| highest | 775 | 1,118 | 2,369 | 12.3 |

There are two parts. Reading the plans adds 560 MiB at 192 units, 2.9 MiB per unit. Then **every judgment with its image adds 245 to 325 MiB at 192 units**, about 1.5 MiB per unit, and none of it comes back. The highest value is reached while the list is made, at the end of the run.

Which structure holds it was read from the code and not measured (no heap profile). After the plans it is what the loop collects from all units: the offers of every reader at every site (`judge_sites::Offers`), the ladders of all sites, and the input files of each unit. For each judgment, `Search::cache` keeps the whole `Judgment` until the search ends. Its `Measured` holds a full copy of the ladders of **all** sites (`Frame::capture`), the image and all rejection rows, although a trial changes few sites. A part can also be freed memory that the allocator keeps, from the maps of `cover_records::kept`.

So the memory grows with units x judgments, and a run with more judgments than these needs more than the 45 to 144 GiB named above at 7,600 units.

## The `stay` line

The step in question is `Offers::recheck_definitions` -> `recheck_readers` (`judge_sites.rs`), called by `Engine::rechecked` (`sweep/control/prepare.rs`). In a real run of several thousand units it was seen on one core for hours.

**With 48 units and `stay llvm::rotl`** (declared in `llvm/ADT/bit.h`, which 35 of the 48 units read): readers read again **0**; wall and CPU of the step **0**; its share **0 %**. The run is the same as the one without the line: wall 276 s against 270, alone 16.1 s against 15.8, 4 judgments, 1,903 moving units in both plans. This name already stays without the line, because something that stays depends on it.

So four names that do move without a line were tried, on 8 units spread over the first 192: `llvm::alignTo`, `llvm::Align`, `llvm::isa`, `llvm::format`. The first two were stopped after their first judgment, the other two ran to their end. The step did not run in any of them.

*Why, by reading:* a `stay` line is applied when the plan is made. The entity is then not a mover at all, and the search never has to keep it back. `Engine::rechecked` runs only if the **search** keeps a mover back: `applied` in `prepare` is the pins and withdrawals of the search and the movers whose places it leaves as written (`base_only`), or all movers if the edit set is empty. None of these happened here, with or without a line. A run that measures this step needs a section in which the search holds something back; the tool has no option that forces it.

*What it would cost, an estimate:* each affected reader that has an offer with a definition set is parsed by `slip_kiln::parse_observer_with`, one after the other. The plain map of these units, which also is one parse and a little more, needs 2.8 s per unit on one of 8 busy CPUs (67.4 s x 8 / 192). `prepare` runs once per image, and nothing of the last recheck is kept for the next image. For 7,600 units, if all are affected: 2.8 s x 7,600 = 5.9 hours **per image**, and 47 hours for 8 images as in these runs. This is an upper limit by the number of readers. No other step of the top process found here comes near that.

**Other serial steps of the top process that grow with the units**, by share at 192: `cover_records::kept` (28 %), the reducer in `Projection::edits` (11 %; it can use threads, but gets one unless the run is given `--jobs`), the rest of `Projection::build`, the loop that reads the plans, the loop in `verify_pass` that reads the verdict and the map of every unit after each judgment, `Coordinator::check_shard`, `Basis::pre_image_gaps` (reads two shards per unit), the folds after the two surveys, and `placement::Report::prepare`.

## (e) What was not done

- The section is `llvm` -> `mason` with an empty destination. The sections `clang` -> `llvm` need more than 10 times the worker time per unit: a trial of 8 units of `clang-tooling` was stopped after 31 minutes. Three sizes of it did not fit. The steps of the top process are the same code, but a full destination has more names per unit.
- `recheck_definitions` was not measured, only estimated (above).
- No heap profile, so (d) names the structures from the code.
- The 8 images per run are few. How many images a run of several thousand units builds was not measured, and all hours above assume that it is the same number.
- One run per size, so there is no spread. The growth of the last doubling depends on which units were added, so it is not a law for 7,600.
- The three sizes take the first units of the section, and these are smaller than the 192 that follow. A choice spread over the section would have been the better base for the exponents.

## The scripts

`run.sh` runs one size with the profiler and the watcher (`watch-top.py`), `steps.py` makes the tables of steps and functions of one run, `growth.py` compares runs, and `watch-threads.py` lists the threads that the top process starts, for parses that the profiler does not follow.
