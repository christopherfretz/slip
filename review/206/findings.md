# WP-206 independent review: findings (PR #36, head `39c7ebf9`)

Reviewer: Opus, 2026-11-29. Worktree `slip/.worktrees/rev-206` at `39c7ebf9`, kiln submodule at `040bc36bf`. Probes and logs are in `.build/review-206/zz_*`. `git status --short` is clean at the end.

## Verdict

**I found no wrong-answer.** Every failure I could inject failed the step and named the binary: a non-zero exit, SIGSEGV, SIGABRT, SIGKILL and SIGTERM, a kill by capped-run's RSS cap (137), a SIGSEGV under capped-run (139), a missing binary, one that is not executable, and one that is busy (`ETXTBSY`). Both paths run the same binaries with the same per-binary test counts as `cargo test`. The parser matches Python's `json` exactly on the real streams.

It should not merge as is, for three reasons:
- **MF1:** under the shared FIFO the runner runs up to 17 binaries at once, not 4.
- **MF2:** it leaks jobserver tokens when it is interrupted.
- **MF3:** the run passes with whatever the parser found, zero binaries included, and five of my mutants survive, two of them "runs fewer tests".

## Must-fix

**MF1. Concurrency is up to 17 binaries, not 4, on our host** (`xtask/src/test_runner.rs:395-405`, `xtask/src/ci.rs:269`).
- With a jobserver, `resolve_pool` sets the cap to `available_cores()`, which is 24 here. The FIFO's 16 tokens plus the implicit one are then the only bound.
- Probe P7 (a private FIFO with 16 tokens): `cap=24`, 17 binaries at once.
- The real `test` step with 8 shared tokens idle: the sampler saw up to 11 test processes at once.
- The handback's 5.73 GiB peak was measured with a private 3-token FIFO (N = 4). That is not how our gate runs.
- The brief's `SLIP_CI_JOBS` (default `min(cpus, 4)`) does not exist in the code. Without a jobserver the default is cores/4, which is 6 here.
- The risk: the 16 GiB cgroup is shared by the coordinator and up to 8 subagents. Kiln-step binaries peak at about 1.4-1.5 GiB each, and each one has a 6 GiB cap of its own. 17 × 8 libtest threads also oversubscribe the CPU against one token each.
- **Fix:** `N = min(SLIP_CI_JOBS (default 4), memory.max / per-binary budget)`, with the jobserver as an extra limit only. Print N in the step header, and re-measure the peak with the shared FIFO at the chosen N.

**MF2. Jobserver tokens leak on SIGTERM/SIGINT** (`run_binaries`; no signal path).
- Probe P8: a private FIFO with 4 tokens and 4 binaries running. One binary sends SIGTERM to the runner process. Afterwards the FIFO holds **1** token, so 3 leaked.
- The gate is interrupted routinely (operator Escape, tool timeouts). During the roughly 5-minute kiln test phase it holds up to 16 bytes of `/run/slip/jobserver.fifo` for every agent. On main, `cargo test` held no FIFO tokens while tests ran.
- **Fix:** install the product's `slip_exec::signals` path (kill the children, then `jobserver::release_all()`), or stop taking FIFO tokens for test binaries (a fixed N, see MF1).

**MF3. The binary set fails open** (`ci.rs:248`, `test_runner.rs:145-149`, `ci.rs:370`).
- The step passes with whatever `parse_cargo_messages` returned. `xtask/tests/ci.rs:138` even asserts `test: ok (Ts; 0 binaries)`.
- A `{` line that fails to parse is skipped silently. So is a `compiler-artifact` that is missing a field. The error from `read_to_end` is ignored, and a failing `cargo metadata` falls back to defaults.
- Mutant M6 (skip binaries that have no times entry) survives all of `cargo test -p xtask`. So does M10 (`specs.pop()`). Nothing checks that what ran is what `cargo test` would run.
- Today the parser is exact: 83/83 and 77/77, identical to Python on the real streams. So this is not a wrong answer now, but a gate must fail closed.
- **Fix:**
  - Fail the step on any `{` line that will not parse, and on any test artifact with a missing field.
  - Cross-check against `cargo metadata`: every target with `test: true` in the selected packages appears exactly once.
  - Assert `results.len() == specs.len()`, and `> 0` when such targets exist.
  - Add tests that kill M6 and M10.

## Should-fix

