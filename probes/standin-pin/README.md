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
