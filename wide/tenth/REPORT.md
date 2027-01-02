all of clang with 100 added units (1,792 headers, 33 dropped), twenty-three renames, 19 hand edits, tool = tool main c0cc385c619c (+ WP-1135's branch 16183171c7cf, approved) at the landed front end 4e74e6cc8194, 1,342 units: NOT ENDED YET (first version, written at the start of the judgment)

Every figure is `tool main c0cc385c619c (+ WP-1135's branch 16183171c7cf, approved) at the landed front end 4e74e6cc8194`, from ONE run, unless it says otherwise. Machine: AMD EPYC 9555P, 64 CPUs, 125 GiB. The hand edits are not reviewed. A *reading* is what I conclude from code and counts.

## Before the run

- **The check of the tool:** the eighth pass's small program with the array type, through `slip migrate run`: a verdict at the first judgment, **y** (one judgment, published, decided by the records, nothing undecided).
- **The stand-in** is the ninth pass's: twenty renames and nineteen hand edits. All 1,243 entries of its database parse with 0 errors.
- **The three new renames were made before the run, by `slip rename`, and not by the steps file.** A `rename` line in a steps file does not rename. It checks that the rename was made. If not, the run ends with exit 3 and the words: "`rename` in line 1 of the steps file is not applied: `legacy::LiveVariables` is still there; run slip rename --from … --write". So the three were made in one call of `slip rename --renames` over the 22 units that hold them (`rename-three.sh`): accepted, nothing refused, nothing left. They are 199 places (`LiveVariables` 60, `Interpreter` 113, `Dependence` 26) in 189 lines of 19 files, in about four minutes. The steps file keeps the three lines as the run's check.
- **The added units** come from `added-units.py`: one for each header directory of `llvm/include/llvm`, and one for the interpreter's private header. Each parses whole. LLVM's side of the three clashes is in them: `LiveVariables` in `see-CodeGen.cpp`, `Dependence` in `see-Analysis.cpp`, `Interpreter` in `see-private-Interpreter.cpp`. The table and the 33 dropped headers, each with its first error: [`analysis/added-units.md`](analysis/added-units.md).

## (b) The steps so far, beside the ninth pass

**The judgment began at minute 51.3** (the ninth pass: 50.0). All added units are judged with the others: 1,342 readers. `image 1` started from 6,036 edits, as many as in the ninth pass: the added units bring no edit of their own.

| Step | From minute | Wall, s | CPU s a unit | Workers at once | Top process at its end, MiB | Ninth: from minute | Ninth: wall, s | Ninth: CPU s a unit | Wall / ninth |
|---|---|---|---|---|---|---|---|---|---|
| survey | 0.0 | 666 | 30.6 | 64 | 35 | 0.0 | 640 | 31.5 | 1.04 |
| survey, read | 11.1 | 57 | - | - | 657 | 10.7 | 56 | - | 1.02 |
| survey, placements: discover | 12.1 | 175 | 8.0 | 64 | 972 | 11.6 | 171 | 8.4 | 1.02 |
| survey, placements: check | 15.0 | 170 | 7.9 | 64 | 1072 | 14.5 | 165 | 8.2 | 1.03 |
| survey, placements: rediscover | 17.8 | 28 | 7.2 | 64 | 1080 | 17.2 | 27 | 7.1 | 1.04 |
| survey, with placements | 18.3 | 572 | 25.8 | 64 | 1081 | 17.7 | 551 | 26.7 | 1.04 |
| fold 1 | 27.8 | 24 | - | - | 1330 | 26.9 | 23 | - | 1.04 |
| plan, placements: discover | 28.2 | 232 | 10.7 | 64 | 1330 | 27.3 | 230 | 11.4 | 1.01 |
| plan 1 | 32.1 | 653 | 30.0 | 64 | 1351 | 31.1 | 646 | 31.6 | 1.01 |
| plan 1, read | 43.0 | 36 | - | - | 2804 | 41.9 | 36 | - | 1.00 |
| reduce 1 | 43.6 | 35 | - | - | 4016 | 42.5 | 35 | - | 1.00 |
| plain map | 44.2 | 393 | 18.2 | 64 | 3826 | 43.1 | 384 | 19.0 | 1.02 |
| plain map, read 1 | 50.7 | 2 | - | - | 3939 | 49.5 | 2 | - | 1.00 |
| image 1 | 50.8 | 30 | - | - | 7011 | 49.5 | 30 | - | 1.00 |

**State at minute 90 of the run:** 1116 of 1,342 readers have ended, 47 are running. Peaks so far: 10.8 GiB (top process), 59.9 GiB (all processes, sampled).

## (e) The front end's file

`lib/Target/X86/X86RegisterInfo.cpp`: stack overflow **y** at `-O3` after 14 min 43 s and **y** at `-O0` after 14 min 29 s. The evaluator's repeating frames: [`analysis/x86-register-info.md`](analysis/x86-register-info.md).