**SF1. The spawn-failure and runner paths are untested; the runner fails open.**
- M8 (a spawn error counted as success) and M12 (runner = `None`, so binaries run outside `capped-run.sh`) both survive. The current code is right: P3 shows missing, EACCES and ETXTBSY all fail and are named.
- `resolve_runner` (`test_runner.rs:446`) returns `None` without a word if `rustc -vV` fails or the triple differs. Runners set in `.cargo/config.toml` are ignored.
- **Fix:** add tests for both mutants. Warn, or fail, when some `CARGO_TARGET_*_RUNNER` is set but none resolved. Name the runner in the step header.

**SF2. Dropping `env_remove` at exec goes unnoticed** (M13 survives; `test_runner.rs:696-698`).
- The real path does strip the variables. With `SLIP_DIGEST_ONLY` and `SLIP_TEST_THREADS` set in the shell, 0 of 75 binaries saw them.
- This gap already existed on main at the cargo level; it now exists in two places. A stray `SLIP_DIGEST_ONLY` narrows the pair tests, so the gate would run fewer tests and still say ok.
- **Fix:** add a test that runs one binary with these variables in the parent environment.

**SF3. Signals are never named in the real gate.**
- `capped-run.sh` turns a signal into exit 128+n. P4 under the runner shows `exited with status 137` (an RSS kill) and `139` (SIGSEGV). WP deliverable 1 asks for the signal's name.
- **Fix:** when a runner is in use, decode a status above 128 as a possible signal. Or have `capped-run.sh` re-raise the signal.

**SF4. Pipes wait for EOF, so an orphaned grandchild stalls the gate** (`execute_one`, `cmd.output()`, `test_runner.rs:702`).
- Probe P10: the binary `sleep 6 &; exit 0` exited at once, but `run_binaries` returned only after **6.0 s**. Under `cargo test` the output was inherited, so a leaked worker never stalled the gate.
- With output buffered and no progress lines, such a stall prints nothing.
- **Fix:** send stdout/stderr to files (under the target dir), wait on the child, and print a periodic "still running: …" line.

**SF5. The runtime environment differs from Cargo's** (`build_specs`, `test_runner.rs:305-355`). These are the variables that differ, from per-binary env dumps on both paths:
  - Build-script `cargo:rustc-env` values are missing. `SLIP_KILN_PIN` is set by cargo in all 12 slip_kiln binaries and absent under xtask.
  - xtask sets variables that cargo does not set at runtime:
    - `CARGO_CRATE_NAME` (in all binaries);
    - `CARGO_TARGET_TMPDIR` (in integration tests);
    - `CARGO_BIN_EXE_*` (in unit-test binaries).
- No test reads any of these at runtime today (grep), so no verdict changes.
- These are the same on both paths: cwd, argv, `RUST_TEST_THREADS`, `SLIP_TEST_ROOT`, `OUT_DIR`, `CARGO_MANIFEST_DIR` and all `CARGO_PKG_*`.
- **Fix:** take `env` from the `build-script-executed` messages, and drop the extra variables (or document them).

## Notes

- **N1. No timeout,** the same as `cargo test`. A hung binary hangs the gate and never passes it. capped-run's "starter gone" kill still works, because its starter is now xtask.
- **N2. Exit 0 with `test result: FAILED` printed passes** (P2). That is identical to `cargo test`, which also judges by exit status alone. libtest exits 101 on any failure.
- **N3. stdin is null** (`output()`), where cargo inherited it. No test reads stdin.
- **N4. The isolation shards no longer take jobserver tokens.** On main the test did `Pool::from_env()` and `acquire()` per group, on at most 4 threads. Now up to `RUST_TEST_THREADS=8` shards run per binary, outside the jobserver. `ranges` likewise went from `test_threads()` (at most 4) to 8. This costs CPU only.
- **N5. `s12_a_trip_at_load_is_the_hosts_limit` (`stack.rs:200`) now trips on the first guard check, whatever the input.**
  - Its guard is 1 MiB, equal to `RED_ZONE`, and the guard trips when less than `RED_ZONE` is left.
  - It still tests that a trip at load is classified `host-failure`: mutant S2 is killed.
  - It no longer shows that `<slip/meta.h>` overflows a small stack. Fix the comment.
