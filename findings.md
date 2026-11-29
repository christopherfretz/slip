# WP-206 FR1 re-check (PR #36, head `e0c6c5f3`, holds main `2400ecec`)

I couldn't save this to `/Volumes/AgentWork/slip-helper/.build/review-206/b/findings.md`: the tool refused, saying subagents return findings as text. The full text is below. Probes and logs are in `/Volumes/AgentWork/slip-helper/.build/review-206/b/zz_probes/` and `zz_logs/`. `/build/slip-helper/zz-206b` (probes, private test roots, target dirs) has been removed. The worktree is clean at `e0c6c5f3` and no probe processes are left.

## Summary
- **No wrong-answer.** I found no way to make the gate pass while a test failed or did not run.
  - **`test` step:** 77 of 77 binaries match `cargo test`, with 0 differences in passed, failed, ignored or measured.
  - **`kiln` step:** 84 of 84 match, with 0 differences. Totals are 2299 passed, 0 failed, 25 ignored. The `api` binary (`harness = false`, no libtest summary) shows the same 176 PASS lines on both paths. Doc tests are 0 on both.
  - **Bad input:** every malformed, truncated or partial input fails the step and names the problem.
- **MF1, MF2 and MF3 are closed** as ruled, for SIGTERM and SIGINT.
- **New must-fix MF-A: the gate is red on our host because a test is not isolated from its environment.** It is the coordinator's failure, and the class is wider than that one test.
- **Should-fix:**
  - **SF-A:** SIGHUP and SIGQUIT are not caught.
  - **SF-B:** a target behind `required-features` gives a false failure.
  - **SF-C:** `SLIP_TEST_RSS_CAP_KB=0` is rejected.
  - **SF-D:** the default per-binary cap doesn't match `env.sh`.
  - **SF-E:** two new defences have no test (mutants O1 and O5 survive).
- **Mutants:** 16 of 18 are killed, including all 10 of neon's. That covers all 5 of the first review's survivors.

## Must-fix

### MF-A. The caller's environment leaks into the tests' in-process gate runs
**Where:** two tests call `ci::run(...)` in-process: `xtask/tests/ci.rs:399` (`s2_full_gate_order`) and `ci.rs:677` (`wp206_m12_runner_env_and_config_wrap_binaries`, case 2). Both reach `resolve_step_runtime` (`xtask/src/ci.rs:345-366`), which reads the test process's own environment:
- `std::env::vars_os()`, so every `CARGO_TARGET_*_RUNNER`;
- `MAKEFLAGS`, so the shared `/run/slip/jobserver.fifo`;
- `SLIP_CI_JOBS` and `SLIP_TEST_RSS_CAP_KB`;
- the cgroup `memory.max`;
- `CARGO_HOME` and `HOME` for the config walk.

The scratch directory comes from the ambient `SLIP_TEST_ROOT` (`ci.rs:307`, `test_runner.rs:1536`). The subprocess helper `FakeEnv::xtask_cmd` (`ci.rs:174-198`) strips the runner vars, `MAKEFLAGS`, `SLIP_CI_JOBS` and `SLIP_TEST_RSS_CAP_KB`. The in-process path strips nothing.

**Reproduction:** clean source, `cargo test -p xtask --test ci --test test_runner --no-fail-fast`:

| environment | `ci` | `test_runner` |
|---|---|---|
| bare (`env -i`, toolchain PATH only) | 20/20 | 16/16 |
| under `env.sh` | 19/20: `wp206_m12` fails at `ci.rs:680` | 16/16 |
| `env.sh`, aarch64 runner unset, `SLIP_TEST_RSS_CAP_KB=0` | 18/20: `s2_full_gate_order` and `wp206_m12` fail, "must be >= 1" | — |
| same, `SLIP_CI_JOBS=0` | 18/20, the same two | — |
| same, `CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUNNER=/bin/true` | 19/20: `s2_full_gate_order` fails | — |

