**WP-206 fix round 2 re-check: PR #36, head `1711b5c4`, holds main `43cec8fc`**

## Verdict: merge
I found no wrong answer. In every case I tried, the gate either gave the right verdict or failed closed. The `test` step runs every binary that main's `cargo test` runs. MF-A and SF-A to SF-D are closed. SF-E is half closed: O5 is now killed, but O1 still survives. That is a should-fix and does not block the merge.

Two process notes:
- The kiln submodule in `rev-206c` was not initialised. I checked it out at the pinned `040bc36bf` from the local module store, with no network fetch and no config change. It stays checked out and `git status --short` is still empty.
- I couldn't save this document from inside the subagent, so it is only here. Probes are in `/Volumes/AgentWork/slip-helper/.build/review-206/c/zz_probes/` and logs in `/Volumes/AgentWork/slip-helper/.build/review-206/c/zz_logs/`. `/build/slip-helper/zz-206c` has been removed and no probe processes are left. `/tmp/slip-xtask-zz-p8-10298-0` is from the first review, not mine, so I left it.

## Wrong answers
None.

## Must-fix
None.

## Should-fix
- **SF-1 (what is left of SF-E): mutant O1 still survives.** O1 disables the call to `verify_results_match_expected` in `ci.rs:400`, and all 283 xtask tests pass. Neon's new test `wp206_sfe_verify_results_match_expected_all_four_cases` tests the function directly, so a mutant inside the function would die, but nothing exercises the call site. It is a backstop that only matters if the scheduler drops a binary. Fix: add a seam that lets a ci-level test inject a dropped result, or accept it as untestable defence in depth (your call). The handback also says `wp206_sfe_scratch_empty_after_pass_and_fail` "kills O1"; it covers O5's class, not O1.

## Notes
- **N-1. Cargo steps now run in their own process group** (`Child::spawn`, `process_group(0)`). SIGINT, TERM, HUP and QUIT sent to xtask now kill cargo, which closes N-A. But a SIGKILL to xtask's whole process group now leaves cargo running. Probe PG: the fake cargo build was still alive after `killpg(SIGKILL)`. On main it shared the group and died with it. The orphan runs to the end and returns its own tokens, so nothing leaks. Test binaries already behaved this way in FR1 (capped-run's "starter gone" watchdog covers them).
- **N-2. Targets that cargo builds even though their `required-features` look disabled fail closed, with an error that doesn't mention required-features.** This would happen with features unified across workspace members (probe RF4), or a feature in `dep/feat` form (RF5). The error reads "unexpected test target", which is safe. No such targets exist today.
- **N-3. A SIGKILL mid-run still leaks the tokens the run holds** (1 of 4 left in the FIFO) **and leaves its children running** (8 without a runner). Nothing can catch SIGKILL. The leftover scratch directory is swept by the next run (probe SK).
- **N-4. Two remaining ambient reads, neither on the in-process gate path:**
  - `ScratchDirGuard::create` still falls back to ambient `SLIP_TEST_ROOT`, then `CARGO_TARGET_DIR`, then the current directory, when `scratch_base` is `None`. `run_test_step` always passes one, and every test_runner test sets it.
  - `cargo()` reads `CARGO`, but the tests pass cargo explicitly.
- **N-5. The sweep trusts `/proc/<pid>`.** That is safe while everything sharing a `SLIP_TEST_ROOT` runs in one PID namespace, as it does today. A run from another container sharing the same root would look dead and lose its directory.
- **N-6. Ambient `CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_RUNNER=/bin/true` still lets `s2_full_gate_order` pass, because the test doesn't check that its binaries ran.** The in-process path no longer reads that variable, so this is not a leak. Mutant A shows that `wp206_m12` catches a regression.

## FR1 re-check items

