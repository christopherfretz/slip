# The stand-in with the trial switch for friend lines (WP-827)

One short run of the move of clang's `Basic` library from `clang` to `llvm` (104 readers)
with `SLIP_TRIAL_FRIEND_LINES=1`. It is stopped with SIGTERM when judgment 9 begins. The
reference without the switch is `a-short/` of the branch `probes/standin-pin`, commit
b8592d8a7a79. It was not run again.

- `side-by-side.txt`: the counts per judgment of both runs, and the stays by reason.
- `short-on/`: the logs, the counts and one `stay-explain.<plan>` per plan.
- `tools/`: the scripts. `run-standin.sh` has the whole command.

The command has `--judge-rounds 40`, as the reference has: with a budget of 8 the engine
holds whole files as the budget runs out, which gives other plans. Judgment 9 in the
counts is the part of it that was done when the run was stopped.

Local paths are replaced by `ROOT`, `WORK`, `RUNS`, `TOOL`, `WORKSPACE` and `FIXED`.
