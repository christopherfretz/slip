# Design 258r: the gate's test step runs `cargo test`, and only postpones what cargo hands it

Fable revisit of WP-258 (trigger (a): a wrong answer in two consecutive review rounds). 2026-12-03 11:15 ET.
Unit branch `origin/wp/258-runner-and-find-slip`, head `33dacdedc`, PR #94.
Probe evidence (real cargo 1.95, this host): `258r-probes/results.txt`.

## 1. Decision in one page

The class is "the gate re-decides something cargo decides". Rounds 1 and 2 closed instances of it (env, library path, selection, runner split, triple, `CARGO_HOME`). The design below removes the places where a decision can be made at all.

**The step is `cargo test`.** Its reference command is

```
SLIP_REQUIRE_ALL=1 cargo test --no-fail-fast [-p <crate>]… -- --show-output
```

run in the gate environment, in the repository root. The step's verdict is that command's exit status, plus checks that can only add a failure.

**The only thing the gate adds is postponement.** Cargo runs test binaries one after another. Slip's `test` and `kiln` steps take about 28 minutes at `N=4`; the same binaries one at a time take up to about 85 minutes (§3). So the gate asks cargo to start each test binary through a wrapper, `<xtask> ci-run-test`. The wrapper has exactly two behaviours:

1. **In place (the default).** It restores the few variables the gate changed and `exec`s the argv cargo gave it, unchanged. Cargo sees the real exit status. This is `cargo test`.
2. **Postponed.** If exactly one argument is byte-equal to a test executable that `cargo test --no-run` reported, the wrapper writes cargo's exact `(argv, cwd, env)` to a record and exits 0. After cargo exits, the gate runs every record verbatim, in parallel, and counts every status.

Nothing else exists. The wrapper never parses, splits, resolves or builds an argv, an environment or a path. A case the wrapper does not recognise runs in place, which is always right. A case the gate cannot set up runs with no wrapper at all (**plain mode**), which is literally the reference command.

**Where the user's runner comes from: cargo.** The gate installs the wrapper in two ways, neither of which needs the target triple, `CARGO_HOME` or any configuration file:

- Every `CARGO_TARGET_*_RUNNER` variable in the gate environment has `<xtask> ci-run-test ` put in front of its value. Cargo splits the whole string, so the user's words are split by cargo (finding FU-4, closed by construction; probe `s2b`).
- A `--config` entry under a key no file can hold, `target.'cfg(not(slip_ci_<nonce>))'.runner = ["<xtask>", "ci-run-test"]`. Cargo consults `cfg` runners only when no `target.<triple>.runner` exists, so:
  - no user runner: the wrapper runs (probe `s1`);
  - a triple runner in a config file: cargo uses the user's, the wrapper never runs, tests run serially under the user's runner (probe `s3b`);
  - a `cfg` runner in a config file: cargo itself reports "several matching instances" at `--no-run` (probes `s3`, `s3a`); the gate sees its dry run fail and uses plain mode.

**Deleted:** `TomlScanner` and the whole config scan, `resolve_runner`, `parse_runner`, `find_cargo_configs`, `resolve_executable`, the triple lookup in the test step, the `CARGO_HOME` return of `probe_cargo_env`, `ci: FAILED (runner)`, the `--tests` capture build, the separate `cargo test --doc` and `has_doctest_targets`, the `required-features` evaluation and the metadata cross-check, the per-binary `--show-output` and `SLIP_REQUIRE_ALL` insertion.

## 2. What the step must add over `cargo test`

Read from `spec/harness.md` §2, `scripts/env.sh`, `scripts/capped-run.sh` and the WP-206/240/246/256 pins.

| Need | Who provides it under this design |
|---|---|
| RSS cap per test binary | the user's runner (`capped-run.sh`, from `env.sh`'s `CARGO_TARGET_<T>_RUNNER`); cargo applies it |
| `RUST_TEST_THREADS` | the gate environment; cargo passes it on |
| the gate environment (cleared, table of §2) | unchanged: the environment cargo is started in |
| `SLIP_REQUIRE_ALL=1` | set once, in the environment of every cargo command of the step |
| skip lines of passing tests (`--show-output`) | cargo's own `--` (§6) |
| binaries in parallel, bounded by memory and the jobserver | **postponement**, the one mechanism the gate adds |
| per-binary timing, logs, heartbeat, longest-first order | the replay scheduler (`run_binaries_with_options`), unchanged |
| `NOT_IN_GATE` | the replay drops the record (deliberate, printed, §8 R7) |
| skip accounting, `--require-no-skips` | unchanged; can only add a failure |