- **N6. The pitfalls `ETXTBSY` fix is real.**
  - The `--probe` loop waits out the window in which a sibling thread's forked child still holds the inherited write descriptor.
  - Once one exec succeeds, no writer can come back: ours is closed, and the descriptor is `O_CLOEXEC`.
  - The `rename` adds nothing, because it is the same inode, and the comment's "atomic" overstates it.
  - It fails closed after 2 s.
- **N7. D3 checked:** with opt-level 1, the dependencies keep `debug_assertions` and `overflow_checks` on. The JSON profiles show this for all 16 kiln and 7 third-party artifacts; workspace crates stay at opt-level 0. `profile.harness` inherits from release and is not affected.
- **N8. Pre-existing, same on both paths:** `capped-run.sh` exempts `xtask-*` by basename, so xtask's own unit-test binaries run without the RSS cap.
- **N9. Stack recalibration checked at opt-level 0** (dependencies at opt-level 0 via `--config`): `a_tripped_guard_is_seen_before_a_run_and_retires` passes (3.0 s), and `stack.rs` gives 4 passed, 1 ignored (67.8 s). The tests cannot pass vacuously: mutants S1 and S2 are killed, and the lib test asserts `session.stack_exhausted()` directly.
- **N10. Sharding (D2) is sound.**
  - The coverage assertions catch a dropped shard, a duplicated index, a hash that empties a shard, and K = 17 with only 16 tests.
  - The assignment is FNV-1a over the `/`-separated relative path, or the group's first case name, so it is the same on every machine.
  - Correctness does not depend on it anyway: the union is checked against the unsharded walk.

## Equivalence (reproduced)

The method:
- I built the head with `cargo test --no-run --message-format=json-render-diagnostics` for both package sets.
- I ran `cargo xtask ci --step test` and `--step kiln`, and plain `cargo test` for the same package sets.
- All four went through a logging runner (`zz_runner.sh`). For every binary it dumps cwd, argv and env, then runs `--list` and `--list --ignored` under `capped-run.sh` instead of the tests.

