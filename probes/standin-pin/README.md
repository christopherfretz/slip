# The `clang` -> `llvm` stand-in at main and at the new front-end pin (WP-816)

Notes and logs of a measurement. No product code. Local prefixes in the logs are replaced by names: `ROOT` (the tree with
`src/` and `build/`), `WORK` (database, owned files, policy), `RUNS`, `CHECKOUTS`, `WORKAREA`, `WORKSPACE`.

Labels of every figure: x86_64, C++17, clang level 19 (`clang++-19` in the database), libstdc++ 14.2.0, closed world, engine
(`--judged-control`), destination full. Machine: 8 CPUs, 12 GiB memory limit, no swap, `-j 4` passed to `slip migrate run`.

| | Slip | front end |
|---|---|---|
| tool A | main `4a14071977ad4e39302b62c7be1586e34714d39b` | `3c6aabacdcc87e245ea64f7d5f2499670f90f05a` |
| tool B | `work/802-pin` `aa853d340cab036086a6dea4accd0282b77d91be` | `c8b9d3935437eccf94899b4756f5482271922a0c` |

How the short runs are bounded: the command has `--judge-rounds 40`; the run gets SIGTERM when judgment 9 begins, so judgments
1 to 8 are complete. A budget of 8 would not give the same plans: with few judgments left the engine keeps whole files
(`crates/slip_cli/src/migrate_run/sweep/control/stay.rs`, `left < 2 * before`).

## Step 1, set-up

- 1,124 objects built, 104 units, 283 + 35 = 318 owned files, the same list as `probes/standin-clang-llvm`.
- Unmoved `BasicTests`: 84 listed, 81 passed, 0 failed, 3 skipped (`setup/ref-list.txt`, `setup/ref-run.txt`).
- No module or PCH flag in the database.
- Cost, from `setup/time-*.txt`. The job slots were shared with the build of the tools, so elapsed is longer than alone.

| | CPU (user + system) | Elapsed |
|---|---|---|
| copy of the source | 3.6 s | 3.6 s |
| cmake | 23.3 s | 26 s |
| `make BasicTests` | 2,766 s | 12 min 18 s |

- Disk: `src/` 2.0 GiB, `build/` 393 MiB.

## Step 2, run A-short (tool A, `-j 4`)

Command: `tools/run-standin.sh a-short <tool A> 8`. Ended by SIGTERM while plan 5 was being computed, after judgment 8 was complete
(104 shards and its round file). No `slip` process was left, no job slot lost (`a-short/end-reason`).

`a-short/count_accepted.txt`; accepted = verified + by outcome:

| Judgment | Plan | Stays in the plan | Verified | By outcome | Accepted | Rejected | Not parsed |
|---|---|---|---|---|---|---|---|
| 1 | 1 | 0 | 1 | 7 | 8 | 4 | 92 |
| 2 | 1 | 0 | 5 | 13 | 18 | 42 | 44 |
| 3 | 2 | 3 | 1 | 8 | 9 | 22 | 73 |
| 4 | 2 | 3 | 5 | 13 | 18 | 82 | 4 |
| 5 | 3 | 34 | 1 | 8 | 9 | 8 | 87 |
| 6 | 3 | 34 | 5 | 13 | 18 | 17 | 69 |
| 7 | 4 | 89 | 1 | 10 | 11 | 12 | 81 |
| 8 | 4 | 89 | 5 | 15 | 20 | 14 | 70 |

- Plan 1 proposes every owned unit: `stay-explain.1` is empty and `kept` is 0. The number of units is not in a stopped run's output
  (it is in the summary, which only a run that ends writes).
- `a-short/places.txt`: rejected readers by place of their not-waived rows, per judgment. `a-short/rows.json.gz`: every reader.
- The reference's 38 of 104 is of a trial build that is not on main (`wip/tool-f7`, `probes/standin-clang-llvm`), so it is not a figure of main.
- Cost (`a-short/time.txt`): 9,517 s CPU, 40 min 50 s elapsed. Judgment 1 began after 9 min 21 s (`a-short/judgment-start.tsv`).
  Memory (`a-short/memory.tsv`, every 5 s): coordinator 1.3 GiB at most, largest worker 1.2 GiB, all together 3.9 GiB. Store 1.3 GiB, round files 295 MiB.