## 3. Single phase or two: the cost

Measured on main's last full gate (`.build/merge-261-ci.log`) and the gate target directory's `slip-ci-times.json`:

- `test`: 95 binaries, 95.1 s wall. `kiln`: 108 binaries, 1591.4 s wall, longest `inert` 856 s. Together 1686 s at `N=4`.
- Sum of the per-binary times of those 202 binaries: 5079 s.

A single-phase gate (cargo runs every binary in place, serially) takes at most about 5079 s for the two steps, 3393 s (56 minutes) more than today. The sum was measured under four-way contention, so the true serial figure is lower; I did not run it (it is an hour and a half of the host). Even at 60% of the sum it adds about 23 minutes to every gate, and the gate runs once per merge with up to three at a time.

The two-phase cost over today is one extra fresh `cargo test --no-run` (the dry run; 0.06 s on the probe workspace, a few seconds on Slip's) and nothing else: today's capture run becomes phase B, today's `cargo test --doc` moves inside phase B.

**Decision: two-phase stays, as postponement.** Single phase stays too: it is plain mode, the fallback for every case the gate cannot set up, and the oracle of the differential test.

## 4. The step, exactly

Let `SEL` be the step's `-p` arguments (none for `test`) and `ENV` the gate environment plus `SLIP_REQUIRE_ALL=1`. `P` is the gate's own executable path.

**A0, build.** `cargo test --no-run --message-format=json-render-diagnostics SEL` in `ENV`, nothing overridden. Failure fails the step.
- This builds what `cargo test` builds, by cargo's default selection (round 2 WA: examples link here).
- It makes cargo validate the user's runner configuration with no interference (an empty or whitespace-only runner variable is cargo's error here: probes `s4`, `s4d`).
- `E` is the set of `executable` paths of `compiler-artifact` messages with `profile.test == true`. `E` is cargo's statement; the gate only compares bytes with it.
- `E` empty fails the step (add-only; `wp206_zero_binaries_fails_step`).

**Mode.** Deferred mode needs all of:
1. `P` is non-empty and every byte is ASCII alphanumeric or one of `/ . _ - +` (so no definition of whitespace or quoting can split it, and it is a valid TOML literal string);
2. the plan directory and its `executables` and `restore` files were written;
3. **A1, dry run** passes: `cargo test --no-run SEL OVERRIDES` in `ENV + OVERRIDE_ENV`.

Otherwise the mode is plain and the step prints `<step>: note: running through cargo, serially (<reason>)`.

`OVERRIDE_ENV`: for every variable of `ENV` whose name starts with `CARGO_TARGET_` and ends with `_RUNNER` and whose value is non-empty UTF-8, the value becomes `P ci-run-test <value>` (one space, value verbatim). Plus `SLIP_CI_TEST_PLAN=<plan dir>`.
`OVERRIDES`: `--config "target.'cfg(not(slip_ci_<nonce>))'.runner=['P','ci-run-test']"`, `<nonce>` 16 random hex digits per step run.

**B, run.**
- Deferred: `cargo test --no-fail-fast SEL OVERRIDES -- --show-output` in `ENV + OVERRIDE_ENV`.
- Plain: `cargo test --no-fail-fast SEL -- --show-output` in `ENV`.

Cargo's output is streamed to the gate log and its lines go through the skip-line parser (add-only). `B_ok` is cargo's exit status.

**Fallback.** If the plan directory holds a `fallback` file after B (deferred), the gate prints the note with the file's reason, discards the records and runs B again in plain mode. Only the plain run's status counts.