| item | status |
|---|---|
| MF-A | **closed as a class**: all 7 environment rows green, no ambient reads on the in-process path, no `/tmp` leftovers |
| SF-A | **closed**: SIGHUP and SIGQUIT return all tokens, leave no survivors and no scratch, also under capped-run, while waiting for a token, and with children that trap the signals. Mutant B is killed. The sweep works |
| SF-B | **closed**: disabled targets are skipped and named in a note. An enabled but missing target fails, so does a step whose only target is skipped. Mutant C is killed. See N-2 |
| SF-C | **closed**: cap 0 is accepted and means off. `nope` fails |
| SF-D | **closed**: the schedule reads `SLIP_CI_EST_RSS_KB` (default 2 GiB). The kill cap doesn't change N |
| SF-E | O5 **closed** (killed); O1 **open** (SF-1) |
| N-A | **closed** for catchable signals (see N-1) |

## Q1. MF-A
Each row ran all of `cargo test -p xtask --no-fail-fast`, with every test binary under capped-run (my `zz_wrap.sh` gives each binary exactly the row's environment):

| row | passed / failed | new `/tmp/slip-xtask-*` | left in `SLIP_TEST_ROOT` |
|---|---|---|---|
| bare `env -i` (toolchain only, no `SLIP_TEST_ROOT`) | 283 / 0 | none | — |
| `env.sh` | 283 / 0 | none | empty `xtask/` |
| `env.sh` + aarch64 runner `/bin/true` | 283 / 0 | none | empty `xtask/` |
| `env.sh` + x86_64 runner `/bin/true` (FR1's row) | 283 / 0 | none | empty `xtask/` |
| `env.sh` + `SLIP_TEST_RSS_CAP_KB=0` | 283 / 0 | none | empty `xtask/` |
| `env.sh` + `SLIP_CI_JOBS=0` | 283 / 0 | none | empty `xtask/` |
| combined (jobs 0, cap 0, both runners `/bin/true`) | 283 / 0 | none | empty `xtask/` |
| poison: `ci` and `test_runner` only, with `SLIP_CI_JOBS`, `SLIP_CI_EST_RSS_KB` and `SLIP_TEST_RSS_CAP_KB` all `nope`, `SLIP_BLESS=1`, `CARGO_BUILD_TARGET=x86_64…`, a bogus `MAKEFLAGS` FIFO and both runners `/nonexistent` | 43 / 0 | none | empty `xtask/` |

- **Grep of the in-process path:** in `ci.rs` and `test_runner.rs`, every `std::env`, cgroup, cores, `MAKEFLAGS`, `HOME` and `CARGO_HOME` read now sits in `StepEnv::from_process`, which only `main` calls.
- **`target_triple`** reads only its callback.
- **The tests' `StepEnv`** takes only the ambient `PATH` and `RUSTC`, which they need.
- **Writes:** `Fixture::empty` uses `$SLIP_TEST_ROOT/xtask`. Nothing new appeared in the target dir or the worktree.

## Q2
See the item table above. The schedule probes on the real binary, with a 16 GiB cgroup:

| setting | result |
|---|---|
| defaults | N=4, mem_cap=8 |
| cap 6291456 | N=4 |
| cap 0 | N=4 |
| cap 1 | N=4 |
| estimate 6291456 | N=2, mem_cap=2 |
| estimate 0 with jobs 9 | N=9, mem_cap unbounded |
| estimate `nope`, `-1` or 2^66; cap `nope` | step fails and names the variable |
| estimate `" 4194304 "` | accepted, mem_cap=4 |

## Q3. The ETXTBSY helper (`312da604`)
- **Bounded:** yes. There is a 2 s deadline, with backoff from 5 ms doubling to a 50 ms ceiling.
- **Only ETXTBSY:** `ErrorKind::ExecutableFileBusy` or raw errno 26. Everything else returns at once. Mutant D (also retry on ENOENT) is killed by `etxtbsy_spawn_retry_helper`.
- **Can it hide a real failure?** No. An ETXTBSY means the exec never happened, so a retry can't run anything twice. A file that stays busy returns the error after 2 s. A missing file or one that is not executable returns on the first attempt (the corpus_rename bad-interpreter probe asserts NotFound). The product's own runner does not retry, so a busy test binary is still a named failure.
- **Coverage:** every script a test writes and then executes, in `crates/*/tests` and `xtask/tests`, goes through `wait_executable` or a spawn-retry helper:
  - pitfalls: `run_bounded`, `write_executable_script`, `make_cc`;
  - xtask tests: ci, test_runner, corpus, corpus_rename, census, demo, invariants, transform.
- **Not exec sites:** the remaining permission writes (`invariants::s9_find_slip`, `transform.rs:832`, `slip_apply`, `slip_cli` `verify_job` and `ownership_fold`) only set modes.
- **The one deliberate exception:** the `busy` case in `test_runner.rs:926` is meant to hit ETXTBSY.

## Q4. Same tests, same verdicts (main `43cec8fc` vs head)
Built with `cargo test --no-run --message-format=json`; every binary listed with `--list` and `--list --ignored` under capped-run.

- **`test` step:** 80 binaries on main, 81 on head. The one extra is the new `xtask/tests/test_runner`; none were dropped.
  - Count changes: `slip_exec/process` 12→13 and `xtask/ci` 12→21, all additions.
  - Totals: 1,431 tests on main, 1,463 on head.
  - `cargo xtask ci --step test` with a listing runner ran exactly those 81 artifacts: 79 logged, plus xtask's two unit binaries, which my runner lets through by name.
- **`kiln` step:** 87 binaries on both, none dropped.
  - Only `ranges` (36→52) and `isolation` (1→17) changed: one test replaced by 16 shards plus a coverage test.
  - Ignored counts are the same, and the `api` binary (`harness = false`) lists 179 on both.
  - Totals: 2,494 tests on main, 2,526 on head.

## Q5. Mutation table
Each mutant was applied alone, tests ran under `env.sh` through capped-run, and the file was reverted with `git checkout --`. The baseline passed 283/283.

| id | mutation | result | killed by |
|---|---|---|---|
| O1 | `verify_results_match_expected` call disabled (`ci.rs:400`) | **survived** | none (SF-1) |
| O5 | the signal callback keeps the scratch dirs | killed | `wp206_signal_cleanup_returns_tokens_and_kills_children` |
| A | in-process run reads the ambient runner var (`std::env::vars_os()`), under `env.sh` | killed | `wp206_m12_runner_env_and_config_wrap_binaries` |
| A' | the same, with the ambient runner `/bin/true` | killed | `wp206_m12_…` |
| B | SIGHUP and SIGQUIT not caught (`signals.rs`) | killed | `wp206_signal_cleanup_…` |
| C | required-features skip always on | killed | `wp206_sfb_required_features_skips_disabled_and_names_them` (end to end, it would also fail closed as "unexpected target") |
| D | the ETXTBSY retry also retries ENOENT | killed | `slip_exec::etxtbsy_spawn_retry_helper` |

## Q6. Regressions
- `cargo test -p xtask -p slip_exec`: 448 passed, 0 failed.
- `cargo test -p slip_cli --test pitfalls`: 21 passed, 0 failed.

## Signal probes (real xtask binary, fake workspace, private FIFOs)
| case | tokens | survivors | scratch | exit |
|---|---|---|---|---|
| SIGTERM, SIGINT, SIGHUP, SIGQUIT mid-run | 4/4 each | 0 | clean | by the signal |
| SIGHUP while waiting for a token | 1/1 | 0 | clean | by the signal |
| SIGHUP, children trap TERM/INT/HUP | 4/4 | 0 | clean | by the signal |
| SIGQUIT, children also trap QUIT | 4/4 | 0 | clean | by the signal |
| SIGHUP and SIGQUIT under capped-run, N=2 | 4/4 | 0 | clean | by the signal |
| SIGTERM and SIGHUP during build, metadata or doc tests | 4/4 | 0, cargo child killed (N-A closed) | clean | by the signal |
| SIGKILL of xtask | 1/4 | 8 | dir left | next run sweeps it |
| SIGKILL to the process group during the build | — | fake cargo alive | — | N-1 |

**Sweep:**
- The dead pid's directory was removed.
- The live pid's directory was kept.
- A zero-padded pid name was kept.
- A symlink was kept.