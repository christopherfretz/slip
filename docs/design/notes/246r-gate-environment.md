# WP-246 design revisit: the gate runs in its own environment (2026-12-02)

Read at head `91857a5fc`: `xtask/src/ci.rs`, `transform.rs`, `test_runner.rs`, `spec/harness.md` §2 and §6.4, `docs/wp/WP-246.md`, both findings files, neon's handback.

## 0. The diagnosis

Both wrong answers have one cause. The gate inherits the caller's whole environment and subtracts a list of names. A subtraction list is only right when it is complete, and nobody can know when it is: round 1 missed `KILN_RESOURCE_DIR` and `CCC_OVERRIDE_OPTIONS`, FR1's sweep missed `KILN_DEFAULT_GCC` and the seeds, and cargo's `[env]` adds names back after the subtraction. A miss is silent (`ci: ok`).

The design inverts the default. The gate builds one environment from a fixed list of names and gives exactly that to every process it starts. A missing name then shows up as a loud failure (a tool cannot run), never as a silent green. Three additions close what an allow-list alone cannot:

- cargo re-adding `[env]` entries to what it runs (a probe at gate entry);
- `transform` and `clang-lint` running under `cargo run` (they are spawned directly);
- an oracle that has stopped rejecting, by whatever route (a canary compile).

Two facts measured here with cargo 1.95.0 and a scratch crate (since deleted):

- Cargo `[env]` reaches `rustc` as well as the program `cargo run` starts: `option_env!("ZZ_COMPILE")` saw the `[env]` value. So `[env]` can set compile-time inputs such as `KILN_DEFAULT_GCC`, and removal by `ci` cannot stop it.
- With a cleared environment (`PATH`, `HOME`, `CARGO_HOME`, `RUSTUP_HOME`, `CARGO_TARGET_DIR` passed), the child of `cargo run` saw exactly these additions: `CARGO`, `CARGO_MANIFEST_DIR`, `CARGO_MANIFEST_PATH`, `CARGO_PKG_*`, `LD_LIBRARY_PATH`, `RUSTUP_TOOLCHAIN`, `RUSTUP_TOOLCHAIN_SOURCE`, `RUST_RECURSION_COUNT`, `SSL_CERT_DIR`, `SSL_CERT_FILE`, and the three `[env]` entries (the `force = true` one overriding the exported value). `PATH` was unchanged. So "what cargo injected" is computable by difference.

Also measured: `clang++-19 -fsyntax-only` on `int zz = "not an int";` exits 1, and exits 0 under `CCC_OVERRIDE_OPTIONS="# +-E"` (G1 confirmed). A `clang++.cfg` in `~/.config/clang` was not loaded by Debian's clang 19, so default config files are not a demonstrated hazard on our hosts.

## 1. Threat model

**A green gate guarantees** that every verdict in it was produced from the repository's checked-out sources by the tools the `host:` line names, by version and by resolved path; that every process the gate started ran with only the *gate environment*, a fixed list of variable names, each of which is recorded on the `host:` line, set by the gate, or unable to choose a tool, an input or a verdict; that cargo added no variable of its own configuration to what it ran; and that the clang oracle rejected an ill-formed program in that same run. **It guarantees this against whatever configuration a developer or host happens to have:** exported variables, cargo `[env]` at any level (plain or `force = true`), and the order of `PATH`, including a wrapper directory such as ccache's. **It does not defend against configuration built to fool it:** a program at the recorded path that forges its version or behaves almost like clang, configuration changed during the run, or altered toolchain files. Those are named residues (below).

Classification:

| Finding | What it is | Scope | Closed by |
|---|---|---|---|
| F0 (round 1, WA) | cargo `[env]` `SLIP_CLANG` | in scope (a developer's cargo config) | gate environment + entry probe + direct spawn |
| F1 | exported `SLIP_P1_LIST`, `SLIP_CASE`, `SLIP_PITFALLS_ONLY` (and FR1's two more) | in scope (stray export) | gate environment: not on the list |
| F2 | `KILN_RESOURCE_DIR`, `CCC_OVERRIDE_OPTIONS` exported | in scope | gate environment |
| F3 | mutant R2 (empty values) | test gap | existing test, kept |
| Follow-ups | `CPATH` family, `SLIP_CI_HOST_ROOT` | in scope | `CPATH` family removed (no longer recorded); `host_root=` stays |
| N1 | audit row | doc | done in FR1 |
| G1 (WA) | cargo `[env]` `CCC_OVERRIDE_OPTIONS` disables the oracle | in scope | as F0, plus the oracle canary, which catches a disabled oracle whatever the route |
| G2 | basename-only mutant survives | test gap | decoy case (§4) |
| G3 | `clang++-19` wrapper earlier on `PATH` | **recording is in scope** (ccache and distcc do this); **rejecting it is residue R1** (a forged version is adversarial) | resolved path on the `host:` line |
| G4 | `KILN_DEFAULT_GCC` at compile time | in scope | gate environment (exported) + entry probe (`[env]`) |
| G5 | seed variables | in scope | gate environment: not on the list |
| N | `host:` values not escaped | in scope | quoting rule (§3) |

Named residues, each stated in spec §2 (text in §5):

| | Residue | Pin |
|---|---|---|
| R1 | A program at the recorded path that is not the real compiler (a `PATH` wrapper, forwarding or forging). The gate records the path; it does not reject. | the G3 test asserts `ci: ok` with the wrapper's path on the `host:` line |
| R2 | Cargo's configuration other than `[env]`: rustflags, rustc wrappers, profiles, patches, target directory, the test runner (already named in the step header), whether from a config file or from `CARGO_*`/`RUSTFLAGS` variables. The gate builds as cargo is configured. | `wp246_residue_cargo_configuration_passes_through` |
| R3 | An `[env]` entry whose name is one cargo or rustup sets itself for what it runs (`LD_LIBRARY_PATH`, `SSL_CERT_*`, `CARGO_PKG_*`, `RUSTUP_*`, …) is not seen by the probe. | a probe-test case with `[env] SSL_CERT_FILE` asserts `ci: ok` |
| R4 | Host state that is not environment: file contents of the named tools, dotfiles under `$HOME`, versions of the tools `preflight` checks only for presence (`patch`, `git`, `python3`, `cmake`, `make`, `df`). For clang, the canary bounds it: an oracle that cannot reject fails the step. | the canary tests |
| R5 | Outside the gate (`cargo test`, `cargo xtask transform` run directly) every override still works. By design. | existing `find_clang`/`SLIP_CLANG` tests in `xtask/tests/transform.rs` |
| R6 | `slip_script/tests/header.rs` deliberately uses every C++26 compiler on `PATH` and logs each version (N1). | unchanged |

## 2. The mechanism: decided

**The allow-list environment**, with direct spawn (the reviewer's (i)) as one of its parts. The reviewer's (ii), "the child reports every override it sees", is rejected: it is the same list of names, moved into the child.

Why not (i) alone: it removes cargo's `[env]` from `transform` and `clang-lint` only. Exported variables still depend on the subtraction lists (G4 and G5 were exported, not `[env]`), and `[env]` still reaches every build and the doc tests.

Why not the allow-list alone: cargo re-adds `[env]` to whatever it runs, after `ci` cleared it.

### 2.1 The gate environment

`ci` computes it once, at entry, from its own process environment, and uses it for two things only: every lookup `ci` itself makes (`PATH`, `RUSTC`, runner variables, the knobs), and the environment of every process `ci` starts. Every `Command` in `ci.rs` and `test_runner.rs`, including the `--version`, `rustc -vV` and `git` probes, is built by one constructor that calls `env_clear()` and then sets the gate environment. Nothing else in the gate reads `std::env`.

Names passed through unchanged when set (exact names unless marked as a prefix):

| Group | Names | Why it cannot make a silent green |
|---|---|---|
| Recorded | `PATH`, `RUSTC`, `SLIP_KILN_PIN`, `SLIP_CI_HOST_ROOT` | on the `host:` line: resolved clang paths, `rustc=`, `kiln=`, `host_root=` |
| Process basics | `HOME`, `USER`, `LOGNAME`, `TMPDIR`, `TERM`, `NO_COLOR` | locations and display (R4 for `$HOME` dotfiles) |
| Cargo and rustup | prefix `CARGO_`, prefix `RUSTUP_`, `CARGO`, `RUSTC_WRAPPER`, `RUSTC_WORKSPACE_WRAPPER`, `RUSTDOC`, `RUSTFLAGS`, `RUSTDOCFLAGS`, `RUST_BACKTRACE` | cargo's configuration (R2); the runner is named in the step header |
| Scheduling and limits | `MAKEFLAGS`, `SLIP_JOBSERVER_FIFO`, `KILN_JOBSERVER_FIFO`, `SLIP_JOBS`, `SLIP_CI_JOBS`, `SLIP_CI_EST_RSS_KB`, `SLIP_TEST_RSS_CAP_KB`, `RUST_TEST_THREADS` | how many run at once, not what they decide |
| Stricter only | `SLIP_CI_REQUIRE_NO_SKIPS`, `SLIP_TEST_VOLUME` | can only add a failure |
| Work directories | `SLIP_TEST_ROOT` | where scratch goes |

Set by the gate, never taken from the caller: `SLIP_REQUIRE_ALL=1` for test binaries and doc tests (absent for `transform` and `clang-lint`, because it is not on the list); the per-binary `CARGO_*` and `OUT_DIR` values `build_specs` already computes; `CARGO_MANIFEST_DIR=<root>/xtask` for the directly spawned `xtask` (`xtask::repo_root()` reads it at run time).

Everything else is absent. That includes every FR1 list entry, `CPATH`, `CPLUS_INCLUDE_PATH`, `C_INCLUDE_PATH`, `KILN_DEFAULT_GCC`, `KILN_DEFAULT_LLVM_DIR`, `SLIP_VERIFY_SEED`, `SLIP_REDUCE_SEED`, `LD_LIBRARY_PATH`, `LD_PRELOAD`, locale variables (the gate runs in the POSIX locale, which is what our hosts already do: `LANG` and `LC_ALL` are unset here) and `SLIP_CORPUS_DIR` (every reader is `#[ignore]`).

Decisions inside this:

- **`CPATH` family: removed, not recorded.** Kiln reads none of them, so with one set the oracle and Slip already see different headers. A host that truly needs one fails loudly and the name can then be added as a recorded field.
- **Seeds: removed.** To replay a seed, run the test directly (R5).
- **No prefix for `SLIP_` or `KILN_`.** Prefixes are how `SLIP_CI_HOST_ROOT`-style names slip through.
- **The list may grow in FR2 only as a loud failure demands.** If the full gate fails because a tool needs a variable, the implementer adds the exact name, with its row (reader, group, why) in the spec table and in the handback. If the need is `LD_LIBRARY_PATH` for a test binary, `ci` sets it the way `build_specs` sets cargo's variables; it is not passed through.
- **One informational line** after `host:` when the caller's environment holds `SLIP_*` or `KILN_*` names that are not passed: `ci: note: not in the gate environment: <names, sorted>`. It replaces the FR1 refusals' "unset this" message. It is a courtesy, not a guarantee.
- **`SLIP_BLESS` stays refused** at entry (WP-090's rule and test, unchanged). It is the only refusal.

### 2.2 Direct spawn

The `transform` and `clang-lint` steps start `<xtask> transform [--clang-lint]`, where `<xtask>` is `std::env::current_exe()` resolved once at gate entry (a parameter of `ci::run`, so tests pass a fake). No cargo sits between `ci` and the oracle. With the test binaries, which `test_runner` already spawns directly, every run-time verdict except the doc tests now comes from a process whose environment is exactly the gate environment. `transform`'s own `cargo build -p slip_cli` inherits the gate environment; the `slip` it builds is then spawned directly, as today.

If `current_exe()` cannot be resolved or started (the binary was replaced during the run), the step fails with the `cannot run` message. That is loud.

### 2.3 The entry probe: what cargo adds

Builds and doc tests must go through cargo, and cargo applies `[env]` to `rustc`, build scripts and doc tests. So before the first step that runs cargo, `ci` runs once:

```
$CARGO run --quiet --package xtask -- ci-env
```

in the repository root with the gate environment. `ci-env` is a new hidden `xtask` command that prints its environment as NUL-terminated `NAME=value` records. `ci` compares it with the gate environment. A variable that is absent from the gate environment, or has a different value, is an *injection* unless its name is one cargo or rustup sets itself:

- exact: `CARGO`, `CARGO_HOME`, `RUSTUP_HOME`, `LD_LIBRARY_PATH`, `RUST_RECURSION_COUNT`, `SSL_CERT_DIR`, `SSL_CERT_FILE`;
- prefix: `CARGO_PKG_`, `CARGO_MANIFEST_`, `RUSTUP_`.

`PATH` gets no exemption: it was unchanged in the measurement. If the implementer finds rustup prepending on some launch path, the only allowed difference is leading entries equal to `$CARGO_HOME/bin` or under `$RUSTUP_HOME/toolchains/`, and the spec says so.

Any injection fails the gate before any step:

```
ci: cargo adds SLIP_CLANG to what it runs (an [env] entry of a cargo configuration file); the gate runs only in its own environment: remove the entry
ci: FAILED (cargo-env)
```

The exemption list errs in the loud direction: a name cargo sets that the list lacks fails the gate and names itself.

This is what makes G4 closed for `[env]` and not only for exports, and it covers the doc tests. It runs with `--quick` too (the `test` step builds). It is skipped only when no selected step runs cargo (`preflight`, `lint`). Cost: one `cargo run` of an already-built binary.

### 2.4 `cargo xtask ci` itself runs under `cargo run`

So `[env]` reaches `ci`'s own process, and `ci` cannot tell an `[env]` value from an exported one. It does not need to:

- An injected name **not on the list** goes no further than `ci`: no child gets it from `ci`, and the probe fails the gate because cargo would give it to the builds.
- An injected name **on the list** (reviewer's case C, a forced `PATH`) simply *is* the gate's value. `ci`, the probes, the `host:` line and every child use that one value, and the `host:` line records what it selects (the wrapper's path). Child cargos apply the same `[env]` and arrive at the same value, so the probe passes.
- `ci` run as a bare binary (not through cargo) does not see `[env]`; its cargo children do. The probe sees the difference and fails. Both launches are covered.

### 2.5 The oracle canary

G1's wrong answer was not "a variable got through". It was "the oracle stopped rejecting and nothing noticed". That deserves a check that does not depend on knowing the route, in the spirit of §6.4's mutation oracle.

Before its first oracle compile, `xtask transform` (normal runs and `--clang-lint`) compiles two built-in sources with the selected compiler, using the same function and environment that build the oracle's command line (`-fsyntax-only`, `-MD -MF` included where the oracle uses them):

- `int slip_canary = 0;` must exit 0;
- `int slip_canary = "not an int";` must exit non-zero.

Otherwise the run fails and no test is judged:

```
transform: ERROR the clang oracle is not checking: <compiler> accepted an ill-formed program
transform: ERROR the clang oracle cannot run: <compiler> rejected `int slip_canary = 0;`
```

(`clang-lint:` prefix for `--clang-lint`.) This holds outside the gate as well: a `SLIP_CLANG` wrapper that accepts everything fails a direct `cargo xtask transform`. Two compiles per run.

### 2.6 What FR1 keeps and what goes

Deleted:

- `TOOL_OVERRIDE_VARS` and both removal loops;
- `PAIR_TEST_VARS`, `build_specs`' `env_remove` parameter and `BinarySpec::env_remove` (the binaries start from a cleared environment);
- `FORBIDDEN_GATE_VARS` and `gate_entry_refusals`, except the `SLIP_BLESS` refusal;
- `INCLUDE_PATH_ENV_VARS` and the `CPATH=`-style `host:` fields;
- `cmd.env_remove(REQUIRE_ALL)`;
- `cargo xtask transform` as the step's command.

Kept:

- `transform` printing `clang: <path> (<version>)`: it is the log's record of the compiler that ran.
- `verify_clang_oracle`. With direct spawn it can only fail if `ci`'s and `transform`'s lookups disagree, but it is the one end-to-end statement that the compiler the oracle used is the one the `host:` line names, and it is what would catch a later change to either lookup. It now compares against the `host:` line's `clang++-19` and `clang++-19.path` fields.
- `host_root=`.
- The sweep table in `docs/wp/WP-246.md`, rewritten as "on the list / not on the list".

## 3. The `host:` line

Fields, in this order, separated by `; `:

| # | Key | Value | Present |
|---|---|---|---|
| 1 | `rustc` | first line of `--version` of `$RUSTC`, else `rustc` on `PATH` | always (`missing`) |
| 2 | `clang++-19` | first line of `--version` | always (`missing`) |
| 3 | `clang++-19.path` | the resolved path: first executable `clang++-19` on `PATH`, parent directory canonicalized, file name kept (`resolve_clang_path`, the function `transform` uses for its `clang:` line) | always (`missing`) |
| 4 | `clang-19` | first line of `--version` | always (`missing`) |
| 5 | `clang-19.path` | as 3 | always (`missing`) |
| 6 | `libc++` | as today | always (`missing`) |
| 7 | `libstdc++` | as today | always (`missing`) |
| 8 | `kiln` | as today (honours `SLIP_KILN_PIN`) | always (`unknown`) |
| 9 | `host_root` | `SLIP_CI_HOST_ROOT` | only when not `/` |

Example:

```
host: rustc=rustc 1.95.0 (59807616e 2026-04-14); clang++-19=Debian clang version 19.1.7 (3+b1); clang++-19.path=/usr/bin/clang++-19; clang-19=Debian clang version 19.1.7 (3+b1); clang-19.path=/usr/bin/clang-19; libc++=19.1.7; libstdc++=14; kiln=ad39b2f43
```

Answers to the brief's four items:

- **Resolved paths (G3): yes,** as separate fields, not `(<path>)` after the version. Versions already end in a parenthesis, so a suffix form would be ambiguous.
- **Compile-time inputs (G4): no field.** `KILN_DEFAULT_GCC` and `KILN_DEFAULT_LLVM_DIR` cannot reach a gate build: not on the list when exported, and a failed probe when in `[env]`. Slip is then built with Kiln's own default, which is what `kiln=` names.
- **Seeds (G5): no field.** They do not reach the binaries.
- **Escaping (N):** a value is written bare when it is non-empty, has no `;`, `"`, `\` or control character, and no leading or trailing space. Otherwise it is written as a Rust debug string (`"…"`, `str::escape_debug`). A non-UTF-8 value is converted lossily and always quoted. `ci::parse_host_line` is added so the rule is testable by round trip; it splits on `; ` outside quotes.

## 4. Tests and mutants

Every finding keeps a permanent non-`zz` test. Names are kept where the assertion survives, so the history of each finding stays findable.

| Finding | Permanent test (`xtask/tests/ci.rs` unless noted) | Asserts |
|---|---|---|
| (new) the class | `wp246_only_the_gate_environment_reaches_children` | With a sentinel `ZZ_UNLISTED` and every formerly listed name exported, over the full gate order: every cargo command, test binary, `xtask` child and `--version`/`git` probe logs its whole environment; each name is on the list or gate-set, each passed value is the caller's. A fake `clang++-19` and `git` on `PATH` do the logging for the probes. |
| F0, G1 | `wp246_f0_cargo_env_force_slip_clang_caught_by_gate` (real cargo, scratch `CARGO_HOME` and an ancestor `.cargo/config.toml`) | For each of `SLIP_CLANG`, `SLIP_CLANGXX`, `SLIP_BIN`, `KILN_RESOURCE_DIR`, `CCC_OVERRIDE_OPTIONS`, `CPATH`, `KILN_DEFAULT_GCC`, `SLIP_VERIFY_SEED`, and a sentinel, plain and `force = true`: `ci: FAILED (cargo-env)` naming the variable, no step run. The `CCC_OVERRIDE_OPTIONS="# +-E"` case uses the reviewer's fixture that fails clang (case D). Also: no `[env]` gives `ci: ok`; an `[env]` entry equal to a listed exported value gives `ci: ok`; `[env] SSL_CERT_FILE` gives `ci: ok` (R3); the `xtask` binary run directly (not through cargo) with an `[env]` sentinel fails the same way. |
| G1, the wrong answer itself | `xtask/tests/transform.rs`: `wp246_clang_oracle_canary_fails_an_oracle_that_accepts_everything` | Direct `xtask transform --clang-lint` and a normal run, with (a) `CCC_OVERRIDE_OPTIONS="# +-E"` exported and (b) `SLIP_CLANG` an accept-all wrapper: the run fails with the "not checking" line and judges no test. With a reject-all wrapper: the "cannot run" line. |
| F0, G1 route | `wp246_transform_steps_do_not_run_through_cargo` | The fake cargo logs no `xtask transform`; the fake `xtask` logs `transform` and `transform --clang-lint` with the gate environment and `CARGO_MANIFEST_DIR=<root>/xtask`. |
| F0, G2 | `wp246_f0_transform_and_clang_lint_oracle_mismatch_fails_step` | Existing cases, plus a decoy named `clang++-19` in another directory with the real version, and the real path with another basename (`clang-19`): both fail. |
| G3, R1 | `wp246_g3_host_line_names_the_resolved_clang_paths` | A forwarding wrapper `clang++-19` earlier on `PATH` that prints the real version: `clang++-19.path=` is the wrapper's path, and `ci: ok`. The same through cargo `[env] PATH = { force = true }` in the real-cargo test (case C). A symlinked directory on `PATH` prints the canonical parent. |
| G4 | `wp246_g4_kiln_default_gcc_never_reaches_the_build` (the reviewer's probe, renamed) | Exported `KILN_DEFAULT_GCC` and `KILN_DEFAULT_LLVM_DIR` are absent from `cargo test --no-run`, clippy, `release` and doc tests. |
| G5 | `wp246_g5_seeds_never_reach_test_binaries` (the reviewer's probe, renamed) | As named, for the `test` and `kiln` binaries. |
| N | `wp246_host_line_values_are_quoted_and_parse_back` | `host_root` values containing `; `, `"`, `\`, a newline, a leading space, non-UTF-8: `parse_host_line(format_host_line(x)) == x`, and the line has one line. |
| F1 | `wp246_f1_verdict_and_narrowing_vars_never_reach_test_binaries` (replaces `…_refused_at_entry`; the round-1 probe's form) | All six FR1 names except `SLIP_BLESS`, set to `1` and to `""`: `ci: ok`, no binary sees them, and the note line names the `SLIP_*` ones. `wp090_the_gate_never_blesses` is unchanged. |
| F2, F3 | `wp246_tool_overrides_never_reach_any_cargo_command_or_test_binary`, `wp246_slip_clang_never_reaches_transform_and_clang_lint` | Unchanged assertions (empty values included); the second now reads the fake `xtask`'s log. |
| Follow-ups | `wp246_host_line_records_non_default_host_root_and_no_include_env` | `host_root=` as before; exported `CPATH`, `CPLUS_INCLUDE_PATH`, `C_INCLUDE_PATH` are not on the line and reach no child. |
| Pair tests (WP-206, WP-240) | `wp206_m13_…`, `wp240_cargo_command_strips_pair_test_vars_from_all_steps` | Unchanged assertions. |
| R2 | `wp246_residue_cargo_configuration_passes_through` | Exported `RUSTFLAGS` and `CARGO_PROFILE_DEV_DEBUG` reach every cargo command unchanged and are not on the `host:` line. A deliberate pin: changing it is a spec change. |

Mutants, one at a time, each killed by a named test, with SHA-256 before and after as in FR1:

| Mutant | Must be killed by |
|---|---|
| M-E1 no `env_clear` on cargo commands | `…only_the_gate_environment…`, G4 test |
| M-E2 no `env_clear` on test binaries | `…only_the_gate_environment…`, G5 and F1 tests |
| M-E3 no `env_clear` on the `xtask` child | `…slip_clang_never_reaches_transform_and_clang_lint` |
| M-E4 no `env_clear` on the `--version`/`git` probes | `…only_the_gate_environment…` |
| M-E5a..h add one name to the list: `SLIP_CLANG`, `CCC_OVERRIDE_OPTIONS`, `KILN_RESOURCE_DIR`, `KILN_DEFAULT_GCC`, `SLIP_VERIFY_SEED`, `SLIP_P1_LIST`, `CPATH`, `SLIP_DIGEST_ONLY` | the test of that finding |
| M-E6 pass the prefix `SLIP_` | `…only_the_gate_environment…` |
| M-E7 `SLIP_REQUIRE_ALL` passed through from the caller to `transform` | `wp240_show_output_and_transform_env_contract` |
| M-P1 skip the entry probe | the real-cargo test |
| M-P2 probe compares names only | real-cargo test, bare-binary case with a forced listed name of another value |
| M-P3 the probe's exemption covers every name | real-cargo test |
| M-D1 the steps run `cargo xtask transform` again | `…transform_steps_do_not_run_through_cargo` |
| M-F0a, M-F0b, M-F0c-path, M-F0c-ver (FR1's) | as in FR1 |
| **R-basename** (path compared by file name) | the decoy case |
| R-dirname (path compared by parent only) | the other-basename case |
| M-C1 canary off; M-C2 only the well-formed half; M-C3 only the ill-formed half | the canary test (accept-all, reject-all) |
| M-H1 no `.path` fields; M-H2 `.path` from an uncanonicalized lookup | G3 test |
| M-H3 no quoting | N test |
| M-B1 drop the `SLIP_BLESS` refusal | `wp090_the_gate_never_blesses` |
| M-TR-lint, M-TR-all (FR1's) | as in FR1 |

## 5. The package

**One fix round, FR2, on PR #88** (`wp/246-gate-clang-oracle`), not a re-cut. What FR1 built that survives (the `clang:` line, its check, `host_root=`, the finding-named tests, the variable sweep) is the base FR2 stands on, and one PR keeps each finding next to its test. The WP's title becomes "the gate runs in its own environment, and its record names its oracle"; size M. Files: `xtask/src/ci.rs`, `test_runner.rs`, `transform.rs`, `main.rs` (`ci-env`), `xtask/tests/ci.rs`, `xtask/tests/transform.rs`, `spec/harness.md` §2 and §6.4, `docs/wp/WP-246.md`. No crate source, no Kiln change.

The brief to the implementer names the bug class as: **a subtraction list that must be complete** (of variable names, or of routes into a child). Its variant probes are: one more unlisted name per reader the sweep table knows; each spawn site without the constructor; `[env]` at each config level, plain and forced, for builds and doc tests.

**Stop condition.**

- FR2 is done when every test of §4 exists and passes, every mutant is killed, `cargo test -p xtask` and clippy are clean, and a full `cargo xtask ci` is green on a head that holds main. Then the independent re-check.
- A re-check finding in residues R1 to R6 is not a finding against this unit.
- A re-check finding that some process the gate starts did **not** get the gate environment (a spawn site missed) is an implementation miss: fixed with its test on the same PR, one round (FR3) at most.
- A re-check finding of a silent green **with** the gate environment in force and the probe passing means the hazard is not an environment route. The unit merges as it stands if the finding is recorded as a residue with a pin; the hazard becomes its own work package. It does not become FR3.
- A name on the allow-list shown to choose a tool or soften a verdict is a one-line removal with its test, not a round.
- If FR3 does not end in MERGE, trigger (d) applies and the unit goes to the operator.

### Spec text: `spec/harness.md` §2

Replace the bullet "Before any step runs, the gate refuses…" with:

```
- Before any step runs, the gate refuses to run if `SLIP_BLESS` is set
  (even empty; `spec/landed/api/WP-090.md`). Otherwise its first line
  names the host's toolchain and the pinned Kiln commit, as fields
  separated by `; `, in this order:
  `host: rustc=<ver>; clang++-19=<ver>; clang++-19.path=<path>; clang-19=<ver>; clang-19.path=<path>; libc++=<ver>; libstdc++=<ver>; kiln=<pin>`
  followed by `; host_root=<path>` when `SLIP_CI_HOST_ROOT` is not `/`.
  `<ver>` is the first line of `--version`; `<path>` is the first
  executable of that name on `PATH`, with its directory made canonical
  and its file name kept. An absent tool is `missing` in both fields.
  A value is written bare unless it is empty, has a `;`, `"`, `\` or
  control character, or starts or ends with a space; then it is written
  as a Rust debug string. `ci::parse_host_line` reads the line back.
- When the caller's environment holds `SLIP_*` or `KILN_*` variables
  that are not part of the gate environment (below), the next line is
  `ci: note: not in the gate environment: <names>`, sorted.
- Before the first step that runs cargo, the gate runs
  `cargo run --quiet --package xtask -- ci-env` in the gate environment
  and compares the environment that command reports with the gate
  environment. A variable that is new or changed, and is not one cargo
  or rustup sets itself (`CARGO`, `CARGO_HOME`, `RUSTUP_HOME`,
  `LD_LIBRARY_PATH`, `RUST_RECURSION_COUNT`, `SSL_CERT_DIR`,
  `SSL_CERT_FILE`, and the prefixes `CARGO_PKG_`, `CARGO_MANIFEST_`,
  `RUSTUP_`), comes from an `[env]` entry of a cargo configuration
  file. The gate then prints
  `ci: cargo adds <NAME> to what it runs (an [env] entry of a cargo configuration file); the gate runs only in its own environment: remove the entry`
  for each, then `ci: FAILED (cargo-env)`, and no step runs.
```

In the `transform` and `clang-lint` bullets, replace "runs `cargo xtask transform`" and "runs `cargo xtask transform --clang-lint`" with "runs this `xtask` executable itself, `transform` (§6.3)" and "…`transform --clang-lint`", each followed by: "started directly, not through cargo". Change the step table's `clang-lint` row the same way.

Replace the paragraph "Cargo is `$CARGO` if set … (WP-246)." up to, but not including, "A cargo that cannot be started…" with:

```
**The gate environment.** Every process the gate starts (cargo, the
test binaries, `xtask transform`, the host probes) runs with a cleared
environment holding only the variables of this table, taken from the
caller when set, and the gate reads its own settings from the same
set. A variable that is not in the table reaches nothing the gate
runs, whatever the caller exports and whatever value it has.

| Group | Variables |
|---|---|
| recorded on the `host:` line | `PATH`, `RUSTC`, `SLIP_KILN_PIN`, `SLIP_CI_HOST_ROOT` |
| process basics | `HOME`, `USER`, `LOGNAME`, `TMPDIR`, `TERM`, `NO_COLOR` |
| cargo and rustup | `CARGO`, every `CARGO_*`, every `RUSTUP_*`, `RUSTC_WRAPPER`, `RUSTC_WORKSPACE_WRAPPER`, `RUSTDOC`, `RUSTFLAGS`, `RUSTDOCFLAGS`, `RUST_BACKTRACE` |
| scheduling and limits | `MAKEFLAGS`, `SLIP_JOBSERVER_FIFO`, `KILN_JOBSERVER_FIFO`, `SLIP_JOBS`, `SLIP_CI_JOBS`, `SLIP_CI_EST_RSS_KB`, `SLIP_TEST_RSS_CAP_KB`, `RUST_TEST_THREADS` |
| can only add a failure | `SLIP_CI_REQUIRE_NO_SKIPS`, `SLIP_TEST_VOLUME` |
| work directories | `SLIP_TEST_ROOT` |

The gate itself sets `SLIP_REQUIRE_ALL=1` for the test binaries and the
doc tests (the `transform` and `clang-lint` steps run without it), the
`CARGO_*` and `OUT_DIR` values cargo would give each test binary, and
`CARGO_MANIFEST_DIR` for the `xtask` it starts. So the tool overrides
(`SLIP_CLANG`, `SLIP_CLANGXX`, `SLIP_BIN`, `KILN_RESOURCE_DIR`,
`CCC_OVERRIDE_OPTIONS`), the compile-time defaults (`KILN_DEFAULT_GCC`,
`KILN_DEFAULT_LLVM_DIR`), the include-path variables (`CPATH`,
`CPLUS_INCLUDE_PATH`, `C_INCLUDE_PATH`), the seeds (`SLIP_VERIFY_SEED`,
`SLIP_REDUCE_SEED`), the pair tests' variables (§6.1) and the
run-narrowing ones (`SLIP_P1_LIST`, `SLIP_CASE`, `SLIP_PITFALLS_ONLY`,
`WP172_INSPECT_ITEM9`, `SLIP_WP086_DUMP_LIMIT`) never reach the gate;
each still works on a step or test run directly. The gate runs in the
POSIX locale. Cargo is `$CARGO` if set and non-empty, else `cargo` on
`PATH`, run in the repository root.

**What a green gate does not show.** The gate is built against the
configuration a host happens to have, not against one made to fool it.
(1) It records the path of `clang++-19` and `clang-19`; it does not
show that the program there is the real compiler (a wrapper earlier on
`PATH` is recorded, not refused). (2) It builds as cargo is configured:
rustflags, wrappers, profiles, patches and the test runner, from a
configuration file or from `CARGO_*`/`RUSTFLAGS` variables, are not on
the `host:` line (the runner is in each step's header). (3) An `[env]`
entry named like a variable cargo or rustup sets itself is not seen by
the entry check. (4) Files are not environment: the contents of the
named tools, files under `$HOME`, and the versions of `patch`, `git`,
`python3`, `cmake`, `make` and `df` are not recorded; for clang, the
canary of §6.4 fails an oracle that cannot reject.
```

In the later paragraph, delete "whatever the caller exports" after the doc tests and the sentence "The `transform` and `clang-lint` steps run with `SLIP_REQUIRE_ALL` removed from their environment, whatever the caller exports (their", keeping the reason as: "The `transform` and `clang-lint` steps run without `SLIP_REQUIRE_ALL` (their `require:` checks are host properties…".

### Spec text: `spec/harness.md` §6.4, the "Clang." paragraph

```
**Clang.** The compiler is `$SLIP_CLANG` if set, else `clang++-19`, else
`clang++` on `PATH`. When a compiler is selected, `xtask transform`
(normal runs and `--clang-lint`) prints
`clang: <resolved-abs-path> (<--version>)`, the path resolved as on the
gate's `host:` line (§2). Before the first oracle compile it runs the
compiler, exactly as the oracle will, on two sources of its own:
`int slip_canary = 0;` must be accepted and
`int slip_canary = "not an int";` must be rejected. If the second is
accepted the run fails with
`<step>: ERROR the clang oracle is not checking: <compiler> accepted an ill-formed program`;
if the first is rejected, with
`<step>: ERROR the clang oracle cannot run: <compiler> rejected …`;
no test is judged either way. In the gate, `SLIP_CLANG` is not part of
the gate environment and `xtask transform` is started directly (§2), so
the compiler is the `clang++-19` on `PATH`; `ci` fails the `transform`
and `clang-lint` steps unless each printed exactly one `clang:` line
whose path and version are the `host:` line's `clang++-19.path` and
`clang++-19`. If there is no compiler the oracle is skipped, the runner
counts it (`clang oracle skipped: <n>`), and `cargo xtask ci` fails
unless it was given `--no-clang`.
```

Also update the `ci.rs` module doc's output block and environment paragraph to match §2.

## 6. For the operator

1. Both wrong answers came from the gate inheriting the whole environment and subtracting names; the design flips it: every process the gate starts gets only a fixed list of variables, so a forgotten name now fails loudly and cannot pass quietly.
2. Cargo's own config can still add variables to builds, so the gate checks at entry what cargo adds and refuses to run if it adds anything; and the clang oracle must reject a known-bad program on every run, so a disabled oracle fails whatever disabled it.
3. One fix round on PR #88, no Kiln change; a wrapper sitting at the recorded compiler path is recorded on the `host:` line, not refused, and the spec says so.