| Step | Binaries: xtask / cargo | Tests listed (incl. ignored) | Per-binary count diffs | Matches handback |
|---|---|---|---|---|
| `test` | 77 / 77 (75 logged; xtask's lib and main binaries bypass any runner by basename on both paths) | 1,374 (1,372 run, 2 ignored) | 0 | yes (1,372 passed, 2 ignored) |
| `kiln` | 83 / 83 | 2,441 | 0 | yes (2,417 passed, 24 ignored) |

From main to head, the binary set is identical apart from the new `xtask/tests/test_runner.rs`; no target was added to or removed from any Cargo.toml. Test counts change only in these binaries:

| Binary | Tests on main | Tests on head |
|---|---|---|
| `ranges` | 36 | 52 (one test replaced by 16 shards, plus the coverage test) |
| `isolation` | 1 | 17 |
| `xtask/tests/ci.rs` | 12 | 13 |
| `test_runner` | none (new) | 6 |

Three more checks:
- The `harness = false` target `slip_script/tests/api` is included (176+3).
- No `--ignored` set and no feature is dropped.
- Doc tests run through `cargo test --doc` with the same `-p` set. On main they ran only if every binary passed; now they always run.

The per-binary table is in the appendix below.

## Mutation table

Each mutant was applied alone and reverted with `git checkout`. For xtask mutants I ran all of `cargo test -p xtask`; for the D and S mutants, the named test binaries.

| # | Mutation | Result | Killing test(s) |
|---|---|---|---|
| M1 | `ok: failures.len() < results.len()` (claimed) | killed | `wp206_failing_binary_fails_step_and_runs_remaining`, `wp206_scheduler_respects_…`, `wp206_verdict_is_order_independent_…` |
| M2 | `max_parallel = total` (claimed) | killed | `wp206_scheduler_respects_max_concurrency_and_jobserver_tokens` |
| M3 | drop `shard_15` from `ranges` (claimed) | killed | `s5_4_…_shards_cover_all` (3199 vs 3405) |
| M4 | `doc_ok = true` (claimed) | killed | `wp206_doc_tests_are_run_and_failure_fails_step`, `s2_binary_runs_cargo_steps`, `s2_full_gate_order` |
| M5 | a signal exit counted as success | killed | `wp206_signal_killed_binary_fails_step_and_names_signal` |
| M6 | skip binaries with no times entry | **survived** | none |
| M7 | parser drops `lib` unit-test artifacts | killed | `wp206_artifact_parser_picks_exact_test_executables` |
| M8 | spawn error counted as success | **survived** | none |
| M10 | drop one binary (`specs.pop()`) | **survived** | none |
| M12 | runner never resolved (binaries run uncapped) | **survived** | none |
| M13 | `env_remove` not applied at exec | **survived** | none |
| D1 | duplicate shard index in `ranges` (15 to 14) | killed | `…_shards_cover_all` ("more than one shard") |
| D2 | hash `% (K-1)`, so shard 15 is empty | killed | `…_shards_cover_all` ("shard is empty") |
| D3 | `PAIR_SHARDS = 17`, but only 16 tests | killed | `…_shards_cover_all` (3207 vs 3405) |
| D4 | drop isolation `shard_07` | killed | `s2_4_rule3_s2_7_isolation_shards_cover_all_groups` (136 vs 145) |
| D5 | duplicate isolation index | killed | same ("more than one shard") |
| S1 | run-trip classification off (`if false && stack_exhausted`) | killed | `stack.rs::s2_5_rule5_a_trip_in_a_run_is_a_host_failure_and_retires` |
| S2 | load trip mapped to `transform-compile` | killed | `stack.rs::s12_a_trip_at_load_is_the_hosts_limit` |

## Timing (light)

- `cargo xtask ci --step test`, warm, on the real runner: **24.4 s** and 26.2 s (77 binaries, longest `order` at 17-18 s).
- Peak process-tree RSS was 1.0 GiB, with up to 11 test processes at once while 8 shared tokens were idle.
- The `kiln` step was not timed: it ran only with `--list`, in 66.6 s including clippy.
- The head's test build from clean, with the shared jobserver, took 2m04s for the kiln packages.

## Appendix: per-binary equivalence

#### `test` step (xtask path vs `cargo test` path, both through the logging runner)

| Binary (source) | xtask: listed / ignored | cargo test: listed / ignored |
|---|---|---|
| `crates/slip_apply/src/lib.rs` | 4 / 0 | 4 / 0 |
| `crates/slip_apply/tests/compose.rs` | 15 / 0 | 15 / 0 |
| `crates/slip_apply/tests/patch.rs` | 10 / 0 | 10 / 0 |
| `crates/slip_apply/tests/splice.rs` | 9 / 0 | 9 / 0 |
| `crates/slip_apply/tests/write.rs` | 50 / 0 | 50 / 0 |
| `crates/slip_cdb/src/lib.rs` | 0 / 0 | 0 / 0 |
| `crates/slip_cdb/tests/check.rs` | 10 / 0 | 10 / 0 |
| `crates/slip_cdb/tests/database.rs` | 24 / 0 | 24 / 0 |
| `crates/slip_cdb/tests/normalise.rs` | 56 / 0 | 56 / 0 |
| `crates/slip_cdb/tests/one_spelling.rs` | 3 / 0 | 3 / 0 |
| `crates/slip_cdb/tests/plan.rs` | 19 / 0 | 19 / 0 |
| `crates/slip_cdb/tests/split.rs` | 15 / 0 | 15 / 0 |
| `crates/slip_exec/src/lib.rs` | 17 / 0 | 17 / 0 |
| `crates/slip_exec/tests/admission.rs` | 21 / 0 | 21 / 0 |
| `crates/slip_exec/tests/jobserver.rs` | 13 / 0 | 13 / 0 |
| `crates/slip_exec/tests/objects.rs` | 19 / 0 | 19 / 0 |
| `crates/slip_exec/tests/pool.rs` | 21 / 0 | 21 / 0 |
| `crates/slip_exec/tests/process.rs` | 12 / 0 | 12 / 0 |
| `crates/slip_exec/tests/signals.rs` | 9 / 0 | 9 / 0 |
| `crates/slip_exec/tests/store.rs` | 30 / 0 | 30 / 0 |
| `crates/slip_exec/tests/worker.rs` | 22 / 0 | 22 / 0 |
| `crates/slip_model/src/lib.rs` | 9 / 0 | 9 / 0 |
| `crates/slip_model/tests/blake3.rs` | 7 / 0 | 7 / 0 |
| `crates/slip_model/tests/container.rs` | 19 / 0 | 19 / 0 |
| `crates/slip_model/tests/declared.rs` | 33 / 0 | 33 / 0 |
| `crates/slip_model/tests/edits.rs` | 54 / 0 | 54 / 0 |
| `crates/slip_model/tests/edits_properties.rs` | 4 / 0 | 4 / 0 |
| `crates/slip_model/tests/editset.rs` | 44 / 0 | 44 / 0 |
| `crates/slip_model/tests/editset_properties.rs` | 6 / 0 | 6 / 0 |
| `crates/slip_model/tests/formats.rs` | 48 / 0 | 48 / 0 |
| `crates/slip_model/tests/found.rs` | 13 / 0 | 13 / 0 |
| `crates/slip_model/tests/json.rs` | 33 / 0 | 33 / 0 |
| `crates/slip_model/tests/keys.rs` | 27 / 0 | 27 / 0 |
| `crates/slip_model/tests/landings.rs` | 4 / 0 | 4 / 0 |
| `crates/slip_model/tests/negatives.rs` | 7 / 0 | 7 / 0 |
| `crates/slip_model/tests/ownership.rs` | 8 / 0 | 8 / 0 |
| `crates/slip_model/tests/relaxed.rs` | 6 / 0 | 6 / 0 |
| `crates/slip_model/tests/sections.rs` | 56 / 0 | 56 / 0 |
| `crates/slip_model/tests/token_use.rs` | 2 / 0 | 2 / 0 |
| `crates/slip_model/tests/watched_rows.rs` | 2 / 0 | 2 / 0 |
| `crates/slip_model/tests/wire.rs` | 14 / 0 | 14 / 0 |
| `crates/slip_reduce/src/lib.rs` | 6 / 0 | 6 / 0 |
| `crates/slip_reduce/tests/groups.rs` | 7 / 0 | 7 / 0 |
| `crates/slip_reduce/tests/memory.rs` | 5 / 2 | 5 / 2 |
| `crates/slip_reduce/tests/order.rs` | 2 / 0 | 2 / 0 |
| `crates/slip_reduce/tests/pieces.rs` | 23 / 0 | 23 / 0 |
| `crates/slip_reduce/tests/reduce.rs` | 58 / 0 | 58 / 0 |
| `crates/slip_reduce/tests/window.rs` | 13 / 0 | 13 / 0 |
| `crates/slip_spelling/src/lib.rs` | 0 / 0 | 0 / 0 |
| `crates/slip_spelling/tests/disk.rs` | 5 / 0 | 5 / 0 |
| `crates/slip_spelling/tests/walk.rs` | 27 / 0 | 27 / 0 |
| `crates/slip_verify/src/lib.rs` | 0 / 0 | 0 / 0 |
| `crates/slip_verify/tests/agreement.rs` | 41 / 0 | 41 / 0 |
| `crates/slip_verify/tests/compare.rs` | 64 / 0 | 64 / 0 |
| `crates/slip_verify/tests/conclude.rs` | 16 / 0 | 16 / 0 |
| `crates/slip_verify/tests/groups.rs` | 3 / 0 | 3 / 0 |
| `crates/slip_verify/tests/ownership.rs` | 7 / 0 | 7 / 0 |
| `crates/slip_verify/tests/rebuilt.rs` | 6 / 0 | 6 / 0 |
| `crates/slip_verify/tests/relaxed.rs` | 14 / 0 | 14 / 0 |
| `crates/slip_verify/tests/run.rs` | 36 / 0 | 36 / 0 |
| `crates/slip_verify/tests/spelling.rs` | 13 / 0 | 13 / 0 |
| `xtask/src/bin/fake-slip.rs` | 0 / 0 | 0 / 0 |
| `xtask/tests/census.rs` | 13 / 0 | 13 / 0 |
| `xtask/tests/ci.rs` | 13 / 0 | 13 / 0 |
| `xtask/tests/corpus.rs` | 11 / 0 | 11 / 0 |
| `xtask/tests/corpus_rename.rs` | 26 / 0 | 26 / 0 |
| `xtask/tests/demo.rs` | 24 / 0 | 24 / 0 |
| `xtask/tests/fscheck.rs` | 6 / 0 | 6 / 0 |
| `xtask/tests/invariants.rs` | 26 / 0 | 26 / 0 |
| `xtask/tests/jobserver.rs` | 13 / 0 | 13 / 0 |
| `xtask/tests/lint.rs` | 22 / 0 | 22 / 0 |
| `xtask/tests/perf.rs` | 26 / 0 | 26 / 0 |
| `xtask/tests/test_runner.rs` | 6 / 0 | 6 / 0 |
| `xtask/tests/transform.rs` | 45 / 0 | 45 / 0 |
| `xtask/tests/wp.rs` | 4 / 0 | 4 / 0 |

#### `kiln` step (xtask path vs `cargo test` path, both through the logging runner)

| Binary (source) | xtask: listed / ignored | cargo test: listed / ignored |
|---|---|---|
| `crates/slip_cli/src/lib.rs` | 30 / 0 | 30 / 0 |
| `crates/slip_cli/src/main.rs` | 0 / 0 | 0 / 0 |
| `crates/slip_cli/tests/args.rs` | 21 / 0 | 21 / 0 |
| `crates/slip_cli/tests/cli.rs` | 18 / 0 | 18 / 0 |
| `crates/slip_cli/tests/declare.rs` | 42 / 0 | 42 / 0 |
| `crates/slip_cli/tests/identifier_obligation.rs` | 2 / 0 | 2 / 0 |
| `crates/slip_cli/tests/image.rs` | 12 / 0 | 12 / 0 |
| `crates/slip_cli/tests/locate.rs` | 8 / 0 | 8 / 0 |
| `crates/slip_cli/tests/names_relocation.rs` | 2 / 1 | 2 / 1 |
| `crates/slip_cli/tests/negatives_cost.rs` | 1 / 1 | 1 / 1 |
| `crates/slip_cli/tests/ownership_fold.rs` | 9 / 0 | 9 / 0 |
| `crates/slip_cli/tests/ownership_observers.rs` | 41 / 0 | 41 / 0 |
| `crates/slip_cli/tests/pitfalls.rs` | 21 / 0 | 21 / 0 |
| `crates/slip_cli/tests/rebuilt.rs` | 23 / 1 | 23 / 1 |
| `crates/slip_cli/tests/rename.rs` | 48 / 0 | 48 / 0 |
| `crates/slip_cli/tests/stages.rs` | 43 / 0 | 43 / 0 |
| `crates/slip_cli/tests/tasks.rs` | 32 / 0 | 32 / 0 |
| `crates/slip_cli/tests/verify.rs` | 48 / 0 | 48 / 0 |
| `crates/slip_cli/tests/verify_job.rs` | 160 / 0 | 160 / 0 |
| `crates/slip_cli/tests/verify_overlay.rs` | 2 / 0 | 2 / 0 |
| `crates/slip_digest/src/lib.rs` | 358 / 4 | 358 / 4 |
| `crates/slip_digest/tests/api_keys.rs` | 28 / 0 | 28 / 0 |
| `crates/slip_digest/tests/demand.rs` | 7 / 0 | 7 / 0 |
| `crates/slip_digest/tests/determinism.rs` | 9 / 0 | 9 / 0 |
| `crates/slip_digest/tests/differ.rs` | 7 / 0 | 7 / 0 |
| `crates/slip_digest/tests/dynamic_exception_cxx14.rs` | 8 / 0 | 8 / 0 |
| `crates/slip_digest/tests/emitted.rs` | 7 / 0 | 7 / 0 |
| `crates/slip_digest/tests/equal.rs` | 7 / 0 | 7 / 0 |
| `crates/slip_digest/tests/expr_chains.rs` | 10 / 0 | 10 / 0 |
| `crates/slip_digest/tests/indeterminate.rs` | 7 / 0 | 7 / 0 |
| `crates/slip_digest/tests/inert.rs` | 8 / 0 | 8 / 0 |
| `crates/slip_digest/tests/ledger_facts.rs` | 38 / 0 | 38 / 0 |
| `crates/slip_digest/tests/local_chains.rs` | 10 / 0 | 10 / 0 |
| `crates/slip_digest/tests/map.rs` | 20 / 0 | 20 / 0 |
| `crates/slip_digest/tests/names.rs` | 11 / 0 | 11 / 0 |
| `crates/slip_digest/tests/ns_found.rs` | 5 / 0 | 5 / 0 |
| `crates/slip_digest/tests/ns_holds_order.rs` | 3 / 0 | 3 / 0 |
| `crates/slip_digest/tests/ns_views_order.rs` | 2 / 0 | 2 / 0 |
| `crates/slip_digest/tests/one_spelling.rs` | 2 / 0 | 2 / 0 |
| `crates/slip_digest/tests/operands.rs` | 7 / 0 | 7 / 0 |
| `crates/slip_digest/tests/records.rs` | 13 / 0 | 13 / 0 |
| `crates/slip_digest/tests/relaxed.rs` | 12 / 0 | 12 / 0 |
| `crates/slip_digest/tests/resolved.rs` | 8 / 0 | 8 / 0 |
| `crates/slip_digest/tests/rule_use.rs` | 9 / 0 | 9 / 0 |
| `crates/slip_digest/tests/rules.rs` | 21 / 0 | 21 / 0 |
| `crates/slip_digest/tests/runner.rs` | 26 / 0 | 26 / 0 |
| `crates/slip_digest/tests/spelling.rs` | 97 / 1 | 97 / 1 |
| `crates/slip_digest/tests/stmt_chains.rs` | 9 / 0 | 9 / 0 |
| `crates/slip_digest/tests/tables.rs` | 30 / 0 | 30 / 0 |
| `crates/slip_digest/tests/trace.rs` | 24 / 0 | 24 / 0 |
| `crates/slip_digest/tests/written_on_off.rs` | 8 / 0 | 8 / 0 |
| `crates/slip_kiln/src/lib.rs` | 32 / 1 | 32 / 1 |
| `crates/slip_kiln/tests/check.rs` | 11 / 0 | 11 / 0 |
| `crates/slip_kiln/tests/lookups.rs` | 38 / 0 | 38 / 0 |
| `crates/slip_kiln/tests/one_spelling.rs` | 7 / 0 | 7 / 0 |
| `crates/slip_kiln/tests/overlay.rs` | 10 / 0 | 10 / 0 |
| `crates/slip_kiln/tests/parse.rs` | 38 / 1 | 38 / 1 |
| `crates/slip_kiln/tests/ranges.rs` | 52 / 1 | 52 / 1 |
| `crates/slip_kiln/tests/scan.rs` | 24 / 0 | 24 / 0 |
| `crates/slip_kiln/tests/session.rs` | 24 / 0 | 24 / 0 |
| `crates/slip_kiln/tests/sites.rs` | 47 / 0 | 47 / 0 |
| `crates/slip_kiln/tests/snippet.rs` | 14 / 0 | 14 / 0 |
| `crates/slip_kiln/tests/written.rs` | 50 / 0 | 50 / 0 |
| `crates/slip_refactor/src/lib.rs` | 8 / 0 | 8 / 0 |
| `crates/slip_refactor/tests/rename.rs` | 84 / 2 | 84 / 2 |
| `crates/slip_script/src/lib.rs` | 17 / 0 | 17 / 0 |
| `crates/slip_script/tests/api.rs` | 179 / 179 | 179 / 179 |
| `crates/slip_script/tests/budgets.rs` | 19 / 1 | 19 / 1 |
| `crates/slip_script/tests/contexts.rs` | 5 / 0 | 5 / 0 |
| `crates/slip_script/tests/demo.rs` | 1 / 0 | 1 / 0 |
| `crates/slip_script/tests/effects.rs` | 43 / 0 | 43 / 0 |
| `crates/slip_script/tests/entry.rs` | 8 / 0 | 8 / 0 |
| `crates/slip_script/tests/examples.rs` | 3 / 0 | 3 / 0 |
| `crates/slip_script/tests/header.rs` | 12 / 0 | 12 / 0 |
| `crates/slip_script/tests/identity.rs` | 7 / 0 | 7 / 0 |
| `crates/slip_script/tests/isolation.rs` | 17 / 0 | 17 / 0 |
| `crates/slip_script/tests/script_runner.rs` | 24 / 0 | 24 / 0 |
| `crates/slip_script/tests/stack.rs` | 5 / 1 | 5 / 1 |
| `crates/slip_script/tests/subject_calls.rs` | 86 / 4 | 86 / 4 |
| `crates/slip_script/tests/subject_entities.rs` | 57 / 1 | 57 / 1 |
| `crates/slip_script/tests/subject_keys.rs` | 19 / 0 | 19 / 0 |
| `crates/slip_script/tests/subject_references.rs` | 78 / 1 | 78 / 1 |
| `crates/slip_script/tests/wire.rs` | 48 / 0 | 48 / 0 |
