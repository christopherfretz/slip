# Design 258r2: the test step holds its evidence in memory, accounts for every binary cargo names, and shards at the replay

Second Fable revisit of WP-258 (trigger (a): a wrong answer in the round after a revisit). 2026-12-04 04:39 ET.
Unit branch `origin/wp/258-runner-and-find-slip`, head `909fe61cb`, PR #94. It replaces §4, §8 and the "missing members" rule of design 258r (`docs/design/notes/258r-test-step-from-cargo.md`); everything of 258r this note does not name stays.
Probe evidence (real cargo 1.95, this host): `docs/design/notes/258r2-probes/` (`gate.py`, `wrap.py`, `results.txt`).

## 1. Decision in one page

**The class** is "absence of evidence reads as success". 258r made the gate stop re-deciding what cargo decides. What it left is the gate's own bookkeeping: records and a plan in files that any process can delete, and two rules that read a missing record as "cargo ran it itself" (`captures.is_empty()` gives `b_ok`; `build_deferred_specs` allows members of `E` with no record).

**Three changes remove it.**

1. **Records live in the gate's memory.** The wrapper `ci-run-test` no longer reads a plan directory or writes a record file. It connects to a Unix socket the gate listens on, sends cargo's `(argv, cwd, env)`, and exits 0 only when the gate answers "postponed". The gate stores the record before it answers. So "a wrapper exited 0 without running the test" implies "the gate holds its record", by the order of two statements in one process. There is no plan file, no records directory and no `fallback` file, so nothing can be deleted, swept, truncated or replaced.
2. **One rule, no "empty is special".** After phase B the records must name every member of `E` exactly once (`R = E`; `E` is cargo's own list from `cargo test --no-run`). Then the gate replays all of them and builds a ledger by walking `E`, so a member with no observed exit status is an error, not a default. If `R ≠ E` for any reason, the deferred attempt is void: its records are discarded and the step is one plain `cargo test`, whose exit status is the verdict. A protocol violation (bad token, duplicate, truncated request) fails the step outright.
3. **Sharding is a selection among records, never among cargo's targets.** Every slice runs the same phase B (the whole step, doc tests included) and holds the same complete `R = E`. `--shard K/N` only chooses which records to replay. Each slice writes an accounting file; the fan-in `check` job proves the slices agree on the item list and that every item ran in exactly one slice.

**What goes away:** the plan directory and its three files, `CaptureDirGuard` for the plan, `read_capture_dir`, `write_capture_record_atomic`, `read_plan_fallback`/`write_plan_fallback`, the A1 dry run, the `captures.is_empty()` branch, "missing members of `E` are not an error", and `StepEnv.cargo_home`.

**Deferral stays** (§3). The wrapper is needed anyway, because it is the only way to select per binary without a cargo selection flag, and GitHub's slices use it. Once it exists, the parallel replay is the scheduler main already has.

**stdin, signals, exit codes** (§7): every process the step starts reads `/dev/null`, in both modes; a process passed if and only if `ExitStatus::success()`.

**Merge order** (§10): WP-275, then WP-278, then WP-258 fix round 4, which merges main and reconciles both.

## 2. Why 258r left the class open

| 258r rule | What it trusted | How it failed |
|---|---|---|
| Records are files under `<root>/xtask-ci-out-<pid>-<seq>/records/` | That nobody else writes there | A doc test (run in place during B) deletes them; `sweep_stale_scratch_dirs` deletes the folder when it sees the pid as dead |
| "Members of `E` with no record: cargo ran them in place, `B_ok` holds their status" | That a wrapper which exited 0 always left a record | With the record gone, cargo saw exit 0, the gate saw nothing, and the step said `ok` |
| No records at all: the result is `B_ok` | The same | The same; this is re-check d's reproduction |

Main's `verify_results_match_expected` caught a missing binary because it compared the results with an expected set. It was deleted with good reason: its expected set came from the gate's own reading of `cargo metadata` (default members, `required-features`, feature evaluation), a model of cargo. The check comes back here, keyed on `E`, which is cargo's statement and not a model.

The inference "no record, so not postponed" is sound only if a record cannot be lost after the wrapper exits 0. In a file it can. In the gate's memory it cannot, short of the gate itself dying, and a dead gate prints no `ci: ok`.

Probe (`probes/results.txt`; a Python stand-in for the gate and the wrapper, real cargo, a crate with a failing unit test, a passing integration test and two doc tests):

| Variant | Records | Phase B exit | Outcome | `cargo test` |
|---|---|---|---|---|
| normal | `R = E` (2 of 2), 2 doc tests in place | 0 | replay statuses `[0, 101]`: FAILED | 101 |
| a doc test deletes the socket directory (re-check d's attack) | `R = E` still | 0 | replay `[0, 101]`: FAILED | 101 |
| socket path removed before B | `R = ∅` | 101 (every wrapper exits 2) | void, plain run: 101 | 101 |
| wrong token | none accepted, 4 violations | 101 | FAILED (accounting) | 101 |

Cargo starts the members of `E` first and the doc tests after them (`order=EEdd`), each doc test through the runner.

## 3. Is deferral worth it? (question 1)

Measured figures: main's gate runs `test` in 141–223 s and `kiln` in 1,538–1,677 s at four binaries side by side; `kiln` is dominated by `inert` (about 800–1,000 s) and `migrate_survey` (928 s). The sum of the per-binary times of both steps is 5,079 s (258r §3).

| Option | Local gate | GitHub | Mechanism left |
|---|---|---|---|
| (i) 258r record/replay, made fail-closed (this design) | unchanged: about 28 minutes for the two steps | 4 `kiln` slices of 10–17 minutes, as WP-275 measured | wrapper, session, replay scheduler |
| (ii) plain `cargo test`, wrapper applies cap, log and timing in place, serial | 23 to 56 minutes longer per gate (258r §3) | a slice does about 3 s of binary time per second of wall time today (`bench/ci-shards.toml`, `concurrency = 3`); serial slices need about 7 `kiln` jobs instead of 4 to keep the same wall time, each paying about 5 minutes of setup and build | wrapper (still needed), no scheduler |
| (iii) split by cargo flags (`-p`, `--test`, `--doc`) per job | | | none, but it is a second model of cargo |

- **(iii) is rejected.** A `-p` subset changes feature unification, so a slice would build binaries the unsharded step never builds. There is no flag for "everything except doc tests" (`--all-targets` adds benches; `--lib --bins --tests --examples` builds examples as tests, the round-2 wrong answer). Any split by target flag needs the gate to know which targets exist, which is the model 258r deleted.
- **(ii) does not remove the wrapper.** Selecting per binary without a cargo flag can only happen where cargo hands over a binary, and that is the runner. GitHub's slices therefore need the wrapper and the records in any case. What (ii) removes is only the scheduler, which is main's existing `run_binaries_with_options`, and it costs 23–56 minutes on every local gate and about three more runner jobs per run.
- **GitHub does change one thing.** With the fan-out, local wall time alone would no longer justify building postponement. It is kept because the slices are built from the same records, so the parallel replay inside a slice comes at the price of code that exists. The complexity that the wrong answer came from (files, the fallback file, the dry run, the two "missing is fine" rules) is removed instead.

**Choice: (i), with the evidence in memory and one accounting rule.** Plain mode stays as the single fallback and as the reference of the differential.

## 4. The step, exactly

`SEL` is the step's `-p` arguments (none for `test`). `ENV` is the gate environment plus `SLIP_REQUIRE_ALL=1`. `P` is the gate's own executable. Every command below has `/dev/null` as stdin.

### 4.1 Phases

**A0, build and list.** `cargo test --no-run --message-format=json-render-diagnostics SEL` in `ENV`. Failure fails the step. `E` is the set of `executable` paths of `compiler-artifact` messages with `profile.test == true`. `E` empty fails the step. Two members of `E` with the same timing key (`<package>::<kind>::<target>`) fail the step (the key names an item in the ledger and in the slices).

**Session.** Deferred mode needs:
1. `P` in the safe byte set (258r §4, unchanged);
2. a listening socket: a new directory `<scratch base>/slip-ci-s-<16 hex>` (mode 0700, a name `sweep_stale_scratch_dirs` does not match), a socket `s` in it, bound and listening; the path must fit `sun_path`;
3. a token: 32 hex digits, new per step run.

If any of these fails the mode is plain, with the note `<step>: note: running through cargo, serially (<reason>)`.

The session state is one value owned by the gate: `records` (a map from a member of `E` to its record), `in_place` (a count), `void` (a reason, or none) and `violations` (a list). One thread accepts connections and serves them one at a time. Each connection has a 30 s read timeout and a 64 MiB size limit.

`OVERRIDE_ENV` and `OVERRIDES` are 258r's (every non-empty `CARGO_TARGET_*_RUNNER` gets `P ci-run-test ` in front; the `--config` sentinel `cfg` runner with a nonce), with one change: `SLIP_CI_TEST_PLAN` holds `<socket path>:<token>` instead of a directory. The gate keeps the `restore` list (the original value of every variable it rewrote) in memory.

**B, run.** `cargo test --no-fail-fast SEL OVERRIDES -- --show-output` in `ENV + OVERRIDE_ENV`. Output is streamed and scanned for skip lines as today. `B_ok` is `status.success()`. When cargo has exited, the gate closes the listener, removes the socket directory and takes the session state. If the accept thread ended with an error or a panic, that is a violation.

There is no A1 dry run. A `cfg` runner in a config file makes cargo refuse B at once ("several matching instances"); then `R = ∅`, the attempt is void and the plain run gives cargo's own error. The dry run was a second way to learn the same thing.

**After B, in this order** (a pure function `next_after_b(violations, void, record keys, E, shard)`, so the table is tested without cargo):

| Condition | Result |
|---|---|
| `violations` not empty | `<step>: FAILED`, `error: test accounting: <first violation>`. No rerun. |
| `void` set, or the keys of `records` are not exactly `E` | The attempt is void. Under `--shard K/N` with `N > 1`: FAILED (`cannot slice: <reason>`). Otherwise print the note and run plain; the plain run's status is the verdict. |
| otherwise (`R = E`) | Replay. |

The void reason names what was seen: `relative runner path`, or `cargo ran <n − r> of <n> test binaries itself`. *(Fix round 5, re-check e N1: the gate cannot tell a binary cargo ran itself from one whose wrapper never reached it, so the second reason reads `no record of <n − r> of <n> test binaries: cargo ran them itself or their wrapper did not reach the gate`.)*

**Plain.** `cargo test --no-fail-fast SEL -- --show-output` in `ENV`, stdin `/dev/null`. The verdict is `status.success()` and the add-only checks (`--require-no-skips`). Nothing of a void attempt is used: not `B_ok`, not a record, not a skip line.

**Replay.** For each member of `E`, in `E`'s order, the gate has one record. It:
1. drops the `NOT_IN_GATE` ones with today's note;
2. under `--shard`, selects this slice's items (§6);
3. orders longest first and runs them through `run_binaries_with_options`: `argv[0]` with `argv[1..]`, the record's cwd, the record's environment (the gate applied `restore` and removed `SLIP_CI_TEST_PLAN` when it stored the record) and nothing else, stdin `/dev/null`.

**Ledger and verdict.** `ledger(E, records, selection, results)` is a total function over `E`. For each member it returns exactly one of:

| Outcome | Meaning |
|---|---|
| `Passed` | selected, ran, `status.success()` |
| `Failed(reason)` | selected, ran or could not be started |
| `NotInGate` | dropped by name, printed |
| `OtherSlice(k)` | under `--shard`: slice `k` runs it |

It returns an error, and the step fails, if a selected member has no result, has two, or a result names no selected member. Results are matched by the member of `E` (its index), never by a display name. The verdict is

```
B_ok  ∧  every outcome is Passed, NotInGate or OtherSlice  ∧  the add-only checks
```

The step prints `<step>: accounted <n>/<n> (run <a>, not in gate <b>[, other slices <c>])` before its result line. The existing output-capture read (`std::fs::read(&out_path).unwrap_or_default()` in `execute_one`) is the same class: a lost capture file loses skip lines silently. The gate keeps the two capture files open and reads them back through its own handles; a read error is `Failed`.

### 4.2 The wrapper, `xtask ci-run-test <arg>…`

1. Read `SLIP_CI_TEST_PLAN`; split at the last `:` into socket path and token. Missing or malformed: exit 2.
2. Connect. Send one request: magic `SLIPRUN2\0`, the token, then cargo's argv (every `<arg>`), the current directory and the whole environment, in `SLIPCAP1`'s length-prefixed encoding. Shut down the write half. Any error: exit 2.
3. Read the reply to end of file.
   - Exactly `P`: exit 0.
   - `R` followed by a well-formed restore list: remove `SLIP_CI_TEST_PLAN`, set each listed variable back, `exec` `<arg 1>` with `<arg 2…>`. A failed `exec`: exit 127.
   - `F`: exit 3.
   - Anything else, an empty reply, a timeout: exit 2.

The wrapper decides nothing. It holds no list of executables and no restore values, and it cannot exit 0 without the gate's `P`.

### 4.3 The gate's answer to one request

A pure function `decide(E, token, state, request) -> (reply, state')`, unit-tested without cargo:

| # | Condition, first match wins | Reply | State |
|---|---|---|---|
| 1 | request malformed, truncated, over the limit or timed out | none (close) | violation |
| 2 | token differs | `F` | violation |
| 3 | `<arg 1>` contains `/` and does not start with `/` | `F` | `void = "relative runner path"` |
| 4 | exactly one `<arg>` is byte-equal to a member of `E`, and that member has a record | `F` | violation (duplicate) |
| 5 | exactly one `<arg>` is byte-equal to a member of `E` | `P` | the record is stored, then the reply is sent |
| 6 | otherwise (no member of `E`, or more than one) | `R` + the restore list | `in_place += 1` |

Doc tests take row 6: rustdoc starts each through the runner, the path is not in `E`, rustdoc and cargo see the real status, and `B_ok` carries it.

### 4.4 Why the verdict is cargo's, and why nothing can be absent

- **Deferred.** `R = E` means every binary cargo names was handed to the wrapper once, by cargo, and the gate holds what cargo asked for. The ledger gives each an exit status the gate itself observed. Everything else cargo ran (doc tests, anything not in `E`) ran in place under cargo's eyes, and `B_ok` is cargo's observed status for all of it.
- **Plain.** The verdict is one exit status the gate observed, of the reference command.
- **Nothing in between.** The gate never combines a partial set of records with `B_ok`. That combination was the wrong answer.
- **No model of cargo** is added: the gate still passes no selection flag, reads no configuration file and builds no argv. `decide` compares bytes with `E`.

## 5. Accounting by construction (question 2)

| Event | What happens | Result |
|---|---|---|
| Missing record (a wrapper never reached the gate, or cargo used its own runner for that binary) | `R ≠ E` | void, plain run; under `--shard`, FAILED |
| No record at all (config-file triple runner; cargo refused the sentinel; socket unreachable) | `R ≠ E` | the same |
| Extra record (an argv naming no member of `E`) | cannot be stored: row 6 runs it in place | cargo's status, in `B_ok` |
| Duplicate record | row 4 | FAILED |
| Truncated or malformed request | row 1; the wrapper also exits 2, so cargo fails | FAILED |
| Plan deleted | there is no plan on disk | not possible |
| Scratch swept, socket directory deleted | later wrappers cannot connect and exit 2; records already held stay | void and plain, or FAILED through `B_ok`; never `ok` on missing evidence |
| Capture files swept during the replay | the gate reads through handles it kept open | the output is still read; a read error is `Failed` |
| Wrapper killed before the answer | cargo sees a failed runner, `B_ok` is false; no record | void, plain run |
| Wrapper killed after the answer | the record is held, `B_ok` is false | replay, then FAILED |
| Cargo killed during B | `B_ok` is false | FAILED after the replay, or void and plain |
| Gate's accept thread dies | violation | FAILED |
| A replayed binary has no result, or two | `ledger` error | FAILED |
| Forged request with the right token for a member of `E` | cargo's own request for it is then a duplicate (row 4), or came first | FAILED |

**Where the evidence lives.** In the gate's address space: `E`, the restore list, the token and the records. On disk there is one socket, in a directory whose name carries no pid and matches no sweeper, and losing it can only cause a failure or a plain run. The session directory is registered with the signal cleanup as scratch directories are today. A stale one (after `SIGKILL`) is an empty directory with one socket; the workspace reaper removes it.

**What is not defended.** A process of the same user that reads the token from a sibling's `/proc/<pid>/environ` and speaks the protocol can add violations (a failure) but cannot remove a record or make one pass. A process that can write the gate's memory, or replace the test executables between A0 and the replay, is outside what any gate here defends.

**The sweeper** (`sweep_stale_scratch_dirs`) is left as it is. After this design it can cause a failed binary (a capture file cannot be created) but not a wrong `ok`. Making it immune to PID namespaces (an owner-held `File::lock`, taken by the sweeper before removal) is a small follow-up package, not part of round 4.

## 6. Sharding (question 3)

**Who owns selection.** The replay. `--shard K/N` never reaches a cargo command line.

1. Every slice runs A0 and the same B. So every slice builds the whole step, runs every doc test in place, and must reach `R = E` by itself. A slice that cannot (plain mode, a void attempt) fails: it has no way to run a share of a plain `cargo test`.
2. The items are the members of `E` after the `NOT_IN_GATE` drop, by timing key. A binary named in `[split]` of `bench/ci-shards.toml` is replaced by its tests.
   - Its test list is the record's own argv with `--list` appended, in the record's cwd and environment, parsed by `ci_shard::parse_libtest_list` (which fails closed).
   - A part runs the record's argv with `--exact <names…>` appended. Appended, not put in front: the record's argv begins with the user's runner words.
   - A part's libtest summary must count exactly the names it was given (`passed + failed + ignored + measured`), or it is `Failed`.
3. `ci_shard::partition` is unchanged: a pure function of the item list, the cost table and `N`.
4. The ledger marks every item of another slice `OtherSlice(k)`. An unsharded run is `1/1` and takes the same path with no split.

**Doc tests run in every slice.** No cargo flag means "everything but doc tests" (§3), and telling the wrapper to skip what it does not recognise would be a new fail-open rule. The cost is the step's doc tests in each extra slice, against about 5 minutes of setup and build each slice already pays. WP-275's cost table gives 30 s for the `test` step's doc tests and 80 s for `kiln`'s fixed work, of which clippy is about 70 s; so about 10 s per extra `kiln` slice (my reading of the table, not a measurement). Each slice's own `B_ok` covers them, so no slice depends on another for doc tests.

**Kiln's clippy** is a separate cargo command, not a test binary. It stays in slice 1 and is recorded in the accounting file as `once: ["clippy"]`.

**Proof that nothing is lost between slices.** With `--accounting <dir>` the step writes `<dir>/<step>.<K>-of-<N>.json`:

```json
{ "schema": 1, "step": "kiln", "shard": {"k": 2, "n": 4}, "mode": "deferred",
  "b_ok": true, "ok": true,
  "items": ["slip_cli::test::tasks", "slip_digest::test::inert::a_rule_…", "…"],
  "ran": [{"item": "slip_digest::test::inert::a_rule_…", "ok": true}],
  "not_in_gate": ["…"], "once": [] }
```

`items` is the complete sorted item list of the step as this slice computed it (split tests included), `ran` is this slice's part of it. A plain run writes `"mode": "plain"` and no items.

The fan-in job runs `.github/scripts/check-accounting.py --step test --step kiln <dir>` over the downloaded artifacts and fails unless, for each named step:
- at least one file exists, every file has `ok: true` and `mode: "deferred"`;
- all files agree on `n`, and their `k` values are exactly `1..n`, each once;
- all files hold the same `items` and the same `not_in_gate`;
- every item is in exactly one file's `ran`, with `ok: true`, and no `ran` entry is outside `items`;
- every name in any `once` appears in exactly one file.

This is what catches two slices that disagree about the list (a test that exists only under one environment, a different cost table, a different commit), which the partition's own tests cannot see. The script compares sets and holds no model. It is Python because the `check` job has no toolchain and a five-minute limit; the tests run it on fixture directories from `xtask/tests/ci_github.rs`.

## 7. stdin, signals, exit codes (question 4)

One rule each, the same in deferred and plain mode:

1. **stdin.** Every process the step starts gets `/dev/null`: A0, B, the plain run, each replayed record, each `--list`. The reference command is therefore `SLIP_REQUIRE_ALL=1 cargo test --no-fail-fast SEL -- --show-output < /dev/null`. The gate's own stdin never reaches a test.
2. **Pass.** A process passed if and only if `std::process::ExitStatus::success()` is true: it exited, with status 0. A signal death, a non-zero status, a spawn error and a wait error are failures. This is cargo's own test for a test binary and the gate uses the same call for cargo itself.
3. **One predicate.** The replay's verdict is computed from that predicate in one place (`BinaryResult` holds the `ExitStatus` or the spawn error; `passed()` is the only reader the verdict has). `FailureReason` (`Signal`, `RunnerSignal`, `ExitCode`) is built from it for display only. Mutant MD1 edits a second, independent expression; after this there is none.
4. **The wrapper in place** uses `exec`, so cargo sees the program's own status, signals included.
5. **The gate's exit codes** do not change.

## 8. Residue: what the step still decides (replaces 258r §8)

R1, R2, R5, R7, R9, R10 and R11 of 258r stand. Changed or new:

| # | Decision | Why it is safe |
|---|---|---|
| R3′ | A record is run later, by the gate, in parallel, longest first, after the doc tests, as a child of the gate. Every test process reads `/dev/null`. | Argv, cwd and environment are cargo's. stdin is the same in both modes and in the reference. |
| R4′ | A test binary is recognised by byte equality with a member of `E`, in the gate. | A miss runs in place, and then `R ≠ E` sends the step to plain mode. |
| R6′ | A relative runner program voids the attempt. | The gate never resolves it; cargo does, in the plain run. |
| R8′ | Add-only failures: `E` empty; two members with one key; a protocol violation; a ledger error; a lost capture; `--require-no-skips`; any void attempt or plain mode under `--shard N>1`; an in-place wrapper that cannot reach the gate (a test destroyed the socket). | They can only turn `ok` into `FAILED`. Each has a named test. |
| R12 | `R ≠ E` discards the attempt and runs plain. | The plain run is the reference command. It costs a second run only for a runner cargo takes from a config file (§11 item 1). |
| R13 | Under `--shard`, a `[split]` binary runs as parts, each the record's argv plus `--exact <names>`; the names come from the record's argv plus `--list`. | A model of libtest, not of cargo, used only for binaries the table names. The list must parse, each part must count its names, and `check` proves the union. The local unsharded gate never splits. |
| R14 | The slices' accounting files are compared by a script outside the gate. | It can only fail `check`. |

## 9. Cost budget (question 5)

**The gate itself.** Per step run the design removes one `cargo test --no-run` (A1) and the plan files, and adds one socket round trip per wrapper call. Budget: `test` and `kiln` wall time and CPU within ±3% of FR3's on the same host and session. On GitHub, each `kiln` slice other than slice 1 gains the step's doc tests (about 10 s, §6).

**The tests.** Re-check d measured, warm, at load 30–46: main `ci` 176.8 CPU-s; head `ci` 146.8, `ci_test_step` 92.5, `ci_differential` 47.8, together 287 CPU-s (1.62×). WP-278 moves the WP-257 tests into `ci_toolchain` and shares one preflight among them (its handback: 82.6 → 38.4 CPU-s for `ci` + `ci_toolchain`), so the WP-257 share is paid by WP-278, not by round 4.

Budget for round 4, measured in one session, head against the main it merged (with WP-275 and WP-278), one warm sample each, CPU as user + system of the binary and its children:

| Quantity | Limit |
|---|---|
| `ci_test_step` + `ci_differential` together | at most 110 CPU-s under re-check d's conditions, that is 0.78× of FR3's 140.3, with every new test of this round included |
| `ci` + `ci_toolchain` | at most main's own figure for the two (no growth) |
| each `xtask` test binary, wall inside `--step test` | under 45 s, so none is the step's longest binary (`read_only_cuts_spec_checker`, 51–54 s) |
| `--step test`, total CPU of all binaries | at most 1.10× main |

Which tests pay, and how (move or shrink, never drop):

1. **The differential** (`wp258_differential_gate_equals_cargo_test`, over 60 s in re-check c, 140 s wall in d). Split the one `#[test]` into four that libtest runs side by side, each on its own lane (its own workspace root and target directory, built once per lane). The matrix is unchanged; every row stays in exactly one lane; a fifth test asserts the lanes' row counts add up to the table. The A1 removal takes one cargo call out of every deferred row. The new signal and stdin rows are added to existing workspaces (about one reference run and one gate run each on a built tree).
2. **`ci_test_step`** (18 real-cargo tests, 92.5 CPU-s). Tests that build their own workspace and target directory move onto two shared lanes of the same kind where their subject allows (a test that needs its own `CARGO_HOME` or build script environment keeps its own). The accounting rules of this round are tested on `decide` and `ledger` as unit tests in `xtask/src`, with no cargo; only four need real cargo (`wp258_lost_record_is_not_green`, `wp258_config_file_runner_runs_plain_once`, `wp258_long_scratch_path_runs_plain`, `wp258_slice_cannot_run_plain`).
3. **`ci`** keeps only fake-cargo tests of the step; the three WP-257 tests re-check d names as dominant (`wp257_bug_class_variant_probes`, `wp257_oracle_*`) are in `ci_toolchain` after WP-278.

If a limit cannot be met, the handback names the tests that dominate with their CPU. A limit is not met by deleting or `#[ignore]`-ing a test.

## 10. Merge order and rules (question 6)

**Order: WP-275, WP-278, then WP-258 fix round 4.**

- **WP-275 first, on main's runner, as its WP says.** It has no wrong answer, the operator wants it quickly, and inside each slice main's `verify_results_match_expected` still holds. It needs nothing from this design to merge. Its fix round 1 should not spend effort on the pre-258 runner path (`resolve_runner`, `list_tests`' runner argument): round 4 deletes it.
- **WP-278 second** (or first; the two do not touch the same code). It is independent of the test step and sets the cost baseline of §9.
- **WP-258 round 4 last.** It merges main and owns both reconciliations, so the unit that changes the test step also proves the slices on it. Its green `cargo xtask ci` on a head that holds main, plus a green GitHub `check` on the PR, is its gate.

**WP-278 merge rule.**
1. `xtask/tests/common/ci_support.rs::host_target_triple` keeps its `OnceLock` and calls `test_runner::target_triple_with_env(&common::gate_fixture_env())`. The duplicate `common::host_target_triple` is removed and its callers use `ci_support`'s. `test_runner::target_triple` stays deleted.
2. For the conflicts in `xtask/tests/ci.rs`: WP-278's file layout wins (WP-257 and WP-278 tests live in `ci_toolchain.rs`); for each test function, WP-258's text wins where WP-258 changed or deleted it. The `wp256_*` runner tests, `wp206_m12_runner_env_and_config_wrap_binaries`' runner half and `wp206_mfa_target_triple_does_not_leak_ambient_env` stay deleted.
3. Check, in the handback: the set of test names of `cargo test -p xtask -- --list` equals (main's set ∪ round 4's set) minus the tests round 4 deletes by name.

**WP-275 merge rule.** See "WP-275 contract changes".

## 11. Not decided here

1. **The serial cost of plain mode is bounded, not measured** (as in 258r). With a config-file triple runner cargo runs every binary itself in B, `R = ∅`, and the step then runs plain: that configuration pays two serial runs. No host of this project uses one (`env.sh` sets the variable; GitHub sets no runner). Taking `B_ok` when `R = ∅` exactly would also be sound now that a record cannot be lost, and would save the second run. I did not take it: it is the one branch re-check d broke, and one rule with no exception is easier to keep true. If that configuration ever matters, this is the place to revisit.
2. **Linux abstract sockets** would leave nothing on disk at all. I chose a path socket for one portable code path. If the session directory ever proves to be a nuisance, that is the change. *(Taken in WP-258 fix round 5: re-check e MF1 found the path's length, which depends on the scratch path and the pid's width, sending the step to plain mode on some hosts. The socket is now the abstract `slip-ci-s-<16 hex>`; a host without abstract addresses runs plain.)*
3. **The sweeper's PID-namespace weakness** (§5) is a follow-up package.
4. **Whether `check` should require the accounting proof for `test`** when `test` is a single job (`1/1`): the script handles it and I ask for it, but it adds nothing over the job's own verdict until `test` is sliced.
5. **`NOT_IN_GATE` in plain mode** still runs the target (258r §10 item 4).
6. **The threat model** (re-check f N1, Q2): the session defends against lost or destroyed evidence, not against workspace code or same-uid processes that target the gate (`spec/harness.md` R11). No `SO_PEERCRED` or parent-pid check.

## Fix round 4 contract

Bug class: **absence of evidence reads as success** (a missing record, result, file or output is taken as "fine"). Run your own variant probes for it and list them in the handback. No second reader and no model of cargo: `decide` and `ledger` compare bytes with `E`; nothing parses a runner, a path or a configuration file. Kiln is not involved.

1. **Merge main first** (it holds WP-275 and WP-278) and apply the two merge rules of §10 and "WP-275 contract changes". Keep the merge commit separate from the round's changes.
2. **Session** (§4.1). New module `xtask/src/ci_session.rs`: the listener, the token, the state, `decide` (§4.3) and the request and reply encodings. The socket directory is `<scratch base>/slip-ci-s-<16 hex>`, mode 0700, registered for signal cleanup, removed when B ends. A bind failure or a path over the `sun_path` limit gives plain mode.
3. **Wrapper** (§4.2). Rewrite `run_test_main` to the three steps. It reads no file. Exit 0 only on the reply `P`.
4. **Step** (§4.1). `run_test_step` becomes A0, session, B, then the table, as the pure function `next_after_b`. Delete `prepare_deferred_mode`'s plan writing and `cargo_dry_run_ok` (A1), the `fallback` handling, `replay_deferred_records`' `captures.is_empty()` branch and its `specs.is_empty()` shortcut. `build_deferred_specs` takes the session's records, and "members of `E` with no record are not an error" is removed from code and comment.
5. **Ledger** (§4.1). `ledger(E, records, selection, results)` is total over `E` and matches by index. The verdict is computed from it. Print the `accounted` line.
6. **One pass predicate** (§7). `BinaryResult` carries the exit status or the spawn error; the verdict reads only `passed()`. `status_failure` feeds display only.
7. **stdin** (§7). `/dev/null` for B in both modes (today `Stdio::inherit()` in `run_cargo_test_b`), and for `--list`.
8. **Capture files.** `execute_one` keeps its handles and reads back through them; a read error is a failure of that binary.
9. **Delete**: `write_test_plan`, `read_test_plan`, `TestPlan`, `write_plan_fallback`, `read_plan_fallback`, `write_capture_record_atomic`, `write_capture_record`, `read_capture_dir`, `CaptureDirGuard`, `StepEnv.cargo_home` (finding 4). Keep `encode_capture_record` and `parse_capture_record` as the request body's encoding.
10. **Sharding** (§6): as "WP-275 contract changes" items 1–6.
11. **Tests**: every test of "Bug classes and probes", permanent and non-`zz`. Re-check d's four probes land under these names: `wp258_lost_record_is_not_green`, the signal rows of the differential, the stdin rows of the differential, and `wp258_whitespace_only_runner_var_is_cargos` (d's passing probe, kept as a pin).
12. **Mutants**, with SHA-256 before and after and the killing test: every row of the mutant table below, and MD1 as re-check d wrote it.
13. **Cost** (§9): the four limits, measured head against merged main in one session, per binary, CPU and wall, in the handback. Also the full `cargo xtask ci` step times beside main's, and the mode of `test` and `kiln` (both deferred on this host).
14. **Spec.** `spec/harness.md` §2: the test-step paragraph becomes §4 of this note; the residue table becomes 258r §8 with §8 of this note applied; add the stdin and pass rules of §7 and the accounting table of §5. §2.1: the changes of "WP-275 contract changes" item 7. Add this note to `docs/design/notes/` with its probes.
15. **Done:** `cargo test -p xtask` unfiltered with the runner variable set and unset; clippy; the full `cargo xtask ci` under `scripts/env.sh`; a green GitHub `check` on the PR head with the accounting step in it.

## WP-275 contract changes

Before WP-275 merges: none. It merges on main's runner as written. Its `Order of work` line "whichever of WP-258 and WP-275 merges second reconciles" becomes "WP-258 fix round 4 reconciles". The changes below are made in round 4, on the merged tree, and replace the matching lines of WP-275's scope and of `spec/harness.md` §2.1.

1. **Selection is among records.** `slice_of` receives the specs built from the session's records. `ci_shard::select` and `list_tests` lose their `runner` and `base_env` parameters: a list run is the record's argv with `--list` appended, in the record's cwd and environment, stdin `/dev/null`. No `resolve_runner`, no expected targets from `cargo metadata`.
2. **Parts append.** A part's argv is the record's argv followed by `--exact` and the names (today they go in front of the binary's arguments).
3. **Part count check stays and is required**: the summary of a part counts exactly its names (WP-275 review FU; `spec.expected_tests`).
4. **Doc tests run in every slice**, inside B. "The doc tests run in slice 1 only" is removed from the WP, the spec and `wp275_shards_run_each_binary_once` (which now asserts every slice's B ran the doc tests and each binary's record was replayed in exactly one slice). `[fixed] test` leaves `bench/ci-shards.toml`; `[fixed] kiln` (clippy, slice 1) stays.
5. **A slice that cannot defer fails.** Plain mode or a void attempt under `--shard K/N` with `N > 1` is `FAILED (cannot slice: <reason>)`. An empty slice still passes and says so, but only after `R = E` held.
6. **Accounting file.** `xtask ci --accounting <dir>` writes §6's file for the `test` and `kiln` steps. `gate-slice.sh` passes `--accounting .build/ci-out/accounting`, so the existing artifact upload carries it. `--list-binaries <step>` prints the items from A0's `E` (no `cargo metadata` set).
7. **`check` proves the union.** The job gains a checkout (no submodules, `persist-credentials: false`), a pinned `actions/download-artifact` of the `gate-test` and `gate-kiln-*` artifacts, and `python3 -I .github/scripts/check-accounting.py --step test --step kiln <dir>` after its existing "every job succeeded" step. `spec/harness.md` §2.1 states the five conditions of §6.
8. **Main's slice check is replaced, not dropped.** `run_and_count`'s call of `verify_results_match_expected` goes with the function; the ledger (round 4 item 5) is its successor, and under `--shard` it accounts for the items of other slices by name.

## Bug classes and probes

| Class | What closes it | Probes |
|---|---|---|
| D1: absence of evidence reads as success | records in memory behind an acknowledgement; `R = E` or the attempt is void; a ledger total over `E` | `wp258_lost_record_is_not_green`, `wp258_wrapper_exits_zero_only_on_p`, `wp258_after_b_table`, `wp258_decide_table`, `wp258_ledger_is_total_over_e`, `wp258_swept_capture_is_not_green`, `wp258_test_step_keeps_no_evidence_on_disk` |
| D2: a verdict combined from two partial sources | void attempts are discarded whole | `wp258_after_b_table`, `wp258_void_attempt_uses_nothing_of_b`, `wp258_config_file_runner_runs_plain_once` |
| D3: the verdict depends on the mode | one stdin rule, one pass predicate | the differential's signal and stdin rows, `wp258_replay_pass_is_exit_status_success` |
| D4: slices lose or double an item | selection among records; accounting files; `check` | `wp275_shards_run_each_binary_once`, `wp258_slice_cannot_run_plain`, `accounting_check_*` |
| C1–C4 of 258r | unchanged | 258r's tests, kept |

### Tests (all permanent, non-`zz`)

Real cargo:
- **`wp258_lost_record_is_not_green`** (re-check d finding 1, the probe's crate): a failing `#[test]` and one doc test that deletes everything under `SLIP_TEST_ROOT` it can reach, the session directory included. The gate says `FAILED`; `cargo test` exits 101. A control with a passing unit test gives `ok` on both sides. A third case adds a second doc test: the gate may then say `FAILED` where cargo passes (a later wrapper cannot connect), and the test asserts only that the gate never says `ok` where cargo fails. That direction is the residue: a test that destroys the socket can fail the gate, never pass it.
- **`wp258_config_file_runner_runs_plain_once`**: a `[target.<triple>] runner` in a file, with a failing test and with none. `R = ∅`, the note `cargo ran 2 of 2 test binaries itself` is printed, a printing runner shows each binary ran under the user's runner in B and once more in the plain run, and the verdict is the reference's.
- **`wp258_long_scratch_path_runs_plain`**: `SLIP_TEST_ROOT` so long that the socket cannot be bound. The note names the reason, the mode is plain, the verdict is the reference's.
- **Differential rows** (in `wp258_differential_gate_equals_cargo_test`'s lanes), each with no runner and with a shell runner (`sh -c 'exec "$@"' --` and one that does not `exec`, so the shell reports 128 + signal), deferred and plain:
  - a test binary that calls `std::process::abort()` (SIGABRT);
  - a `harness = false` binary that sends itself SIGKILL;
  - a `harness = false` binary that exits 0 after a signal-killed child (control: passes);
  - a test that fails unless stdin is at end of file, and one that fails if it is; both run with the gate's stdin a pipe holding data, a closed stdin, and `/dev/null`. The reference is run with `< /dev/null`.
- **`wp258_whitespace_only_runner_var_is_cargos`** (d's passing probe).
- **`wp258_slice_cannot_run_plain`**: `--shard 1/2` with the gate's executable at a path with a space: `FAILED`, not a plain run.
- **`wp275_shards_run_each_binary_once`**, on records: across `N` slices every record is replayed once, every split test once, doc tests in every slice's B, clippy once; the accounting files pass the script.

No cargo (unit tests in `xtask/src`):
- **`wp258_decide_table`**: one case per row of §4.3, including the order of rows (a bad token with a relative runner is a violation, not a void).
- **`wp258_after_b_table`**: `next_after_b` for violations, void, `R = ∅`, `R` one short of `E`, `R = E`, each with and without `--shard 1/2`, each with `B_ok` true and false. Only `R = E` with no violation reaches the replay.
- **`wp258_wrapper_exits_zero_only_on_p`**: the real `xtask ci-run-test` against a listener the test owns. No socket, a socket that closes at once, an empty reply, garbage, `PP`, a truncated `R`: exit 2. `F`: exit 3. `P`: exit 0. `R` with a restore list: the program runs with the variables set back and `SLIP_CI_TEST_PLAN` gone. No `SLIP_CI_TEST_PLAN`: exit 2.
- **`wp258_ack_follows_store`**: with a reply writer that fails, the record is still in the state.
- **`wp258_ledger_is_total_over_e`**: a missing result, a doubled result, a result for an unselected member, an empty selection under `1/1`: each an error.
- **`wp258_void_attempt_uses_nothing_of_b`**: after a void attempt the step's outcome holds the plain run's status and skip lines only, none of B's.
- **`wp258_replay_pass_is_exit_status_success`**: statuses 0, 1, 101, 134, 137, SIGABRT, SIGKILL, spawn error, with and without a runner; only status 0 passes.
- **`wp258_swept_capture_is_not_green`**: the scratch directory is removed while a binary that prints a skip line runs under `--require-no-skips`; the skip is still counted, or the binary fails.
- **`wp258_test_step_keeps_no_evidence_on_disk`**: source pins: no `records`, `executables`, `restore` or `fallback` file name and no `read_dir` in `ci_env_exec.rs` and `ci_session.rs`; `ci-run-test`'s source has one `ExitCode::SUCCESS`, in the `P` arm; `unwrap_or_default` does not follow a read of a capture file.
- **`accounting_check_*`** (`xtask/tests/ci_github.rs`, running the script on fixtures): a complete set passes; then one failing case each for a missing slice, two files with one `k`, differing `n`, differing `items`, an item in no `ran`, an item in two, a `ran` entry with `ok: false`, a plain-mode file, a step with no file, `once` in two slices, a file with `ok: false`.

### Mutants the round must kill

| Mutant | Killed by |
|---|---|
| MD1 (re-check d): the replay's `ok` ignores signal failures | the differential's signal rows; `wp258_replay_pass_is_exit_status_success` |
| the wrapper exits 0 when it cannot connect | `wp258_wrapper_exits_zero_only_on_p` |
| the wrapper exits 0 on an empty or malformed reply | `wp258_wrapper_exits_zero_only_on_p` |
| `decide` answers `P` before storing | `wp258_ack_follows_store` |
| duplicate accepted (second record replaces the first) | `wp258_decide_table` |
| token not compared | `wp258_decide_table` |
| `R ≠ E` with records present goes to replay ("missing is in place") | `wp258_after_b_table` |
| `R = ∅` returns `B_ok` with no plain run | `wp258_after_b_table`, `wp258_config_file_runner_runs_plain_once` (the second run of each binary) |
| violations ignored | `wp258_after_b_table` |
| `ledger` skips a member with no result | `wp258_ledger_is_total_over_e` |
| `ledger` matches by name instead of index | `wp258_ledger_is_total_over_e` (two members, one target name) |
| B's stdin inherited again | the differential's stdin rows |
| capture read error ignored | `wp258_swept_capture_is_not_green` |
| plain mode allowed under `--shard 1/2` | `wp258_slice_cannot_run_plain` |
| a part puts `--exact` in front of the record's argv | `wp275_shards_run_each_binary_once` with a runner variable set |
| a slice drops its last item (WP-275's M1) | `wp275_shards_run_each_binary_once`, `accounting_check_*` |
| the script accepts differing `items` / a missing `k` / an item in two slices | `accounting_check_*` |
| `check` loses the accounting step | a `ci_github` pin on the workflow |
