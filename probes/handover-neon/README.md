# Experiment Runner Scripts & Hand-Over Index

Reusable runner helpers not otherwise present in the Slip repository or the project recipe:

- `run.sh`: timed wrapper around `cargo xtask corpus target run <target> --keep --verify-timeout 3600` recording commit SHAs, start/end timestamps, stdout/stderr log, and `/usr/bin/time -v` metrics under `$SLIP_WORK_ROOT/runs/`.
- `watch_closure.py`: checkpoint-by-checkpoint watcher for long `cargo xtask corpus target run` jobs with rejected-reader delta alerts, pin-change alerts, single-site tracking (`--track-site`), cascade stop (`SIGTERM` + orphan cleanup), and RSS/checkpoint/judgment safety limits. Reads `$SLIP_WORK_ROOT` and `$SLIP_CORPUS_DIR`.
- `jobserver.sh`: standalone POSIX FIFO jobserver (`serve [SLOTS]`, `status`, `add <N>`) for GNU Make, Cargo, and `slip_exec` on standalone hosts without an external jobserver daemon.

## Populated-destination stand-in (`clang` -> `llvm` on `BasicTests`, 104 units)

The complete stand-in runbook, positive shard-verdict counter, and archived trial artifacts live on branch `probes/standin-clang-llvm` (`90d99e35c5bcd117089170da80122002297e1dc4`):
- `probes/standin-clang-llvm/RUNBOOK.md` (exact CMake configure, `make BasicTests`, 104-unit / 318-owned selection, policy, `slip migrate run` command, measured resource profile & 8-CPU / 12 GiB fit analysis, traps)
- `probes/standin-clang-llvm/count_accepted.py` (positive shard-verdict counter)
- `probes/standin-clang-llvm/wp799-t1-archive/` (`closure-meta.json`, `moves-preprocessed-entity.policy`, `image-jr8.patch`, `had.txt`, `rows.tsv`, `sites.tsv`, logs)
- `probes/standin-clang-llvm/wp799-t4-archive/` (published Trial 4 `final.patch`, `basictests.log`, `summary-meta.json`, `migrate.log`, `trial-rows.txt.gz`)