**How the env.sh failure happens** (`.build/wp206b-ci.log:1591` and `zz_logs/zz_envsh2.log`):
- The step prints `runner=/Volumes/AgentWork/slip-helper/scripts/capped-run.sh`.
- The ambient `CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_RUNNER` beats the fixture's `.cargo/config.toml`, which is what `resolve_runner` is designed to do. The test simply doesn't control its own input.
- `s2_full_gate_order` passes under `env.sh` only by coincidence: capped-run happens to wrap its fake binaries.
- It also draws tokens from the shared host FIFO from inside a unit test. Its header reads `jobserver=fifo:/run/slip/jobserver.fifo`.

**Same class, harmless today:** `ci.rs:637` calls `target_triple(&|n| std::env::var_os(n))`, so it reads the ambient `CARGO_BUILD_TARGET` and `RUSTC`.

**Clean:** `xtask/tests/test_runner.rs`.
- `resolve_concurrency` and `resolve_runner` take explicit inputs.
- The signal probes do `env_remove("MAKEFLAGS")` (lines 658 and 1260).
- Only `PATH` is ambient (line 898), and these tests need it.

**`temp_dir()`:** every wp206 test makes its `Fixture` under `/tmp/slip-xtask-<tag>-<pid>-<n>` (`xtask/tests/common/mod.rs:110-111`). That breaks the host rule that test work dirs go under `SLIP_TEST_ROOT`.
- The helper predates WP-206 (WP-005/WP-011), but WP-206 adds about 20 more users of it.
- A test process killed by a signal skips `Drop` and leaves its directory behind.
- One is left from the first review's P8 probe: `/tmp/slip-xtask-zz-p8-10298-0`. It isn't mine, so I left it.

**Fix:**
1. Make the in-process runs hermetic. Either pass a `StepEnv` (a map or closure) into `ci::run`/`run_test_step`, filled from `std::env` in `main` and built from scratch in tests, or drive both call sites through `xtask_cmd`.
2. With a `StepEnv`, those two tests set exactly this:
   - no `CARGO_TARGET_*_RUNNER`;
   - no `MAKEFLAGS`;
   - no `SLIP_CI_JOBS` or `SLIP_TEST_RSS_CAP_KB`;
   - `SLIP_TEST_ROOT` and `CARGO_HOME` pointing at the fixture.
3. `Fixture::empty` uses `$SLIP_TEST_ROOT/xtask/` when it is set and absolute, and `temp_dir()` otherwise.
4. Acceptance: `cargo test -p xtask` is green in three environments, and no new `/tmp/slip-xtask-*` appears when `SLIP_TEST_ROOT` is set:
   - under `env.sh`;
   - under `env -i`;
   - under `env.sh` plus `SLIP_CI_JOBS=0 SLIP_TEST_RSS_CAP_KB=0 CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUNNER=/bin/true`.

**Bug class for the fix brief:** a test reads process-wide state it did not set (environment, cgroup, shared FIFO, system temp). Neon's variant probes should cover every variable read by `resolve_step_runtime`, `ScratchDirGuard::create`, `target_triple` and `transform::work_base`.

## Question 1: wrong-answer probes (none pass wrongly)
**Equivalence:** real runs under `env.sh` with the shared FIFO; `zz_eq_test.tsv` and `zz_eq_kiln.tsv`.
- **`test`:** 77 binaries on both paths, 0 per-binary differences.
  - Totals: 1388 passed, 1 failed, 2 ignored. The failure is the `ci` binary on both paths, which is MF-A.
  - xtask exits 1 in 51.9 s; `cargo test` exits 101 in 75.8 s.
- **`kiln`:** 84 binaries on both paths, 0 differences.
  - xtask passes in 779.7 s at N=2; `cargo test` exits 0 in 1165.8 s.

**Adversarial cases:**