**Replay** (deferred, no fallback). The gate reads the records. A record that does not parse, or two records naming the same member of `E`, fails the step. It drops `NOT_IN_GATE` records with today's note, orders longest first and runs each record through the existing scheduler: `argv[0]` started with `argv[1..]`, the record's cwd, the record's environment and nothing else (`replace_env`). A bare `argv[0]` is looked up on the record's `PATH`. `R_ok` is "every record ran and exited 0".

**Verdict.** `B_ok ∧ R_ok ∧` (add-only checks). Members of `E` with no record are not a failure: cargo ran them in place (a config-file triple runner, a second target kind) and `B_ok` holds their status.

**Header.** Deferred: today's line; `runner=` is the words before the `E` element in the records (cargo's own split), `none` when empty, `mixed` when records differ. Plain: the note above, and `<step>: ok (<s>s; cargo test)`.

### The wrapper, `xtask ci-run-test <arg>…`

Dispatched on raw `args_os()`, as `ci-capture-test` is today (which it replaces).

1. Read `SLIP_CI_TEST_PLAN`. Missing, or its files unreadable: exit 2 (cargo fails, the step fails).
2. Restore the environment: remove `SLIP_CI_TEST_PLAN`; for each `name, value` of the plan's `restore` file (NUL-separated bytes: the original of every rewritten variable), set it back.
3. If `<arg 1>` contains `/` and does not start with `/`: write `fallback` ("relative runner path") and exit 3. Cargo resolves a relative runner program against its own directory (probe `r1`); in the wrapper's position it arrives unresolved (probe `r2`). The wrapper does not resolve it: it asks for plain mode.
4. If exactly one `<arg>` is byte-equal to a line of the plan's `executables` file: write a record (magic, argv, cwd, the restored environment; temporary name then rename) and exit 0. A write error: exit 1.
5. Otherwise `exec` `<arg 1>` with `<arg 2…>` in the restored environment. A failed `exec`: exit 127.

Doc tests take branch 5: rustdoc starts each through the runner (`$TMPDIR/rustdoctest…/rust_out`, probes `s1`, `r4`), the path is not in `E`, it runs in place, rustdoc and cargo see the real status.

### Why the verdict equals `cargo test`'s, by construction

- A0 is `cargo test --no-run`. B differs from the reference command only by a runner cargo itself resolved, and that runner either execs what cargo asked or records it.
- A record is cargo's argv, cwd and environment with the gate's own changes undone byte for byte. Replaying it is the `exec` cargo would have made.
- Every unrecognised case reaches branch 5 or plain mode, both of which are `cargo test`.
- The gate holds no model of cargo: no selection flags, no config files, no triple, no split, no environment construction. There is nothing left to disagree with cargo about except the list in §8.

## 5. The runner (question 2)

- **Source and split.** Cargo, always. With a runner variable, cargo splits `P ci-run-test <value>`; the first two words are ASCII and the rest is the user's value, so the words after `ci-run-test` are cargo's split of the user's value under any whitespace rule. With a config-file runner, cargo uses it directly and the wrapper is not involved. FU-4 has no code left to be wrong.
- **`TomlScanner`: deleted**, with `scan_cargo_config`, `config_has_target_runner`, `find_cargo_configs` and `ConfigScan`. The scanner existed because overriding `CARGO_TARGET_<T>_RUNNER` hides a config runner. The gate no longer creates a triple-keyed runner. It only edits variables that already exist (which already beat every file) and adds a `cfg` runner, which cargo ranks below every triple runner and refuses beside any other `cfg` runner.
- **Failing closed on a config runner: no longer needed, and no longer done.** A config-file runner (triple or `cfg`, with `include`, relative, in a parent directory or `CARGO_HOME`) is honoured by cargo itself, serially. `ci: FAILED (runner)` is removed. `build.target` in a config file needs no handling either: nothing depends on the triple.
- **Can cargo tell us about a config runner?** Not as a value on stable (`cargo config get` is nightly). It tells us by behaviour: the dry run A1. That is the probe the brief suggests, folded into the step.

## 6. Triple, `CARGO_HOME`, fixtures (question 3)