| case | result |
|---|---|
| W1 exits 0 after printing FAILED | passes, same as `cargo test` (first review's N2) |
| W2 prints nothing, exits 0 | passes, same as `cargo test` |
| W3 SIGKILL between the last test and exit | fails, "killed by signal 9 (SIGKILL)" |
| W3b, W3c under capped-run | fail and named, "(runner exit 137)" and "139" |
| W3d plain `exit 137` under a runner | fails, reported as SIGKILL (note N-C) |
| W3e RSS cap kill | fails |
| W4a `test = false`, not built | passes |
| W4b `test = false` but the artifact is built | fails, "unexpected test target" |
| W5 duplicate binary name across crates | both run |
| W6 doctest-only crate next to others | passes; alone it fails, "0 targets with test: true" |
| W7 `required-features` not enabled | fails when it should pass (SF-B) |
| W8 invalid UTF-8 output | verdict comes from the exit status, correct |
| W9 two concurrent ci runs sharing one `SLIP_TEST_ROOT` | each gets its own 60/60 lines, 0 foreign; both scratch dirs removed |

## MF1: closed
Fake workspaces with private FIFOs:

| case | N printed | peak binaries | tokens after |
|---|---|---|---|
| C1, 16 tokens, env unset | 4 | 4 | 16/16 |
| C2, cap 6 GiB, 16 GiB cgroup | 2 | 2 | 16/16 |
| C3, `SLIP_CI_JOBS=16`, cap 1 GiB | 16 | 16 | 16/16 |
| C4, jobs 32, cap 512 MiB | 32 | 17 (FIFO bound 16+1) | 16/16 |
| C5, 2-token FIFO | 4 | 3 | 2/2 |
| C6, 0 tokens | 4 | 1, completes | 0/0 |
| C6b, no jobserver, jobs 8 | 8 | 8 | — |

**Parsing:**
- `" 3 "` is accepted.
- `3abc`, `-1`, a huge value and `""` are rejected.
- A cap of 2^60 or 32 GiB gives N=1.

**`memory.max`:**
- `max` gives no memory bound.
- A value below one cap gives N=1.
- The cgroup v1 path (`memory.limit_in_bytes` below 2^60) and an unreadable file (no bound) are handled. I checked those two by reading `read_cgroup_memory_max` and `admission::read_system`, not by running them.

**Default cap vs `env.sh`:** they don't match (SF-D). The real runs and kiln wall times are under Measured peaks below.

## MF2: closed for SIGTERM and SIGINT
Private FIFOs; survivors found by explicit PID.

| case | tokens | survivors | scratch dirs |
|---|---|---|---|
| S1 SIGTERM mid-run, with grandchildren | 4/4 | 0 | clean |
| S2 SIGINT mid-run | 4/4 | 0 | clean |
| S3 signal while waiting for a token (1-token FIFO) | 1/1 | 0 | clean |
| S8 children that trap TERM, INT and HUP | 4/4 | 0 (SIGKILL to the group) | clean |
| S10, 12 race trials | no leak, no double return | 0 | clean |
| S4/S5/S5b SIGTERM during build, metadata or `--doc` | 4/4 | the cargo child runs to the end (N-A) | clean |
| S7 second signal at 0.2 s | 4/4 | 0 | clean; handled as a duplicate, cleanup took 12 s with a slow `kill` |
| S7b second signal at 1.0 s | 4/4 | 0 | 3 entries left; took 10 s to exit (N-B) |
| **SIGHUP/SIGQUIT, no runner** | **1/4** | **all 8** | **left** |
| **SIGHUP under capped-run, N=2** | **3/4** | 0 (capped-run's watchdog, within 1.5 s) | **left** |

## MF3: closed
Every case below fails the step and names what is wrong:
- F1 truncated line, F2 stream cut short, F3 non-JSON;
- F4 array, string, missing `reason` or non-string `reason`;
- F5 missing `profile`, F6 null `executable`;
- F7 `success: false`, including on a second `build-finished`;
- F8 metadata truncated, without `packages`, without the `test` field, or exiting nonzero;
- F9c `test` as a string;
- F10 binary missing on disk: a named spawn failure, and the other binaries still run;
- F11 extra binary not in metadata, F12 duplicate line;
- F13 empty stream ("discovered 0 test binaries, expected 2");
- F15 non-UTF-8 output.

These pass, and that is safe:
- F2b (no `build-finished` line) and F7b/F7c (`build-finished` without a boolean `success`): the metadata cross-check still guards the binary set.
- F9/F9b (missing or empty default members): every package is expected, which fails closed.

F14: when cargo's build exits nonzero, the step fails but xtask prints no reason of its own (`ci.rs:441-480`).

## Should-fix
- **SF-A. SIGHUP and SIGQUIT are not caught** (`crates/slip_exec/src/signals.rs:105` catches only `[SIGINT, SIGTERM]`).
  - With no runner, 3 of 4 tokens leak, the children survive and `xtask-ci-out-<pid>-*` stays behind.
  - Under capped-run, N-1 tokens still leak.
  - **Fix:** catch SIGHUP and SIGQUIT with the same cleanup. At step start, remove stale `xtask-ci-out-<dead pid>-*` (the only cleanup possible after SIGKILL). Add a SIGHUP token test.
- **SF-B. `required-features` targets give a false failure** (`expected_test_targets`, `test_runner.rs:506`). Metadata lists them as `test: true` even when cargo won't build them. None exist in the workspace today.
  - **Fix:** skip targets whose features are disabled, or name `required-features` in the error.
- **SF-C. `SLIP_TEST_RSS_CAP_KB=0` is rejected** (`test_runner.rs:828-829`, and asserted by the test at `ci.rs:762`). `scripts/env.sh:47-50` and `capped-run.sh` document 0 as "watchdog off". With `SLIP_TEST_RSS_CAP_KB=0 source env.sh`, the gate refuses to run.
  - **Fix:** treat 0 as "no memory bound from the cap". Keep rejecting non-numeric values.
- **SF-D. The default cap (4 GiB) doesn't match `env.sh`** (6 GiB here, 8 GiB on larger hosts).
  - The `env.sh` value wins, so this host runs at N=2 and `kiln` took 779 s, against neon's 296 s at N=4.
  - Kiln binaries peaked at 1.5 GiB of tree RSS.
  - **Fix:** a coordinator decision. Either accept "N follows the enforced cap", or add a scheduling estimate separate from the kill cap.
- **SF-E. Two new defences are untested.**
  - **O1:** `verify_results_match_expected` disabled at `ci.rs:315`. It survives; no test calls the function.
  - **O5:** the signal callback stops removing scratch dirs (`test_runner.rs:1521-1523`). It survives; no test checks for `xtask-ci-out-*`.
  - **Fix:** a unit test of `verify_results_match_expected` with a missing, a duplicated, an extra and 0 results. Assert the scratch base is empty after the signal test, and after a passing and a failing run.

## Notes
- **N-A.** On a signal during the build, metadata or `--doc`, xtask exits within 0.5 s and returns its tokens, but its cargo child isn't in the live table and runs to the end. A grandchild whose leader already exited also survives (S9). Both are the same on main.
  - **Fix (optional):** spawn the cargo steps through `slip_exec::process::Child`.
- **N-B.** On a second signal, `kill_live_children_now` spawns `kill` once per child, synchronously, so exit can take seconds. This is slip_exec's design.
- **N-C.** Under a runner, a binary that does `exit 137` itself is reported as SIGKILL. The raw code is shown and the verdict is right.
- **N-D.** `target_triple` (`test_runner.rs:912`) ignores `build.target` in `.cargo/config.toml`. The effect fails closed.
- **N-E.** The P10 orphan (`sleep 6 &`) no longer stalls the step: 0.01 s. 3.3 MB of output didn't deadlock.

## First-review items

| item | status |
|---|---|
| MF1 | closed |
| MF2 | closed for SIGTERM/SIGINT; SIGHUP/SIGQUIT open (SF-A) |
| MF3 | closed |
| SF1 | closed: M8 and M12 killed, config runner honoured, a runner var that matches no triple fails, runner named in the header. The test is not hermetic (MF-A) |
| SF2 | closed (M13 killed) |
| SF3 | closed (`RunnerSignal`; W3b, W3c) |
| SF4 | closed: no stall, heartbeat seen, scratch dirs removed after success, failure and SIGTERM/SIGINT. Left after SIGHUP/SIGKILL (SF-A); cleanup untested (SF-E) |
| SF5 | closed per neon's `wp206_sf5_…` test; I did not redo the per-binary env dump |
| N1–N4, N7–N10 | unchanged, no action needed |
| N5, N6 | fixed (comments only) |

## Mutation table
Each mutant was applied alone, then all of `cargo test -p xtask` was run with the runner var unset, then the file was reverted with `git checkout -- <file>`. The unmutated baseline passed.

| id | mutation | result | killed by |
|---|---|---|---|
| M1 | `ok: failures.len() < results.len()` | killed | `wp206_failing_binary_…`, `…scheduler_respects…`, `…verdict_is_order_independent…` |
| M2 | `max_parallel = total` | killed | `wp206_concurrency_formula_and_variants`, `…scheduler_respects…` |
| M4 | `doc_ok = true` | killed | `wp206_doc_tests_are_run_and_failure_fails_step` |
| M5 | signal exit counted as success | killed | `wp206_signal_killed_binary_fails_step_and_names_signal` |
| M6 (first-review survivor) | drop binaries without a times entry | killed | `s2_full_gate_order`, `wp206_m13_…`, `wp206_m6_and_m10_…` |
| M7 | parser drops `lib` test artifacts | killed | `wp206_artifact_parser_…`, `wp206_metadata_cross_check_…` |
| M8 (survivor) | spawn error counted as success | killed | `wp206_spawn_failures_fail_and_are_named` |
| M10 (survivor) | `specs.pop()` | killed | 10 `ci` tests |
| M12 (survivor) | runner forced to `None` | killed | `wp206_m12_…`, `…scheduler_respects…` |
| M13 (survivor) | `env_remove` dropped | killed | `wp206_m13_pair_test_vars_stripped_…` |
| O1 (mine) | `verify_results_match_expected` disabled | **survived** | none (SF-E) |
| O2 (mine) | scheduler drops the last pending binary | killed | 9 tests |
| O1+O2 (mine) | both together (the wrong-answer path) | killed | the same 9 |
| O3 (mine) | runner exit above 128 counted as success | killed | `wp206_runner_decodes_signal_exits_above_128` |
| O4 (mine) | no `install_signal_handlers` | killed | `wp206_signal_cleanup_returns_tokens_and_kills_children` |
| O5 (mine) | signal cleanup keeps scratch dirs | **survived** | none (SF-E) |
| O6 (mine) | "missing target" check off | killed | `wp206_malformed_json_…`, `wp206_metadata_cross_check_…` |

A process error of mine, now corrected: while the mutants ran, I ran `cargo test -p xtask` in a second target dir on the same worktree. Those runs compiled whatever mutant was in place; the first one's failures were exactly M6's set. I threw those results away. The MF-A table comes from clean source, after the mutants finished.

## Measured peaks

| run | N | peak binaries | peak tree RSS | wall |
|---|---|---|---|---|
| `xtask ci --step test` (`env.sh`, shared FIFO) | 2 | 2 | 776,408 KiB | 51.9 s |
| `cargo test`, same packages | — | 1 | — | 75.8 s |
| `xtask ci --step kiln` | 2 | 2 | 1,528,460 KiB | 779.7 s |
| `cargo test`, kiln packages | — | 1 | — | 1165.8 s |
| fake C3 / C4 (16-token private FIFO) | 16 / 32 | 16 / 17 | — | — |