- **Triple:** not needed by the step. `target_triple_with_env` leaves `capture_test_invocations`. Its last caller is the `ci-env` entry probe (WP-256), which already tolerates `None`; that is outside this unit (§10).
- **`CARGO_HOME`:** not needed by the step. `probe_cargo_env` stops returning it; `StepEnv::cargo_home` stays only for WP-256's `PATH` check. The handback's Finding 7 text is corrected (rustup's proxy, not cargo, exports `CARGO_HOME`).
- **wp240** passes again without a fixture change, because nothing in the step runs `rustc -vV`.
- **Fixture rule** (so the next test does not depend on its host): a test that starts the gate or real cargo builds its environment from `gate_fixture_env()`, a helper in `xtask/tests/common` that copies `PATH`, `HOME`, `CARGO`, `CARGO_HOME`, `RUSTUP_HOME` and `RUSTUP_TOOLCHAIN` from the test's own environment when set. Cases remove or override entries of that base; no test starts from an empty list. `wp258_fixtures_use_the_toolchain_base` greps `xtask/tests/` for hand-built toolchain environments (a `CARGO_HOME` literal outside the helper) as a tripwire. CI runs `cargo test -p xtask` under `scripts/env.sh` with the runner variable set and unset.

## 7. Harness flags (question 4)

`--show-output` goes after cargo's `--`, once, on the command line. Cargo gives it to every test binary, `harness = false` included, and to rustdoc for doc tests. The step appends nothing per binary.

Finding N-6 becomes a statement about the reference command rather than a gate decision: a custom harness in this workspace receives `--show-output` exactly as it does for a developer who types `cargo test -- --show-output`, and must accept libtest's flags. The differential test compares against that command, so a harness that misreads the flag gives the same verdict on both sides.

Rejected: `RUST_TEST_NOCAPTURE=1` in the environment instead. It reaches only libtest harnesses, but it interleaves the output of parallel tests, which breaks the skip-line attribution, and it leaks into every child process of every test.

## 8. Residue: what the step still decides (question 5; replaces §2's item (6) and the capture paragraphs)

| # | Decision | Why it is safe |
|---|---|---|
| R1 | The command line: `--no-fail-fast`, `-- --show-output`, the `kiln` step's `-p` list. No selection flag. | It is the definition of the step; the differential compares against the same line. `--no-fail-fast` does not change the exit status. |
| R2 | `SLIP_REQUIRE_ALL=1` in cargo's environment (so rustc and build scripts see it too). | Same in A0, A1, B and the reference; no Slip build reads it. |
| R3 | A record is run later, by the gate: in parallel with other binaries, longest first, after the doc tests, with piped output, as a child of the gate rather than of cargo. | Argv, cwd and environment are cargo's. Tests that depend on the order of binaries or on their parent were already outside what the gate promises. |
| R4 | A test binary is recognised by byte equality with an `executable` of A0. | A miss runs in place: right, only slower. |
| R5 | `P` must be in the safe byte set. | Otherwise plain mode. |
| R6 | A relative runner program reaches the wrapper unresolved. | The wrapper asks for plain mode; it never resolves. |
| R7 | `NOT_IN_GATE` records are not run (deferred mode only; in plain mode cargo runs them). | Deliberate and printed. The one place the gate can say `ok` where `cargo test` fails; the covering target runs in the same step. |
| R8 | Add-only failures: `E` empty; a corrupt or duplicate record; a record that cannot be started; `--require-no-skips`. | They can only turn `ok` into `FAILED`. Each is pinned. |
| R9 | Variables named `CARGO_TARGET_*_RUNNER` are rewritten whether or not cargo reads them, and restored before anything runs. | A variable cargo ignores is restored unseen. A runner cargo takes from elsewhere is used by cargo directly. |
| R10 | The sentinel key holds a per-run nonce. | A file cannot hold the same key; any other matching `cfg` runner makes cargo refuse, and the gate goes plain. |
| R11 | Phase B rebuilds nothing (same command and environment as A0 but for runner settings, which are not in cargo's fingerprints). | If it did rebuild, the new binary is not in `E` and runs in place. |

No longer decided by the step: which targets are built or run, whether doc tests exist, `required-features`, argv, cwd, any environment variable cargo sets, the library path, the runner's source, split and path resolution, the triple, `CARGO_HOME`, which config files cargo reads.

## 9. Bug classes and probes

**C1. The gate re-decides what cargo decides** (selection, environment, runner, triple). Closed by removal: grep pins below, and the differential.

**C2. A postponed run differs from the run cargo asked for** (argv, cwd, environment, restoration). Probe: the process-view differential.

**C3. A fail-closed or fallback branch with no pin** (round 2 SF-3). Every branch of §4 has a named test and a mutant.

**C4. A test that passes only on its author's host** (round 2 MF-2). The fixture rule of §6.

### The differential (C1), `wp258_differential_gate_equals_cargo_test`

Real cargo. For each workspace × configuration, run the reference command and `xtask ci --step test` (or `--step kiln` shape with `-p`) in the same environment; assert `gate says ci: ok` ⟺ `cargo exit status 0`. No per-case expected verdict is written down. The test asserts separately that the corpus holds both outcomes and that at least the cases marked D ran deferred and those marked P ran plain (read from the step's note), so the comparison cannot become vacuous.

Workspaces:
1. lib, bin and integration tests, passing; the same with a failing unit test; with a failing integration test.
2. An example that fails only at link time (round 2 WA); an example with `test = true` and a failing test; a bench that does not compile (cargo passes).
3. `harness = false`: exits 0; exits 1; treats unknown arguments as filters.
4. Build script with `rustc-env` (including `CARGO_PKG_NAME`), `links`, link-search inside `OUT_DIR` and outside the target dir; a package whose build script runs twice (resolver 2).
5. Doc tests: failing; `should_panic`; `compile_fail`; a bin-only package; `doctest = false`; edition 2024.
6. A `required-features` test that would fail if run; a `test = false` target; a proc-macro crate with tests.
7. Two packages with a test of the same name; `-p` selecting one while the other fails; default members.
8. A test asserting cwd is its manifest directory, that `env!` values equal the runtime values, that `SLIP_CI_TEST_PLAN` is absent and that it sees the runner variable's original value; a test that starts cargo itself.

Configurations:
- no runner (D);
- variable: absolute path (D); with arguments (D); words separated by U+00A0 (D); a bare name on `PATH` (D); `./rel.sh` (P by fallback); empty; whitespace only (both sides fail in cargo);
- variable for another triple only (D by sentinel);
- file: `[target.<triple>]` (in place under it); `[target.'cfg(all())']` (P); both a file `cfg` runner and the variable (D); a runner reached through `include`; a relative runner in a parent directory's config; a runner in `$CARGO_HOME/config.toml`; an array runner;
- a runner that exits 3; a runner that exits 0 without running anything;
- `CARGO_BUILD_TARGET=<host triple>`; `[build] target` in a file;
- the gate's executable copied to a path with a space (P).

### The process view (C2), `wp258_test_processes_see_what_cargo_gives`

A printing test binary and a printing runner record argv, cwd and the full environment. Under the reference command and under the gate, for the lib test, an integration test, a `harness = false` test and a doc test, the records are equal with no exceptions list. Run deferred and plain. This is review 258b's `zz_review258b_capture_matches_cargo_test`, made permanent and exact.

### Removal pins (C1), `wp258_test_step_holds_no_model_of_cargo`

Source greps over `xtask/src`: no `TomlScanner`, `scan_cargo_config`, `find_cargo_configs`, `parse_runner`, `resolve_runner`, `split_ascii_whitespace` or `split_whitespace` in `ci.rs`/`test_runner.rs`/`ci_env_exec.rs`; no `"--tests"`, `"--doc"`, `"--lib"`, `"--bins"`, `"--examples"`, `"--all-targets"` argument in the test step; `rustc`/`-vV` not reachable from `run_test_step`; `ci-run-test`'s source contains no `join(` on an argument.

### Mutants the round must kill (C3)

| Mutant | Killed by |
|---|---|
| A0 or B gains `--tests` | differential (link-failing example) and `wp258_test_step_builds_what_cargo_test_builds` |
| wrapper defers when no argument is in `E` (doc tests vacuous) | differential (failing doc test) |
| wrapper defers without writing the record | `wp258_every_record_is_replayed` |
| replay drops the last record / ignores a failing record's status | same |
| duplicate record accepted | `wp258_duplicate_record_is_refused` |
| environment not restored (plan variable or runner variable leaks) | process view |
| `fallback` file ignored | `wp258_relative_runner_falls_back_to_cargo` |
| relative `<arg 1>` exec'ed anyway | same |
| A1 failure ignored (deferred mode forced) | differential (file `cfg` runner) |
| sentinel without nonce | `wp258_sentinel_key_cannot_collide` |
| unsafe `P` still rewritten | differential (path with a space) and a unit test |
| `B_ok` ignored | differential (failing doc test, runner exiting 3 in place) |
| `--show-output` appended per binary again | process view (`harness = false` argv) |
| `E` empty accepted | `wp206_zero_binaries_fails_step` |

## 10. Not decided here

1. **The serial cost is bounded, not measured** (§3). The decision does not depend on the exact figure.
2. **The `ci-env` entry probe still calls `rustc -vV`** to name the variable it overrides (WP-256's code, `ci.rs` near line 1812). It tolerates failure and errs toward `FAILED (cargo-env)`. Making it triple-free is a separate small package; I did not design it.
3. **The `required-features` note** (`wp206_mfa_step_env_and_sfb_required_features_note`) is dropped, because producing it means evaluating features as cargo does. If the operator wants the note back it must come from cargo (for example a diff of `cargo metadata` target names against `E`'s `target.name`, with no feature logic), and it must stay a note.
4. **`NOT_IN_GATE` in plain mode** runs the target. Moving the exclusion into the target itself would make both modes agree; not needed for this round.

## Fix round 2 contract

Bug class: **the gate re-decides what cargo decides**. Run your own variant probes for it and list them in the handback. Kiln is not involved. No second reader: the wrapper and the gate compare bytes and never split, resolve or parse a runner, a path or a configuration file.

1. **Step shape.** Replace `capture_test_invocations` and the body of `run_test_step` with §4: A0, mode choice with dry run A1, B, fallback, replay, verdict. `SLIP_REQUIRE_ALL=1` goes into the environment of every cargo command of the step; `-- --show-output` goes on B's command line. Remove the per-spec `--show-output` push and `SLIP_REQUIRE_ALL` upsert, the separate `cargo test --doc`, and `has_doctest_targets`.
2. **Wrapper.** Replace `ci-capture-test` with `ci-run-test` exactly as the five numbered steps of §4. Plan directory: `executables` (NUL-separated paths of `E`), `restore` (NUL-separated name, value pairs), `records/`, `fallback`. Keep the `SLIPCAP1` record format and the signal-safe directory guard. The record holds the restored environment.
3. **Overrides.** Build `OVERRIDE_ENV` and `OVERRIDES` as in §4. No triple, no `CARGO_HOME`, no file is read. `P` outside the safe byte set gives plain mode.
4. **Replay.** A spec is the record: `argv[0]`, `argv[1..]`, cwd, environment, `replace_env`. Remove the `runner` parameter from `RunOptions`, `run_test_step` and `format_step_header`'s inputs; the header's `runner=` comes from the records (§4). Refuse corrupt and duplicate records. Missing members of `E` are not an error.
5. **Delete** from `xtask/src/test_runner.rs` and `ci.rs`: `TomlScanner`, `scan_cargo_config`, `config_has_target_runner`, `ConfigScan`, `find_cargo_configs`, `is_config_candidate`, `push_unique_config`, `is_valid_toml_bare_scalar`, `resolve_runner`, `parse_runner`, `resolve_executable`, `target_triple` (keep `target_triple_with_env` only for the `ci-env` probe), `runner_env_var` if unused, `expected_test_targets*`, `enabled_features`, `parse_package_features`, `verify_specs_match_metadata`, `verify_results_match_expected`, `format_skipped_features_note`, `has_doctest_targets`, the `CARGO_HOME` return of `probe_cargo_env`, the runner resolution block of `ci::run` and the `runner` failure name. Keep `cargo metadata` only for `target_directory` and the package-id-to-name join used by timing keys and `NOT_IN_GATE`.
6. **Tests removed with their code:** the scanner tests (`wp258_ruling_b_scanner_…`, `wp258_include_runner_fails_closed`, `wp258_build_target_bom_hex_and_home_unset_ruling_b`, `wp258_variant_config_runner_shapes_and_no_false_positives`, `wp206_runner_resolution_config_and_errors`), `wp258_doc_tests_skipped_when_no_lib_target` and the `required-features` note half of `wp206_mfa_…`. Each config shape they covered becomes a row of the differential. `wp258_test_runner_refuses_cargo_config_runners` flips to `wp258_config_runners_are_cargos`: R1–R4 and neon give the verdict of the reference command, and a printing runner shows cargo's runner ran.
7. **Tests added, all permanent and non-`zz`, real cargo unless noted:**
   - `wp258_differential_gate_equals_cargo_test` (§9, the full table);
   - `wp258_test_processes_see_what_cargo_gives` (§9);
   - `wp258_test_step_builds_what_cargo_test_builds` (round 2 finding 1: the link-failing example gives `ci: FAILED (test)`);
   - `wp258_runner_split_from_cargo` (finding 4: `marker.sh<U+00A0>--x` runs `marker.sh` with `--x`, deferred);
   - `wp258_duplicate_record_is_refused` (finding 3's successor to `wp258_capture_extra_record_is_refused`; unit level, kills MP1's shape) and `wp258_every_record_is_replayed`;
   - `wp258_relative_runner_falls_back_to_cargo`, `wp258_sentinel_key_cannot_collide`, `wp258_test_step_holds_no_model_of_cargo`, `wp258_fixtures_use_the_toolchain_base`;
   - `wp240_cargo_command_strips_pair_test_vars_from_all_steps` unchanged and passing under `scripts/env.sh`, runner variable set and unset (finding 2).
8. **Fixtures.** Add `gate_fixture_env()` (§6) and move every gate-spawning test of `xtask/tests/ci.rs` that builds a toolchain environment by hand onto it. The fake cargo must run test executables through the runner it is given (the rewritten variable, else the `--config` sentinel), as real cargo does in probes `s1` and `s2b`; real-cargo tests are the authority where they disagree.
9. **Mutants.** Run every mutant of §9's table, SHA-256 before and after, and list the killing test.
10. **Spec.** Rewrite `spec/harness.md` §2: the runner-resolution bullet goes; the test-step paragraph becomes §4; "What a green gate does not show" item (6) becomes the table of §8; the step table's `test` row reads `cargo test --no-fail-fast -- --show-output over the selected crates`; remove `ci: FAILED (runner)`. Correct the WP's Finding 7 wording (round 2 finding 5).
11. **Done:** `cargo test -p xtask` unfiltered with the runner variable set and unset, clippy, and the full `cargo xtask ci` under `scripts/env.sh`. The handback states the wall time of `test` and `kiln` beside main's (95 s and 1591 s) and the mode each ran in (both must be deferred on this host).

## Bug classes and probes

| Class | What closes it | Probes |
|---|---|---|
| C1: the gate re-decides what cargo decides | the code that decided is deleted; one reference command | `wp258_differential_gate_equals_cargo_test`, `wp258_test_step_holds_no_model_of_cargo`, `wp258_test_step_builds_what_cargo_test_builds`, `wp258_runner_split_from_cargo`, `wp258_config_runners_are_cargos` |
| C2: a postponed run differs from cargo's | records are cargo's bytes, restored and replayed verbatim | `wp258_test_processes_see_what_cargo_gives`, `wp258_every_record_is_replayed` |
| C3: an unpinned fail-closed or fallback branch | one named test and one mutant per branch of §4 | `wp258_duplicate_record_is_refused`, `wp258_relative_runner_falls_back_to_cargo`, `wp258_sentinel_key_cannot_collide`, `wp206_zero_binaries_fails_step`, the mutant table |
| C4: a test that depends on its author's host | one fixture base for the toolchain environment | `wp258_fixtures_use_the_toolchain_base`, wp240 under `env.sh` both ways |
