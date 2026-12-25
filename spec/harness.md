# harness — `cargo xtask`

Status: draft (M0). Implemented by `xtask`. The harness is specified to the
same standard as the tool: a re-implementation of Slip needs a
re-implementable definition of "passes".

`xtask` is a workspace member run through the alias `cargo xtask`. It is
`#![forbid(unsafe_code)]`, links none of the crates that link Kiln, and
reaches `slip` only as a built executable. Its only dependencies are the
workspace crates `slip_model`, `slip_exec` and `slip_verify` (path
dependencies through `[workspace.dependencies]`; `slip_verify` links no Kiln
and depends on Kiln-free workspace crates only, giving the transform runner
the one rule of whether a result permits writing, §6.3), and through
`slip_exec` `signal-hook`, which §3.1 allows.

M0 defines the gate (§2), the lints (§3), the work-package table (§4), the
jobserver commands (§5), performance records (§7) and corpora (§8).
§11 is the probe of a file system that confuses the names of a
hard-linked file, and what the harness relies on of one.
Transform tests (§6) are outlined here and specified with M2. M1 adds the
corpus invariants (§9) and the first demonstration (§10); the pitfall
tests are specified in `spec/pitfalls.md` §1.

## 1. Principles

1. **One definition of the gate.** `cargo xtask ci` is what "the gate" means
   locally and in any CI system; CI configuration only chooses slices.
2. **Lints run first** and need no build of anything but `xtask`.
3. **Nothing is skipped silently.** `cargo xtask ci` sets `SLIP_REQUIRE_ALL=1`
   in the environment of every `test` and `kiln` cargo invocation (reaching
   every test binary and doc test), and checks
   host toolchain and tool prerequisites in `preflight` before running tests.
   Gate prerequisites — the tools and headers `preflight` checks, plus
   build-order requirements such as the `slip` binary in `verify_cli_part2` —
   fail or become `ERROR` under `SLIP_REQUIRE_ALL=1` rather than skipping.
   Host properties (volume case folding, mount trust such as `/dev/shm` and
   `/tmp`, uid 0) and the fixed item-7 clang AST dump-size limit stay `SKIP`,
   are always surfaced in the gate log, and are counted in the `skips:` summary
   (where `--require-no-skips <reason>` / `SLIP_CI_REQUIRE_NO_SKIPS` can fail
   the gate on any named reason). `ci` removes `SLIP_REQUIRE_ALL` from the
   environment of the `transform` and `clang-lint` steps, whatever the
   caller exports, because `transform`'s `require:`
   directive only checks host properties (`case-insensitive`), while
   `clang++-19` is already gated by `preflight` (and missing clang already
   fails `transform` without `--no-clang` and fails `clang-lint` outright);
   their `SKIP` lines still feed the `skips:` summary and `--require-no-skips`.
   When a caller explicitly sets `SLIP_REQUIRE_ALL=1` on `cargo xtask transform`,
   an unavailable `require:` capability or missing-compiler clang oracle skip
   becomes `ERROR` (§6.3, §6.4).
4. **Tight gates on deterministic numbers, loose on time.** Counters are
   compared exactly; time and memory are recorded and reviewed as trends
   (§7).
5. **Shared machine.** The harness starts its commands with
   `std::process::Command`, not through `slip_exec::process`, and takes no
   jobserver token for them. `cargo` and `make` are jobserver clients: they
   inherit the environment and take their own tokens through `MAKEFLAGS`.
   `git` and `cmake` (§8) run without a token ("Open questions").

## 2. The gate

```
cargo xtask ci [--quick] [--step <name>]… [--shard K/N] [--keep-going] [--require-no-skips <reason>]…
cargo xtask ci --list-binaries test|kiln
```

Steps, in order. A failing step stops the gate unless `--keep-going`.

| Step | What | `--quick` |
|---|---|---|
| `preflight` | host toolchain & tool prerequisite checks (WP-240) | no |
| `lint` | §3 | yes |
| `fmt` | `cargo fmt --all --check` | yes |
| `clippy` | `cargo clippy --all-targets --message-format=json-render-diagnostics -- -D warnings` over the selected crates | yes |
| `test` | `cargo test --no-fail-fast -- --show-output` over the selected crates | yes |
| `kiln` | the same clippy and test over the crates that link Kiln | no |
| `transform` | transform tests (§6) | no |
| `clang-lint` | this `xtask` executable itself, `transform --clang-lint` over `migrate` fixtures (§6.4), started directly, not through cargo | no |
| `release` | `cargo check --workspace --release --all-targets` | no |

The *selected crates* are the workspace's default members (the crates that
do not link Kiln). `--quick` is the implementer's bar before handback for
work in those crates; work in a crate that links Kiln runs the full gate.
`--quick` does not run `preflight`.
`--step` runs only the named steps, in gate order; it may repeat, and a
step named twice runs once. With `--quick` and `--step` together the named
steps run and each must be a quick step: `--quick --step kiln` and
`--quick --step preflight` are usage errors. `--require-no-skips <reason>`
(or `SLIP_CI_REQUIRE_NO_SKIPS`, `;`- or newline-separated) fails the gate
with `ci: FAILED (skips)` if any test emitted a skip line matching
`<reason>` as a substring; it may repeat, and an empty reason is a usage
error. An unknown step, a `--step` without a name, a `--require-no-skips`
without a non-empty reason, or an unknown option is a usage error:
`xtask ci: <message>` and the usage text on standard error, exit status 2,
nothing runs.

- Before any step runs, the gate refuses to run if `SLIP_BLESS` is set
  (even empty; `spec/landed/api/WP-090.md`). Otherwise its first line
  names the host's toolchain and the pinned Kiln commit, as fields
  separated by `; `, in this order:
  `host: rustc=<ver>; clang++-19=<ver>; clang++-19.path=<path>; clang-19=<ver>; clang-19.path=<path>; kiln=<pin>`
  followed, whenever a selected step queries or runs Kiln (`preflight`,
  `kiln`, `transform` or `clang-lint`), by the toolchain Kiln selected for the host
  (built with `cargo build -p slip_cli --message-format=json-render-diagnostics`
  and queried by spawning the reported `slip` executable directly with
  `toolchain --json` in the gate environment — no `cargo run`, no target
  runner, matching how `transform` runs `slip`, `spec/exec.md` §8.15;
  `kiln=<pin>` is then taken directly from the built `slip`'s `kiln_pin`):
  `; kiln.clang_compat=<major>; kiln.llvm_dir=<path>; kiln.llvm_major=<major>; kiln.libcxx=<path>; kiln.gcc=<path>; kiln.resource_dir=<path>; kiln.clangxx=<path>`.
  `<ver>` is the first line of `--version` (for `clang++-19`, the version
  banner from its `-v` probe run via `oracles::clang_command`); `<path>` is the first
  executable of that name on `PATH`, with its directory made canonical
  and its file name kept. An absent tool or failed Kiln toolchain query
  is `missing`; an unset optional field in a successful `slip toolchain --json`
  response (for example `kiln.llvm_dir=none; kiln.llvm_major=none` and
  `kiln.clangxx=none` on a host without `opt`/`llc`) is `none`. A value is written bare unless it
  is empty, has a `;`, `"`, `\` or control character, or starts or ends
  with a space; then it is written as a Rust debug string.
  `ci::parse_host_line` reads the line back.
- When the caller's environment holds `SLIP_*` or `KILN_*` variables
  that are not part of the gate environment (below), the next line is
  `ci: note: not in the gate environment: <names>`, sorted.
- Before the first step that runs cargo, the gate runs
  `cargo run --quiet --package xtask -- ci-env` in the gate environment
  with `CARGO_TARGET_<TRIPLE>_RUNNER` (and any other
  `CARGO_TARGET_*_RUNNER` in the gate environment) overridden for that
  one command to a pass-through that cannot alter the environment and
  parses none of the arguments cargo gives it: `<xtask> ci-env-exec`,
  where `<xtask>` is the gate's own executable, which starts its first
  argument with the others, unchanged (`/usr/bin/env --`, `/bin/env --`
  or `env --` when that path is not UTF-8 or holds whitespace; `env`
  reads a leading `NAME=VALUE` argument as an assignment, so it fails
  when cargo's target directory holds `=`). So a configured target
  runner (such as a shell wrapper) neither injects variables like `PWD`
  or `SHLVL` nor strips `[env]` injections before `ci-env` runs. The
  gate compares the environment that command reports with the probe
  environment. If the command fails to run, exits non-zero, or emits
  malformed or empty output, the gate fails with
  `ci: FAILED (cargo-env)` and no step runs. A variable that is new or
  changed, and is not one cargo or rustup sets itself (`CARGO`,
  `CARGO_HOME`, `CARGO_MAKEFLAGS`, `RUSTUP_HOME`, `LD_LIBRARY_PATH`,
  `RUST_RECURSION_COUNT`, `SSL_CERT_DIR`, `SSL_CERT_FILE`, and the
  prefixes `CARGO_PKG_`, `CARGO_MANIFEST_`, `RUSTUP_`), comes from an
  `[env]` entry of a cargo configuration file. `PATH` is not exempt; the
  only allowed difference in `PATH` is leading entries equal to
  `$CARGO_HOME/bin` (else `$HOME/.cargo/bin`) or strictly under
  `$RUSTUP_HOME/toolchains/` (else `$HOME/.rustup/toolchains/`, with no
  `..` components), which rustup prepends when `$CARGO_HOME/bin` is not
  already first on `PATH`. The gate then prints
  `ci: cargo adds <NAME> to what it runs (an [env] entry of a cargo configuration file); the gate runs only in its own environment: remove the entry`
  for each, then `ci: FAILED (cargo-env)`, and no step runs.
- `preflight` checks every gate prerequisite before `lint` on full runs.
  Every `PATH` entry must be an absolute path (any relative or empty
  `PATH` entry fails closed so Kiln's toolchain selection cannot depend
  on working directory), and `clang++-19`, `clang-19`, `patch`, `df`,
  `git`, `python3`, `cmake`, and `make` must be on `PATH`. The manifest
  lint requires Python 3.11 or later with its standard-library `tomllib`.
  Kiln's own
  host toolchain is queried by building `slip` with
  `cargo build -p slip_cli --message-format=json-render-diagnostics` and
  spawning the reported `slip` executable directly (no `cargo run`, no
  target runner, matching how `transform` runs `slip`) with
  `toolchain --json` in the gate environment; a failing, non-zero, or
  malformed query fails closed. **Preflight invariant (Design 257r):**
  in the gate, Kiln must select an LLVM 19 installation (`opt`, `llc`,
  and `clang++` in `bin/`, apt package `llvm-19`), and the oracle is the
  `clang++` of the LLVM installation Kiln selected (same real path:
  `realpath(clang++-19 on PATH) == realpath(kiln.clangxx)`, and clang's
  `-v` output for each probe command reports as `InstalledDir:` exactly
  the directory of `realpath(kiln.clangxx)`, so a wrapper Kiln itself
  selected, which runs another clang, is refused; WP-283), started
  only by `oracles::clang_command` (§6.4): an exact environment
  (`TMPDIR`), `--no-default-config`, and the arguments xtask gives it.
  Preflight observes the oracle only through that same constructor, in a
  scratch directory under the gate's work directory removed afterwards.
  For the four probe commands (`[]`, `["-nobuiltininc"]`,
  `["-stdlib=libc++"]`, `["-stdlib=libc++", "-nobuiltininc"]`), Kiln's
  lookup-log search list and clang's printed `-v` search list (strictly
  parsed: fixed delimiters, one leading space per entry, no
  `(framework directory)` suffixes, non-zero exit fails closed) are both
  quote-empty and are equal as ordered real paths once each side's
  single non-empty contiguous run of builtin directories, told by its
  own `-nobuiltininc` (which must be a pure removal), is replaced by a
  marker. Each directory of `libcxx_include_dirs` must appear in Kiln's
  `-stdlib=libc++` search list and each of `libstdcxx_include_dirs` in
  Kiln's default search list; Kiln's libc++ must exist with `<ranges>`;
  Kiln's GCC installation and libstdc++ headers must exist and match
  the oracle's `Selected GCC installation:` (failing when either side
  has none); and Kiln's resource directory must be non-empty. All
  failures are reported together (the identity check does not
  short-circuit), each naming both selections or the apt package(s) to
  install (`llvm-19`, `clang-19`, `libc++-19-dev`, `libc++abi-19-dev`,
  `lld-19`, `build-essential`, `patch`, `coreutils`, `git`, `python3`,
  `cmake`, `make`, `scripts/provision.sh --full`).
- `lint` runs in-process over the repository root and prints its
  violations (§3), or `lint: <error>` when the files cannot be listed.
- `fmt`, `clippy` and `test` run the commands of the table without `-p`,
  so cargo takes the default members.
- `kiln` runs the same clippy and test with
  `-p slip_kiln -p slip_digest -p slip_script -p slip_refactor -p slip_cli`,
  the test only if clippy passed.
- **Each step that runs the oracle identifies it first (WP-283).** The test
  binaries of `test` and `kiln` start `clang++-19` only through
  `tests/common/oracle.rs` (§6.4): no test crate can construct a process
  outside `tests/common/` (the `clippy` and `kiln` steps refuse
  `std::process::Command::new` there, §3.2), and the oracle is a value with
  no path, so the only processes that can be made of it are the four that
  file makes. The `transform` and `clang-lint` steps start it through
  `xtask transform`.
  Before running anything, each of these steps repeats preflight's
  checks of the oracle: the probes ran, `clang++-19` is on `PATH`, Kiln's
  toolchain query succeeded and names a `clangxx`, the identity, the
  `InstalledDir:` of every probe command, the oracle's LLVM major (19)
  and Kiln's `llvm_major` against it, and the search lists. Any failure
  is printed as `<step>: <reason>` and fails the step before cargo or
  `xtask transform` runs. Under `--quick` the `test` step builds no
  `slip` and does not identify the oracle; it prints
  ``test: note: the clang oracle is not identified under `--quick` (spec/harness.md §2)``.
- The `test` and `kiln` steps build every test target and do not run those
  of `NOT_IN_GATE` (`xtask/src/ci.rs`), each covered whole by another
  target the gate runs; the step prints `<step>: note: not run in the gate
  (NOT_IN_GATE): <package>/<target>…`, and they stay runnable by hand
  (`cargo test -p <package> --test <target>`). Today:
  `slip_refactor/relocate_render`, whose every case `slip_cli`'s
  `relocate_render_verify` runs with `slip verify` added (WP-220).
- `transform` builds `slip` and invokes the checked `xtask` executable directly
  as `transform --slip <path>` (§6.3), using the executable path Cargo
  reported. It fails if any transform test reports `FAIL`, `XPASS`,
  `ERROR` or `KILLED`.
  Until the runner exists it prints
  `transform: no transform tests yet (spec/harness.md §6)` and passes.
- `clang-lint` runs the checked `xtask` executable as `transform --clang-lint`
  (§6.3, §6.4), started directly, not through cargo,
  over the `migrate` fixtures and fails if clang is absent, no `migrate`
  fixture is found, or any fixture's `pre/` or expected `post/` is
  rejected or uncompiled.
- `release` runs `cargo check --workspace --release --all-targets` so
  `#[cfg(debug_assertions)]` / release-only compilation breaks across the
  workspace (including tests and benchmarks) fail the gate.

**The gate environment.** Every process the gate starts (cargo, the
test binaries, `xtask transform`, the host probes) runs with a cleared
environment holding only the variables of this table, taken from the
caller when set, and the gate reads its own settings from the same
set. A variable that is not in the table reaches nothing the gate
runs, whatever the caller exports and whatever value it has.

| Group | Variables |
|---|---|
| recorded on the `host:` line | `PATH`, `RUSTC`, `SLIP_KILN_PIN` |
| process basics | `HOME`, `USER`, `LOGNAME`, `TMPDIR`, `TERM`, `NO_COLOR` |
| cargo and rustup | `CARGO`, every `CARGO_*`, every `RUSTUP_*`, `RUSTC_WRAPPER`, `RUSTC_WORKSPACE_WRAPPER`, `RUSTDOC`, `RUSTFLAGS`, `RUSTDOCFLAGS`, `RUST_BACKTRACE` |
| scheduling and limits | `MAKEFLAGS`, `SLIP_JOBSERVER_FIFO`, `SLIP_JOBSERVER_STRICT`, `KILN_JOBSERVER_FIFO`, `SLIP_JOBS`, `SLIP_CI_JOBS`, `SLIP_CI_EST_RSS_KB`, `SLIP_TEST_RSS_CAP_KB`, `RUST_TEST_THREADS` |
| can only add a failure | `SLIP_CI_REQUIRE_NO_SKIPS`, `SLIP_TEST_VOLUME` |
| work directories | `SLIP_TEST_ROOT` |

The gate itself sets `SLIP_REQUIRE_ALL=1` in the environment of every cargo
command of the `test` and `kiln` steps (the `transform` and `clang-lint` steps
run without it), runs postponed test binaries verbatim with cargo's exact
`(argv, cwd, restored env)` captured via `xtask ci-run-test` (which removes
`SLIP_CI_TEST_PLAN` and restores every rewritten `CARGO_TARGET_*_RUNNER`
variable byte for byte before recording or `exec`ing), and sets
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
(1) Preflight refuses any wrapper, copy, or other driver for `clang++-19`
whose real path differs from `kiln.clangxx` or that reports another
`InstalledDir:`, whereas `clang-19` and the
other tools are still only recorded or required (see L7). Nor does it
record what else the `PATH` that cargo's children see selects: the
linker (`cc`) rustc runs and the programs a build script runs (`git`, a
compiler) are found on that `PATH`, whether it is the caller's, a forced
`[env] PATH` (which `cargo xtask` gives `ci` itself, so it is the gate's
value), or one with the leading entries rustup adds (above); pinned by
`wp256_nc_path_cargo_children_see_is_not_recorded`. (2) Cargo can
select a compiler through `build.rustc` or `CARGO_BUILD_RUSTC` and a
target directory through `build.target-dir`, `CARGO_BUILD_TARGET_DIR`
or `CARGO_TARGET_DIR`. The `host:` line’s `rustc=` field names `$RUSTC`
or the `rustc` on `PATH`. The line omits Cargo flags, wrappers, profiles
and patches. **Compiler selection limit.** The hosted jobs pin the
toolchain in their environment. The local gate permits Cargo's compiler
selection. Gate entry refuses nonempty caller compiler wrappers.
Each test step names its runner in its header. (3) An `[env]`
entry named like a variable cargo or rustup sets itself is not seen by
the entry check, and neither is a plain (not forced) `[env]` entry
`CARGO_TARGET_<TRIPLE>_RUNNER`, because the check sets that variable
itself for its one command. Cargo chooses its runner from its own
configuration, not from `[env]`, and no program the gate starts reads
the variable; when `cargo xtask` gives it to `ci` itself (the caller has
none), it is the gate's value, which the `test` and `kiln` steps name in
their header (pinned by `wp256_nb_plain_env_runner_entry_is_not_seen`; a
forced entry is seen and fails the gate). (4) Files are not environment: the contents of the
named tools, files under `$HOME`, and the versions of `patch`, `git`,
`python3`, `cmake`, `make` and `df` are not recorded; for clang, the
canary of §6.4 fails an oracle that cannot reject. (5) The clang oracle is
`clang++-19` while Kiln parses at its default `-fclang-compat` level
(recorded on `host:` as `kiln.clang_compat=22`), so `__clang_major__`
and clang-22 compatibility predefines/extensions differ between Slip and
the oracle; a later package decides whether to align them. (6) The `test` and `kiln` steps run
`SLIP_REQUIRE_ALL=1 cargo test --no-fail-fast [-p <crate>]… -- --show-output`
and hold no model of cargo (no selection flags, no config files, no triple,
no runner split, no environment construction); the only decisions remaining in
the step are the postponement residue (`docs/design/notes/258r-test-step-from-cargo.md` §8
with `docs/design/notes/258r2-test-step-accounting.md` §8 applied):

| # | Decision | Why it is safe |
|---|---|---|
| R1 | The command line: `--no-fail-fast`, `-- --show-output`, the `kiln` step's `-p` list. No selection flag. | It is the definition of the step; the differential compares against the same line. `--no-fail-fast` does not change the exit status. |
| R2 | `SLIP_REQUIRE_ALL=1` in cargo's environment (so rustc and build scripts see it too). | Same in A0, B, the plain run and the reference; no Slip build reads it. |
| R3′ | A record is run later, by the gate, in parallel, longest first, after the doc tests, as a child of the gate. Every test process reads `/dev/null`. | Argv, cwd and environment are cargo's (the program name is passed verbatim to the OS after `chdir`, never pre-resolved). stdin is the same in both modes and in the reference. |
| R4′ | A test binary is recognised by byte equality with a member of `E`, in the gate. | A miss runs in place, and then `R ≠ E` sends the step to plain mode. |
| R5 | The initiating executable and its preserved wrapper path `P` must be in the safe byte set (ASCII alphanumeric or `/ . _ - +`). | Otherwise plain mode. |
| R6′ | A relative runner program voids the attempt. | The gate never resolves it; cargo does, in the plain run. |
| R7 | `NOT_IN_GATE` records are not run (deferred mode only; in plain mode cargo runs them). | Deliberate and printed. The one place the gate can say `ok` where `cargo test` fails; the covering target runs in the same step. |
| R8′ | Add-only failures: `E` empty; two members with one key; a protocol violation; a ledger error; a lost capture; `--require-no-skips`; any void attempt or plain mode under `--shard N>1`; an in-place wrapper that cannot reach the gate (its plan names no listening gate). | They can only turn `ok` into `FAILED`. Each has a named test. |
| R9 | Variables named `CARGO_TARGET_*_RUNNER` are rewritten whether or not cargo reads them, and restored before anything runs. | A variable cargo ignores is restored unseen. A runner cargo takes from elsewhere is used by cargo directly, and then `R ≠ E`. |
| R10 | The sentinel key holds a per-run nonce (`cfg(not(slip_ci_<nonce>))`). | A file cannot hold the same key; any other matching `cfg` runner makes cargo refuse B, and the gate goes plain. |
| R11 | The session defends against evidence that is lost, deleted, swept or truncated, not against workspace code or same-uid processes that target the gate. | A hostile build script can hold the plan, start an impostor listener, forge one record per binary with the real token, and redirect cargo's own requests through `cargo:rustc-env` (WP-258 re-check f N1, `review-probes/258f` `zz_review258f_impostor_plus_forge`): the gate then says `ok` where `cargo test` fails. Such code can already subvert the reference `cargo test`; forging without diverting cargo's requests makes a duplicate and FAILS. |
| R11 | Phase B rebuilds nothing (same command and environment as A0 but for runner settings, which are not in cargo's fingerprints). | If it did rebuild, the new binary is not in `E` and runs in place. |
| R12 | `R ≠ E` discards the attempt and runs plain. | The plain run is the reference command. It costs a second run only for a runner cargo takes from a config file. |
| R13 | Under `--shard`, a `[split]` binary runs as parts, each the record's argv plus `--exact <names>`; the names come from the record's argv plus `--list`. | A model of libtest, not of cargo, used only for binaries the table names. The list must parse, each part must count its names, and `check` proves the union. The local unsharded gate never splits. |
| R14 | The slices' accounting files are compared by a script outside the gate. | It can only fail `check`. |

**Gate-host prerequisite and toolchain preflight limits (Design 257r §7).**
The gate host must have the `llvm-19` package installed (`opt`, `llc`,
and `clang++` in `/usr/lib/llvm-19/bin`) so Kiln selects LLVM 19 and
exposes `kiln.clangxx` for preflight's identity check. Even with a green
preflight, the following remain outside what the gate checks:

- **L1, files (extends limit 4).** Identity is a path and clang's own
  report of its installation (`InstalledDir:`), not contents. A wrapper
  at the selected installation's `bin/clang++` that runs another clang is
  refused (that clang reports its own directory), but a changed driver
  that still reports the selected directory (a binary rebuilt in place, or
  a wrapper running clang with `-no-canonical-prefixes` and its own path
  as `argv[0]`), or changed files inside a compared directory or inside
  either resource directory, are not seen. The canary (§6.4) still fails
  an oracle that cannot reject.
- **L2, builtin headers.** Kiln's and clang's builtin headers are
  different files by design. Preflight compares where they are searched,
  not what they hold; a header only one of them ships resolves
  differently.
- **L3, predefined state (extends limit 5).** Predefined macros, the
  default language standard, default `-f` settings and the target triple
  are each tool's own and are not compared. Kiln parses at
  `kiln.clang_compat=22`, the oracle is clang 19.
- **L4, four commands.** Preflight compares C++ with the default library
  and with libc++, with and without builtin headers. What a test's own
  command flags change (`--sysroot`, `-isysroot`, `-nostdinc`,
  `-nostdlibinc`, `--gcc-toolchain`, `--target`, `-resource-dir`, its
  own search directories) is decided by each tool's driver and compared
  by no one. C commands are not probed.
- **L5, directories, not headers.** Lists are compared as real paths of
  directories. Per-header effects beyond order (a file changed between
  preflight and a compile, a directory replaced after preflight) are not
  seen; the `transform` step still must print the `host:` line's
  compiler path and version.
- **L6, outside the gate.** A direct `xtask transform`, with or without
  `SLIP_CLANG`, gets the fixed oracle spawn shape (§6.4) and nothing
  else: no identity check, no comparison. Kiln's own variables
  (`KILN_RESOURCE_DIR`, `KILN_LLVM_DIR`) work there as before.
- **L7, other tools.** Identity covers `clang++-19` only. `clang-19` and
  the remaining tools are recorded or required, not identified.
- **L8, `--quick`.** The commit tier's `test` step identifies no oracle
  (above); a test binary's clang is then whatever `clang++-19` is first
  on `PATH`.
- **L9, the test crates' processes.** What the compiler checks is that a
  test crate starts a process only through `tests/common/` and starts the
  oracle only in the constructor's shape (§3.2). It does not see what a
  process does once started. A shell command string (`proc::tool("sh")`
  with `-c`), a launcher such as `env`, `xargs`, `nice` or `timeout`, or a
  compiler copy under another name can start an unidentified compiler in
  the test's environment. `Subject`s
  (`crates/slip_script/tests/header.rs`'s `g++` and other clangs) are not
  identified. `InstalledDir:` is checked for the four probe commands, not
  for each test's own flags (L4), and a test's own `-B`, `--ld-path` or
  `-fuse-ld=` chooses its linker. `xtask`'s own tests start stand-ins and
  clang as the subjects of the harness they test and are outside the rule.
- **L10, the build's linker and conductors.** `corpus rename --build`
  identifies both CMake drivers; `cmake`, `make`, `patch`, the shell,
  `python3`, the archiver and **the linker** are the first of their names on
  `PATH` and are not identified. A silent `ld` earlier on `PATH` links
  anything. The compiles of a build carry no report of their own; their
  flags are the database's, which Kiln's driver accepted (§6.5 check 1).

A cargo that cannot be started fails the step with
``cannot run `<cargo> <args>`: <error>``.

Each step prints `==> <name>` when it starts and `<name>: ok (<seconds>s)`
(seconds with one decimal, `fmt: ok (8.4s)`) or `<name>: FAILED` when it
ends. For the `test` and `kiln` steps
(`docs/design/notes/258r-test-step-from-cargo.md` §4 as replaced by
`docs/design/notes/258r2-test-step-accounting.md` §4), let `SEL` be the
step's `-p` arguments (none for `test`), `ENV` be the gate environment plus
`SLIP_REQUIRE_ALL=1`, and `P` be the gate's preserved executable path. Every
process the step starts reads `/dev/null` on stdin: A0, B, the plain run,
each replayed record and each `--list`; the gate's own stdin never reaches
a test.
- **A0, build and list.** Run `cargo test --no-run --message-format=json-render-diagnostics SEL`
  in `ENV` with nothing overridden. Failure fails the step. `E` is the set of
  `executable` paths of `compiler-artifact` messages with `profile.test == true`;
  an empty `E` fails the step (`cargo test --no-run reported 0 test
  executables`), and so do two members with one timing key
  (`<package>::<kind>::<target>`). `cargo metadata --no-deps --format-version 1`
  is read only for `target_directory` and package-id-to-name lookup (timing
  keys, `NOT_IN_GATE` and which crates are the workspace's). A0 verifies the
  effective profiles reported in every `compiler-artifact` message (see Build
  settings); a violation fails the step.
- **Session.** Deferred mode requires: (1) `P` is non-empty UTF-8 whose every
  byte is ASCII alphanumeric or one of `/ . _ - +`; (2) a listening Unix
  socket at the new abstract address `slip-ci-s-<16 hex>` (Linux's abstract
  namespace: no file, so its length depends on no path and no test that
  removes files can take it away; a bind that fails, or a host without
  abstract addresses, is a reason); (3) a token of 32 hex digits, new per
  step run. Any process in the network namespace can connect: a request
  without the token is a violation, never a record. Otherwise the step runs in **plain mode**, printing
  `<step>: note: running through cargo, serially (<reason>)`. The session
  state lives in the gate's memory only: the records (a map from a member of
  `E` to its record), `in_place` (a count), `void` (a reason or none) and
  `violations`. One thread serves connections one at a time, each with a 30 s
  read timeout and a 64 MiB limit. Nothing of the session is a file: no
  socket, no plan, no records directory, no `fallback` file.
- **B, run.** `cargo test --no-fail-fast SEL OVERRIDES -- --show-output` in
  `ENV + OVERRIDE_ENV`, where every non-empty UTF-8 `CARGO_TARGET_*_RUNNER`
  variable in `ENV` gets `<P> ci-run-test ` in front, `SLIP_CI_TEST_PLAN` is
  `<abstract name>:<token>`, and `OVERRIDES` is `--config
  "target.'cfg(not(slip_ci_<nonce>))'.runner=['<P>','ci-run-test']"`
  (`<nonce>` 16 random hex digits per step run). The gate keeps the original
  value of every variable it rewrote (the restore list) in memory. Cargo's
  output streams to the gate log and every line goes through the skip-line
  parser. `B_ok` is `status.success()`. When cargo has exited the gate closes
  the listener (which frees the name) and takes the session state; an
  accept thread that ended with an error or a panic is a violation. There is
  no dry run: a `cfg` runner in a config file makes cargo refuse B at once.
- **The wrapper**, `xtask ci-run-test <arg>…`, decides nothing and reads no
  file. It splits `SLIP_CI_TEST_PLAN` at its last `:` into the socket's
  abstract name and token (missing or malformed: exit 2), connects to that
  abstract address and sends one request (magic
  `SLIPRUN2\0`, the token, then cargo's argv, the current directory and the
  whole environment in `SLIPCAP1`'s length-prefixed encoding; any error: exit
  2) and reads the reply to end of file: exactly `P` exits 0; `F` exits 3;
  `R` and a well-formed restore list removes `SLIP_CI_TEST_PLAN`, sets each
  listed variable back and `exec`s `<arg 1>` with `<arg 2…>` (a failed `exec`
  exits 127); anything else, an empty reply or a timeout exits 2. It cannot
  exit 0 without the gate's `P`.
- **The gate's answer** to one request, first match wins:

  | # | Condition | Reply | State |
  |---|---|---|---|
  | 1 | request malformed, truncated, over the limit or timed out | none (close) | violation |
  | 2 | token differs | `F` | violation |
  | 3 | `<arg 1>` contains `/` and does not start with `/` | `F` | `void = "relative runner path"` |
  | 4 | exactly one `<arg>` is byte-equal to a member of `E`, and that member has a record | `F` | violation (duplicate) |
  | 5 | exactly one `<arg>` is byte-equal to a member of `E` | `P` | the record (environment restored, `SLIP_CI_TEST_PLAN` removed) is stored, then the reply is sent |
  | 6 | otherwise (no member of `E`, or more than one) | `R` + the restore list | `in_place += 1` |

  Doc tests take row 6: they run in place under cargo, and `B_ok` carries
  their status.
- **After B**, in this order (`next_after_b`): violations fail the step
  (`error: test accounting: <first violation>`), with no rerun; a `void`
  reason, or record keys that are not exactly `E`, make the attempt void
  (under `--shard K/N` with `N > 1` the step fails, `cannot slice:
  <reason>`; otherwise it prints the note above and runs plain, and the
  reason is `relative runner path` or `no record of <n − r> of <n> test
  binaries: cargo ran them itself or their wrapper did not reach the gate`,
  the two causes the gate cannot tell apart); otherwise (`R = E`) the gate
  replays.
- **Plain.** `cargo test --no-fail-fast SEL -- --show-output` in `ENV`. The
  verdict is its `status.success()` and the add-only checks
  (`--require-no-skips`). Nothing of a void attempt is used: not `B_ok`, not
  a record, not a skip line.
- **Replay.** For each member of `E`, in `E`'s order, the gate holds one
  record. It drops the `NOT_IN_GATE` ones with the note above, under
  `--shard` selects the slice's items (§2.1), orders the rest longest first
  using `<target>/slip-ci-times.json`, prints the deferred header (`runner=`
  from the words before the `E` element in the records: `none`, exact joined
  words, or `mixed`) and runs every record verbatim (`argv[0]`, `argv[1..]`,
  cwd, restored environment only, `/dev/null` on stdin, with `argv[0]`
  passed unchanged to the OS so `PATH` lookup happens in the record's
  working directory and preserves `argv[0]`, stripping verbose passing-test
  `--show-output` blocks while surfacing every skip line). The gate keeps
  each binary's two capture files open and reads them back through its own
  handles; a read error fails that binary.
- **Ledger and verdict.** The ledger is total over `E` and matches results by
  the member of `E` (its index), never by a display name. Each member is
  exactly one of `Passed` (selected, ran, passed), `Failed(<reason>)`
  (selected, ran or could not be started), `NotInGate` (dropped by name) or
  `OtherSlice(<k>)` (under `--shard`); a selected member with no result or
  with two, or a result for no selected member, fails the step. A process
  passed if and only if `ExitStatus::success()` is true (it exited with
  status 0): a signal death, a non-zero status, a spawn error and a wait
  error are failures, and that one predicate is the only reader the verdict
  has (the failure reasons are display). The step passes iff `B_ok`, every
  outcome is `Passed`, `NotInGate` or `OtherSlice`, and the add-only checks
  pass. Before its result line the step prints `<step>: accounted <n>/<n>
  (run <a>, not in gate <b>[, other slices <c>])`. Deferred mode prints
  `<step>: ok (<s>s; <n> binaries, longest <name> <s>s)`; plain mode prints
  `<step>: ok (<s>s; cargo test)`.

How each lost or extra piece of evidence ends (Design 258r2 §5):

| Event | What happens | Result |
|---|---|---|
| Missing record (a wrapper never reached the gate, or cargo used its own runner for that binary) | `R ≠ E` | void, plain run; under `--shard`, FAILED |
| No record at all (config-file triple runner; cargo refused the sentinel; every wrapper's plan names no listening gate, e.g. a forced `[env]` `SLIP_CI_TEST_PLAN`) | `R ≠ E` | the same |
| Extra record (an argv naming no member of `E`) | cannot be stored: row 6 runs it in place | cargo's status, in `B_ok` |
| Duplicate record | row 4 | FAILED |
| Truncated or malformed request | row 1; the wrapper also exits 2, so cargo fails | FAILED |
| Scratch swept | the socket is abstract, so wrappers still reach the gate; the records are in memory | replay; the verdict is cargo's |
| Capture files swept during the replay | the gate reads through handles it kept open | the output is still read; a read error is `Failed` |
| Wrapper killed before the answer | cargo sees a failed runner, `B_ok` is false; no record | void, plain run |
| Wrapper killed after the answer | the record is held, `B_ok` is false | replay, then FAILED |
| Cargo killed during B | `B_ok` is false | FAILED after the replay, or void and plain |
| The gate's accept thread dies | violation | FAILED |
| A replayed binary has no result, or two | ledger error | FAILED |
| Forged request with the right token for a member of `E` | cargo's own request for it is then a duplicate (row 4), or came first | FAILED |

Not defended: a process of the same user that reads the token from the
gate's environment and speaks the protocol can add violations (a failure)
but cannot remove a record or make one pass; a process that can write the
gate's memory, or replace the test executables between A0 and the replay.
The `transform` and `clang-lint` steps run without `SLIP_REQUIRE_ALL` (their
`require:` checks are host properties such as `case-insensitive`, while
`clang++-19` is already enforced by `preflight` and by `transform`/`clang-lint`
themselves), and any emitted `SKIP …` lines still feed into the gate's skip
accounting. At the end of the run (before the final verdict
line), `ci` prints `skips: none` or `skips: <n> total` followed by each
distinct skip reason with its count (`  <count>x <reason>`), and checks any
`--require-no-skips` / `SLIP_CI_REQUIRE_NO_SKIPS` constraints. Concurrency is bounded by
`N = min(SLIP_CI_JOBS (default min(4, cores)), memory.max / est_rss_bytes).max(1)`
with the make FIFO jobserver (`MAKEFLAGS`) as an additional limit only:
- `SLIP_CI_JOBS`: positive integer upper bound on concurrent test binaries
  (default `min(4, cores)`).
- `SLIP_CI_EST_RSS_KB`: per-binary scheduling RSS estimate in KiB, separate
  from the per-binary kill cap (`SLIP_TEST_RSS_CAP_KB`); defaults to `2097152`
  (2 GiB). Setting `SLIP_CI_EST_RSS_KB=0` disables the cgroup memory bound.
- `SLIP_TEST_RSS_CAP_KB`: per-binary kill cap in KiB (`0` or unset: none;
  non-numeric values fail closed). The gate samples each test binary's
  resident memory summed with its descendants' twice a second and kills a
  binary over the cap: every process of the tree it sampled, then the
  binary's process group, so a child that left the group (`setsid`; `slip`
  starts its workers in groups of their own) dies with it. The binary fails
  with `killed: it and its children held <n> KiB resident, over
  SLIP_TEST_RSS_CAP_KB=<cap>`. `xtask`'s own binaries (`xtask`,
  `xtask-<hash>`) are exempt (WP-275; the development host's
  `scripts/capped-run.sh` runner applies the same rule). With a cap above
  0, `preflight` fails where this process's `/proc/self/status` has no
  `VmRSS` line: the cap would read every binary as 0 bytes. Residue, as
  `capped-run.sh`: a grandchild whose parent exited (a double fork) leaves
  the tree, so neither its memory nor the kill reaches it; only a cgroup
  per binary would.
- **Build settings.** Before starting any step, the gate checks the initiating
  `xtask` executable's debug assertions and uses a runtime overflow witness
  under panic unwinding. Missing checks fail with `ci: FAILED (xtask-profile)`.
  Before the Cargo environment probe, the gate preserves the checked
  executable for transform tests, `clang-lint`, and the `test` and `kiln`
  steps' Cargo wrapper. Cargo can replace the public target path during
  the probe and subsequent builds. A run that selects `test` or `kiln`
  keeps the copy in Cargo's target directory, where it survives a build
  script clearing a separate test scratch root. Other re-entry uses the
  test root when set and Cargo's target directory otherwise. Failure to
  preserve the copy fails the gate with `ci: FAILED (xtask-reentry)`.
  The gate sets `CARGO_PROFILE_DEV_DEBUG=0` and
  `CARGO_INCREMENTAL=0` in its environment unless the caller sets them (a
  caller's value passes through): no debug info, which made tests that
  start `slip` many times up to ten times slower on a hosted runner
  (`survey_store_key_matrix` more than 82 minutes, 460 s without), and no
  incremental state, which no gate run reuses
  (`wp275_the_gate_owns_its_build_settings_and_applies_the_cap`). Other
  `CARGO_PROFILE_*` settings in its environment fail `preflight` unless
  they end in `_DEBUG`, `_INCREMENTAL`, `_CODEGEN_UNITS`,
  `_SPLIT_DEBUGINFO` or `_STRIP`: an opt-level, debug assertions, overflow
  checks, a panic strategy or LTO can change what the tests check.
  Each gate Cargo build sets `debug-assertions=true`, `overflow-checks=true`,
  `opt-level=0` and `panic="unwind"` for the `dev` and `test` profiles using
  `cargo --config`. These profile settings take precedence over the same
  keys in the manifest, Cargo configuration files and environment.
  Per-package profile tables can still change individual targets.
  The default and Kiln Clippy and test builds and the
  `cargo build -p slip_cli` dev build used for the Kiln toolchain probe and
  `transform --slip` require `profile.debug_assertions=true` and
  `profile.overflow_checks=true` on every compiler artifact, including
  dependencies, build scripts and procedural macros. They also require
  `profile.opt_level="0"` on workspace artifacts other than build scripts
  and procedural macros, but for the exceptions below. Cargo metadata
  identifies workspace crates. An absent or different required value names
  the crate and fails the check.
  Clippy's stream must contain compiler artifacts and a successful
  completion record. Its test-mode artifacts can have null executable
  paths. Doc tests and the Cargo environment probe use the profile pins
  without inspecting their artifacts. The release check exercises the
  release profile.
  **Opt-level exceptions.** A workspace crate with a row in
  `OPT_LEVEL_EXCEPTIONS` (`xtask/src/test_runner.rs`) must have exactly the
  opt-level of its row, and every other one exactly 0. Debug assertions and
  overflow checks stay required for all. The only row is `slip_model` at 3:
  every `slip migrate run` hashes its own executable with that crate, and a
  run over one file of two lines takes 3.7 s of CPU time at opt-level 0 and
  0.5 s at 3. A new row needs its reason and measured cost here. A row that
  names no workspace crate fails a test of xtask.
  **Dev-only dependency-profile limit.** Standalone `lint`, `fmt`, `test`
  and `release` steps lack a checked dev build. `test` checks the test
  profile and the initiating executable. Any Cargo environment probe
  runs without inspecting its dev artifacts. A dev-only override on
  `slip_model`, `slip_exec` or `slip_verify` is caught when a checked
  dev build includes that crate in the same invocation, for example through
  `preflight`, `clippy` or the Kiln toolchain probe. Artifact refusals tell the caller
  to remove the Cargo profile override or unset the profile environment
  variable; for a crate with an opt-level row whose level differs, they say
  to set that level in its profile stanza instead. An initiating-executable
  refusal also suggests building `xtask` with the dev profile.
  **Workspace build-dependency limit.** The gate requires opt-level zero
  for a workspace library used solely as a build dependency, even when
  Cargo's build override optimizes it. The artifact identifies it as a
  library and carries no host marker. No Slip workspace crate uses that
  shape today.
  Cargo always uses unwinding for the test harness. `preflight` refuses these
  codegen options (including `-O` for `opt-level`) in `RUSTFLAGS`,
  `CARGO_ENCODED_RUSTFLAGS`, `CARGO_BUILD_RUSTFLAGS` and
  `CARGO_TARGET_*_RUSTFLAGS`, and in `RUSTDOCFLAGS`,
  `CARGO_ENCODED_RUSTDOCFLAGS` and `CARGO_BUILD_RUSTDOCFLAGS`. Such flags can
  override the compiler options Cargo picks, including for doctests.
  The gate supplies empty `RUSTFLAGS` and `RUSTDOCFLAGS` when absent
  from the caller's environment. Those values shadow `[build]`
  rustflags and rustdocflags and `[target.'cfg(..)']` rustflags from
  Cargo configuration files. Caller flags, including linker flags,
  remain subject to the existing preflight checks.
  Gate entry also checks caller Rust flag variables, including encoded
  and target-specific forms, before Cargo starts. It refuses `allow`,
  `warn` and `force-warn` levels for the protected lint names (§3.2),
  and caps of `allow` or `warn`. Joined and split option arguments use
  their Cargo argument boundaries. Entry and `--list-binaries` also
  refuse nonempty `RUSTC_WRAPPER`, `RUSTC_WORKSPACE_WRAPPER` and their
  `CARGO_BUILD_` equivalents. The gate supplies an empty `RUSTC_WRAPPER`
  when absent, so Cargo opts out of a configured `build.rustc-wrapper`.
  Cargo's `build.rustc-workspace-wrapper` remains outside this environment
  check.
- On `SIGINT`, `SIGTERM`, `SIGHUP`, or `SIGQUIT`, all live child process groups
  are killed and reaped, all held jobserver tokens are returned, and active
  scratch directories and the session directory are removed; stale
  `xtask-ci-out-<dead pid>-*` directories are swept at step start (the
  sweeper can make a binary fail, never a missing record pass).
The gate's exit status is 0 only if every step that ran passed, else
1; the last line is `ci: ok` or `ci: FAILED (<steps>)`, the failed steps
joined by `, ` in gate order.

Three gating tiers use this command (`docs/design/06-engineering-plan.md`
§3): *commit* is `ci --quick`; *merge* is `ci` plus the corpus slice
(`perf check` of §7.3 on a map run of the corpus, and from M1 the
invariants of §9);
*release candidate* adds full corpora, oracles and performance budgets, and
is specified with M5.

### Known gate flakes

Record a gate flake here on the day it appears in a gate log. Remove its
entry after a fix with a permanent regression test has merged.

| Test binary and case | Failure class | Work package |
|---|---|---|
| `slip_exec` `pool::s6_pressure_requeues_newest` | Observer exceeds its timeout under exec-readiness pressure | WP-273 |

### 2.1 Slices and CI

`--shard K/N` (`1 <= K <= N`; WP-275) makes the `test` and `kiln` steps
run slice `K` of `N`; the other steps named with it run whole. A slice is
a selection, never a filter (`xtask/src/ci_shard.rs`):

- Selection is among the session's records, never among cargo's targets:
  `--shard` never reaches a cargo command line. Every slice runs the same
  A0 and B (the whole step, doc tests included) and must reach `R = E` by
  itself; a slice in plain mode or with a void attempt fails (`cannot
  slice: <reason>`). The items are the members of `E` after the
  `NOT_IN_GATE` drop, one per binary, except a binary named in the cost
  table's `[split]`: the step runs its record's argv with `--list` appended
  (in the record's directory and environment, stdin `/dev/null`) and each
  test it names is an item.
  The list must be libtest's (`<name>: test` lines and a `<n> tests, <m>
  benchmarks` line whose count matches, no name twice), or the step fails.
  A split binary that lists no test is one item, whole.
- The items, keyed `<package>::<kind>::<target>` (and `::<test>`), are
  placed heaviest first, ties by key, each into the slice whose expected
  wall time with it is least, ties to the least load, then the lowest
  slice; a slice's expected wall time is its heaviest item or its load
  divided by the table's `concurrency`, whichever is longer (with
  `concurrency = 1`, the least load); slice 1 starts with the step's
  `[fixed]` seconds. Every item is in exactly one slice, and the partition depends
  only on the item list and the table, never on the host or
  `slip-ci-times.json`, so the `N` slices of one run agree.
- Slice `K` replays its whole binaries' records unchanged and, per split
  binary with tests in it, one process: the record's argv followed by
  `--exact` and those names (appended: the argv begins with the user's
  runner words); no `--skip` and no substring filter is passed. The
  step's header is preceded by `<step>: shard K/N: <a> of <b> binaries
  whole, parts of <c> split (bench/ci-shards.toml)` and a line per split
  part. The ledger marks every item of another slice `OtherSlice(k)`.
  The slice starts them heaviest first by the table (a part weighs its
  tests; ties by key) instead of by `slip-ci-times.json`, so a fresh
  runner without recorded times does not start a long binary last.
- A part must run every name it was given: the passed, failed, ignored
  and measured counts of its libtest `test result:` lines must add up to
  the number of `--exact` names, or the part fails with `ran <n> tests,
  but was given <m> names (--exact)` (or `printed no test summary, …`).
- The step's doc tests run in every slice, inside B (no cargo flag means
  "everything but doc tests"), and each slice's own `B_ok` covers them. The
  `kiln` step's clippy, a separate cargo command, runs in slice 1 only.
- A slice that holds no binary prints `<step>: note: this slice holds no
  binary` and passes, once `R = E` held.
- With `--accounting <dir>` the `test` and `kiln` steps write
  `<dir>/<step>.<K>-of-<N>.json` (`1-of-1` unsharded): `schema` 1, `step`,
  `shard` (`k`, `n`), `mode` (`deferred` or `plain`), `b_ok`, `ok`, `items`
  (the step's complete sorted item list as this slice computed it, a split
  binary's tests as `<key>::<test>`; none in plain mode), `ran` (this
  slice's items, each with `ok`), `not_in_gate` and `once` (`["clippy"]`
  in the `kiln` step's slice 1). Any other step, or no step that writes
  one, is not an error.
- `--shard 1/1` is the whole step. `--shard` given twice, with a malformed
  value, or without the `test` or `kiln` step selected is a usage error.

The cost table `bench/ci-shards.toml` gives expected seconds on the CI
runner: `default = <s>` (a binary it does not name, such as one added
later), optionally `concurrency = <n>` (at least 1, default 1: seconds of
binary time a slice runs per second of wall time), `[fixed]` (`<step> = <s>`: a step's work outside its binaries),
`[binaries]` (`"<key>" = <s>`), `[split]` (`"<key>" = true`) and `[tests]`
(`"<key>::<test>" = <s>`; the other tests of a split binary share what
their binary's seconds leave, at least 0.1 s each). Comments start with
`#`; any other line, a duplicate key or a negative number fails the
step. Only the balance depends on the numbers. Regenerate the table from
a green CI run's downloaded `gate-*` artifacts (and `runner-timing` artifact,
or `--run-id <id> --date <YYYY-MM-DD>` when absent) with
`python3 -I .github/scripts/rebalance-shards.py <artifacts-dir> --output bench/ci-shards.toml`.

`cargo xtask ci --list-binaries test|kiln` prints the step's binaries,
keyed as above and sorted, from A0's `E` (`cargo test --no-run`; `cargo
metadata` only for package names) without `NOT_IN_GATE`: what `--shard`
partitions, before `[split]`. Any other argument is a usage error.

**Host independence.** The gate assumes nothing of the development host:
without `MAKEFLAGS` it runs no jobserver (the FIFO of §5 is that host's);
without `CARGO_TARGET_<TRIPLE>_RUNNER` it runs the binaries directly (the
host's `scripts/capped-run.sh` is such a runner); the memory cap
(`SLIP_TEST_RSS_CAP_KB`) and the build settings are the gate's own (§2);
without `SLIP_TEST_ROOT` scratch directories go to the target directory
(a test's own scratch to the system's temporary directory); the host's
cargo slot guard is a shell function outside the gate; and no code reads
`CARGO_TARGET_DIR` at compile time (the host exports it, a runner does
not; `ci_github::no_compile_time_read_of_cargo_target_dir`).

**GitHub Actions.** `.github/workflows/ci.yml` runs the gate on every push
to `main`, every pull request and on `workflow_dispatch`, with a read-only
token (`permissions: contents: read`, with `actions: read` also granted
to the `check` job) and no separate secrets. Concurrency: a pull
request's runs share a group (`ci-<ref>`, `cancel-in-progress`), so a
newer push cancels the older run; every other run's group is its commit's
own (`ci-<sha>`), so no run of `main` is cancelled by another push.
GitHub keeps one running and one pending run per group and cancels the
pending one when a newer one arrives, whatever `cancel-in-progress` says,
so a group per branch would leave a push to `main` between two others
without a verdict. (A re-run of the same commit shares its group.) Each job checks out with the
`kiln` submodule and without keeping the token (`persist-credentials:
false`), runs the setup action `.github/actions/slip-ci` (the packages
`preflight` requires, the Rust toolchain `rust-toolchain.toml` names,
lld-19 through `RUSTFLAGS`) and one slice of the gate through
`.github/scripts/gate-slice.sh`, unconditionally (no `if:`, no
`continue-on-error`, no `shell:` and nothing after the script on its
line; every `run` step runs in bash), which keeps the gate's log,
a record `record.json` (its arguments, the gate's exit status, the job's
and each step's wall time, null for a step that failed, the container's
peak memory and out-of-memory kills, the largest process's peak resident
set, the CPU seconds, and a `host` object with CPU model, part and
implementer from `/proc/cpuinfo`, `nproc` and the runner region if exposed)
and `slip-ci-times.json` as a 30-day artifact
`gate-<job>`, and fails the job on a `ci: note: not in the gate
environment` line. The
jobs: `lint` (preflight, lint, fmt, clippy), `test` (preflight, test),
`kiln K/N` (preflight, `kiln --shard K/N`, N the length of the matrix
list), `transform` (preflight, transform), `clang-lint, release`
(preflight, clang-lint, release), and `check`,
which needs every other job, runs `if: always()` and fails unless every
needed job's result is `success`, so a failed, cancelled or skipped job
fails it. A job's success says only that its steps exited 0, not that the
gate ran in it (a condition, a no-op shell or a step that swallows the
status would each pass), so `check` then downloads every `gate-*`
artifact (`actions/download-artifact`, pinned by commit) and runs
`.github/scripts/check-records.py` on them, which fails unless every
record names `--step preflight`, has exit status 0 and has a number of
seconds for each `--step` it was given. The steps of all records together
must match `GATE_STEPS`, which `ci_github` keeps equal to `STEPS`. A step
run with `--shard K/N` must appear once per slice 1..N with a common N.
`check` rejects a whole run of a step that also ran in shards. Every other step but `preflight` runs in exactly one record.
`check` then proves the slices' union (Design 258r2 §6, WP-275 contract
change 7): it checks out the repository (no submodules,
`persist-credentials: false`) and runs `python3 -I
.github/scripts/check-accounting.py --step test --step kiln <dir>` on the
downloaded artifacts, whose accounting files `gate-slice.sh` writes with
`--accounting .build/ci-out/accounting`. It fails unless, for each named
step: (1) at least one file exists, and every file has `ok: true` and
`mode: "deferred"`; (2) every `k` and `n` is an integer (not a
boolean or a float), all files agree on `n`, and their `k` values are
exactly `1..n`, each once, compared as integers; (3) all files hold the same `items` and the
same `not_in_gate`; (4) every item is in exactly one file's `ran`, with
`ok: true`, and no `ran` entry is outside `items`; (5) every name in any
`once` appears in exactly one file. The script compares sets and holds no
model of the gate; it catches two slices that disagree about the item
list, which the partition's own tests cannot see.
Then, on the same files and the cost table (`bench` is in the sparse
checkout), `python3 -I .github/scripts/check-step-lists.py
bench/ci-shards.toml <dir>` checks the real lists, a binary being an
item's first three `::` parts: the `kiln` step has more than 10
binaries, one of them `slip_kiln::…`, and the `test` step more than 10,
one of them `xtask::test::ci_github`; each step's items are sorted and
unique; no binary is in both steps; no item belongs to a binary in its
step's `not_in_gate`; and every `[split]` name is a binary of one of the
steps. These were `ci_github`'s real-workspace tests, moved here so the
`test` job neither builds the Kiln crates' tests (WP-258 fix round 4, cost
ruling (a)) nor lists its own step a second time (fix round 5); the exact
cover of the slices stays in `ci_github`, on synthetic lists.
The `host` object is diagnostic and can differ between records. A job
whose gate never ran writes no record, and the absence of a record is
never a pass. The record format stays small; the test-step accounting is
a file of its own.

After the verdict steps, `check` reads Actions timing through the
workflow token's read-only API access on successful and failed runs
while the job is active. The `runner-timing` artifact contains
`runner-timing.json` with the `run_id`, `run_attempt`, and three UTC
timestamps. The original run's `created_at` anchors push-to-check time,
`run_started_at` anchors the current attempt, and `observed_at` is
when `check` collected the timing. `elapsed_seconds` runs from original
workflow-run creation to that observation. Each entry in
`jobs` has `id`, `name`, `created_at`, `runner_started_at` (the first
step's start time), and `completed_at`. The running `check` job's
`completed_at` is null at observation time. A first step starting
before the current attempt's `run_started_at` marks its row as
`reused: true`. The row retains its raw API timestamps and has a
null `queue_wait_seconds`. Fresh started jobs report the nonnegative
difference between pickup and creation in seconds. Unstarted jobs
and fresh jobs with inconsistent timestamps carry a null wait.
**Runner clock-skew margin.** A fresh job's first step tolerates a lag
up to the delay between the attempt start and the first step. A
larger lag places the first-step timestamp before the attempt start.
That row is marked reused and carries a null wait, even for a fresh job.
A timing API or upload failure is logged and leaves the check verdict
unchanged.

The jobs run in Debian 13
(`buildpack-deps:trixie-scm`, pinned by digest) on `ubuntu-24.04-arm`, the
development host's system, with `CARGO_BUILD_JOBS=4`,
`RUST_TEST_THREADS=4`, the development host's
`SLIP_TEST_RSS_CAP_KB=4194304`, and a 14 GB container memory limit. The
workflow also sets the gate's build settings, `CARGO_PROFILE_DEV_DEBUG=0`
and `CARGO_INCREMENTAL=0`, as `scripts/env.sh` does on the development
host: a cost setting only (the gate sets them for its own cargo anyway),
so that the outer `cargo xtask` builds with the settings the gate's cargo
uses and the gate does not rebuild `xtask` and its dependencies.
Third-party actions are pinned by commit. The `test` and `kiln` jobs run
in a privileged container: before the gate,
`.github/scripts/folding-volume.sh` loop-mounts an ext4 image made with
`-O casefold -E encoding=utf8`, gives a directory on it the casefold
attribute (`chattr +F`), links `target/tmp/folding` to it (the tests'
folding root, as `scripts/env.sh` links it on the development host) and
checks that it folds; those jobs set `SLIP_CI_REQUIRE_NO_SKIPS="no volume
that folds here"`, so a test that still skips for want of one fails the
gate. Each job's `timeout-minutes` is about three times its measured
length. No build cache yet: Kiln is a path dependency inside the
workspace, which `Swatinem/rust-cache` never caches, and a restored
workspace build is rebuilt anyway (a fresh checkout's modification
times), so every job builds what it runs. A pull request's head commit
never carries a skip marker anywhere in its message, even quoted: GitHub
starts no run for a push whose head commit's message holds `[skip ci]`,
`[ci skip]`, `[no ci]`, `[skip actions]` or `[actions skip]`, or ends
with a `skip-checks: true` trailer, and the run it skips is the one that
would report `check`, so a required `check` would be missing.

**Merging once `check` is required.** A local merge commit pushed to
`main` is refused (or, by a pusher who may bypass the rule, lands
without the gate). Merge through the pull request, or fast-forward
`main` to a pull request's head that is up to date with `main` and whose
`check` passed; and require branches to be up to date before merging,
because a `pull_request` run tests the head merged with `main` as it was
when the run started.

`ci_github` pins the
token, the triggers, the concurrency, the timeouts, `check`'s needs and
`always()` and its check of the records (and runs `check-records.py`,
`gate-slice.sh` and `folding-volume.sh` on fixtures), the unconditional
gate step and its exit status, the shells, the token not persisted, the
memory cap, the folding volume, the pins, and that the jobs' steps are
the gate's.

Skips the CI jobs and the development host share (neither runs these;
older than WP-275): about fifteen tests that look at case in their own
work directory, not under the folding root, skip because it does not fold
(`<dir> is on a volume that does not fold case`, `<dir> is on a
case-sensitive volume`, `<dir> does not fold case`, `requires a
case-insensitive volume`, `the volume is case-sensitive, so h.h names no
file`), and one test skips where the user can list a `chmod 0311`
directory (`uid can list chmod 0311`: root). Residue (WP-275): both
hosts now have a volume that folds case, so those fifteen could make
their trees under the folding root and run instead of skipping.

## 3. Lints

`cargo xtask lint` runs all of these over the repository root (`cargo
xtask` uses the checkout it was built from) and reports every violation on
standard output, one per line, as `<path>[:<line>]: <lint>: <message>`:
lints in the order of the table below and, within a lint, by path then
line. Nothing is printed when there is none. With any, standard error gets
`xtask lint: <n> violation(s)` and the exit status is 1. An argument after
`lint` is a usage error, exit status 2.

| Lint | Rule |
|---|---|
| `kiln-boundary` | Only `crates/slip_kiln/Cargo.toml` names a `kiln_*` dependency. Only `slip_kiln`, `slip_digest`, `slip_script`, `slip_refactor` and `slip_cli` depend on `slip_kiln`, directly or indirectly. |
| `forbid-unsafe` | Every crate root (`src/lib.rs`, `src/main.rs`, each `.rs` file under `src/bin/`) of every workspace member contains `#![forbid(unsafe_code)]`. |
| `dependencies` | Every third-party crate in `Cargo.lock` is in the allow list in this spec (§3.1). |
| `spec-index` | `spec/README.md`'s index: every `spec/*.md` other than `README.md` has a row; every row whose status is not `not written` names an existing file; the status is `not written`, `draft` or `stable`. |
| `spec-shape` | Every `spec/*.md` other than `README.md` contains the headings `## Tests` and `## Open questions`. |
| `landed` | Every file under `spec/landed/` is `<spec>/WP-NNN.md` (or `<spec>/WP-NNN-<part>.md`) for an existing `spec/<spec>.md`, starts with `# WP-NNN — `, and `docs/wp/WP-NNN.md` exists. |
| `wp` | Every `docs/wp/WP-*.md` follows `docs/wp/README.md`: the title line with the same id as the file name; `Status`, `Milestone`, `Track`, `Needs`, `Size` lines with allowed values; `Needs` names existing files. |
| `local-paths` | No committed text file contains an absolute path into a home directory or this host's workspace (`/home/`, `/Users/`, `/root/`, `/Volumes/`). |
| `doc-links` | Every relative Markdown link in `docs/`, `spec/` and `README.md` points at an existing file. |
| `api-tests` | Every directory under `crates/slip_script/tests/api/` with a `transform.cpp` has `t.cpp` and `expect.txt`, lies in no other, and its `// spec:` line names a heading of `spec/api.md`; no other file lies there (`spec/api.md` §11). |
| `real-path` | Outside `crates/slip_spelling/`, non-test code under `crates/*/src/` does not name `canonicalize` unless the line directly above carries `// canonicalize: ` with a non-empty reason (`spec/edits.md` §2.1). |
| `swallowed-result` | No `.rs` file under `crates/` or `xtask/` discards the `Result` of a callback-catching parse helper (`snippet::{parse, parse_with, parse_with_tables, preprocess}`, `parse_observer_with`, `common::{with_side, digest_side, digest_side_with, skip_unparsed}`) directly or via a local binding (`let _ =`, `let _name =`, `if let Ok` without a non-empty `else`, `let Ok ... else`, unguarded discarding `match` arms, `.ok()`, `.unwrap_or_default()`, `.unwrap_or()`, `.is_ok()`, or discarding `.unwrap_or_else()`). |
| `metered` | The metered views behind the digest and inclusion cost guards cannot be bypassed: `crates/slip_digest/src/units.rs` (`mod chain_list`), `crates/slip_digest/src/walk.rs` (`mod metered`) and `crates/slip_kiln/src/inclusions.rs` (`mod metered`) keep their module, read none of its guarded fields outside it, implement no borrowing trait for a metered list and define no `as_slice` (WP-235). |
| `retired-causes` | No digest cause deleted from the code (the table `RETIRED` of `xtask/src/lint/retired_causes.rs`) is named in a listed file under `spec/`, `docs/` or `crates/*/src/`, except the dated records `spec/landed/`, `docs/wp/` and `docs/design/notes/` (WP-231). |
| `oracle-spawn` | Protects Clippy's process rule against test attributes, Cargo manifest lint levels and extra Clippy configuration. It also checks test-tree scripts and the sole use of `user_config_premise` (§3.2, WP-283, Design 283r). |
| `spawn-census` | Every file under `xtask/src/`, `crates/*/src/` and `tests/common/` that constructs a `Command` is listed in `xtask/spawn-census.txt` with its count and kind, and the counts are the files' (§3.2). |
| `test-scratch` | Rust test code uses per-invocation scratch. A shared root source or process ID requires an applicable reason in a standalone line comment on the preceding line (§3.2). |
| `targets` | `bench/targets.toml`, when present, follows §6.6.1: every key and array table is known, every target has its `tier` and `state` from the allowed values and a corpus of `bench/corpora.toml`, a `base` names a target and makes no cycle, an array-table entry has its subject, `why` and `until`, a `met` target's `expected_diff` entries have an `owner`, and every policy file a target names exists and `Policy::parse` accepts it (WP-392). |

Lints read the files tracked by git, so build output and worktrees are
never scanned. If the root holds `.git` (a directory, or a file as in a
worktree), the file list is `git ls-files --stage`; gitlink entries
(submodules such as `kiln`) are not files and their contents are not
listed. Otherwise (a fixture tree) the tree is walked, skipping only
`.git`; symbolic links are listed as files and not followed. Failing to
list files is an error: exit status 1 with `xtask lint: <reason>`.

### 3.1 Allowed third-party crates

| Crate | Used by | Why |
|---|---|---|
| `signal-hook` and its dependencies `libc`, `signal-hook-registry` | `slip_exec` (and `xtask` through it) | Returning jobserver tokens and killing children on `SIGINT`/`SIGTERM` (`spec/exec.md` §7). The handler's `unsafe` stays inside the dependency. |
| `rustix` (safe functions only) and its dependencies `bitflags`, `linux-raw-sys` | `slip_exec` (and `xtask` through it) | `poll`, so that the thread that waits for a jobserver slot can be ended without losing one, and `open` with `O_NOCTTY` (`spec/exec.md` §3). The system calls' `unsafe` stays inside the dependency. |

Kiln's own dependencies (reached through the `kiln` submodule's path
dependencies) are allowed as Kiln's lock file lists them.

The list above is repeated in `xtask/src/lint/crates.rs`; a change is made
in both places.

### 3.2 Lint rules

- **Workspace members** are the directories with a listed `Cargo.toml` that
  match the root manifest's `[workspace] members` and no `exclude` pattern
  (`*` matches within one path component), plus the root if its manifest has
  a `[package]`.
- **`kiln-boundary`.** Dependencies are the keys of `[dependencies]`,
  `[dev-dependencies]`, `[build-dependencies]` and those tables under
  `[target.<cfg>]`, in both the `name = …` / `name.workspace = true` and the
  `[dependencies.name]` forms; a `package = "…"` rename names the real
  crate. The root's `[workspace.dependencies]` declares crates and is not a
  dependency, so the root may list `kiln_*` there. "Directly or indirectly"
  follows dependencies of every kind between members, so a dev-dependency
  path to `slip_kiln` counts. Messages:
  ``names Kiln crate `<crate>`; only crates/slip_kiln/Cargo.toml may`` at the
  dependency's line, and
  `` `<crate>` depends on `slip_kiln` (<a> -> … -> slip_kiln); only
  slip_digest, slip_script, slip_refactor and slip_cli may`` at the line of
  the first hop.
- **`forbid-unsafe`.** A root passes when a line, after leading spaces,
  starts with `#![forbid(unsafe_code)]`. Every `.rs` file under `src/bin/`,
  at any depth, counts as a root. A `[lib]` or `[[bin]]` `path` outside
  these places is not followed.
- **`dependencies`.** A third-party crate is a `Cargo.lock` package with a
  `source`; a workspace member has none, so `xtask`'s dependencies on
  `slip_model`, `slip_exec` and `slip_verify` are not third-party. Allowed: the §3.1
  crates at any version, and every package with a `source` in
  `kiln/Cargo.lock` at the same name and version. The Kiln lock is read
  from disk (it is in the submodule); when it cannot be read the message
  ends `(kiln/Cargo.lock cannot be read)`. No `Cargo.lock` is no violation.
  Message: ``third-party crate `<name> <version>` is not allowed by
  spec/harness.md §3.1``.
- **`spec-index`.** The index is the first Markdown table after the line
  `## Index` (outside fenced code) up to the next `## ` heading. The first
  column names the file (a link's target, else the text without
  backticks) relative to `spec/`; the last is the status, of which a
  trailing parenthesised note is not part (`not written (M1)` is
  `not written`). Specs are listed `spec/*.md` files other than
  `spec/README.md`, not files in subdirectories.
- **`spec-shape`.** The headings must be whole lines outside fenced code.
- **`landed`.** The title's id must be the file name's id. `spec/README.md`
  is not a spec a landed file can name. `<part>` names one brief of a
  package the supervisor split (`WP-091-queries.md`): lower-case ASCII
  letters, digits and `-`, neither empty nor ending in `-`; the id is the
  `WP-NNN` before it.
- **`wp`.** An id is `WP-` and three or more digits. Lines 3 to 7 are
  exactly `- Status:`, `- Milestone:`, `- Track:`, `- Needs:`, `- Size:` in
  that order and line 2 is blank (`docs/wp/README.md`: "The first seven
  lines are checked"). Allowed values: status `todo`, `in-progress`,
  `review`, `done`, `dropped`; milestone `M` and digits; track `A` to `H`;
  size `S`, `M`, `L`; needs `none` or comma-separated ids with files.
  `Parallel with` is not checked.
- **`local-paths`.** Kiln's detector with Slip's four prefixes: a path
  starts at the start of a line, after a character that cannot be in a
  path, or after a one-letter flag (`-I`), not after `>`, `}`, `)`, `$`, `*`;
  a bare prefix (followed by a quote, a backtick or the end) is not a path.
  Binary files (NUL byte, or not UTF-8) are skipped. **No file is exempt**:
  the rule's text names only bare prefixes, and the lint's tests build
  their local paths with `concat!` of a bare prefix and a name, so the
  committed tree spells none and `cargo xtask lint` passes on itself.
  Message: ``absolute local path `<path>` ``.
- **`doc-links`.** Documents are listed `*.md` files under `docs/` and
  `spec/`, and `README.md`. Links are inline links and images (angle-bracket
  targets accepted) and reference definitions, outside fenced code and
  inline code. Targets with a scheme, `mailto:`, a leading `#` or a leading
  `/` are not relative and not checked. The `#anchor` and `?query` are
  dropped, `%20` is decoded, and the target is resolved against the
  document's directory; it must be a listed file, a directory containing
  listed files, or a path inside a submodule that exists on disk. A target
  above the root fails. Anchors are not checked. Message:
  ``link `<target>` points at no file``.
- **`real-path`.** Every listed `.rs` file under `crates/<crate>/src/`
  except `crates/slip_spelling/` is lexed (comments and string literals
  skipped). An outer `#[cfg(test)]` skips its stacked outer attributes
  and the following item, ending at a balanced `{ ... }` body, at `;` or
  `,` at depth 0, or before an enclosing `}` at depth 0 (so a
  `#[cfg(test)]` field, enum variant or match arm never skips past its
  enclosing block). Any remaining `canonicalize` identifier token (call,
  function value, or `use` import) requires the line directly above to
  begin, after leading whitespace, with `// canonicalize: ` followed by
  a non-empty reason. Message:
  ``names `canonicalize`; use `slip_spelling::real_path`, or justify on the line above with `// canonicalize: <reason>` (spec/edits.md §2.1)``.

- **`swallowed-result`.** Scans `.rs` files under `crates/` and `xtask/`
  with the textual Rust tokeniser (`xtask/src/lint/rust_tokens.rs`,
  comments and string literals skipped) for calls to
  `snippet::parse`, `snippet::preprocess`, `parse_with`,
  `parse_with_tables`, `parse_observer_with`, `common::with_side`,
  `common::digest_side`, `common::digest_side_with`, and
  `common::skip_unparsed` (a callback panic in these helpers comes back
  as `Err`, so discarding it silently swallows test assertions). Tracks
  unpropagated `let <var> = <call>(...);` bindings within their block
  scope and rejects: `let _ = <call>(...)` and `let _<name> = <call>(...)`
  without `?`, `.unwrap`, `.unwrap_err`, `.expect`, `.expect_err`, or a
  non-discarding `.unwrap_or_else` at depth 0; `if let Ok(...) = <expr> { ... }`
  with no `else` or an empty `else {}` (a non-empty `else` is accepted);
  `let Ok(...) = <expr> else`; `match <expr> { ... }` with an unguarded
  `Err(_)` / `Err(_name)` / `Err(..)` / `_` arm whose body discards the
  error when no earlier guarded `Err(...) if ...` arm handles panics;
  and `.ok()`, `.unwrap_or_default()`, `.unwrap_or(...)`, `.is_ok()`, or
  a discarding `.unwrap_or_else(|_| ...)` / `.unwrap_or_else(|...| ())`
  on the call or tracked binding.

- **`metered`.** For each file in the table of `xtask/src/lint/metered.rs`
  (the three of §3), lexed with the textual Rust tokeniser: the file must
  have `mod <module> {` (else one violation without a line, ``has no `mod
  <module>`, which holds its metered views (WP-235 FR2 FU-3)``); outside
  that module's braces, a `.` followed by one of the module's guarded field
  names (`items`, `visits` in `units.rs`; `buf`, `visits`, `inner` in
  `walk.rs`; `inner`, `slice`, `steps` in `inclusions.rs`) and not by `(`
  is a field read past the meter (``reads `.<field>` outside `mod
  <module>`: read the record through its metered view``); anywhere in the
  file, `fn as_slice` or `fn as_mut_slice` (``defines `<fn>`: a metered
  list is read only through its metered iterator``), and an `impl` header
  (to its `{` or `;`) naming `Deref`, `DerefMut`, `Index`, `IndexMut`,
  `AsRef`, `AsMut`, `Borrow` or `BorrowMut` before its `for` and one of the
  file's metered lists (`ChainList`; `WorkStack`, `WorkIter`;
  `MeteredRecord`) after it (``implements `<trait>` for `<list>`: a
  metered list is read only through its metered iterator``). A file not
  listed in the repository, or naming none of its metered lists, is
  skipped.
- **`retired-causes`.** Each entry of `RETIRED` is a cause string
  deleted from the code and the package that deleted it. Every listed file
  whose path starts with `spec/` or `docs/`, or is `crates/<crate>/src/…`,
  and does not start with `spec/landed/`, `docs/wp/` or
  `docs/design/notes/`, is read as text (a file that is not UTF-8 is
  skipped); each line containing a retired cause is a violation, once per
  cause: ``names `<cause>`, a cause retired by <package>``. Tests
  (`crates/*/tests/`) and `xtask/` are not read, so the table and the
  lint's own tests may spell the causes. A retired cause left in a spec, a
  ledger row or a request reads as a guard that still fails closed (WP-231
  re-check c N1); reviving one means taking it off the table.
- **`oracle-spawn`.** The enforcement is the compiler's, not this lint's:
  the root `clippy.toml` disallows `std::process::Command::new`, and the
  gate's `clippy` and `kiln` steps run clippy over every target with
  warnings denied, so a test crate that names that function by any spelling
  does not pass. `xtask/` has its own `clippy.toml` without the entry (the
  harness and its tests start stand-ins and the tools under test). A product
  crate that starts processes allows the lint at its crate root with a
  reason, scoped to that crate's product code. The threat model covers
  honest code that bypasses the oracle rule by accident. The lint checks
  the following paths and settings.

  1. Under `crates/*/tests/`, `tests/common/` and modules those files
     include with `#[path]`, `allow` and `expect` attributes cannot name
     a lint starting `disallowed_method` or name `clippy::all`,
     `clippy::style`, `warnings` or `renamed_and_removed_lints`. The shared
     constructors `tests/common/oracle.rs` and `tests/common/proc.rs` may
     allow the Clippy process rule.
  2. Cargo manifests inherit the workspace lints and cannot lower
     `disallowed_methods`, `style` or `all` below `warn` in the workspace
     or a crate's Clippy settings. `python3 -I -S` with `tomllib` reads the
     manifest tables in one invocation with an empty environment.
  3. `clippy.toml` at the root holds the entry for
     `std::process::Command::new`. The only other tracked Clippy
     configuration is `xtask/clippy.toml`.
  4. Under `crates/*/tests/` and `tests/common/`, extensions `sh`, `bash`,
     `zsh` and `pl` and script shebangs are refused. The lint lists the
     permitted generated-fixture tools by path
     (`crates/slip_digest/tests/gen/*.py`).
  5. `user_config_premise` is named only in `config_dirs_refused` of
     `crates/slip_cli/tests/g1.rs`.

  Messages: `<path>:<line>: oracle-spawn: a test crate may not switch off
  the process rule (…)`, `<path>: oracle-spawn: a script in a test tree; a
  test starts processes itself, through tests/common/`, `clippy.toml:
  oracle-spawn: the entry for std::process::Command::new is missing`. The
  lint knows no compiler's name.
- **`spawn-census`.** `xtask/spawn-census.txt`: lines `<path> <count>
  <kind>`, sorted by path, `<kind>` one of `oracle`, `build`, `subject`,
  `gate`; `#` starts a comment. `<count>` is the number of token runs
  `Command :: new` in the file (comments and strings are not tokens). A
  listed file with another count, a listed file that is gone, and an
  unlisted file under `xtask/src/`, `crates/*/src/` or `tests/common/` with
  such a run are violations: `<path>: spawn-census: <n> process
  constructor(s), the census says <m>`.

- **`test-scratch`.** Reads Rust tokens under `tests/`, `benches/`
  and `src/` test items, including an external module declared with
  `#[cfg(test)]`. It reports each source of a potentially shared scratch
  path, regardless of the expression that uses it. The sources are
  `env!("CARGO_TARGET_TMPDIR")`, `std::env::temp_dir`, and references
  and imports of `process::id`. A renamed, glob, or public import
  is reported when the imported path or glob base ends in
  `process`, `env`, `work_root`, or `folding_root`, regardless of
  its prefix. The source rule also reports a path ending in
  `work_root::VAR` or a
  `"SLIP_TEST_ROOT"` literal except when the literal is the key of
  `.env(…)` or `.env_remove(…)`.
  It reports calls and renamed imports of `work_root`,
  `work_root_or`, `folding_root`, `folding_volume` and
  `folding_checked`. A non-call root-provider reference is
  allowed as the direct argument to `Scratch::from_root` or
  `Scratch::from_cargo_root`. A direct Cargo fallback passed to
  `work_root_or` counts as part of that one call.
  The shared `Scratch` and `work_root` implementations own the underlying
  allocations. A helper that returns results derived from scratch work
  accepts or returns the guard so it stays alive through the caller's
  assertions. Both
  the ordinary and folding work root sweeps retain marked failed
  scratch for 24 hours. Hard-coded absolute paths in test code are left
  to review.

  The import and call checks use the spelled tokens. Review uses of an
  alias that no longer carries a named source tail, macro fragments
  that assemble a source path, and `concat!` keys. The checks also
  leave a shadowing type named `Scratch` and a local method named
  `env` or `env_remove` to review.

  A standalone `// test-scratch: <reason>: <explanation>` line comment
  on the preceding line covers one occurrence. The closed reasons are
  `atomic sequence` when the same function uses `fetch_add`,
  `one case owner` for a path exclusive to one test case,
  `never written` for a read-only use, `not a path` for a process ID
  used as data, and `tool allocates` for a directory given to a tool
  that makes unique names or takes locks. The test never writes a fixed
  name in that directory. A tool allocation comment
  has the form `// test-scratch: tool allocates: <tool>: <explanation>`.

## 4. Work packages

`cargo xtask wp` prints the work packages in `docs/wp/` as a table: id,
status, milestone, track, size, needs, title; ordered by id.
`cargo xtask wp --ready` lists those with status `todo` whose needs are all
`done`.

The table has a header row `id status milestone track size needs title`,
columns padded to the widest cell and separated by two spaces, trailing
spaces trimmed. `needs` is the ids joined by `, `, or `none`. Ids order
numerically (`WP-999` before `WP-1000`). `--ready` prints the same table,
header included even when empty. A file that fails the `wp` lint makes the
command print those violations to standard error and exit 1; any other
argument is a usage error, exit 2.

## 5. Jobserver

```
cargo xtask jobserver status [--fifo <path>] [--jobs <n>]
cargo xtask jobserver refill [--fifo <path>] [--jobs <n>]
```

As `spec/exec.md` §3 "Inspection". Neither command blocks.

- `status` prints `jobserver: <fifo>: <idle> of <n> tokens idle` and exits
  0. It changes nothing.
- `refill` tops the pool up to `<n>` idle tokens and prints
  `jobserver: <fifo>: <idle> idle, <added> added`. It is only correct while
  no client holds a token; the command cannot know that and says so in its
  usage text.

The line goes to standard output, the fifo's path as given or resolved
(`Path::display`).

- **Options.** `--fifo <path>` and `--jobs <n>`, each at most once, in any
  order, value as the next argument. A missing value, an empty `--fifo`, a
  repeated option, any other argument, and a missing or unknown command are
  usage errors: `xtask jobserver: <message>` and the usage text on standard
  error, exit 2.
- **The fifo** is `--fifo`, else `slip_exec::jobserver::resolve_fifo`: the
  last `--jobserver-auth=` word of `MAKEFLAGS` if it is `fifo:<path>` (a
  descriptor form names no path and falls through), else a non-empty
  `$SLIP_JOBSERVER_FIFO`, else `/run/slip/jobserver.fifo`. A `MAKEFLAGS`
  that is not UTF-8 is ignored, as `default_fifo` ignores it.
- **`<n>`** is `--jobs`, else `$SLIP_JOBS`, else 8
  (`slip_exec::jobserver::DEFAULT_POOL_SIZE`). It is ASCII digits only (no
  sign, no spaces), not 0, fitting `usize`. A bad `--jobs` is a usage error
  (exit 2) ``--jobs: `<v>` is not a positive integer``; a bad `$SLIP_JOBS`,
  including an empty one, is an error (exit 1)
  ``SLIP_JOBS: `<v>` is not a positive integer``, and one that is not UTF-8
  is the error ``SLIP_JOBS `<v>`: not UTF-8``. This is stricter than
  `slip_exec::jobserver::resolve_pool_size`, which trims and accepts 0.
- **Checks before opening** (exit 1, `xtask jobserver: <path>: <what>`):
  `does not exist`; `is not a fifo` (symbolic links followed; a directory
  or regular file is never opened); ``is a character device: its server
  counts the slots, so ask the host's own status command`` (never opened);
  `cannot stat: <error>`. A failure of
  `status` or `refill` itself is `cannot read the pool: <error>` or
  `cannot refill: <error>`.

### 5.1 Interface

`xtask::jobserver`:

```rust
pub enum Failure { Usage(String), Error(String) }               // exit 2, exit 1
pub struct Request { pub refill: bool, pub fifo: PathBuf, pub jobs: usize }
pub fn main(args: &[String], env: &dyn Fn(&str) -> Option<OsString>) -> ExitCode;
pub fn run(args: &[String], env: &dyn Fn(&str) -> Option<OsString>) -> Result<String, Failure>;
pub fn parse(args: &[String], env: &dyn Fn(&str) -> Option<OsString>) -> Result<Request, Failure>;
pub fn inspect(request: &Request) -> Result<String, String>;
```

The environment is a parameter, so tests never read the host's own.

## 6. Transform tests

A transform test is a directory: an input tree, a transform, and the
expected result (post-image, report, exit status) as golden files; §6.2
gives the format. Outcomes follow Kiln's model: `PASS`, `FAIL`, `SKIP`
(a test's declared `require:` host capability is unavailable; does not
fail the gate unless `SLIP_REQUIRE_ALL=1`, which turns it into `ERROR`),
`XFAIL` (`xfail: <reason>` required), `XPASS` (fails the gate), `ERROR`
(the test itself is wrong: a bad directive, a pre-image the front end or
clang rejects), `KILLED` (a run ended by a signal or its timeout, §6.3;
fails the gate, never masked by `xfail`). A test without a `require:`
directive always runs, and what it cannot check for lack of a capability
is an oracle skipped (§6.4), counted and named. Unknown directives are
errors. Every test names the spec section it covers.

**Golden files.** A golden is the JSON rendering (`spec/model.md` §10) or the
exact bytes of an output. `--bless` rewrites goldens and prints each path it
changed; it never runs in the gate.

### 6.1 The digest's pair tests

The pair tests of `slip_digest` (`crates/slip_digest/tests/{differ,equal,demand,indeterminate}/`,
the forms of `spec/digest-kinds.md` §1.5) parse each side with
`slip_kiln::snippet`: Kiln's front end over the test's files held in
memory, as `kiln -std=<std> [--target=<t>] <args> -fsyntax-only` would,
with no predefined macro, no header search beyond the test's own files and
no file system (`crates/slip_kiln/src/snippet.rs`, "Language options",
lists what else differs from that command line). The default line is
`-std=c++20` for `x86_64-unknown-linux-gnu`. A side's main file (`t.cpp`
for both sides, or each side's `a.cpp` / `b.cpp`) changes it with header
lines, in any order, among its leading lines:

```
// std: c++26
// errors: yes
// target: aarch64-unknown-linux-gnu
// args: -fcf-protection=branch -frounding-math
```

- The header block is the main file's leading lines that are header lines
  or `#include "side.h"`; it ends at the first line that is neither. A
  header line is exactly `// <key>: <value>`, with the keys `std`,
  `errors` (value `yes`), `target` (one word) and `args` (split at
  spaces, no quoting). A line of the block that looks like one
  (`//`, blanks, a word of letters and `-`, blanks, `:`) but is not one
  (`// arg:`, `//target:`, `// std:c++26`, a key given twice) fails the
  test; a comment that does not look like one ends the block. A header
  line anywhere after the block (after a blank line, a comment, a
  byte-order mark, a `/* */`) fails the test: it would not be read.
- `target` is a triple Kiln's driver knows (`aarch64` or `x86_64` Linux);
  `args` are Kiln driver arguments that change the language, never what
  is read or written or the form of the diagnostics. A line on which
  `kiln` would stop before the job (a driver error, an invalid
  diagnostic option, a driver warning `-Werror` makes an error, a
  per-input error such as `-fgnu89-inline` for C++) is refused too.
  `slip_kiln::snippet::parse_with` refuses them, and the refusal fails
  the test (`spec/landed/harness/WP-038.md`).
- In a `t.cpp` test both sides read the same lines. In an `a.cpp` /
  `b.cpp` test each side reads its own, so a `differ` test may differ in
  nothing but its `// args:` line: that shows a command-line fact is in
  the digest.
- A file of the test directory other than `t.cpp`, `a.cpp`, `b.cpp` and
  `expect.txt` is a file of both sides' snippets, and so is each file of
  `crates/slip_digest/tests/support/` the directory has none of the name
  of: `meta.h` declares the `std::meta` intrinsics and class types the
  reflection tests use, as Kiln's own test header
  (`kiln/tests/support/kiln_meta.h`) declares them.
- `SLIP_DIGEST_DUMP=1` prints, for each side, the command line in effect
  and the units; `SLIP_DIGEST_ONLY=<text>` makes the four pair runners
  run only the directories whose path contains `<text>`, and they print
  `SLIP_DIGEST_ONLY=<text>: <n> of <m> directories`. Nothing else
  narrows (the determinism and tables tests use every directory). The
  runners work on a pool (`SLIP_TEST_THREADS`, `SLIP_DIGEST_TIMES`,
  `SLIP_DIGEST_DERIVED`: `spec/landed/harness/WP-047.md`), and
  `cargo xtask ci` removes these variables and `SLIP_DIGEST_ONLY` from
  the environment of what it runs.

### 6.2 A transform test

```
tests/transform/<area>/<name>/
  test.txt        directives
  pre/            the input tree
  post/           the files of the expected post-image that differ from pre/, at the same relative paths
  expect.txt      the expected standard output of the run (§6.3)
  cdb.json        optional: the compilation database, with @ROOT@ for the tree's directory
  why.md          required in area `migrate`: the rule and expected outcome
  <policy>        optional: the policy file named by `policy:` in `test.txt`
```

`<area>` is the transform (`rename`, `migrate`). An area directory may
also hold a regular file `INDEX.md`; any other non-directory entry there
is an error of discovery. Sources are self-contained: no
system header. A directory `pre/dep/` is read-only code, as in
`spec/pitfalls.md`.

`test.txt` holds one directive per line, `<name>: <value>`; blank lines
and lines starting with `#` are skipped:

| Directive | Meaning | Default |
|---|---|---|
| `spec` | the section covered, as `edits §9.3`; may repeat | required |
| `run` | the transform command and its own options: `rename --from a::f --to g` | required, once |
| `state` | the expected `State` of the result (`spec/edits.md` §8.5), or `usage`, `input`, or `survey` (for `migrate survey`, exit 0, no `--write`) | required |
| `exit` | the expected exit status | 0 for `verified` and `survey`, 2 for `usage`, 3 for `input`, 4 for `incomplete`, else 1 |
| `std` | the language standard | `c++20` |
| `args` | arguments added to every default command | none |
| `tu` | the main files, relative to the tree | every `*.cpp` not under `dep/`, in byte order of paths |
| `owned`, `readonly`, `rebuilt` | paths relative to the tree; may repeat | `owned: .`, and `readonly: dep` if `pre/dep` exists |
| `allow` | `residue`, `unparsed`, `partial` or `errors`: the run is given `--allow-<value>`; may repeat | none |
| `oracle` | `no-<oracle> <reason>` turns one oracle of §6.4 off for this test (`no-clang` is forbidden in area `migrate`) | all on |
| `require` | `case-insensitive`: a host or volume capability the test needs (may repeat; no duplicates); if unavailable, the test is `SKIP` (or `ERROR` under `SLIP_REQUIRE_ALL=1`) | none |
| `symlink` | `<link> -> <target>`: a symbolic link the runner creates in the work tree before each run (relative `<link>` not colliding with `pre/` or another symlink, relative `<target>` staying inside the tree and passing through no other declared symlink; never stored in git; may repeat) | none |
| `post` | `none`: the run may write and writes nothing (below) | absent |
| `timeout` | the seconds each invocation (of `slip`, and of clang by the clang oracle) may take, 1 to 86400 | 600 |
| `policy` | a plain file name in the test directory (not one of the fixed entries), passed to `slip` as `--policy <path>` | absent |
| `stderr` | a required line of standard error (matched verbatim or after a leading `slip: ` prefix); may repeat | none |
| `xfail` | the reason the test is expected to fail | absent |

Without `cdb.json`, each main file has the command
`kiln -std=<std> <args> -I@ROOT@ -I@ROOT@/dep -c <file>`, with directory
`@ROOT@`, in the order of `tu`.

The expected post-image is `pre/` with the files of `post/` laid over it.
A `post/` file equal to its `pre/` file (bytes and mode), or with no
`pre/` file, is an error of the test. A test **may write** when its state
is `verified`, or `verified_with_residue` with `allow: residue` or `allow:
errors` (a result of either state permits writing only so, `spec/edits.md`
§8.5). A test that may write has a `post/` holding at least one file, or
says `post: none` (its run writes nothing, and the expected post-image is
`pre/`); either is required, and both are an error. `post: none` is
checked again against the run's record (§6.3 step 4): it is for a result
that does not permit writing, or whose overlay changes no file. A test that may not
write has no `post/` and no `post: none`. No entry of a test, nor anything under `pre/` or `post/`, is a symbolic
link in git (a `post/` that is one would lead `--bless` out of the
test); each is an error of the test. Tests that need symbolic links
declare them with `symlink: <link> -> <target>` in `test.txt`, and the
runner creates them in the work tree.

### 6.3 Running

```
cargo xtask transform [--only <substring>]… [--bless] [-j <n>] [--no-clang] [--slip <path>]
        [--verbose] [--clang-lint]
```

`--slip` names the executable under test (default: the workspace's
`slip`, which the runner builds first); the runner's own tests give it a
scripted stand-in. `--no-clang` is §6.4's. `--clang-lint` runs the clang
oracle (§6.4) over every `migrate` fixture's `pre/` and expected `post/`
(or every test matching `--only`) without building or running `slip`,
failing if no test is selected, clang is absent, or clang rejects any
command or leaves a `post/` file uncompiled.
The tests are the directories `tests/transform/<area>/<name>/`; any other
entry there (a file other than `INDEX.md` inside an area, a symbolic link)
is an error of discovery, and `--only` that selects no test is an error.

For each test, in byte order of paths:

1. `pre/` is copied to a fresh **tree** under the work base (§11.5),
   every `symlink:` directive is created inside it (and included in the
   expected pre-image; `--bless` accepts those symlinks unchanged), and a
   fresh store is made beside it. For a test with `require:
   case-insensitive`, the runner probes whether the work directory's
   volume folds case, and skips the test (`SKIP`) if it does not. Nothing
   is written into the test's own directory except by `--bless`.
2. `slip <run> --db <database> --owned … --readonly … [--policy <file>] --store <store>
   --relative-to <tree> --write -j 2` and the `allow` options. `--write` is
   always given: a result that does not permit it must leave the tree
   untouched, and the test checks that. If `slip` exits with status 2 and
   first standard-error line ``slip: unknown command `<cmd>` ``, the
   command does not exist yet and the run is a `FAIL` (hence `XFAIL` under
   `xfail:`, never `ERROR` and never a false pass for `state: usage`; an
   unexpected pass under `xfail:` is `XPASS` and fails the gate). Every invocation (this one and
   the oracles') runs in a process group of its own and has the test's
   `timeout`: when it ends, the whole group is killed and the test is
   `KILLED`, also when the invocation itself has ended and a process it
   started holds its output open. When the group cannot be killed (no
   `kill` program works), the child alone is, and the `KILLED` message
   says the group may have survivors; a process that left the group (a
   new session) is beyond the runner's reach. After each invocation the work
   directory holds only the tree, the stores, the database and the
   oracles' directories, and the test's directory is byte for byte as it
   was; anything else is a `FAIL` ("wrote outside its tree", "changed
   the test's directory").
3. **The output's structure** is checked first (a `FAIL` before anything
   is compared or blessed): each of `plan`, `transform`, `round`,
   `edits`, `declared`, `overlay` and `result` at most once; a `state`
   line only right after `edits` (`accepted` or `refused`) or right after
   `result` (a state of `spec/edits.md` §8.5, exactly), the result's the
   last; a `usage` or `input` run prints no `result` line.
4. **The store** of a run that ends in a state: the result named by its
   `result` line is read from `results/<id>.rslt` (`spec/edits.md` §10.4)
   and must be there and valid; its state must be the printed one, its
   `edits`, `declared` and `overlay` the printed ids (and its plan, round
   and transform, where printed); the edit set, the declared changes
   (`declared/<id>.decl`, `spec/exec.md` §2) and the overlay must be in
   the store and valid, the overlay of that edit set; no `write.journal`
   may be left. **The records are of this tree**: every file the edit set
   or the overlay names is a regular file of `pre/` at its path under
   the tree (the tree's path, then `/`, then a relative path with no
   `.` or `..`), and the record's pre-image of it (size and content
   digest) is that file's. Any lie is a `FAIL`.
   **The tree is the verified overlay's** when the result permits writing
   (below; every run is asked to write): each file the overlay changes
   (`post` not `pre`) has, in the tree, the overlay's `post` size and
   content digest and `pre/`'s mode; every other entry is `pre/`'s;
   nothing else exists. Verification proves the overlay, so this ties
   the written bytes to what was verified, not only to `post/`. A
   difference is a `FAIL` of its own, before anything is compared or
   blessed, "tree differs from the verified overlay: <the first
   difference>"; a run that wrote nothing is "permitted and not
   written". A test that says `post: none` under a result that permits
   writing and an overlay that changes a file is malformed against its
   own record, a `FAIL` that says so.
5. **Compared**: the exit status; the state; standard output with
   `expect.txt`, after replacing every 64-digit id by `<id>` and the
   tree's path by `@ROOT@` (exact line-by-line equality outside area
   `migrate`; in area `migrate`, each line of `expect.txt` — which must
   be a normative `state <state>` or
   `refuse(<reason>) <file>:<l>:<c> pin <e1>, <e2>|none` line, with at
   least one `refuse(` line when `state: refused` — must appear in
   standard output as a set, and the set of `refuse(` lines in standard
   output must equal `expect.txt`'s); any required `stderr:` lines
   against normalised standard error (verbatim or after a leading
   `slip: ` prefix); the tree, entry by entry, with the expected
   post-image (a file or directory added, missing, different in bytes or
   mode, or of another kind — a symbolic link in place of a file — fails).
   The first difference of each is printed. **Writing**: whether the run
   may write is `slip_verify::conclude::permits` over the result record,
   its edit set and the test's `allow` lines — never the state's name; a
   tree written when it does not permit is a `FAIL`.
6. The oracles of §6.4.

The runner takes job tokens as every harness command does (§5). It runs
tests in parallel, each with `-j 2`, and prints one line per outcome that
is not `PASS`, then `transform: <n> passed, <n> failed, …` with every
outcome that occurred, then `oracles: <n> off, <n> skipped (--verbose
names them)` when an oracle was turned off by `oracle:` or skipped.
`--verbose` prints, under each test, `  <area>/<name>: oracle <name>
off|skipped: <reason>` for each. Exit status 1 if the gate would fail.

**`SLIP_REQUIRE_ALL=1`** (§1 principle 3): `cargo xtask ci` sets
`SLIP_REQUIRE_ALL=1` on every `test`, `kiln`, and doc-test (`--doc`) run to
enforce gate prerequisites (the tools and headers `preflight` checks, plus
build-order requirements such as the `slip` binary in `verify_cli_part2`).
Host properties (volume case folding, mount trust, uid 0) and the fixed
item-7 dump-size limit stay `SKIP` and are surfaced and counted in the
`skips:` summary. `cargo xtask ci` deliberately removes `SLIP_REQUIRE_ALL`
from the environment of `transform` and `clang-lint`, whatever the caller
exports, because `transform`'s `require:`
directive checks host properties (`case-insensitive`, §6.2), while
`clang++-19` is already gated by `preflight` (and missing clang fails
`transform` without `--no-clang` and fails `clang-lint` outright); any
`SKIP` lines from `transform` and `clang-lint` still feed the `skips:`
summary and `--require-no-skips`. When a caller explicitly invokes
`cargo xtask transform` with `SLIP_REQUIRE_ALL=1` (e.g. on a case-insensitive
host asserting every `require:` case runs), an unavailable `require:`
capability (`SKIP`) becomes an `ERROR` (`<reason> (SLIP_REQUIRE_ALL=1)`), and
a test that passes with its clang oracle skipped for want of a compiler (not
for `--no-clang`) becomes an `ERROR`, "the clang oracle was skipped: no
compiler (SLIP_REQUIRE_ALL=1)".

`--bless` rewrites `expect.txt` and `post/` from the run, for tests whose
output's structure and store are sound, whose records are of the tree,
whose state and exit status are as `test.txt` says, and whose written
tree the result permits and is the verified overlay's (so `post/` holds
only what verification proved); a test that may write, whose result
does not permit writing or whose overlay changes nothing, and whose run
wrote nothing must say `post: none`. It never changes `test.txt`.
`--bless` is refused with an `ERROR` naming the case for area `migrate`,
whose oracles are written by hand.

### 6.4 Oracles

Checks that hold for every transform test, beyond its golden files. Each
is a way the untrusted parts (transform, reduce, apply) and the trusted
ones (digest, verify) are tested against something other than
themselves.

| Oracle | Runs when | Passes when |
|---|---|---|
| `determinism` | always | a second run in a fresh store with `-j 1` gives the same exit status, transform, edit set, declared, overlay and result ids, the same standard output, and the same written tree |
| `verify` | the result record's state is `verified` or `verified_with_residue` | this is corpus invariant (c): the run itself verified the post-image. The oracle adds that `slip check` over the run's own edit set, in the same store, gives the same result id, whose record is the run's, with the printed state the record's |
| `back` | the tree was written | the inverse transform (for `rename --from a::f --to g`: `rename --from a::g --to f`) on the written tree, with a fresh store, ends in the same state modulo residue on one side (`verified` and `verified_with_residue` both accept each other) and leaves the tree byte-identical to `pre/` |
| `clang` | the tree was written, and a clang is available | every command of the test, with the compiler replaced by clang and `-fsyntax-only`, exits 0 on the pre-image (else `ERROR`) and on the written tree; on the written tree each command also writes the files it read (`-MD -MF`), and a file the run changed that no command read is a `FAIL`, "post-image not compiled: <file>" |
| `mutation` | the result record's state is `verified` or `verified_with_residue` | each mutated edit set, given to `slip check`, does **not** verify (below) |

An oracle that does not run, for any reason but `oracle: no-<name>`, is
**skipped**, with its reason ("the tree was not written", "no compiler",
"the result is not_verified", "the run has no result"), and counted
(§6.3). No oracle is passed over silently. A written tree reaches the
oracles only once it is the verified overlay's (§6.3 step 4), so `clang`,
`back` and `determinism` (whose tree must equal it) judge the image that
was verified.

**Back.** Residue need not be symmetric between the old and new names (an
`#if 0` branch or an uninstantiated template may spell only the old name,
giving `verified_with_residue` forward and `verified` backward), so the
oracle accepts `verified` and `verified_with_residue` in either direction
while still rejecting any other state mismatch (`not_verified`, `refused`,
`incomplete`). When `name_taken` is not symmetric (`spec/edits.md` §9.5,
for example a derived class declaring the old name where the inverse
rename is refused `name_taken`), a test turns the oracle off with
`oracle: no-back <reason>` citing `spec/edits.md` §9.5.

**Clang.** The compiler is `$SLIP_CLANG` if set, else `clang++-19`, else
`clang++` on `PATH`, resolved to an absolute path. Every oracle process
(normal runs, `--clang-lint`, the canary below, and `ci` preflight's
oracle probes) is constructed only by `oracles::clang_command`, which
runs that absolute program path with a cleared environment holding
`TMPDIR` only, `--no-default-config` as its first argument, the command
arguments, `-fsyntax-only`, `-fno-crash-diagnostics`, and (on written
trees) `-MD -MF`. A compiler needing more environment, or older than
clang 16 (`--no-default-config`), is not supported as the oracle.
In the test crates the oracle is a value, `oracle::oracle()`: the first
executable `clang++-19` on `PATH` (the one the gate's `test` and `kiln`
steps identify, §2) and the directory of its real path. It has no public
path but `as_command_word`, the driver's path as a word of a compile command
a test writes. It makes four processes and no other: `compile` (absolute
program, an environment holding `TMPDIR` only, `--no-default-config` first,
then `-fno-crash-diagnostics`), `link` (`compile` and `-fuse-ld=lld`: the
linker is the installation's `ld.lld`, since there is no `PATH` to find
another), `tool` (an installation tool of the closed list `LlvmTool`, today
`llvm-nm`; `TMPDIR` only) and `user_config_premise` (`compile` without
`--no-default-config`, for the one premise "clang reads `<dir>/clang++.cfg`
under `--config-user-dir=<dir>`", §3.2). Every other process of a test crate
comes from `tests/common/proc.rs`: `program` and `tool` (the test's own
environment; they refuse, by value, the oracle's driver and any file of its
installation directory), `built` (a program the oracle linked: absolute
path, `TMPDIR` only), and `oracle::Subject` (another compiler a test
examines, found by name, never the oracle: `TMPDIR` only, not identified).
No script is run with the oracle (§3.2).

When a compiler is selected, `xtask transform` (normal runs and
`--clang-lint`) prints
`clang: <resolved-abs-path> (<--version>)`, the path resolved as on the
gate's `host:` line (§2). Before the first oracle compile it runs the
compiler, through `oracles::clang_command`, on three sources of its own:
`int slip_canary = 0;` must be accepted, and both
`int slip_canary = "not an int";` and
`template <class T> void slip_canary_tpl() { int slip_canary = "not an int"; }`
must be rejected (catching softeners such as `-fdelayed-template-parsing`).
If either ill-formed source is accepted the run fails with
`<step>: ERROR the clang oracle is not checking: <compiler> accepted an ill-formed …`;
if the first is rejected, with
`<step>: ERROR the clang oracle cannot run: <compiler> rejected …`;
no test is judged either way. In the gate, `SLIP_CLANG` is not part of
the gate environment and `xtask transform` is started directly (§2), so
the compiler is the `clang++-19` on `PATH`; `preflight` verifies that
every `PATH` entry is absolute, that Kiln selected LLVM 19 whose
`clang++` has the same real path as `clang++-19` on `PATH`, that for the
four probe commands both sides are quote-empty and have equal ordered
real-path search lists once each side's single non-empty contiguous
builtin run (told by `-nobuiltininc`) is replaced by a marker, and that
Kiln's libc++ and GCC installation agree with the host and oracle (§2),
and `ci` fails the `transform` and `clang-lint` steps unless each printed
exactly one `clang:` line whose path and version are the `host:` line's
`clang++-19.path` and `clang++-19`. If there is no compiler the oracle is skipped, the runner
counts it (`clang oracle skipped: <n>`), and `cargo xtask ci` fails
unless it was given `--no-clang`.

**Mutation.** The trusted base must reject what the untrusted parts get
wrong, so the harness gets it wrong on purpose. From the run's edit set
it makes, one at a time:

- the edit set without edit `i`, for every `i` if there are at most 8
  edits, else for `i = ⌊k·n/8⌋`, `k = 0..7` (with it go the instances at
  its range, which no other edit or site refusal has: an instance stands
  at one, `spec/edits.md` §6.1);
- the edit set with one more edit: the pieces of the first edit, at a
  `kept` range (the first 4 in order);
- the edit set with the `key` of one spelled piece replaced by its
  bitwise complement (the first 4 spelled pieces in order): the name is
  the same and the entity meant is not.

Each is published as a new `EDTS` (the harness links `slip_model`) and
given to `slip check` with the declared changes of the original. The
oracle runs only when the run's result is `verified` or
`verified_with_residue` (a result that did not verify has nothing for a
mutation to break, and one that is `incomplete` would fail every
mutation); otherwise it is a skip. The check's state is its result
record's, which must agree with the printed one. The outcome must be
`not_verified` (for a changed key: by a failed spelling obligation of the
changed key itself, an obligation of the check's overlay whose key is the
mutated piece's, `spec/verify.md` §10.3), or, for a dropped edit only,
`verified_with_residue` with a residue entry that is not a mention, in the
dropped edit's file, within the dropped range; a dropped edit that leaves
no edit makes a refused set, which must end `refused`, and only it.
`verified`
fails the test: an edit was lost or invented and nothing noticed. That is
a hole in the trusted base and blocks a release, like a `bad` tree that
verifies (`spec/pitfalls.md`). A dropped edit that provably changes
nothing observable is turned off per test with `oracle: no-mutation
<reason>`.

### 6.5 Transforms on a corpus

```
cargo xtask corpus rename <corpus> --from <name> --to <identifier> [--kind <k>]
        [--owned <path>]… [--readonly <path>]… [--rebuilt <path>]…
        [--dependent offer|refuse|leave] [--expect <state>] [--accept] [--build]
        [--test <binary>]… [--skip-census] [-j <n>] [--slip <path>]
```

runs `slip rename` over the corpus's database (§8) with a store under the
corpus's build directory, `--allow-unparsed`, `--allow-residue`, and
`--candidate-patch` (`spec/edits.md` §8.6: the patch whatever the state,
its first line saying whether the result is accepted; never `--write`:
the corpus's source tree is shared and stays as fetched). Ownership resolution is shared with `corpus migrate` (§6.6):
relative `--owned`, `--readonly` and `--rebuilt` paths resolve against the
corpus directory, `--owned` defaults to the corpus's source directory `src/`,
and `--rebuilt` defaults to the corpus's build tree `build/` when that
directory exists (so generated files in the build tree are marked rebuilt).
`--dependent` forwards to `slip rename` (whose default is `offer`). It then
checks, in order:

1. **coverage**: the plan matches the corpus's **expected excluded
   entries** (§8.1, empty for `llvm`) and may also exclude entries for
   `not_a_compile` (`spec/cdb.md` §5). Every plan observer has map outcome
   `ok`, except the corpus's **expected unparsed observers** (§8.1, §8.7),
   which must have their listed non-`ok` outcomes (read from the store's
   map phase run record and its shards).
2. **state**: the state is `--expect` (default `verified_with_residue` or
   `verified`);
3. **determinism**: `slip reduce` run again over the same shards gives the
   same edit set id;
4. with `--accept`: every command of the plan, run by clang with
   `-fsyntax-only` and a clang VFS overlay file that maps each overlay
   path to its blob, exits as it does on the pre-image — only status 0
   is acceptance and only status 1 (without clang's crash text on
   standard error) is a rejection; any other status, a signal, a
   timeout, or clang's crash text (`PLEASE submit a bug report`,
   `frontend command failed due to signal`) fails the check, naming the
   command, even when both images fail the same way (the two units
   clang rejects in `llvm`, §8.7, must be rejected with status 1 the
   same way). Before any of it, the drivers the plan's commands use (and
   only those) are resolved on `PATH` and identified as `corpus migrate`'s
   judge does (§6.6); each verdict run adds `-v` and counts only if that
   run reports the directory of `realpath(kiln.clangxx)` as
   `InstalledDir:` and reports no `Configuration file:` line (a file a
   unit's own flags name is read even under `--no-default-config`);
5. with `--build`: before anything is configured, both CMake drivers
   (`c_compiler` and `cxx_compiler`: the build compiles C files with the C
   driver whatever the plan judged) are resolved and identified as in check
   4, with or without `--accept`, and each is then run once in the build
   environment itself (`-v -fsyntax-only` on an empty file of its language)
   and must exit 0 and report the identified `InstalledDir:` with no
   `Configuration file:` line. The patch is applied to a copy of the
   source directory under the corpus's build directory. The copy is
   configured and generated as the corpus is (§8.3) and built with clang
   (`all`). `cmake`, every `make`, `patch` and `df` run in **the build
   environment**.

   The build environment starts empty and contains exactly `PATH`,
   `TMPDIR`, `PYTHONDONTWRITEBYTECODE=1`, `CLANG_NO_DEFAULT_CONFIG=1`
   and, if the caller names a jobserver make can use, the single
   `MAKEFLAGS=--jobserver-auth=fifo:<path>` word. `PATH` is the one used
   to find the tools. A non-absolute entry stops the command. `TMPDIR`
   is `rename/build-tmp`, removed afterwards. `CLANG_NO_DEFAULT_CONFIG=1`
   disables default configuration files for the build's compilers. The
   build inherits only the fifo word of the caller's `MAKEFLAGS`. All
   other caller variables (`GNUMAKEFLAGS`, `MAKEFILES`, `CC`, `CXXFLAGS`,
   `CPATH`, `CCC_*`, …) and make flags (`n`, `i`, `t`, `k`, `-- VAR=value`,
   …) are excluded. The path must be absolute. White space and the
   characters `$`, `\`, `'`, `"` and `#` are rejected because make
   interprets them. Such a path stops the command with exit 2. If the path
   names neither a fifo nor a character device, or the word has another form,
   a warning says so (`spec/exec.md` §3). Then, and with no such word,
   `MAKEFLAGS` is absent and `make` runs one job
   (`no jobserver fifo: make runs one job`). The build
   succeeds. §2 L10 describes the limits of this check.
6. with `--build`, **back**: the inverse rename over the copy's database,
   with `--write`, leaves every file of the copy byte-identical to the
   corpus's source.

The copy and its build tree are removed when the checks pass, and kept,
with their path printed, when one fails.

It prints the lines of `slip rename`, then one line per check, and writes
`bench/results/<corpus>.rename.<target>.json`: the counters of the edit
set (`spec/edits.md` §6.3), the tally, the residue counts, and from the
transform run record (`spec/edits.md` §10.6) and the two phase records it
names: wall time per step, the coordinator's peak resident size per step,
and the phases' `peak_rss_max` and `peak_rss_sum` (§7.1). Counters are
compared exactly with the file already there, if any; times and sizes
are reported and not gated ("Open questions").

What the command fixes beyond that (`xtask/src/corpus/rename.rs`):

- **Names.** `--from` is identifiers joined by `::` (a leading `::`
  allowed) and `--to` one identifier; anything else is a usage error
  (status 2). `<target>` is `--from` without a leading `::`, each `::`
  written `.`. `--expect` takes one of the five states of
  `spec/edits.md` §8.5. `--slip <path>` names the `slip` executable, as
  for §9 and §10; by default it is `target/release/slip`, never built by
  xtask.
- **Paths.** "The corpus's build directory" is the corpus directory
  `<root>/<name>/` (§8.2): the store is `slip-store/`, the patch
  `rename/<target>.patch`, the overlay file of check 4
  `rename/<target>.vfs.json` (both kept), the copy `rename-copy/` and its
  build tree `rename-build/` (with the inverse run's store,
  `rename-build/slip-store/`, and the logs `patch.log`, `configure.log`,
  `generate.log`, `build.log`). "The source directory" is the clone
  `src/`, not the cmake source directory: it is `--owned`'s default and
  `--relative-to`, so uses in projects the corpus does not configure are
  residue. A given `--owned` must be under `src/` (real paths), or the
  command stops before `slip` runs.
- **Before `slip` runs.** For every run (not only `--build`), and
  **before** the census pre-flight below or any `slip` invocation
  (`slip plan`, `slip parse`, or `slip rename`), the compilation database
  is read and every entry's `directory` must be a non-empty **absolute**
  path that exists and is a directory, and its `file` (non-empty; resolved
  against `directory` when relative) must exist as a regular file.
  Otherwise the command stops before any `slip` invocation and before
  writing any store (neither `stores/census` nor `slip-store`), with exit
  status 2, naming the count and the first 10 (`xtask corpus rename: <n>
  database entry|entries cannot run: <first>`, with entries 2 to 10 on
  indented lines). Each entry line has one of three forms: `entry <i>:
  <reason>` (non-object entry, missing `directory`, or empty `directory`),
  `<dir>: <reason>` (relative, missing, or non-directory `directory`, or
  missing/empty `file`), or `<file>: <reason>` (resolved `file` missing or
  not a regular file).
- **Census pre-flight.** After the compilation-database check above, every
  run whose expected state is `verified` or `verified_with_residue` —
  including runs with no `--expect` (whose check 2 (`state`) defaults to
  `verified` or `verified_with_residue`) — first runs the census (§9.5)
  into `<root>/<name>/stores/census` with the same `slip` and `-j`, prints
  the census's last line, and refuses to start (exit status 1, one line
  naming `cargo xtask census <corpus>`) if the census is not clean. Only
  runs whose `--expect` names a non-verified state (`refused`,
  `not_verified`, or `incomplete`) do not run the census — including when
  combined with `--accept` (for example, `--accept --expect not_verified`
  runs no census). A census error inside `corpus rename` (such as a failing
  `slip parse` or unreadable census store) stops before `slip rename` and
  exits **2** as a command error (`xtask corpus rename: census: …` on
  standard error, matching standalone `cargo xtask census`). Passing
  `--skip-census` bypasses the check, prints `census: skipped
  (--skip-census)` up front before running `slip rename`, records
  `options.skip_census: true` in the result file, and appends
  ` (census skipped)` to the final `corpus rename: ok` or
  `corpus rename: FAILED (…)` line. The census store holds transform-free
  round-0 map shards and is not reused as `slip-store/`, which holds
  round-1+ transform shards. Rebuilding `slip` invalidates the census store
  and incurs one full map parse on the next verified rename, which is
  intentional (§9.5: a census belongs to its `slip` binary).
- **The run.** `slip rename` is given `--kind` and `-j` when the command
  is; its lines are printed as they come. Status 2 or 3, or a run that
  prints no `result` line or a state other than its result's, is an
  error of the command; 0, 1 and 4 go on to the checks. The result, its
  edit set, the latest transform run record that names the result and
  the phase records it names (by content id) are read from the store.
- **Checks.** They run in order and the first failure stops them; each
  prints `check <name>: ok|FAIL|skipped|not run (<detail>)`, with
  `<name>` one of `coverage`, `state`, `determinism`, `accept`, `build`,
  `back`. Every
  step prints `step <step>: started (…)` and `step <step>: done in <s>`.
  A result with no overlay (`refused`) has no post-image: checks 4 to 6
  are `skipped` even when asked for.
- **1 (`coverage`).** Reads the map phase run record named by the
  transform run record (`perf::load`, failing if none is named), checks
  `plan.excluded` against the corpus's `expected_excluded` list (§8.1,
  paths relative to `src/`), and verifies each plan observer's map shard
  against the run record (`invariants::side`) and `expected_unparsed`
  (§8.1, paths relative to `src/`). Each listed path must be excluded for
  its exact reason. Additional exclusions are allowed only for the plan's
  `not_a_compile` reason. The check prints `excluded <path>: not_a_compile`
  for every such entry in plan order, including listed entries and repeated
  paths. This inventory does not use the failure limit. The check appends
  `, <n> not_a_compile` to its detail on success and failure, including
  zero, both on the check line and in the result file's `checks` array.
  With those exclusions accounted for, the check is `ok` when the non-`ok`
  plan observers match `expected_unparsed` with their exact outcomes
  (`<ok> of <total> observer|observers ok`, with `(<u> expected unparsed)`
  and/or `(<x> expected excluded)` when those lists are non-empty).
  `FAIL` otherwise, printing up to 10 failing entries (with a trailing
  `(+<n> more)` line when more than 10 fail) in precedence order:
  unexpected excluded entries (`excluded <path>: <reason>[: <detail>]`),
  mismatched or missing expected excluded entries
  (`excluded <path>: <actual> (expected <reason>)[: <detail>]`),
  unexpected non-`ok` observers (`<path>: <outcome>[: <first error>]`),
  and mismatched or absent expected unparsed observers
  (`<path>: <outcome> (expected <status>)[: <first error>]`). When more
  than one kind fails, the check `<detail>` follows the same precedence
  (first non-empty wins):
  1. `<k> database entry|entries excluded beyond the expected <e>`;
  2. `expected excluded entry <path> is <actual>` (suffixed `(+<m> more)`
     when more than one expected excluded entry mismatches or was not
     excluded);
  3. `<k> observer|observers not ok beyond the expected <e>`;
  4. `expected unparsed observer <path> is <outcome>` (suffixed
     `(+<m> more)` when more than one expected unparsed observer parsed,
     changed outcome, or is absent from the plan).
- **2 (`state`)** also fails an accepted run that wrote no patch (its
  `--candidate-patch` refused, `spec/edits.md` §7.2, §8.6).
- **3 (`determinism`).** `slip reduce --plan <plan> --round <round> --store <store>` (and
  `-j`); status 0 or 1 with the run's edit set id passes, its lines
  printed after `reduce| `.
- **4 (`accept`).** The commands are the plan's observers: the corpus's C compiler
  (§8.1 `c_compiler`) for C and Objective-C, its C++ compiler otherwise,
  found on `PATH`, with the observer's arguments after `argv[0]`,
  `-fsyntax-only`, its directory and environment; once as they are and
  once with `-ivfsoverlay <file>`. The overlay file maps every overlay
  file whose post-image differs from its pre-image to its blob in the
  store, `use-external-names` off. One jobserver token per command pair,
  at most `-j` pairs at once (the jobserver's count without `-j`); a
  pair that does not end within an hour fails the check. Only exit
  status 0 (accepted) and exit status 1 without clang crash text on
  standard error (rejected) may match across images; any other exit
  status, termination by signal, timeout, or crash text on standard
  error (`PLEASE submit a bug report`, `frontend command failed due to
  signal`) fails the check, naming the command. Source text containing
  a crash marker, when quoted in a compiler diagnostic, reads as a
  crash; that direction fails loudly. Up to 20 failing
  commands are printed with their exit description and first crash or
  error line.
- **5 (`build`).** It runs when no check before it failed but `state`
  (WP-288: the candidate is built whatever the state). Each `--test
  <binary>` (a `CMake` target of a gtest binary; `--test` needs
  `--build`) is then built in the copy (`make <binary>`), found in the
  copy's `CMake` file API codemodel, and run with a JSON report; it
  passes when it exits 0 within the test timeout and its report lists
  tests, none failed. The tests are not compared with a run before the
  rename: a test that fails on the corpus as fetched fails every
  candidate. The check fails when the build or a test fails. The build
  and the tests judge the candidate (`spec/edits.md` §8.6), each
  recorded as `passed`, `failed` or `not_run`, never left out:
  `candidate: <accepted|NOT accepted> (state <s>); build <b>, tests <t>:
  wrong <n>, false refusals <n>, accepted builds untested <n>, refused
  builds untested <n>`. `wrong` is 1 for an accepted result whose build
  or tests fail; a false refusal is counted only for a result not
  accepted whose tests ran and passed; a candidate that builds and ran
  no test (no `--test`) is counted apart, as `accepted builds untested`
  or `refused builds untested`, and is neither right nor a false
  refusal. The limit: without `--test` this check judges only a build.
  For the `llvm` corpus the test binary is `SupportTests` (the `support`
  target of §6.6.1). Before `slip`
  runs (in addition to the always-on
  database check above): the tools are found, the file system of the
  corpus directory must have at least twice the bytes of `src/`'s
  regular files free (`df -Pk`), and a `rename-copy/` or `rename-build/`
  left by an earlier run is removed. The copy is of `src/` without its
  top-level `.git`: every regular file written anew from its bytes
  (never a hard link, a reflink or an in-kernel copy), with its mode and
  modification time; links as links. The patch, when not empty, is
  applied with `patch -p0 --batch --forward --no-backup-if-mismatch`.
  cmake runs with §8.3's arguments over the copy, then `make` of the
  `generate` entries (§8.3, without its promised-file check) and
  `make all`, with no `-j` (the fifo word of the build environment bounds
  them).
- **6 (`back`).** Runs the same compilation-database pre-flight check as
  above on `rename-build/compile_commands.json` (failing `back` with
  `database: …` before `slip` runs if any entry cannot run), then runs
  the inverse of §6.4 (`--from <prefix>::<to> --to <last>`) over
  `rename-build/compile_commands.json`, `--owned` mapped into the copy,
  `--allow-unparsed --allow-residue --write`; status 0 or 1 goes on to
  the comparison. `back` does not run a separate `coverage` check on the
  inverse store: the inverse run is guarded by the byte-for-byte
  comparison of every entry of `src/` (without `.git`) and of the copy
  (presence, kind, a regular file's bytes, a link's target; modes and
  times are not).
- **Removal.** `rename-copy/` and `rename-build/` are removed only by
  their full paths and only when strictly under the corpus directory
  (§9.1's rule); `removed <path>` or `kept <path>` is printed for each.
- **The result file** holds `corpus`, `pin`, `from`, `to`, `kind`,
  `options` (`owned` relative to `src/`, `expect`, `accept`, `build`,
  `skip_census`, `jobs`), `tool_slip`, `tool_kiln`, the ids `plan`, `round`,
  `transform`, `edits`, `declared`, `overlay` and `result`, `checks`
  (`check`, `outcome`, `detail`, for all six checks in order: `coverage`,
  `state`, `determinism`, `accept`, `build`, `back`), then the exact
  members `state`,
  `counters` (the edit set's, by name), `tally`, `agreement` (`stale`,
  `unused_rules`), `spellings` (`obligations`, `passed`, `failed`) and
  `residue` (a count per category) and `not_plain_at_macro` (the edit
  set's refusals with reason `not_plain` that have a `macro`, i.e. the
  name was read from an expansion: a whole-invocation range, or a
  spelling that is not plain inside a macro argument), then
  `measured`: the transform run's
  `wall_ns`, per step `wall_ns`, `cpu_ns` and `peak_rss`, per phase
  record §7.1's measurements, and each of the six checks' `wall_ns`
  (`measured.checks`, in the same order), then `candidate` (WP-288:
  `accepted`; `build` and `tests`, each `passed`, `failed` or
  `not_run`; `judged` one of `right`, `wrong`, `accepted_builds_untested`,
  `false_refusal`, `refused_builds_untested`, `refused`, or null when the
  build did not run; and the counts `wrong`, `false_refusals`,
  `accepted_builds_untested` and `refused_builds_untested`, 0 or 1; not
  compared). No absolute
  path is in it. The ids are not compared: every `slip rename` takes the
  store's next round, and the round is in every id after the plan's.
  The exact members are compared with the file there;
  each difference is printed `  <member>[.<name>]: <old> -> <new>`. The
  file is written only when every check passed and nothing differs (or
  there was none); otherwise the run's file is `<file>.new` and the file
  stays. The last lines are `counters: …`, `result <file>` and
  `corpus rename: ok` or `corpus rename: FAILED (<checks>[, counters])`;
  the status is 0 when ok, 1 when a check fails, the census is not clean,
  or counters differ, 2 for a usage or command error.

### 6.6 End-to-end migration on a corpus

```
cargo xtask corpus migrate <corpus> --from <ns> --to <ns>
        [--owned <path>]… [--readonly <path>]… [--rebuilt <path>]…
        [--only <substring>]… [--max-rounds <n>] [--residue-budget <n>] [-j <n>]
        [--slip <path>] [--verify-timeout <seconds>] [--iteration]
        [--reuse-store <dir>] [--keep]
cargo xtask corpus migrate-plot <corpus>
```

Runs Slip's own namespace migration planning path end-to-end on a configured
corpus without editing the corpus source tree, judges every selected
translation unit on the final image by both `clang` and `slip verify`, records
the run, and appends a convergence point to an append-only history (`WP-272`).

- **Hidden harness command (`spec/migrate.md` §9 N-D2).** `corpus migrate`
  invokes `slip migrate run` with `SLIP_HARNESS=1`. `slip migrate run` is
  absent from `--help`, rejects `--write`, and refuses to run without
  `SLIP_HARNESS=1` with an error naming N-D2. It runs round 0 survey and then
  rounds `1..=--max-rounds` (default `4`; the harness passes its own
  `--max-rounds`, default `8`, so that a run reaches its fixed point): fold, the product `plan_unit` claim builder with
  `requalify::survey` attached, `verify_basis`, `reduce`, refusal-pin collection, and
  the next round (R-loop, WP-295; design 09 §11.3):
  - a round with new pins or newly failed maps joins both sets and runs again
    within the round and pin limits;
  - at a fixed point the run tries the named subject and then the
    reporting readers under `migrate.md` §8.3 (WP-474). An explicit residue
    budget retains the stop unless it admits every remaining site, in
    which case the stop is `residue`. A global refusal with no narrower
    reader bound covers the selection. Explicit limits still apply.
    A repaired run with no surviving write can verify its unchanged image
    and stop with `base_verified`;
  - it stops with `max_pins` when `--max-pins <n>` is given and the new pins
    would take the pins in force past `n`, and with `max_rounds` in round
    `--max-rounds`;
  - the last round with a newly failed map stops `map_incomplete`;
  - a set with a blocking refusal is never applied.

  The target registry can supply an inherited integer `residue_budget`,
  including explicit zero. An absent budget leaves the flag omitted and
  allows bounded rollback. Explicit zero preserves strict refusal.
  With admitted residue, verify considers every
  selected observer, including those whose main file was not edited.
  The result reports the site list and its count beside moved percentages
  and judge counts. Observers that see residue have outcome
  `unverified` and cause `residue`. They are outside both verified tiers
  and the judged denominators. Clang diagnostics and independent verify
  evidence remain available.

  It writes each round's JSON record plus the final round's unified patch,
  clang VFS overlay JSON (in §6.5's shape), `DECL` container, and summary
  JSON. Each round records `pins_added`, `pins_total` (the pins in force),
  `frozen_added` and `frozen_total` (after joining any new failures),
  `s8_units` (S8-only stayers in the round's basis),
  `movers` and `stayers` (the owned units under `--from` its basis moves and
  keeps, with the final-round publication rule below) and
  `stay_seeds_by_rule` (the stay set's entries, each counted once under its
  lowest rule: `S1` … `S7`, `S1g`). The summary records `pins_added` over
  every round, `pin_budget` (design 09 §11.3's default `--max-pins`: 2% of
  round 1's attempted movers, rounded up) and `pins_over_budget` (`pins_added` above
  it). The harness passes no `--max-pins`: the budget is recorded and the
  run keeps measuring past it (WP-295, D-C). The summary also records the
  last round's `policy` report and `sides` (§6.6.2, WP-397). Each round also records
  (WP-295, conv-plan-2 §2) `sites_by_reason`, its blocking refused sites by
  class (a site refusal's reason, any other refusal's cause), `pin_none_by_reason`,
  those of them with `pin none`, `pin_none_files`, the number of files they are
  in, and the pin split of the round's new pins (those not already in force):
  `pins_per_use`, the keys some class other than rule H-F's
  (`stay_not_honoured`) pins, `pins_hf_only`, the keys only H-F pins, and
  `hf_roots`, H-F's refused sites. A round that joins its pins adds
  `pins_per_use + pins_hf_only` of them. From WP-300 each round also records
  `wraps`, the wrap halves its edit set accepts, and `wrap_causes`, its wrap
  refusals by cause note (`spec/migrate.md` §9.2: each `note` report whose
  message starts `stay_not_honoured: `, counted under the rest of the
  message, an object from note to count).
  **Published counts (WP-496).** Earlier rounds describe the fold at that
  round. The final round and the summary describe the published image.
  Before writing a changed image, check every mover key
  against the union of the final edit set's replacement and insertion
  subjects. Missing coverage is an internal error reporting the number of
  movers and the number covered. Other subjects can have writes too.

  With site ladders, read the winning selection independently of that
  check. A planned mover observed only at base rungs stays. When a pin
  restored a shared write, the final stay explanation records
  `shared_write`, the site and the responsible pin. A later selection of
  a write for that subject supersedes that explanation. A selected mover
  missing from the final writes still fails the check.

  With no changed file, the final round has zero movers. Its stayers are
  all owned units under `--from`. The same counts appear in the summary's
  `stayer_census`, with `by_rule` attributing all of them to
  `stop:<stop_reason>`, an empty `pinned_by_class` and `moved_pct` zero
  (null for an empty population). The run prints `moved 0/<owned> (<stop_reason>)`.
  Only the final round's optional `attempted` object preserves the
  unpublished fold's census, including its pin causes. If the fold failed
  there is no attempted census. Count the owned units evidenced by valid
  survey ownership rows, with the same file-scoped keys for local entities
  as in the fold. Readers without facts provide no evidence of further units.
  Failures that return before a summary, including invalid arguments or an
  interruption, do not produce a movement result. Save the attempted
  round before publication so a failed publication retains its diagnostic
  record. On a completed run without changes, replace the final record
  with the published counts.

  **Old spellings ([WP-511](landed/migrate/WP-511.md)).** With site
  ladders, the summary and harness line include `old_spelling_aliases`
  (enabled by default) and `alias_count` (distinct published named imports
  for old spellings). Pass `--no-old-spelling-aliases` with
  `--site-ladders` to disable that repair. The per-round
  `site_ladders.aliases` lists its insertions and their requesting sites.

  **Stays after a rejection ([WP-636](landed/migrate/WP-636.md)).** With
  `--judged-control` the harness line has `stay_after_reject=<units>/<readers>`:
  the units that stay because a judgment rejected an image, and the readers
  that rejected it. Each counts once in a run. It is `0/0` if nothing was
  rejected, or if nothing stays for it. `movers` does not show the difference,
  so a high moved share is read together with it. The counts come from the
  `judged_control` field of the history point; the line of a point without
  that field has no `stay_after_reject`.

  **Ladder counts (WP-495, WP-501).** For each owned unit in a published
  image, use the declarations in the final post-image judgment. The unit
  moved if the judgment saw it in the destination namespace and every
  observation of the unit agrees. Its namespace is the semantic namespace
  of its declaration, using the judge's namespace identities under the
  migration rule. If the first declaration is a block-scope function or
  an `extern` variable at block scope, Kiln records the enclosing function
  as its immediate parent. Use the innermost semantic namespace that
  Kiln reports as the target of that declaration.
  Its key is the judge's corresponding unit key, scoped
  by file for local entities. This includes instantiated friends. Part
  records are not declarations. Repeated sightings in one or more
  commands contribute one unit. The final comparison of a composed or
  replayed image takes precedence over the intermediate counts. Its
  placement evidence also determines the last round's `placement_missing`
  flag. A verified identity and an abandoned pass count no movers.

  Each ladder comparison takes these observations from the existing
  digest walk. A temporary, uncapped table per observer stores the plan
  and exact verify shard ids, a row count and one sorted key and side
  per unit in either namespace (33 bytes per row). The coordinator
  combines sides by conjunction. The table has the same lifetime and
  attempt, observer, round and image checks as the diagnostic files.
  An absent, stale or incomplete table gives no positive evidence of
  movement. The round reports `placement_missing` and unexplained stays
  remain visible. This evidence cannot change selection, verification
  or publication. Ordinary runs do not collect or emit it.

  Separately, audit the applied spans against each opening or leading
  cut and each qualified declarator outside the openings. A kept
  declarator can follow its moved binding. A binding through a
  using-declaration counts as the entity it introduces, which a kept
  name follows (RQ-24). A class opening writes the
  friends declared in its text, including those defined later at
  namespace scope. The ladder's written declaration data records these
  friend and class keys separately from the physical definition links.
  A qualified member definition can propagate the class's outside status
  to a friend without declaring it again. Credit the opening only if the
  friend and class share that opening and the class is outside in the
  same file. A block-scope declaration ties its entity to the writer of
  the enclosing function but grants no such exemption. Require a separate
  write for each actual qualified declarator.
  For a macro opening join the invocation file, offset and delivered
  unit key to the token in the replacement list, even if the definition
  is in a different file.
  The round's `site_ladders.moved_without_span` lists moved keys for
  which this audit finds incomplete coverage. A missing span neither
  proves a stay nor identifies a refutation. The checked plan retains
  its own `plan_movers` and `plan_stayers` counts in the ladder report.

  `stayer_census.rows` lists every stayer in key order with its name,
  key and rule. The histogram `by_rule` counts these labels. A pin has
  its recorded evidence under its key, and a rejected reader has its
  withdrawal record. A `-:rung_zero` row has a `finding_id` naming the
  map round and the zero-based indices of the site and refutation in
  that round's `site_ladders.sites[site].refutations[refutation]`.
  Only a recorded refutation of a nonzero choice can supply this reason.
  In the report it takes precedence over a generic unpinned base hold.
  Specific and shared holds keep their reasons. This does not change
  the hold, its source location, the published image or the partition.
  A stayer without a recorded cause is `-:unexplained`. Its count
  appears in `stayer_census.unexplained` and a nonzero count prints a
  census defect line. The summary, round and printed percentage all
  describe the same partition. A verified identity and an abandoned
  pass have no movers and retain their ladder causes.

  For a published nonidentity image, the reported movers are the
  owned units outside the reconciled holds. Compare them with the
  applied set after reconciliation against the final placement
  observations. A missing span is audited separately as above.
  Check that movers and stayers partition the owned units. On disagreement
  the run prints counts and differing keys and exits with status 70
  before writing the round record, summary or final patch.

  Both corpus commands require an overlay, changed files and a nonempty
  final patch to credit moves, including when reading older summaries.
  The outcome line, the target's `moved_owned`, the result and the history
  point use these published counts. Moved and stayed witnesses use the
  same projection, including for legacy summaries. Written declarations
  retain their own denominator with zero movers on an unpublished run.
  Earlier history lines remain as recorded.

  Each round also writes the stay explanation `stay-explain.<round>` into
  its store (kept with `--keep`; diagnostic, read by nothing): a line
  `incomplete_use TAB <file>` per file whose use record is incomplete, then
  a line per stay-set entry, sorted by rule, arm, name and key, giving its
  lowest rule, the arm of that rule that put it there (`declared_only`;
  `member[virtual=…,used=…,incomplete=…]`, its declared-only members counted
  by the first arm that holds each; `policy`; `pin`; `primary_to_dependent`,
  `dependent_to_primary`, `unit_text` or `unnamed_positional`; `adl:<hold
  class>`; `dependency`; `rebuilt_opening`), its name and key, what it came
  through (`via=<count>:` and at most three `<name>=<key>`: the holding
  members, the S7 neighbour, the S4 row's staying units) and where it was
  recorded (`decl=<file>` with no offset for S2 rows, naming the declaring
  file; `at=<file>@<offset>` for other rules). Beside it, the pin explanation
  `pins-explain.<round>`: a line `class TAB <class> TAB sites=… TAB
  pin_none=… TAB pins=… TAB only=…` per class of blocking refusal (a site
  refusal's reason, any other refusal's cause; `only` counts the keys no
  other class pins), then a line `site TAB <cause> TAB <reason> TAB <file>
  TAB <lo> TAB <hi> TAB <name> TAB pins=<n> TAB obs=<n> TAB
  macro=true|false TAB none=<causes>` per blocking refused site, in the edit
  set's order (an insertion site's `lo` and `hi` both its offset; `name` the
  subject's display name or empty; `none` empty unless `pins=0`, then the
  causes the site's `pin none` was noted with, comma-separated:
  `no_unit_holder` or `units_stay`, WP-378), then a line `pin TAB <key> TAB
  sites=… TAB classes=<a>,<b>` per pinned key, by key (WP-295), then a line
  `macro TAB <name> TAB sites=<n> TAB pin_none=<n> TAB reasons=<a>,<b>` per
  macro whose name a refused site's `macro` carries, by name: one line for a
  macro's many sites (WP-373). Last, a line `adopted TAB <key> TAB <class> TAB
  source=<source> TAB subject=<key> TAB name=<name> TAB at=<file>@<lo>-<hi>
  TAB sites=<n>` per pin the round adopts, by key, so every pin in force
  names where it came from by key, not by display name. A pin of refused
  sites (`source=site`) has a line per class of those sites (a
  `spell_rejected` site's class naming its codes, `spell_rejected:<codes>`,
  and a `directive_visibility_unknown` site's the rules that refused it, from
  the note it carries, `directive_visibility_unknown:<arms>`: `u1_basis` the
  fold's U1 `refuse_visibility`, `old_leg_unproved` a pair whose old leg
  Kiln's projected lookup does not answer, `old_leg_unrenamed` one whose old
  leg is absent at the directive with no whole rename of its nominee that
  Kiln certifies, `old_leg_absent` one whose old leg is absent under a whole rename
  with no certified new-only nomination, `fallback_unseen` a
  pair withheld for the fallback set whose nominee has no stayers' opening in
  the unit's image, `moved_target` a directive carried into the new root
  whose target neither the plan writes nor Kiln proves; `unnoted` without a
  note),
  naming the first such site in the edit set's order (its subject's key and
  display name, which need not be the pinned key: a site pins the units the
  refusal needs held) and counting the class's sites that pin the key. A pin
  of any other source is its own subject, with `name`, `at` empty and
  `sites=0`: `source=stringized` (class `stringized_argument_mismatch`, the
  judge's stringized split), `source=judge_pair` (class
  `directive_visibility_unknown`, a judge directive pair) and
  `source=verify_gate` (class `verify_rejected`, an edit under a reader the
  publication gate rejected, or a unit refuted by the ownership fold or a
  spelling obligation). For these unit pins the run's `refutations` list
  records the specific cause, evidence and adopted key
  ([WP-477](landed/migrate/WP-477.md)). A pin recovered from a refusal's subject
  or a write shared with a held reader uses `source=rollback` with that
  refusal's class or `shared_with_held_reader`. A pin none of these names is `unattributed`
  with `source=none`. The lines are diagnostic and change no decision.
  With `SLIP_REQUAL_CENSUS=1` (set by `cargo xtask corpus migrate` unless the
  caller set it) each round also writes the refusal-chain census
  `requal-chains.<round>`: the requalification steps stop at a site's first
  refusal, and in the census a refused site keeps evaluating each later step
  as if the earlier refusal had admitted. Each step answers from Kiln's records
  (or the basis's) only, and a step that needs the output of an earlier step
  that refused records `blocked_by:<step>` instead of an answer. A line `chain
  TAB <file> TAB <lo> TAB <hi> TAB <name> TAB obs=<n> TAB pins=<keys> TAB
  blocking=true|false TAB signature=<signature>` per distinct chain, by site
  then links, then a column `step=<step>;outcome=<outcome>;record=<record>;
  subject=<name>` per link in the order the planner takes the steps. `obs`
  counts the observers that recorded the chain; `pins` are the keys the round's
  edit set pins at the site, comma-separated (the keys of `adopted` and
  `stay-explain.<round>`'s S6 `pin` entries); `blocking` says whether the edit
  set holds a blocking refusal there. A step is one of `block` (the basis's
  block-level refusal of a root opening), `wrap` (its wrap plan), `root_cut`
  (the retained proof of a wrapped root's first cut), `located` (where the
  name's bytes are), `landing` (a written name's tier-1 or tier-2 landing),
  `p0` (P0's proposal), `split_session` (the split session a spelling asks
  for), `spell` (the spelling ladder), `declarator` and `certificate` (a
  declarator's placement proof, a using-declarator's or macro-split
  reference's certificate), `linkage` (the S2 linkage-identity guard) and
  `dvu` (a using-directive's U1 rules); `record` names what the step read.
  An outcome is `admitted`, `refused:<reason>` (the claim reason's name, with
  the cause or Kiln's refusal after `:`, unit ids left out) or
  `blocked_by:<step>`; the signature is the links that did not admit, `
  > `-joined. The census only observes: the round's claims, pins, notes,
  counters and consulted basis reads are the same with it on or off.
  `scripts/requal_chains.py` summarizes a store's chains by signature,
  weighted by the stayers each pin roots (`scripts/pin_attribution.py`).
- **Defaults and read-only corpus trees.** Relative paths given to `--owned`,
  `--readonly`, `--rebuilt`, and `--unobserved` resolve under `<corpus>`
  (`$SLIP_CORPUS_DIR` or `.corpus/<corpus>/`). For `llvm`, defaults match
  `[lib-support-slice]` so the run satisfies the run-level closure check
  (`spec/migrate.md` §9): `--only llvm/lib/Support/ --only llvm/lib/Demangle/`,
  `--owned src/llvm/include/llvm/{ADT,Config,Demangle,Support}` and
  `src/llvm/lib/{Demangle,Support}`,
  `--readonly src/llvm/lib/Support/{BLAKE3,rpmalloc}`,
  `--unobserved src/llvm/lib/Support/{Windows,BLAKE3,rpmalloc}` (when `--owned`
  is also defaulted), and `--rebuilt build` when `<corpus>/build` exists. `src/` is strictly read-only; if `<corpus>` itself
  is read-only, scratch stores and intermediate files are written under
  `$CARGO_TARGET_DIR/tmp/corpus-migrate/<corpus>/` (or
  `target/tmp/corpus-migrate/<corpus>/`) and removed on completion unless
  `--keep` is passed. Each invocation creates a fresh scratch directory,
  including when an earlier run's directory was kept.
- **Judges on the final image.** The judges cover every selected TU whose
  inputs include a changed file, including a TU whose main file was unedited.
  If the round-0 parse failed, the harness treats the inputs as unknown and
  runs the judges even without a known changed input. Clang also runs for
  such an observer if planning emitted no overlay.
  - **(a) `clang`:** resolves the drivers those TUs use (the corpus's
    `c_compiler` for C, `cxx_compiler` otherwise) to absolute paths (`resolve_clang_path`), asks
    Kiln once (`slip toolchain --json` with `PATH` set to the one the
    drivers were found in), verifies every distinct judge compiler's
    canonical path equals Kiln's selected `clang++`
    (`realpath(judge) == realpath(kiln.clangxx)`, Design 257r §2 D3 —
    refusing wrappers, copies, and other drivers before spawning; a failed
    or malformed query, or no `clangxx`, refuses too), then probes each
    as the gate probes `clang++-19` (the four `-v` probe commands of
    Design 257r D4, through the same constructor) and requires the
    gate's own oracle checks (`ci::oracle_identity_failures`, the check
    every gate step runs, §2: the oracle's LLVM major is 19 and Kiln's
    `llvm_major` equals it, `InstalledDir:` of every probe is the
    directory of `realpath(kiln.clangxx)`, and the search lists match
    Kiln's), adds `-v` to each TU's verdict run and counts its verdict
    only when that same run reports that `InstalledDir:` (whatever its
    exit status; WP-283: `-no-canonical-prefixes` with a link elsewhere
    would read another installation), and spawns each TU's compile command strictly through
    `oracles::clang_command` (Design 257r §2 D1: `env_clear()`, `TMPDIR` only,
    `--no-default-config` first, `-fsyntax-only`, `-fno-crash-diagnostics`,
    plus `-ivfsoverlay <vfs>`), bounded by the jobserver and `-j`, matching
    §6.5 check 4: status `0` accepts, status `1` without crash text rejects,
    and any other exit status, crash text, signal, or timeout fails the
    command.
  - **(b) `verify`:** parses pre-image round 0 into a separate verify store,
    copies the final `OVLY` and its changed blobs into that store, and runs
    `slip verify --declared <decl> --overlay <id> --report <file>`. It
    passes the exact observer IDs being judged via the harness-only
    `--harness-selection <file>` (one hex ID per line). A parsed report must
    be an object with tag `slip.verify.v1`. Its plan, round, overlay and
    declared container id must match the judge invocation, its
    `observers.plan` must equal the stored plan's observer count, and its
    `run` path bytes must match the path decoded from the child's run line.
    A non-object or a missing or mismatched identity field fails the run.
    Acceptance requires the matching report selection and count. Reports
    with D-1 `migration_verdicts` use the explicit grade for each selected
    observer (`spec/verify.md` §10.5). A missing, duplicate or unknown
    observer in that section invalidates the grades. A scoped grade still
    requires the external Clang verdict. The whole-run verify verdict
    must agree with the verify exit status in both report forms.
    Without `migration_verdicts`, acceptance requires a positive state
    and no applicable per-observer or run-wide failure.
    `--verify-timeout <seconds>`
    sets the deadline for each of `slip parse` and `slip verify`, with a
    default of 900 seconds (15 minutes). Parse finishes at status 0 or 1
    (`spec/exec.md` §8.5). Status 1 completes the parse with an exclusion
    or a shard failure. These remain part of the plan and map evidence.
    Verify finishes at status 0, 1 or 4. Other statuses, signals,
    timeouts and failure to read the verify report fail the run.
    Each judged child must print exactly one `run <path>` line identifying
    a readable, valid worker run record. The path uses the line escaping
    rule of `spec/verify.md` §7.1. The map record must name the plan from
    parse's single `plan <id>` line and round 0. Its jobs must cover
    exactly the observers selected from that plan by the parse invocation
    (respecting `--only`), including unsuccessful attempts and allowing
    retries. The verify record must name the plan and round
    passed to verify (round 1). Its jobs must cover exactly the observers
    sent to that invocation, under the same attempt rules.
    Each path must resolve beneath
    `<verify-store>/runs/<plan>/`, and the record's start time must be at
    least the wall-clock sample taken immediately before the child was
    spawned. A missing or repeated line, an unreadable or invalid record,
    or a mismatch in provenance, plan, round, phase or job coverage fails
    the run before counting the record's RSS. Malformed report JSON, a
    disagreement with the verify process status or an identity-matched
    report with inconsistent observer outcomes also fails the run. The
    harness must not drop the report and count zero disagreements.
    A report with status 4 supplies acceptance only if it has at least
    one non-accepting observer and each such observer has residue with an
    underlying `verified` or `unchanged` grade. An independent failure
    anywhere in the report withholds its positive grades.
  - **Limit `verify-report-detail`.** The harness checks report identity
    and the consistency of the report's own verdict evidence. It trusts
    `slip verify` to report each observer's acceptance accurately. The
    harness does not cross-check acceptance against the run record's job
    ends. A `Crashed` attempt with no shard and an accepting report still
    counts as verified if the other checks pass. The derived rules id, image
    mappings, presentation limits, finding details and unused diagnostic
    counters also remain the producer's responsibility.
- **Mutually exclusive outcomes.** Every selected TU receives exactly one
  outcome, and the outcome counts sum to the selected TU count. An unmapped
  TU has a failed or missing final map, a failed round-0 parse, or belongs
  to the final frozen set. The map state never exempts a TU from a judge.
  - `wrong`: `verify` accepts and `clang` rejects. Printed first. Any
    nonzero count fails the command with exit 1. Counted over both of
    verify's tiers (WP-342): an observer the report lists as
    `verified_by_outcome` that `clang` rejects is `wrong` too, its cause
    prefixed `verified_by_outcome:` and its line printed
    `WRONG (verified-by-outcome) <main>: …`; the result and the history
    point carry `wrong_by_outcome`, the part of `wrong` in the tier.
  - `broken`: an unmapped TU has an image that `clang` rejects (cause
    `clang:<detail>`) or that `verify` rejects (cause `verify:<cause>`).
    Printed second on every run. A nonzero count fails the command with
    exit 1 when `plan_state` is `complete`, `partial` or `residue`.
  - `frozen`: a TU in the final frozen set reads no changed file and
    needs no judges, or both judges accept. Its cause is its map failure.
  - `verified`: both judges accept and the final map completed without
    freezing the observer.
  - `verified_by_outcome` (WP-342; `verify.md` §4 step 5): `clang` accepts
    and the verify report lists the observer in `verified_by_outcome`
    (as many distinct observers as `observers.verified_by_outcome`, each
    once, subject to the agreement and migration verdicts), and the final
    map completed without freezing the observer. A mismatch may include
    indeterminate findings and the exact removed and added findings of
    cleared directive pairs (WP-492). Count a repeated pair once across
    its written sites. Each site must have zero witnesses, each key must
    belong to one pair and the number of keys must equal `nominations`,
    `nominations_clear` and `findings - indeterminate` in `not_verified`.
    For every waived mismatch, `keys` must equal `findings`. A count
    alone supplies no waiver. The separate pattern-only waiver still
    needs the matching residue and effective closed-world premise. Counted
    apart from `verified` in the transcript, the result's `totals` and
    the history point, never summed with it.
    Where the tier cannot apply (a frozen or unparsed unit) the unit is
    `indeterminate` with verify's cause, as before the tier.
  - `refused`: planning refused or withheld edits, a judge rejected a
    mapped TU's image with a known planning gap, or the TU has an unfrozen
    failed final map (`map_incomplete`) and either both judges accept or
    neither was due to run. A unit held unedited by a pin that resolved a
    prior refusal reports that refusal.
  - `verify_rejected`: `clang` accepts and `verify` rejects (with verify's
    cause).
  - `clang_rejected`: `verify` did not accept and `clang` rejects an image
    whose plan claimed completeness.
  - `unchanged`: unedited with no refusal and clean round-0 parse.
  - `unverified`: an observer of an admitted residue site. Its cause is
    `residue`. Clang and verify can report independent evidence for it.
  - `indeterminate`: an unmapped TU needed judging and a verdict is missing
    or indeterminate, or a mapped TU has an indeterminate verdict. Causes
    include `clang_report`, `verify_report` and verify's own indeterminate
    cause. Digest `unaccounted` and `unsupported` stay as diagnostic counts.

  `clang_failed` counts every TU `clang` rejected, across all outcomes. A
  `complete`, `partial` or `residue` plan must never classify a clang
  rejection as `refused`. A Clang rejection of a residue observer remains
  visible as independent evidence on its `unverified: residue` outcome.

- **Failed planning.** A missing or failed map freezes its observer from the
  next fold (S8). Each following round maps the frozen observer again and
  retains its S8 constraints. A `refusal_free` stop with failed maps requires
  every failed observer to have been frozen in that round's basis.
  Per-round `edit_set_state` reports reduce's verdict about the edit set.
  The summary's `plan_state` is `refused` if reduce refused the final set or
  the fold failed. A `refusal_free` run with frozen observers and only the
  reducer's `no_edit` sentinel still reports `partial`. The raw
  `edit_set_state` preserves the reducer's verdict for that empty set.
  A `base_verified` stop also preserves the raw reduction verdict. The
  ordinary rollback reports `partial` with frozen readers or `complete`
  with none. The ladder sweep reports its checked base as `complete`.
  The plan is `incomplete` for a stop other than `refusal_free`,
  `base_verified` or `residue`, a failed round-zero survey, or a failed final map of an
  unfrozen observer. An incomplete plan's overlay and patch are diagnostic.
  A `refusal_free` run without those failures is `partial` with frozen
  observers and `complete` with an empty frozen set. A `residue` stop
  without those failures has `plan_state: residue` and lists its admitted
  sites. The corpus harness checks the other observers as in a complete
  or partial plan. An observer's `frozen_round` gives
  the first fold affected by its failure, or null. The `frozen_observers`
  report records the first failed round and cause, the unvouched files and
  incomplete blobs, and the units each observer pins. Only `complete` and
  `partial` claim that no selected
  observer is broken.
  The per-unit `map_incomplete` cause identifies an observer whose map
  failed or was missing in its last planning round. This
  applies to unedited units as well. `basis_verified` records whether the
  successful maps and failed observers' round-zero survey facts reproduced
  the basis. `rq_unemitted` identifies
  a requalification proposal with no claim writer output. `final_map_failed`
  and `final_refusal_reasons` describe the last planning round for an
  observer. The final reasons must appear in the cumulative `refusal_reasons`,
  with at least one final reason when `final_map_failed` is true. For edited
  units, refusal attribution uses the last round's reasons;
  earlier reasons remain available in the per-round evidence. The summary
  must include and type every required field, with each selected observer
  appearing exactly once. An OWN-G2 `unlisted_declaring_file` error exits 2
  without appending a point. Other fold failures stop with `fold_error`,
  count the blocked observers in `blocked_by_fold`, and use the path-free
  fold kind as their refusal cause.
- **Outputs and plotting.**
  - `bench/results/<corpus>.migrate.<from>-<to>.json`: last run (Slip commit,
    Kiln pin, `slip` digest, relative selection, rounds with per-round counts,
    per-outcome totals, per-cause counts, wall time and peak RSS per phase, and
    per-TU outcomes and per-round refusal reasons, emitted and dropped
    requalification proposals, digest indeterminate counts, map errors, and
    `h_violation`; corpus paths are relative). `excluded_entries` counts
    database exclusions by cause from the verify-basis parse plan, or from
    the migration plan when there is no judge parse. These counts stay outside
    the selected observer denominator and the history line. Each phase records
    `peak_rss_max`, the largest measured resident size of an individual
    process, and `peak_rss_sum`, the largest sampled sum of concurrent
    worker resident sizes. Both are bytes. The sum is at least the largest
    single observation, including when a worker reports a high-water mark
    between samples. The migration summary must report a sum at least as
    large as its maximum in every phase. Survey and plan use their worker
    run records. Clang
    samples its running judges together. Verify uses the worker run records
    and direct subprocess peaks from parse and verify. Their phases run
    sequentially, so their peaks combine by maximum. Overlay application
    has no workers. The migration subprocess's lifetime high-water mark
    is reported under `coordinator`.
  - `bench/history/<corpus>.migrate.history.jsonl`: tracked with
    `merge=union`. Each run appends one locked write containing a compact JSON
    line and its newline. Every point carries UTC date, commit, Kiln pin,
    Slip digest, `from`/`to`, selection, rounds, stop reason, status, totals,
    top causes, wall time, and both RSS peaks over the phases; from WP-295 a
    completed run's point also carries `movers`, `stayers` and
    `stay_seeds_by_rule` of the last round and the summary's `pins_added`,
    `pin_budget` and `pins_over_budget`, and a summary missing any of them is
    a failed run. From WP-295 (conv-plan-2 §2) a completed point also carries
    `judged` (the units whose final image both judges decided: clang
    returned a verdict and verify accepted or rejected it; a unit verify
    leaves indeterminate is not judged. A report says "wrong 0 of `judged`
    judged"), and from WP-342 `judged_by_outcome` (the units clang judged
    and verify accepted by outcome, counted apart from `judged`) and
    `wrong_by_outcome`,
    `movers_round1`, `movers_final` (the last round's `movers`) and `loss`
    (their difference), `stay_seeds_round1` and `sites_round1` (round 1's
    `stay_seeds_by_rule` and `sites_by_reason`), the floor: `floor`,
    `floor_sites` and `floor_files` (the last round's `pin_none_by_reason`, its
    sum and `pin_none_files`), and `pins_per_use`, `pins_hf_only` and
    `hf_roots`, each an array with one count per round; a round missing any of
    its fields is a failed run. A run that stops with `max_rounds` did not
    reach its fixed point: its point records `status: "unfinished"` (a
    measurement, not a result) and the command does not fail on it. `peak_rss`
    retains the individual process maximum for existing plots. Failed runs
    record `status: "error"` and exit nonzero. History also records
    `plan_state`, `clang_failed`, and `s8_units` from the final fold. The plot
    validates the sum of all ten totals. Older entries have zero `broken`,
    `frozen`, `clang_failed` and `s8_units` with no `plan_state`, and zero
    `verified_by_outcome` before WP-342. Its table prints `vbo%` beside
    `ver%`. It omits
    failed runs with no observer denominator, and `unfinished` runs (not a
    result: their totals are wherever the cap cut the loop).
  - `cargo xtask corpus migrate-plot <corpus>` reads the history JSONL, writes
    a hand-written self-contained SVG (no third-party plotting crates, §3.1) to
    `bench/results/<corpus>.migrate.history.svg` showing `% verified`,
    `% broken`, `% frozen`, `% refused`, `% verify_rejected`,
    `% clang_rejected`, `wrong` count, wall
    time, and peak RSS over time, and prints a plain-text table on stdout.

### 6.6.1 The breadth target registry

```
cargo xtask corpus target list
cargo xtask corpus target run <target> [--plan-only] [--no-tests] [--iteration]
        [--reuse-store <dir>] [--keep] [-j <n>] [--slip <path>]
        [--verify-timeout <seconds>] [--history-dir <dir>]
        [--test-timeout <seconds>] [--fresh-baseline] [--assert-flatten-i4]
cargo xtask corpus target sweep --tier <tier> [the options of run but --plan-only,
        --no-tests, --iteration, --reuse-store, --keep and --fresh-baseline]
cargo xtask corpus target plot [--history-dir <dir>]
```

The optional `--assert-flatten-i4` checks the migration's flattened
image against sequential application and the published overlay bytes
(`edits.md` §8.7.2). The flag leaves the candidate and score unchanged.

`bench/targets.toml` names the migrations the harness measures, one table
per target (WP-392). The code is `xtask/src/corpus/targets.rs`.

A whole LLVM target slice declares the closed-world premise on a plan
over its slice's database. Path targets filter by the observers' real
main-file paths. Test targets use their link closure's filtered database.
An explicit target exclusion or a closure unit without a database entry
withholds the premise. The run summary names each explicit exclusion
and its reason alongside the premise flag.
For a closed-world plan the verify judge reads that same plan and
compares every observer in the slice. Clang judges the same affected
units as on an open-world run.
The outcome tally counts an accepted unwitnessed-pattern residue only
in `verified_by_outcome`.

- **A target.** A table `[<name>]`; a name is dot-separated parts of
  lower-case letters, digits, `-` and `_`, each starting with a letter or a
  digit. Its keys: `corpus` (a table of `bench/corpora.toml`), `from`, `to`,
  `tier` (`landing`, `daily`, `nightly`, `weekly` or `manual`) and `state`
  (`planned`, `bring-up`, `met` or `parked`), all required and non-empty;
  a `parked` target's `why` and `until` (both required for `parked`,
  refused on any other state); the selection,
  `tests` (test binaries: the union of their link closures), optional
  `closure_targets` (extra `CMake` targets whose link closures join a `tests`
  target's selection and are built by the judge without running as test
  binaries; requires `tests`, never combined with `only` or overlapping
  `tests`), or `only`
  (substrings of a unit's path), never both, neither selecting every unit of
  the database; `owned`, `readonly`, `rebuilt`, `unobserved` (as `corpus migrate`'s
  flags, with its defaults when empty; `unobserved` lists owned paths outside
  the configurations the compile database observes — compile-database units
  cannot be waived as unobserved — left untouched and reported in the summary
  and on the curve line); `max_rounds` (default 8), `jobs`; `policy`
  (a policy file relative to the repository, `spec/migrate.md` §7); the
  witnesses `moved` and `stayed`; `budget_minutes`, `budget_rss_gb`. Strings,
  arrays of strings and non-negative integers only; a line that is neither
  a header nor `key = value` (nor the rest of a value spanning lines) is an
  error, never dropped.
- **Array tables** `[[<name>.<list>]]`, each entry with its subject, a `why`
  and an `until`, all non-empty: `excluded` (`unit`, a closure unit relative
  to the corpus's `src/`, kept out of the migration; only with `tests`),
  `frozen` (`unit`), `patch` (`path`, a companion patch) and `expected_diff`
  (`test`, `<test binary>:<Suite.Name>` with a binary of the target's
  `tests`, and an `owner` once the target is `met`). `patch` and
  `expected_diff` need `tests`; a companion patch is a file of the
  repository, applied with `patch -p0` to the corpus's `src/`. A run with
  tests uses `frozen`, `patch` and `expected_diff` (§6.6.3); the witnesses
  are checked by every run (§6.6.2).
- **Inheritance.** `base = "<target>"` inherits every key and array table of
  that target (transitively) except `base`, `tier`, `state`, `why` and
  `until`, which every target states itself. A key or an array table the target writes replaces
  the inherited one. A `base` that names no target or makes a cycle is an
  error.
- **The lint** (`targets`, §3) refuses what the bullets above refuse, a
  policy file that is missing or that `Policy::parse` rejects, and an
  unknown corpus. `target` commands refuse a registry the lint refuses.
- **`list`** prints one line per target: name, tier, state, corpus, the
  migration (with its policy) and the selection.
- **`run`** runs §6.6's pipeline (`run_recorded`) on the target's row. A
  `parked` target is refused, with its `why` and `until`.
  - A target with `tests` configures a scratch build of the corpus
    (`$CARGO_TARGET_DIR/corpus-targets/<target>/`, else `target/`; removed
    after unless `--keep`) with the corpus row's cmake arguments and a file
    API query, reads the link closure of each test binary and each entry of
    `closure_targets` as `corpus support-tests` does
    (`xtask/src/corpus/closure.rs`), takes their union, and removes the
    `excluded` units (an excluded unit outside the
    closure is an error). The selection is a **filtered compilation
    database**: the corpus database's entries whose `file`, resolved against
    their `directory`, is a selected unit, byte for byte and in order, written
    as `compile_commands.json` in the run's work directory and passed as
    `--db` to `slip migrate run` and `slip parse`; no `--only` is passed.
    Closure units with no database entry are printed and recorded.
    Both slice and closure selection pass every selected command to the
    survey. For each excluded entry the harness prints its path and class
    from the summary. `clear` and `touches_run` indicate complete records.
    `incomplete` and `not_preprocessable` disable placement assumptions.
    When placement assumptions are requested, result
    lines also carry `assumptions=on(withheld <n> files, <n> macros)`
    with the distinct counts from `spec/migrate.md` §9.2 or
    `assumptions=off(<n> excluded, <n> unselected, <n> failed)`. Such a
    target runs its tests before and after (§6.6.3) unless `--no-tests` or
    `--plan-only` is given.
  - A target without `tests` runs the build/link judge (`target_tests::run_slice`,
    §6.6.3) unless `--no-tests` or `--plan-only` is given: after the migration
    writes `final.patch`, the judge copies the corpus into a scratch `migrated/`
    tree, applies `final.patch`, verifies read-only paths, seals the sources,
    configures with the CMake file API, and builds every CMake target whose
    compiled units overlap the slice's selected units (with link dependencies,
    dropping subsumed targets). A build or link failure fails the run even when
    the migration itself passed. When the migration changed nothing, nothing is
    built (`build=not_built link=not_built`) and the run keeps `migrated.passed`.
  - `--policy <file>` goes to `slip migrate run` when the row has a policy;
    the selection records it (relative to the repository) and, for a
    filtered database, `database: "filtered"`.
  - `--plan-only` stops after `slip migrate run`: neither judge runs, and
    every unit a judge would decide is `unjudged` (an eleventh outcome, in
    the totals only when not zero, so `corpus migrate`'s results keep their
    shape). The other units keep their outcome. The result and the history
    line carry `plan_only: true`.
  - `--iteration` (WP-480, available on both `corpus migrate` and
    `corpus target run`): skips the harness's independent step 2b (`slip parse`
    + `slip verify` in a clean store) and instead reads per-command verify
    counts from the tool's own last judge verify pass in the migrate store
    (refused with an error if the driver produced none for the published
    overlay, or if any selected verify shard of that judge pass is `Diagnosed`
    with `errors > 0`, since migration diagnostic sidecars are not kept in the
    store after `slip migrate run` exits). Every summary line, result line, and JSON record carries fixed
    fields `audit=skipped`, `verify_source=tool_judge`, and `met=false`
    regardless of the run's numbers; result JSON is written to an
    `*.iteration.json` / `*.iteration.tests.json` sibling so run-of-record
    files are untouched, and no line is appended to `bench/history/` (keeps the
    tracked convergence curves strictly runs of record). Without `--iteration`,
    output and records are byte-for-byte unchanged. **Rule: iteration figures
    are never quoted as figures of record.**
  - `--reuse-store <dir>` (WP-480, available on both `corpus migrate` and
    `corpus target run`; relative paths resolve under the repository): keeps
    the migrate store at `<dir>` across runs so `slip migrate run` reuses valid
    round-0 survey shards through its existing content keys (`spec/migrate.md`
    §10: plan, observer, binary digest, rule, ownership, inputs, and negatives;
    filtered databases are written to a content-addressed path under
    `<dir>/filtered-dbs/` so identical selections keep the same plan id). Prints
    `step survey reuse: reused=<n> recomputed=<m>` and records `survey_reused`
    and `survey_recomputed` from the store's round-0 run records and shards.
    Step 2b, whenever it runs, still uses its own clean `verify-store`.
  - `-j`, `--slip`, `--verify-timeout`, `--iteration`, `--reuse-store` and
    `--keep` are `corpus migrate`'s; `-j` overrides the row's `jobs`.
  - The result is `bench/results/targets/<target>.json` (§6.6's result with
    `target` first, the selection's `target_tests`, `excluded` and
    `closure_units`, and a `closure` object of the closure's targets, units
    and units without a database entry). The history line, §6.6's with
    `target` first, is appended to `<history-dir>/<target>.jsonl`;
    `--history-dir` is relative to the repository, default
    `bench/history/targets` (`merge=union`). `corpus migrate`'s result and
    history are not written.
  - Last, it prints the run's line, `key=value` pairs: `target`, `commit`,
    `kiln_pin`, `units`, `verified`, `vbo`, `unchanged`, `indet`,
    `verify_rejected`, `refused`, `frozen`, `broken`, `unjudged` (when
    present), `wrong`, `status`, `stop_reason`, `rounds`, `movers` (round 1
    `->` final), `moved` (`movers_final / movers_round1`, a percentage with
    one decimal; `-` when round 1 moved none), `pins` (`pins_added`), `wraps`
    (the last round's), `policy` (entries asked `/` honoured), `witnesses`
    (ok `/` failed) and `kept` (held `/` via `/` held 0) of §6.6.2, the wall
    time of each phase (`survey`, `plan`,
    `apply`, `coord`, `clang`, `verify`), judge fields when the judge ran
    (`build=ok|fail|not_built`, `link=ok|fail|not_built`,
    `tests=<pass>/<pass+fail>` with `skipped=<n>` for test targets or `tests=-`
    for test-less targets, and `met=true|false`), `wall`, `rss_sum` and `rss_max`
    (GiB), and `plan_only=true` for a plan-only run; `-` for what the run
    did not record. A run with tests also prints §6.6.3's comparison fields
    (using `tests_status=` when `tests=` carries `<pass>/<pass+fail>`).
- **`sweep --tier <tier>`** runs `run` on every target of the tier that is
  not parked, in the registry's order, each whatever the one before did,
  then prints `<target>: passed`, `failed` or `error: <message>` for each.
  It passes when every run passed.
- **`plot`** reads every `<history-dir>/*.jsonl` as `corpus migrate-plot`
  reads a history; a line whose `target` is not its file's is an error. It
  prints a table of each target's last point (runs, commit, units,
  verified + vbo %, wrong, moved %, rounds, wall) and writes
  `bench/results/targets/history.svg`: one series per target of
  verified + vbo % (not for plan-only points) and of moved %, a red ring on
  each point with `wrong` above 0.

### 6.6.2 Asked against achieved: policy, witnesses, kept

What a run was asked and what it achieved (WP-397; design breadth-plan §2,
§4.3 (c)). This is conformance, outside the trusted base: verify's verdicts
and `wrong` are unchanged by it. Code: `xtask/src/corpus/asked.rs`.

- **The policy report** is `slip migrate run`'s (§6.6, the summary's
  `policy`): per `stay`, `moves` or `only` entry of the last round's fold
  (an `only` entry asks its units to move, as `moves` does), in policy
  order (`spec/migrate.md` §7 sorts it), `entry` (the entry as the policy
  file writes it), `form` (`key`, `wildcard`, `name` or `label`, the fold's
  `PolicyTargetForm`), `asked` (`stay` or `move`), `units` and `bound` (the
  unit ids the fold bound it to, `FoldOutput::bindings`), `achieved` (those
  that ended on the side asked: for `stay`, held by the stay set; for
  `moves` and `only`, one of the fold's movers) and `held`, one object per other unit:
  `unit`, `name`, and the `rule` and `arm` of its stay explanation
  (`FoldOutput::stay_why`, the line of `stay-explain.<round>`; `-` and
  `outside` for a unit the stay set does not hold that is no mover either:
  not owned, or not under `--from`). When no change is published, every
  bound owned unit stays. A request to move one then has rule `stop`
  and the stop reason as its arm. The policy is `null` without a fold
  and `[]` without a policy.
- **The sides** (the summary's `sides`), unit ids, sorted: `movers`, the
  owned units under `--from` the last round's stay set does not hold (the
  units `m4.fold.movers` counts, `FoldOutput::mover_units`), and `stayers`,
  every unit the stay set holds (the keys of `stay-explain.<round>`): the
  owned units `m4.fold.stayers` counts and the rest, read-only dependencies
  (S1) included. Without a published change, `movers` is empty and
  `stayers` also includes every attempted mover. With a fold error,
  `stayers` lists the owned keys available from the survey (§6.6).
  Witnesses use these same published sides.
- **Witnesses.** A registry target's `moved` and `stayed` names are bound by
  the product, never by the harness: after `slip migrate run`, and before the
  judges, each is passed to `slip units --plan <the run's plan> --store <its
  store> --fields --name <witness>` (`spec/exec.md` §8.9, the fold's
  designator index), whose first field is the unit id. `units` parses every
  selected observer itself and takes at most 64, so the selection's
  observers go in batches of `--only <main file>` sets that each select at
  most 64 (an observer a needle selects besides its own counts), one process
  per witness and batch, at most `-j` at once, each holding a jobserver
  token, under `--verify-timeout`. A witness's units are the union over the
  batches. A witness that binds no unit is an error of the run naming it. A
  witness passes when every unit it binds is in `sides.movers` (`moved`) or
  `sides.stayers` (`stayed`); a failed witness prints `WITNESS FAILED:
  <moved|stayed> \`<name>\`: <unit, 16 digits> <mover|stayer|outside>, …` and
  makes the run's status `vacuous`: the run fails, but never as `wrong`. The
  status order is `error`, `vacuous`, `unfinished`, `ok`. A run without a
  fold checks no witness. `corpus migrate` has no witnesses.
- **Kept.** From the verify report (`spec/verify.md` §9.2, §9.4,
  `agreement.kept`), copied per kept key: `held`, the keys some folded
  observer held; `via`, the keys some observer reached through a rule
  (stale); `unfit`; and `held_0`, the keys no folded observer held, listed
  with their names (a triage item: under a selection, or beside an unchanged
  or unverifiable observer, such a key changes no verdict). No count without
  a verify report.
- **Recorded.** The result gains `policy` (the summary's, as written),
  `witnesses` (per witness: `name`, `asked`, `ok`, `units`, `wrong_side` with
  each unit's side) and `kept` (`keys`, `held`, `via`, `unfit`, `held_0`,
  `held_0_keys`), each `null` without a source. The history line gains
  `policy_entries` and `policy_honoured` (an entry is honoured when no unit
  is held) when the summary has a policy report, `witnesses_ok` and
  `witnesses_failed` when the witnesses were checked (the line prints `-`
  for a target without witnesses or a run without a fold), and `kept_held`, `kept_via` and `kept_held_0`
  when verify ran. `corpus migrate`'s result and line change only by these
  fields.
- **Causes** (WP-279). From the same verify report (`spec/verify.md` §7.1,
  `causes` and `not_waived`): the run prints, after the `unjudged` line,
  `verify causes (groups/observers/pre_equals_post): <cause>=<g>/<o>/<s>; …`
  in the report's order (`-` for the groups no shard names a cause for) and
  `verify not_waived (observers/keys): <rule> <cause> <kind>=<o>/<k>; …`,
  each only when not empty. The result and the history line gain
  `verify_causes` (`{ causes, not_waived }`, the report's rows), `null` in
  the result without a verify report. No verdict, status or count reads
  them.
- **Blame** (WP-287). From the same verify report (`spec/verify.md` §7.1,
  `classes` and `overlay_read`): the run prints, after the causes lines,
  `verify classes (observers/keys): <class>=<o>/<k>; …` in the report's
  order and `verify overlay_read (read/not_read): <state>=<r>/<n>; …` in
  the order of the states, each only when not empty. The result and the
  history line gain `verify_blame` (`{ classes, overlay_read }`, the
  report's rows), `null` in the result without a verify report. No
  verdict, status or count reads them.

### 6.6.3 A target's tests before and after

`target run` of a target with `tests` (and neither `--no-tests` nor
`--plan-only`) builds and runs each test binary before and after the
migration and compares them test by test (WP-399, generalising WP-364's
`corpus support-tests`). The code is `xtask/src/corpus/target_tests.rs`;
`corpus support-tests llvm --from llvm --to mason` is an alias of
`target run support` (another migration is refused).

- **The sides.** The work directory (`$CARGO_TARGET_DIR/corpus-targets/<target>/`,
  else `target/`) holds `baseline/` and `migrated/`, each a copy of the
  corpus's `src/` (all but `.git`), made read-only, configured with the
  corpus row's cmake arguments and a file API query in its own `build/`.
  The baseline's codemodel gives each test binary's and each
  `closure_targets` entry's link closure (§6.6.1); their union, less
  `excluded`, is the filtered database the migration runs on. The migration
  runs beside the baseline's builds, each of the two on a jobserver slot of
  its own (`spec/exec.md` §3): the migration on the command's implicit one,
  the baseline on one of the pool's, or once the migration has ended. Each
  has children that run one job without taking a slot.
- **Builds.** One target after another (`tests`, then `closure_targets`),
  `make -k --output-sync=target <T>`
  under `time -v`, with the caller's `MAKEFLAGS` jobserver and nothing
  else: the harness passes no `-j` of its own. Each baseline test binary that
  builds runs twice, each migrated one once, with a gtest JSON report,
  its own `HOME` and `TMPDIR`, and `--test-timeout` (default 1800 s). Entries
  of `closure_targets` are built in both baseline and migrated sides (their
  build failures count toward `build_failed` and fail the judge verdict),
  without test runs. Each `closure_targets` entry whose codemodel `type` is
  `STATIC_LIBRARY` is then linked for real into a scratch shared object with
  `-shared -Wl,--no-undefined -Wl,--whole-archive <target.a>
  -Wl,--no-whole-archive` against its closure's static archives
  (`-Wl,--start-group … -Wl,--end-group`) and external libraries; a link
  failure records a link `BuildFailure` (with any undefined symbols parsed from
  the linker log), sets `link=fail` and `met=false`, fails the run, and makes a
  baseline unclean.
- **The migrated side** is the copy with the migration's `final.patch`
  applied (`patch -p0`). Every file under a `readonly` entry (the longest
  `owned`/`readonly` entry covering a path decides) must then be
  byte-identical to the corpus's, symlinks by target; any change is
  `readonly_edited`. Then the companion patches apply, in order. A
  migration whose patch is empty or whose fold blocked a unit leaves no
  migrated side: `not_migrated`.
- **Per test.** Tests whose two baseline runs disagree are flakes and left
  out. A test whose outcome differs, or that one side lacks, is:
  `declared` when `expected_diff` names `<binary>:<test>`; otherwise
  `wrong` when every closure unit of the binary is `verified`,
  `verified_by_outcome` or `unchanged` (a unit kept out of the migration,
  excluded or without a database entry, excuses nothing); otherwise a
  plain difference. A migrated binary that fails to build makes each of
  its tests a plain difference, never `wrong`, never `same`; one that
  builds and writes no report is a difference on each test, `wrong` on
  accepted code. A binary's status is the worst of `build_failed`,
  `wrong`, `no_report`, `differ`, `declared`, `same`.
- **The status**, worst first: `baseline_failed` (a baseline binary did not
  build, or a run wrote no report of at least one test or timed out),
  `not_migrated`, `wrong`, `readonly_edited`, `differ` (a difference,
  failed build or missing report), `declared`, `same`. The run passes when
  the migration passes, the status is `same` or `declared`, and every unit
  the migration froze is named by `frozen`. A baseline that is not clean
  ends the run in an error.
- **The baseline cache.** A clean baseline (closures, both runs' outcomes,
  build records; no trees) is kept under `<root>/<corpus>/<key>/`, the root
  `$SLIP_BUILD_ROOT/baseline` when that is set (checkouts share it), else
  `<target dir>/baseline`, and reused by a later run of the same key, which then builds no baseline.
  The key is the corpus's fetch stamp (url, tag, commit), the pinned `kiln`
  submodule commit (`kiln <sha>`), and the cmake
  arguments the baseline side is configured with, the row's as they are
  now with the side's own directory written `<side>` (not the corpus's
  configure stamp, which a row change without a reconfigure leaves
  behind), the real path and content digest of `cc`, `c++`, `cmake` and
  `make`, the C++ compiler's `--version` and `#include <...>` search list,
  the test binaries in order, any `closure_targets` in order, and the cache's version (`version 3`, bumped for whole-archive static-library link checks); the whole key text is
  compared, not only its digest. A new entry removes the entries of the
  same tests under other keys. A corpus without a fetch stamp is not
  cached; `--fresh-baseline` does not reuse. Known limits, not detected:
  a system header package updated without a change to these tools or the
  search list, and an edit to the corpus's `src/` at the same commit
  (the harness neither hashes the tree nor reads its sources); pass
  `--fresh-baseline` after either.
- **Results.** `bench/results/targets/<target>.tests.json`: the status,
  a summary line, the counts, the baseline's source (`built` or `cached`)
  and key, the closure, the migration's status and totals, the read-only
  check, the companion patches, `frozen` (declared and unlisted),
  `expected_unused`, and per binary its status, build and run records and
  the `identical` count, `differ`, `declared` and `wrong` (test, baseline,
  migrated outcome), flakes and unaccepted units. The migration's own
  result (§6.6.1) is written as before and gains a `judge` object (`build` and
  `link` each `ok`, `fail` or `not_built`; `met`, true iff `moved_owned > 90%`,
  `build == ok`, `link == ok`, and for test targets no test differs from the
  baseline; `targets`, `build_errors`, `undefined_symbols`, `wall_s`, `cpu_s`,
  and for test targets `tests_passed`, `tests_total` = `pass + fail`,
  `tests_skipped` = `skipped + notrun`, `new_failures` and `lost`) plus top-level
  `met`; the run appends one history line,
  §6.6.1's with `judge`, `met`, and (for test targets) a `tests` object of the
  counts, also when it ends in an
  error. The run's line adds the tests' `wrong` to `wrong=` and prints
  `build=`, `link=`, `tests=<pass>/<pass+fail>`, `skipped=<n>`, `met=`,
  `tests_status=` (the status; printed as `tests=` when no judge counts are present),
  `baseline=`, `binaries=`, `same=`, `differ=`,
  `declared=`, `tests_wrong=`, `flaky=`, `build_failed=`, `not_compiled=`,
  `readonly_edited=` and `frozen_unlisted=`.
- **Reaping.** Every way out removes both sides' sources, build trees and
  scratch (logs stay) and the migration's work directory, unless `--keep`.
- Known limit: verify's notes of changed names and strings
  (`spec/verify.md` §4.4) are not in the migration's result, so a
  `declared` entry is not checked against them.

### 6.7 The script transforms: conformance cases and the scorecard

What a script transform (`spec/api.md`) proposes, what of it is accepted
and what is left is measured in two places: over small programs in the
gate (§6.7.1), and over a corpus target on demand (§6.7.2 to §6.7.4). One
reader, `xtask/src/corpus/scorecard/measure.rs`, counts both.

#### 6.7.1 Conformance cases

```
tests/transforms/<transform>/[transform.cpp]
tests/transforms/<transform>/cases/<case>/
    case.json  compile_commands.json  pre/
    expected/post/  expected/left.json
```

A case is data: `crates/slip_cli/tests/transform_conformance.rs` runs every
directory, and a new case changes no Rust. The transform is
`resource/examples/<transform>.cpp`, or the directory's own
`transform.cpp`. `case.json` has `why` (what the case is there for),
`args` (the author's options, `slip map --transform-arg`), and optionally
`owned` (directories of the tree, default the whole tree), `after` (below)
and `counters` (numbers of §6.7.3 the case pins). `compile_commands.json`
names the tree's directory `@TREE@`; its commands are `clang++ <flags> -c
<unit>` with the same flags.

The case runs `slip plan`, `map`, `reduce`, `check` and `apply --write`,
and all of this must hold:

- The units of `pre/`, compiled and linked as one program by a compiler
  that is not Slip, build, and the program exits 0. Its `main` thus states
  what the program must go on computing.
- With `expected/post/`, the result is accepted and the tree after `apply`
  is `expected/post/`, every file of it, byte for byte. Without it, the
  result is not accepted, `apply` fails and the tree is unchanged.
- The candidate (the overlay's image, accepted or not) `builds and passes`,
  `builds and fails`, `does not build`, or there is `none` (a refused edit
  set). With `expected/post/` it is `builds and passes`, unless
  `case.json`'s `after` says otherwise: a change the transform declares, or
  a limit the case pins and its `why` names.
- `expected/left.json` states what the run left: `state` and `candidate`
  (both exactly when there is no `expected/post/`), `units` (each unit left,
  `at` its first place in `pre/` and its `cause`, §6.7.3), `reports` (each
  of the transform's reports, with place and severity) and `rows` (whole
  lines `slip check` must print, paths relative to the tree). Units and
  reports are complete: one more or one fewer fails the case. An absent
  file states that nothing was left and nothing reported.

Expectations are written from what the C++ means, not from the tool's
output; there is no blessing mode. An expected image that is wrong is
caught by the program it builds. A case that is refused although its
candidate builds and passes pins a false refusal as it is today.

A **wrong twin** is a transform with one mistake that compiles and that the
judge must not accept. Each has a directory of its own, and its `rows` name
the finding it is refused for and the place, so a refusal for another
reason fails the case: `wrong_rename_onto_overload` (a call silently binds
to another overload; its second case, where nothing rebinds, is accepted),
`wrong_undeclared_change` (`swap_arguments`'s exchange with its
`expect_changed` left out; `swap_arguments/declared_change` is the same
program with it) and `wrong_skipped_reference` (one reference is not
renamed and binds to a function of an outer scope;
`rename_function/hides_an_outer_one` is the same program renamed whole and
is accepted). A twin that is accepted
is a `wrong` of the judge.

#### 6.7.2 The scorecard and its rows

```
cargo xtask corpus scorecard [--row <name>]... [--build]
        [--round-trip <inverse option>]... [-j <n>] [--worker-jobs <n>]
        [--slip <path>] [--work <dir>] [--list]
```

runs `corpus script` (`spec/landed/edits/WP-092.md` §5) for each row of
`bench/scorecard.toml`, or those named, one after another, each in
`<work>/<row>/` (default `<target dir>/corpus-scorecard/`). `--list` prints
the rows and runs nothing. A row is a table named by lower case letters,
digits and `-`:

- `why`: what it shows;
- `transform`: the transform's file, relative to the repository;
- `args` (optional): the author's options, in order;
- `target`: a target of `bench/targets.toml` (§6.6.1);
- `expected_diff` (optional): the target's tests that the transform's
  declared change of behaviour changes, `<binary>:<Suite.Name>`.

An unknown key, a key given twice, a missing or empty string and a row
named twice are errors, each at its line. A row states what is run and
never a number that should come out.

Each row's run appends one JSON line to
`bench/results/llvm.script.history.jsonl` (raw results, not tracked). The
command exits 0 when every row passed, 1 when one did not, and 2 on an
error, which ends it; lines appended before stay. A row passes when the
result is accepted, with `--build` its candidate builds and no test
differs beyond `expected_diff`, and with `--round-trip` the trip is
`identical`.

#### 6.7.3 The history line

A **unit** is what is accepted or refused together: the edits a transform
tied into one atomic group (`spec/edits.md` §4.4), or one edit tied to
nothing; the whole run when the transform is indivisible. A unit proposed
by many translation units is one unit. The count must equal `slip
reduce`'s `reduce.groups` and `reduce.groups.rejected` (`spec/edits.md`
§6.3), or the command ends in an error.

- `when`, `commit`, `kiln_pin`, `arch`; `row`, `target`, `transform`,
  `args`, `expected_diff`; `passed` (above); `state` and `accepted`
  (`slip check`'s verdict, `spec/edits.md` §8.5; accepted is `verified`,
  `verified_with_residue` or `verified_by_outcome`).
- `units.proposed`; `units.accepted`: units of an accepted result that the
  reduce step did not refuse; `units.accepted_percent`, to two decimals,
  null when nothing was proposed; `units.left`: the other units, counted by
  **cause**, one for each:
  1. the least cause (`spec/edits.md` §5.5) that refused one of the unit's
     places or subjects, `with_group` only when it is the only one;
  2. else, in a refused edit set: `failed_run` (the transform failed in a
     translation unit), `error_report` (it reported an error), the least
     refusal cause of the set, `unparsed`;
  3. else, in a result that is not accepted: `not_parsed` (the candidate
     does not compile in some translation unit), `spelling` (a written name
     denotes something else), `stale` (a declared rename left its old
     name), `mismatch` (the program means something the transform did not
     declare), `incomplete`, `not_accepted`.
- `edits` in the edit set; `reports` by severity (`error`, `review`,
  `note`): places the transform left and said so are reports, not units.
- `unwitnessed_sites`: places the judge lists as changed with no instance
  to show what they mean: the result's patterns without a witness and its
  residue with the reason `not_instantiated`. Only a namespace rule and an
  edit of a dependent name give one today. An edit of a non-dependent name
  in a template that nothing instantiates is compared in the template and
  **not** listed, so for the shipped script transforms the count is 0 and
  does not say that every site had an instance.
- `declared_bytes`: the owned bytes under a declared change
  (`expect_changed`) in force, overlapping ranges counted once;
  `owned_bytes`: the size of the owned files the translation units read,
  each once. Their ratio says how much of the code the judge was told not
  to hold unchanged.
- `build`, `tests`, `wrong` and `false_refusals`: `corpus script`'s
  `candidate`, defined as in §6.5 check 5. `wrong` is 1 when the result is
  accepted and the build or the tests fail (tests in `expected_diff` do
  not fail them); `false_refusals` is 1 when the result is not accepted
  and its candidate builds and its tests ran and pass. All four are null
  without `--build`: not judged, never 0. `expected_unused`: expected
  differences that did not appear. `builds`: `script.json`'s rows, one per
  binary built.
- `passes`: how often the map phase ran, `judgments`: how often the verify
  phase ran, both counted from the run records of the store.
- `stages`: `cpu_s` and `wall_s` of `plan`, `map`, `reduce` and `check`,
  each process with its workers (`time -v`); `worker_cpu_s`: the workers'
  part of `map` and `verify`, from the run records; `peak_rss` in bytes:
  `coordinator`, the largest of the commands without workers and of the
  coordinator's steps on record, and `workers`, the largest single worker;
  `wall_s` of the whole row, builds included.
- `round_trip`: §6.7.4, or null.

`script.json` (the row's work directory) holds, for this, also `round`,
`result`, `stage_cpu_s`, `stage_peak_rss_kb`, `round_trip`, and each
build's `build_cpu_s`; its `state` is the verdict `slip check` prints last
(the edit set's state is printed before it).

#### 6.7.4 The round trip

`--round-trip <option>`, repeated for each of the inverse run's options
and with exactly one `--row` (also an option of `corpus script`), applies
the candidate to a copy of the target's sources and runs the same transform
over the copy with these options in place of the row's: the database and
the ownership name the copy. The inverse's candidate is applied too, and
the copy is compared with the sources byte for byte (every path but `.git`).
The outcome is the first that holds:

- `nothing_applied`: the run had no candidate, or it changed no file of
  the copy. This is a failure: an unchanged tree shows nothing;
- `inverse_not_accepted`: the inverse run's result is not accepted;
- `differs`: some path differs from the sources;
- `identical`: the only outcome that passes.

`round_trip` holds `outcome`, `args`, `applied` (paths the first run
changed), `inverse_state` and `differ` (paths that differ at the end).

## 7. Performance records

A parallel phase writes a run record (`spec/model.md` §9) into its store
(`spec/exec.md` §2). The commands here take a run record **by its path in
the store**, `<store>/runs/<plan id>/<phase>.<round>.<started>.run`: the
store is the directory three levels up, and the plan and the shards of
the run are read from that store (shared access). The plan, phase and
round are the record's own (`spec/model.md` §9); the file name only
locates it.

```
cargo xtask perf summarize <run record>…
cargo xtask perf record <corpus> <run record>
cargo xtask perf check  <corpus> <run record>
```

**Path shape.** The last three components must be plain names: `runs`, a
plan id (64 lower-case hexadecimal digits), and
`<phase>.<round>.<started>.run` with phase `map` or `verify` and the two
numbers canonical decimal `u64` (`0`, or digits without a leading zero).
The store is the path without those three components, `.` when nothing is
left. Components are taken as written (`Path::components`): a `..` among
the last three is an error, not resolved. A path of another shape is an
error.

**Loading**, in this order:

1. The record is read and validated as a `RUNR` container; its `plan`,
   `phase`, `round` and `started_unix_ns` must be its path's (the store
   names the file by all four, `spec/exec.md` §2). The record is read
   before the store is opened, so an absent or empty directory is never
   initialised as a store.
2. The store is opened `Shared`.
3. The plan must be in the store, validate, and have the content id its
   name says.
4. The **observers of the record** are the distinct `Job.observer` values.
   One that is not an observer of the plan is an error (its main file,
   which the summary prints, would be unknown).
5. For each observer of the record, the shard of the run's phase and round
   is read; one that does not validate, or names another observer, phase or
   round, is an error naming the shard file. A missing shard is not an
   error when loading: `summarize` reports it, `counters` (§7.1, and so
   `record` and `check`) refuse it. A shard's content id is not compared
   with any `Job.shard`.

Errors name their file: the path given, or the store's path for the plan
and shards (`Store::plan_path`, `shard_path`). Every error (an unreadable
or invalid file, an unknown corpus, a cancelled run where counters are
needed, an overflow) prints `xtask perf: <message>` on standard error and
exits 1; a wrong argument count or unknown command is a usage error with
the usage text, exit 2.

### 7.1 What is computed

From the record, its plan and its shards:

- **Observers**: the distinct observers among the record's jobs.
- **Counters**, all exact and deterministic for a given corpus, tool and
  host headers:

  | Name | Value |
  |---|---|
  | `plan.observers` | observers in the plan |
  | `plan.excluded.<reason>` | excluded entries per reason, every reason of `spec/model.md` §7 present, zeros included |
  | `run.observers` | observers in the record |
  | `shard.<status>` | the record's observers by the status of their shard in the store, the four statuses present, zeros included |
  | every shard counter name | the sum of that counter over those shards |

  Shards are those of the record's observers only. An observer of the
  record with no shard in the store is an error: the record is of a
  cancelled run, or the store is not the run's. A shard counter whose name
  is one of the names this table computes (`plan.observers`,
  `plan.excluded.*`, `run.observers`, `shard.*`) is an error, not an
  overwrite.
- **Measured**, none deterministic: `wall_s` (the run's `wall_ns`), `cpu_s`
  (the sum of `cpu_ns` over every job), `peak_rss_max` and the percentiles
  `peak_rss_p50`, `peak_rss_p90`, `peak_rss_p99` (over the jobs that ended
  `completed` with a non-zero `peak_rss`; nearest rank: the value at
  position `ceil(p × n / 100)` of the ascending list, clamped to `1..=n`;
  0 when there is no such job), `peak_rss_sum`, `cores`, `workers_max`,
  `memory_budget` (those four as in the record). Sizes are whole bytes.
  Seconds are printed with three decimals, computed in integers from
  nanoseconds: `(ns + 500 000) / 1 000 000` milliseconds in `u128`,
  printed `<ms / 1000>.<ms % 1000, three digits>` (half up; `u64::MAX` ns
  is `18446744073.710`).

Every sum is a checked `u64` addition; an overflow is an error
(`<what> overflows a 64-bit unsigned integer`).

### 7.2 `summarize`

For each record, in the order given, separated by an empty line:

```
run <path as given>
plan <plan id>
phase <phase> round <round>
tool slip <version> kiln <version>
observers <run.observers> of <plan.observers>
shard <status> <n>                    four lines, in the order of spec/model.md §8
job <end> <n>                         five lines, in the order of spec/model.md §9; every job counted
wall_s <s>
cpu_s <s>
efficiency <cpu / (wall × workers_max), two decimals; `-` if the divisor is 0>
workers_max <n> cores <n> memory_budget <bytes>
peak_rss max <bytes> p50 <bytes> p90 <bytes> p99 <bytes> sum <bytes>
counter <name> <value>                the shard counters, by name
top cpu
  <cpu_s> <main file>                 the ten observers with the greatest summed cpu_ns, greatest first
top peak_rss
  <bytes> <main file>                 the ten observers with the greatest peak_rss of any job, greatest first
```

- Every record is loaded before anything is printed; an error in any of
  them prints nothing on standard output and exits 1.
- Lines are exactly the template with single spaces; the `top` entries are
  indented two spaces; the output ends with a newline. `shard` lines are in
  the order `ok`, `diagnosed`, `rejected`, `failed`; `job` lines in the
  order `completed`, `crashed`, `killed_memory`, `killed_time`,
  `cancelled`, every job (attempt) counted. `counter` lines are the shard
  counters summed over the shards present, by name (byte order). `tool` is
  the record's `tool_slip` and `tool_kiln`.
- **Efficiency** is computed from nanoseconds, not from the printed
  seconds: `cpu_ns × 100 / (wall_ns × workers_max)` rounded half up to two
  decimals in integers; `-` when `wall_ns × workers_max` is 0.
- `top cpu` ranks every observer of the record, zeros included, by its
  summed `cpu_ns` (every attempt); `top peak_rss` by the greatest
  `peak_rss` of any of its jobs, whatever their end. At most ten each;
  ties are broken by observer id, ascending. `<main file>` is the
  observer's main file path from the plan.
- With a cancelled run (an observer without a shard) `summarize` still
  prints everything the record alone gives, the `shard` lines counting the
  shards present, and a line `missing shards <n>` right after them. The
  line is printed only when `n` > 0.
- **Text.** The given path, the tool versions and the main file paths are
  printed as one line: valid UTF-8 as itself, `\` as `\\`, control
  characters below U+0100 and bytes that are not UTF-8 as `\xNN`.

### 7.3 Baselines

A baseline is `bench/baselines/<corpus>.json`, written by `perf record` in
the pretty JSON form (`spec/model.md` §4), members in this order:

```json
{
  "corpus": "llvm",
  "pin": "llvmorg-19.1.7",
  "slip": "0.0.0",
  "kiln": "1.3.0",
  "counters": { "inputs.bytes": 0, "inputs.files": 0, "plan.excluded.missing_file": 0, "plan.observers": 0, "run.observers": 0, "shard.ok": 0 },
  "measured": { "wall_s": 0.0, "cpu_s": 0.0, "peak_rss_max": 0, "peak_rss_p50": 0, "peak_rss_p90": 0, "peak_rss_p99": 0,
                "peak_rss_sum": 0, "cores": 0, "workers_max": 0, "memory_budget": 0 }
}
```

`corpus` is the row name of `bench/corpora.toml` and `pin` its tag (§8);
`slip` and `kiln` are the record's tool versions; `counters` is every
counter of §7.1 sorted by name; `measured` is in the order above. A
baseline contains no absolute path and no time of day.

**Writing.** A baseline is written with `slip_model::json::write_pretty`.
Counters and the whole-number measured values are JSON integers, also
above 2^53 (the string rule of `spec/model.md` §10 is for container
renderings, not baselines). `wall_s` and `cpu_s` are JSON numbers with a
fraction: the `f64` nearest the three-decimal seconds of §7.1, written
shortest round-trip (`7.5`, `4.124`, `0.0`).

**Reading** (for `check`) is with `slip_model::json::parse`. Every member
is required and none other is allowed, in any order. Messages:
`not JSON: <reader error>`, `at the top level: expected an object`,
``no member `<key>` ``, `at <key>: unknown member`,
`at <key>: expected a string`, `at counters: expected an object`,
`at counters.<name>: expected an integer in 0..2^64`,
`at measured: expected an object`, ``at measured: no member `<name>` ``,
`at measured.<name>: unknown member`,
`at measured.<name>: expected an integer in 0..2^64`, and for `wall_s` and
`cpu_s` `at measured.<name>: expected a non-negative number of seconds
with a fraction` (a JSON number without a fraction or an exponent, such as
`4`, is refused). The command prefixes `bench/baselines/<corpus>.json: `.
A baseline whose `corpus` is not the corpus named on the command line is
an error.

- `perf record <corpus> <run record>` looks the corpus up
  (`xtask::corpus::rows`) before reading the record; refuses a record that
  does not cover the plan (`run.observers` ≠ `plan.observers`: ``the
  record covers <a> of the plan's <b> observers``) before computing
  counters; then writes `bench/baselines/<corpus>.json` under the
  repository root through `.<name>.<pid>.tmp` in the same directory and
  one rename (creating the directory, replacing a file that exists,
  removing the temporary file on failure), and prints the full path. A
  baseline update changes `counters` only together with a stated reason in
  the commit message.
- `perf check <corpus> <run record>` compares against the committed
  baseline. `pin` and `counters` are compared **exactly**; `measured` is
  informational and never fails the check; the tool versions are printed
  when they differ and do not fail it. Output, on standard output, in this
  order: `pin: baseline <a>, run <b>` if the pin differs (the run's pin is
  the corpus row's tag); `slip: baseline <a>, run <b>` and `kiln: …` if a
  tool version differs; one line `<name>: baseline <a>, run <b>` per
  counter that is missing, extra or different, by name, `-` standing for a
  counter absent on that side; then all ten measured values
  `<name> <run value> (×<ratio>)` (`wall_s 12.300 (×1.04)`: the run's
  seconds with three decimals, whole numbers in decimal; the ratio is
  `run / baseline` in `f64` printed with two decimals, `-` when the
  baseline value is 0); and last `perf check: <corpus>: ok` (exit 0) or
  `perf check: <corpus>: FAILED (<n> difference(s))` (exit 1), `n`
  counting the pin and the counters.

### 7.4 Interface

`xtask::perf`, with `xtask::perf::render`; of `render`, everything but
`TOP` and `text` is re-exported from `perf`:

```rust
// perf
pub const BASELINES: &str = "bench/baselines";
pub struct RunPath { pub store: PathBuf, pub plan: Digest, pub phase: Phase, pub round: u64, pub started_unix_ns: u64 }
pub fn parse_run_path(path: &Path) -> Result<RunPath, String>;
pub struct Loaded { pub path: RunPath, pub record: RunRecord, pub plan: Plan,
                    pub shards: BTreeMap<Digest, Option<Shard>> }   // every record observer; None: no shard
impl Loaded { pub fn missing_shards(&self) -> usize; }
pub fn load(path: &Path) -> Result<Loaded, String>;
pub const REASONS: [Reason; 6]; pub const STATUSES: [Status; 4]; pub const ENDS: [End; 5];
pub fn reason_name(Reason) -> &'static str; pub fn status_name(Status) -> &'static str; pub fn end_name(End) -> &'static str;
pub fn shard_statuses(loaded: &Loaded) -> [(Status, u64); 4];
pub fn shard_counters(loaded: &Loaded) -> Result<BTreeMap<String, u64>, String>;
pub fn counters(loaded: &Loaded) -> Result<BTreeMap<String, u64>, String>;
pub struct Measured { pub wall_ns: u64, pub cpu_ns: u64, pub peak_rss_max: u64, pub peak_rss_p50: u64,
                      pub peak_rss_p90: u64, pub peak_rss_p99: u64, pub peak_rss_sum: u64,
                      pub cores: u64, pub workers_max: u64, pub memory_budget: u64 }
impl Measured { pub fn texts(&self) -> [String; 10]; pub fn values(&self) -> [(&'static str, Num); 10]; }
pub fn measured(run: &RunRecord) -> Result<Measured, String>;
pub fn percentile(sorted: &[u64], p: u64) -> u64;
pub enum Failure { Usage(String), Error(String) }
pub fn main(repo: &Path, args: &[String]) -> ExitCode;
pub fn run(repo: &Path, args: &[String], out: &mut dyn Write) -> Result<bool, Failure>;  // Ok(false): check failed

// perf::render
pub const TOP: usize = 10;
pub fn seconds(ns: u64) -> String;
pub fn text(bytes: &[u8]) -> String;
pub fn render_summary(given: &str, loaded: &Loaded) -> Result<String, String>;
pub enum Num { Seconds(f64), Count(u64) }
pub const MEASURED: [(&str, bool /* seconds */); 10];
pub struct Baseline { pub corpus: String, pub pin: String, pub slip: String, pub kiln: String,
                      pub counters: BTreeMap<String, u64>, pub measured: Vec<(String, Num)> }
pub fn render_baseline(corpus: &Corpus, loaded: &Loaded) -> Result<String, String>;
pub fn read_baseline(bytes: &[u8]) -> Result<Baseline, String>;
pub fn check(baseline: &Baseline, corpus: &Corpus, loaded: &Loaded) -> Result<(String, bool), String>;
```

`measured` and `render_summary` return `Result` because a sum can
overflow. `check` takes a parsed `Baseline`, so that an error in the
baseline names the baseline file (the caller prefixes it) and an error in
the run names the run's file.

## 8. Corpora

A corpus is pinned third-party source with a CMake build tree that has a
compilation database and the generated sources its translation units
include, so that every entry of the database can be parsed. Building the
corpus itself is not part of it. Corpora live under a corpus root (§8.2),
`.corpus/` (git-ignored) by default, together with the stores of runs over
them. The pins are Kiln's (`kiln/scripts/oss/projects.toml`) so both
projects measure the same code: LLVM 19.1.7 as C++17 first (§8.7).

```
cargo xtask corpus list
cargo xtask corpus fetch <name>
cargo xtask corpus configure <name>
cargo xtask corpus status <name>
cargo xtask corpus path <name> [--db]
cargo xtask corpus survey <name> [--rung <n>] [--from <ns>] [--to <ns>] [--owned <path>]… [--readonly <path>]… [--rebuilt <path>]… [--unlisted-readonly] [--policy <file>] [--only <substring>]… [--limit <n>] [--format text|json] [-j <n>] [--slip <path>]
```

`corpus survey` runs `slip migrate survey` (`spec/migrate.md` §10) over the
corpus's database. Relative paths given to `--owned`, `--readonly` and
`--rebuilt` resolve under the corpus directory `<corpus>` (§8.2: the
directory holding `src/` and `build/`), not under `<corpus>/src` as before
WP-254: the `llvm` rung-1 owned set is `src/llvm/…`, and a path written for
the old base (`--owned llvm`) names a directory that does not exist, which
fails the run as an input error. Absolute paths are used as they are. When
`--rebuilt` is omitted, `<corpus>/build` is added if it exists;
`--unlisted-readonly` is passed through (`spec/edits.md` §2.1, OWN-G2).

### 8.1 `bench/corpora.toml`

One table per corpus; the table name is the corpus name (lower-case ASCII
letters, digits, `-`, `_`). All keys except `expected_unparsed` and
`expected_excluded` are required; any other key is an error.

| Key | Value |
|---|---|
| `kiln` | the name of a table of `kiln/scripts/oss/projects.toml` |
| `cxx_std` | non-negative integer (fitting 32 bits), `CMAKE_CXX_STANDARD` |
| `build_type` | string, `CMAKE_BUILD_TYPE`: non-empty, no whitespace, no `/` |
| `c_compiler`, `cxx_compiler` | strings, compiler names looked up on `PATH`: non-empty, no whitespace, no `/` |
| `configure` | array of strings, further CMake arguments, in order |
| `generate` | non-empty array of distinct entries: a build-target name (`[A-Za-z0-9_.+-]`, not starting with `-`), or `<target>:<file>`, one generated file made by a rule of that target's `build.make` (a relative path without `.`, `..` or empty components, without whitespace or `:`, with an extension of §8.6) |
| `expected_unparsed` | optional array of strings (default empty), each `<outcome>:<path>:<reason>`: `<outcome>` is `diagnosed`, `rejected` or `failed`; `<path>` is a unique relative path under `src/` (no `.`, `..`, empty components, whitespace or `:`); `<reason>` is a non-empty one-line reason. Used by `corpus rename`'s `coverage` check (§6.5) |
| `expected_excluded` | optional array of strings (default empty), each `<reason>:<path>:<note>`: `<reason>` is a plan exclusion reason (`not_a_compile`, `unsupported_language`, `unsupported_flag`, `missing_file`, `malformed_entry`, or `unsupported_compiler`); `<path>` is a unique relative path under `src/` (no `.`, `..`, empty components, whitespace or `:`); `<note>` is a non-empty one-line note. Used by `corpus rename`'s `coverage` check (§6.5) |

The pin comes from the Kiln row, so Slip and Kiln measure the same code:
its `url` (a required string: non-empty, not starting with `-`, no
whitespace), its `tag` (a required string: non-empty, not starting with
`-`, of `[A-Za-z0-9_./+-]`) and its optional `source_subdir` (a relative
path without `.`, `..` or empty components; absent means the checkout
itself). The Kiln row must be a plain git clone: a row whose `archive`,
`local`, `submodules` or `stage_of` is set to anything but `false` is an
error. Other Kiln keys are ignored.

`configure` must not set what xtask sets itself: an argument starting
`-G`, `-S` or `-B`, `--fresh`, or `-D` of `CMAKE_EXPORT_COMPILE_COMMANDS`,
`CMAKE_BUILD_TYPE`, `CMAKE_C_COMPILER`, `CMAKE_CXX_COMPILER` or
`CMAKE_CXX_STANDARD` (with or without a `:TYPE`).

Both files are read with the line reader of the lints (tables, strings,
integers, arrays of strings, `#` comments outside strings). A nested or
array table, an entry outside a table, a duplicate table or key, or a value
of the wrong shape is an error naming the file and line. Errors exit 1
with `xtask corpus: <message>`.

### 8.2 Layout

The corpus root is `$SLIP_CORPUS_DIR` if set and non-empty, else `.corpus/`
in the repository. A relative `$SLIP_CORPUS_DIR` is an error. Corpus
`<name>` lives in `<root>/<name>/`:

| Path | What |
|---|---|
| `src/` | the clone |
| `src.partial/` | a clone in progress; removed before the next clone |
| `build/` | the build tree; `build/compile_commands.json` is the database |
| `fetch.stamp`, `configure.stamp`, `generate.stamp` | §8.4 |
| `fetch.log`, `build/configure.log`, `build/generate.log` | the output of `git clone`, `cmake`, `make` |
| `lock` | §8.5 |
| `stores/<name>/` | stores of the runs xtask makes over the corpus (§9, §10) |
| `demo1/` | the trees, declared files and reports of §10 |
| `slip-store/` | the store of `corpus rename` (§6.5) |
| `rename/` | its patches and clang overlay files, `<target>.patch` and `<target>.vfs.json` |
| `rename-copy/`, `rename-build/` | its patched copy of `src/` and that copy's build tree (§6.5, `--build`); kept only after a failed check |

### 8.3 Steps

**fetch.** Needs `git`. If `src/` exists and the fetch stamp is current
(§8.4), nothing runs. If `src/` exists without a current stamp, its `HEAD`
must be the commit of `refs/tags/<tag>` there; then the stamp is written
(and the later stamps removed), else it is an error that says to remove
`src/` to fetch again: an existing clone is never deleted or overwritten.
Otherwise all three stamps are removed, `src.partial/` is removed if
present, and

```
git -c advice.detachedHead=false clone --quiet --depth 1 --branch <tag> -- <url> <dir>/src.partial
```

runs in `<root>/<name>/`; then `HEAD` is checked against the tag as above,
`src.partial/` is renamed to `src/`, and the stamp is written.

**configure.** Runs fetch first (a no-op when present), then needs
`cmake`, `make`, and the two compilers on `PATH`, each resolved to its
absolute path. `cmake` and `make` run in the build environment of §6.5
check 5 (`TMPDIR` under the corpus directory), so a corpus and a copy of
it are configured in the same environment. The CMake arguments are, in
order:

```
--fresh -S <src>[/<source_subdir>] -B <build> -G "Unix Makefiles"
-DCMAKE_BUILD_TYPE=<build_type> -DCMAKE_C_COMPILER=<cc path>
-DCMAKE_CXX_COMPILER=<cxx path> -DCMAKE_CXX_STANDARD=<cxx_std>
-DCMAKE_EXPORT_COMPILE_COMMANDS=ON <configure…>
```

If the configure stamp is current and the database exists, cmake does not
run. Otherwise the configure and generate stamps are removed, cmake runs in
`build/`, and the stamp is written if it succeeded and wrote the database.

Then the **generate step**: every `generate` target must be a target of
the configured build (§8.6), and every `<target>:<file>` file must have a
rule (a line `<file>:`) in its target's `build.make`, else an error before
anything is built. If the generate stamp is current nothing is built;
otherwise `make <targets…>` (the plain entries, if any) and then, per
`<target>:<file>` entry in order, `make -f <dir>/build.make <file>` run in
`build/`. xtask passes no `-j`. The fifo word of the build environment
bounds make (one job without it). Then the generated check (§8.6) runs,
whether or not make ran. If the check fails, the generate stamp is
removed and configure fails. Otherwise, if make ran, the stamp is
written. Configure prints the number of generated files checked and
the number of database entries (the objects of its top-level JSON
array; anything else is an error).

**status.** Runs nothing; prints `corpus`, `directory`, `source` (present
at the stamped commit, present but not stamped for this pin, or absent),
`build` (configured when a configure stamp exists for the stamped commit),
`database` (path and entries, unreadable, or absent) and `generated`
(`done (<n> targets)` when the generate stamp is current for the configure
stamp and the row's targets, else `not done`). Whether the configure stamp
matches the row is not checked by `status`, since the compilers' paths are
part of it; `configure` is the check.

**path.** Prints `<root>/<name>`; with `--db`, the database's path, and
exits 1 if it does not exist.

**list.** A table `name kiln tag url`, columns padded as in §4.

A wrong argument count, an unknown command or option is a usage error
(exit 2). An unknown corpus is an error naming the known ones.

A step's tool is looked up on `PATH` (absolute directories only, an
executable regular file). A missing one fails with the single line
``xtask corpus: `<tool>` is not on PATH: run scripts/provision.sh --full
(nothing is installed by xtask)``. A command that fails prints the last 20
lines of its log, each prefixed `  | `, and fails with
`<command> failed (<status>); the log is <path>`.

Progress lines (on stdout) say what each step did and how long it took.

### 8.4 Stamps

A stamp is a text file whose first line is `slip-corpus-stamp 1`, written
to `<stamp>.tmp` and renamed. A stamp is current when its bytes are exactly
what the step would write now:

- fetch: `step fetch`, `url <url>`, `tag <tag>`, `commit <sha>` (the commit
  read back from the stamp itself, so a changed `url` or `tag` makes it
  stale);
- configure: `step configure`, `commit <sha>`, then `arg <a>` for every
  CMake argument of §8.3 in order (so the compilers' resolved paths, the
  directories and every `configure` value are part of it);
- generate: `step generate`, every line of the configure stamp after its
  first prefixed `configured `, then `target <t>` per target in order.

So an unchanged row is a no-op, a changed configuration runs cmake and the
generate step, and a changed target list runs only the generate step. A
step that runs removes the stamps after it before it starts.

### 8.5 Lock

`fetch` and `configure` hold `<root>/<name>/lock` (created exclusively,
holding the process id) while they run, and remove it when they end,
successfully or not. If it exists and `/proc/<pid>` exists (or the pid
cannot be read, or there is no `/proc`), the command fails naming the
holder; a lock whose process is gone is taken over. `status`, `path` and
`list` take no lock. (`flock` is not used: on this host's bind-mounted
workspace it does not exclude.)

### 8.6 The generated check

Read from the configured "Unix Makefiles" tree:

- `CMakeFiles/Makefile2` maps a target name `t` to its rule directory by
  the lines `t: <dir>/rule` (`<dir>` ending `.dir`, `t` without `/`), and
  gives target dependencies by the lines `<dir>/all: <dir'>/all`;
- `<dir>/build.make` lists what building the target makes by the lines
  `t: <file>…`.

Recipe lines (tab-indented), comments and blank lines are ignored. The
files a list of targets **promise** are, over the targets and every target
they depend on transitively, each `<file>` of a `t: <file>` line that is not
under a `CMakeFiles` directory and whose extension is one of `inc`, `def`,
`h`, `hpp`, `hh`, `hxx`, `gen`; plus the file of each `<target>:<file>`
entry. Relative paths are relative to `build/`.
Every promised file must exist after the generate step. A failure lists up
to 20 missing paths and fails with
`<m> of the <n> generated files the generate targets promise are missing`.

### 8.7 The `llvm` corpus

`llvm` is Kiln's `llvm_project` row (llvm-project, tag `llvmorg-19.1.7`,
source directory `llvm`) configured as Release, C++17, with `clang-19` and
`clang++-19`, `LLVM_ENABLE_PROJECTS=clang`, `LLVM_TARGETS_TO_BUILD=X86;AArch64`,
tests included, benchmarks and examples excluded, and the optional host
libraries (zlib, zstd, libxml2, libedit, libpfm) off so the configuration
does not depend on what the host has installed.

Its `generate` list covers every target of the configured tree whose
`build.make` lists generated files as its own outputs (the §8.6 rule),
except the four that copy clang's builtin headers into the build tree
(`clang-resource-headers`, `arm-resource-headers`,
`arm-common-resource-headers`, `aarch64-resource-headers`): no translation
unit includes those copies through the build tree (no database command
names `lib/clang/19/include`). It names the umbrella targets
(`intrinsics_gen`, `omp_gen`, `acc_gen`, `vt_gen`, `llvm_vcsrevision_h`,
the three `…TargetParserTableGen`, `X86CommonTableGen`,
`AArch64CommonTableGen`, `clang-tablegen-targets`) and every generator
target they do not reach through `Makefile2`. One generated file,
`tools/clang/lib/Basic/VCSVersion.inc`, is a source of the library target
`obj.clangBasic` rather than the output of a target of its own, hence the
entry `obj.clangBasic:tools/clang/lib/Basic/VCSVersion.inc`.

What a parse of it finds, and why (`bench/baselines/llvm.json` holds the
counts):

- The database has 4069 entries and the plan 4061 observers, none
  excluded (`expected_excluded` is empty for `llvm`): eight files (seven
  of `llvm/utils/TableGen`, and
  `clang/tools/clang-fuzzer/DummyClangFuzzer.cpp`) are each compiled twice
  with one command, and each pair is one observer (`spec/cdb.md` §7).
- Two units are `diagnosed`, and clang 19 rejects them with the same
  error at the same place: `clang/tools/clang-fuzzer/ClangFuzzer.cpp` and
  `clang/tools/clang-fuzzer/ClangObjectiveCFuzzer.cpp` name `uint8_t`
  without including a header that declares it (no target of the
  configuration builds them). These two units are `llvm`'s
  `expected_unparsed` list in `bench/corpora.toml` for `corpus rename`'s
  `coverage` check (§6.5).
- With Kiln at `62d190007`, nineteen units were `failed`: the front end
  panicked in three defects of Kiln's constant evaluator. Six were the two
  of `docs/requests/KD1-oven-panics-llvm.md`; thirteen (eleven of
  `llvm/lib/DWARFLinker/Parallel`, two unit tests) include
  `llvm/ADT/ConcurrentHashtable.h`, whose parenthesised `std::min` call
  as a shift count panicked a fast path Kiln added between Slip's two pins
  (`docs/requests/KD2-oven-minmax-paren.md`). Kiln's `main` fixed both
  (`83566cc47`, WP-044). With Kiln at `913a490bb` (WP-101) none is
  `failed`: 4059 `ok` and the 2 `diagnosed` above.
- Slip's Kiln pin is `49015a109` (Kiln `release/1.4` RC#3; the `v1.4.0`
  tag differs from it in docs only) since WP-218 merge round 2 (PCH
  format 213, module image format 116; `76435783a` from WP-218, PCH 212;
  `fba458ceb` from PR #61,
  PCH 205 and image 113; `fd3b10ed0` from WP-191; `040bc36bf` from WP-173,
  `60fb5ab9d` from WP-163, `4a83f6e3c` from WP-066). Since WP-173 fix round
  1, `tool_kiln` embeds the 9-hex submodule pin (`1.4.0+49015a109`), so plans produced at different
  Kiln pins have distinct plan ids and Slip refuses plans and map runs from
  another pin (naming both Kiln identities).
  The numbers of this section are as of `913a490bb`: no corpus run has
  been made at any later pin, so they are not yet its numbers.
- From WP-156 fix round 3 every digested parse records Kiln's
  written-reference table (`spec/digest.md` §2.4, L0), about +10% parse
  time and +37% peak memory by Kiln's figure. `bench/baselines/llvm.json`
  is not yet re-measured with it: the coordinator measures it after
  WP-156 merges.
- The counts of `bench/baselines/llvm.json` are those of the map task
  (WP-050: the parse task and the semantic digest's walk, `spec/model.md`
  §8.5) at `913a490bb`, so they hold the `digest.*` counters of every
  `ok` shard. Against the parse-only run at `62d190007`, `inputs.files`
  rose by 9730, `inputs.bytes` by 152 341 114 and `pp.tokens` by
  14 471 506: the nineteen units that now parse are counted (whether
  any other unit's inputs moved with the pin was not compared).
- Before the pin moved, the parse task on Kiln's front-end entry (WP-025)
  gave every unit that was not `failed` the shard the dependency-file flow
  of WP-010 gave it at `4bfd999da`: 4040 `ok` and 2 `diagnosed` shards
  with the same outcome and the same inputs, entry for entry.

## 9. Corpus invariants

The two invariants of `docs/design/06-engineering-plan.md` §3, as far as
M1 can state them: there is no transform yet, so "the identity transform
gives zero edits" is "the identity image verifies with nothing declared".

```
cargo xtask invariants a <corpus> [--slip <path>] [--only <substring>]… [--limit <n>] [-j <n>]
cargo xtask invariants b <corpus> [--slip <path>] [--only <substring>]… [--limit <n>] [-j <n>]
```

- The corpus must be configured (§8.3); otherwise the command fails with
  one line saying to run `cargo xtask corpus configure <corpus>`.
- `--slip` is the `slip` executable. Without it, xtask runs
  `cargo build --release --package slip_cli --bin slip --message-format=json-render-diagnostics`
  (passing `$CARGO_TARGET_DIR` when set and non-empty, else unsetting it so
  cargo's own configuration decides the target directory) and uses the
  canonicalized `executable` path reported by cargo's `compiler-artifact` JSON
  message (`docs/wp/WP-258.md`).
- `--only`, `--limit` and `-j` are passed to `slip` unchanged. A run over
  a selection says so in its last line (`… (selection)`), and is not the
  invariant on the corpus.
- `slip` runs with the inherited environment and standard error; its
  standard output is read. A `slip` status other than 0, 1 or (for
  `verify`) 4 fails the command with the status.
- Exit status: 0 when the invariant holds, 1 when it does not, 2 for a
  usage error.

### 9.1 Invariant (a): parsing twice gives equal shards

`invariants a` makes two stores, `stores/a1` and `stores/a2` under the
corpus directory (each removed first if it exists, by walking it: xtask
deletes nothing outside the corpus directory), and in each runs
`slip parse --db <database> --store <store>` with the options above. The
two plans must have one id. It then reads the latest map run record of
each store and, for every observer of the plan that was selected, the
`shard` of its last `Job` entry (`spec/model.md` §9) and that shard's
status.

An observer is **equal** when both runs wrote a shard, neither is
`failed`, and the two content ids are equal: the whole shard, so the
outcome, the inputs, the counters and the `digests`. It is **failed in
both** when both shards are `failed` (nothing about a failed observer is
deterministic; it is counted and not compared). Anything else is
**different**.

```
invariant a <corpus>
plan <plan id>
observers <n>
equal <n>
failed_both <n>
different <n>
  <main file>: <status 1> <shard id 1> | <status 2> <shard id 2>       at most 50, in plan order
run <path of the first run record>
run <path of the second run record>
invariant a: holds                              or: FAILED (<n> observer(s) differ)
```

The invariant holds when `different` is 0 and at least one observer is
selected (over none it ends `FAILED (no observer selected)`;
`spec/landed/harness/WP-051.md` has the forms of a `different` line's
sides and the other rules of the run). It does not need a single
determinate unit: an indeterminate unit has a digest and a flag like any
other, and both must come out the same twice.

### 9.2 Invariant (b): the identity verifies

`invariants b` uses `stores/a1` if it holds a map run of the corpus's
plan made by this `slip` (the run record's `tool_slip` and `tool_kiln`
are those of `slip --version`), and otherwise makes it as §9.1 does. It
then runs

```
slip verify --plan <plan id> --store <store> --round 0 --report <corpus dir>/stores/b.json
```

with the options above: the identity image, nothing declared
(`spec/verify.md` §2, §5.1). From the report and the map run it prints

```
invariant b <corpus>
plan <plan id>
observers <n>                       selected
map_ok <n>                          of them, with an `ok` map shard
verified <n>
indeterminate_only <n>              mismatch, every finding indeterminate (spec/verify.md §7)
different <n>                       mismatch with another finding
not_parsed <n>
unverifiable <n>
failed <n>                          of the map_ok observers
never_parsed <n>                    not counted against the invariant
  <state>: <main file>: <message>   every map_ok observer not verified, at most 50, in plan order
run <path of the verify run record>
report <path>
invariant b: holds                              or: FAILED (<n> of <map_ok> observer(s) not verified)
```

The invariant holds when every selected observer whose map shard is `ok`
is `verified`, and there is at least one (with none it ends
`FAILED (no observer with an ok map shard)`). An observer that is `indeterminate_only` is not verified
and counts against it: (b) cannot hold on a corpus that has an
indeterminate unit, which is the form `digest.md` §10 gives the same
requirement. `different` above 0 is a defect of the walk (two parses of
one tree disagree, which (a) would also show) or a tree that changed
between the two phases (then G2 makes it `unverifiable`).

**At M1's exit** (`docs/design/06-engineering-plan.md` §5) both
invariants hold on the LLVM corpus, the whole plan, with no selection:

- (b) is clean: every `map_ok` observer is `verified`. There is no list
  of excepted observers and no list of excepted causes.
- So no unit of the corpus is indeterminate. A cause the corpus run shows
  (`digest.indeterminate.<cause>`, `digest.cause.*`, §9.3) is removed
  from the walk, whichever it is: `pending` by the package that writes
  the area, `unsupported` and `unaccounted` by a row of
  `spec/digest-kinds.md` and its code, `collision` by the key. A cause
  that is not removed keeps the exit waiting; it is not waived.
- "The corpora" of M1's exit is the LLVM corpus (the row `llvm` of
  `bench/corpora.toml`). A libc++ corpus is not M1's ("Open questions").

### 9.3 What a corpus run records

A map run of a corpus with digests is measured with the commands of §7:
`perf summarize` prints wall and CPU time, the peak resident sizes, and
every counter summed, which now includes `digest.*`
(`spec/model.md` §8.5): units, groups, bytes hashed, indeterminate units,
indeterminate keys by cause (`digest.indeterminate.<cause>`) and by cause
text (`digest.cause.*`). `digest.cause.unaccounted.walk.depth` is the
number of keys the walk's depth bound cut off.

- The **map overhead** of a corpus is the ratio of `cpu_s` of a map run
  with digests to `cpu_s` of the baseline that was recorded without them,
  both on one host, and the same ratio for `peak_rss_max` and
  `peak_rss_p50`. It is recorded where the run is recorded
  (`spec/landed/harness/`); the budget of
  `docs/design/06-engineering-plan.md` §4 is set from the first.
- The baseline of the corpus (§7.3) is recorded again from a map run with
  digests: its `counters` then hold every `digest.*` counter, compared
  exactly from then on. A change of the walk changes them; the commit
  that does says why.
- **The walk's stack.** `slip_digest::STACK_SIZE` must hold the walk's
  recursion bound with the margin its test asserts
  (`expr::tests::frames_fit_the_stack`) in the profile `slip` is shipped
  in: the test is run with `cargo test --release -p slip_digest --lib
  frames_fit_the_stack` and its figures recorded beside the debug ones.
  The gate's `kiln` step runs it in the test profile only.

### 9.4 Interface

`xtask::invariants`, with the helper `xtask::slip_run` that §10 shares:

```rust
// slip_run
pub fn find_slip(repo: &Path, given: Option<&Path>, target_dir: Option<&OsStr>) -> Result<PathBuf, String>;
pub struct Ran { pub status: i32, pub stdout: String }
pub fn run(slip: &Path, args: &[OsString]) -> Result<Ran, String>;
pub fn line<'a>(stdout: &'a str, key: &str) -> Option<&'a str>;       // the rest of the line `<key> …`
pub fn remove_tree(under: &Path, dir: &Path) -> Result<(), String>;   // refuses a `dir` not under `under`

// invariants
pub struct A { pub observers: u64, pub equal: u64, pub failed_both: u64, pub different: Vec<Different> }
pub fn compare_runs(plan: &Plan, first: &Loaded, second: &Loaded, selected: &[Digest]) -> A;
pub struct B { /* the numbers of §9.2 */ }
pub fn check_identity(map: &Loaded, report: &json::Value) -> Result<B, String>;
pub fn main(repo: &Path, args: &[String]) -> ExitCode;
```

`compare_runs` and `check_identity` are pure, so that the tests need no
`slip` and no corpus.

### 9.5 Census: causes of indeterminate units

```
cargo xtask census <corpus> [--slip <path>] [--only <substring>]… [--limit <n>] [-j <n>] [--store <dir>]
```

Counts indeterminate keys, unparsed observers, and unclean non-`ok` shards
over a configured corpus before a run that needs `verified`
(`docs/demos/demo-2.md` §1, §6.5). Locating `slip`, checking that `<corpus>`
is configured, and applying `--only`, `--limit` and `-j` follow §9.

- **Store and reuse.** Default store: `<corpus dir>/stores/census` for a
  full-corpus run, or `<corpus dir>/stores/census-<hex16>` when `--only` or
  `--limit` is given without `--store`, where `<hex16>` is the first 16
  lowercase hex digits of `content_digest` over the compact JSON
  `{"only":[...],"limit":...}`. Giving a selection its own default store
  leaves a full-corpus `<corpus dir>/stores/census` untouched and lets
  repeated runs of the same selection reuse their own store. `--store <dir>`
  overrides the default store for either kind of run.

  The command reads `<store>/census.json` and reuses the newest round-0 map
  run of the corpus's current plan in `<store>` without running `slip parse`
  only when all of the following match:
  1. `format` is `"slip.census.v1"` and `census.json` parses cleanly;
  2. `slip_digest` equals the content digest (`slip_model::hash::content_digest`)
     of the `slip` executable's bytes — after a `slip` rebuild, incurring
     one extra full map parse is **correct**, because a census belongs to
     its binary (different binary bytes can walk or classify units
     differently even with the same `--version` string);
  3. `tool_slip` and `tool_kiln` match `slip --version` and the run record;
  4. `kiln_pin` matches the repository's `kiln` submodule `HEAD` (or the
     corpus row's tag when no `kiln` git checkout exists);
  5. `selection.only` and `selection.limit` match the current arguments;
  6. `plan` matches `slip plan --db <database> --store <store>`;
  7. the newest map run of `plan` in `<store>` is the exact run recorded in
     `census.json` (`run`), is round 0, has no missing shards, and covers
     the exact selected observer set (so a newer run written into the store
     by another `slip` with the same `--version` string is never accepted);
  8. every reused shard records both positive `inputs` (`Some`) and negative
     inputs (`negatives: Some`, `spec/model.md` §8.6) — missing either fails
     closed — every recorded positive input file still exists on disk as a
     regular file with the exact recorded size and content digest, and every
     recorded negative path is still confirmed absent on disk
     (`symlink_metadata` returns `NotFound`, so any newly created file,
     directory, dangling symlink, or unreadable entry invalidates reuse).
  When any check fails (or when in doubt), `slip parse` runs afresh. An
  existing non-reusable `<store>` is removed (via `slip_run::remove_tree`)
  **only** if it is the current run's default store
  (`<corpus dir>/stores/census` for full runs, or
  `<corpus dir>/stores/census-<hex16>` for a selection) or a direct child
  directory of `<corpus dir>/stores/` containing a regular `census.json`
  file; for any other existing path (including `<corpus dir>/src`, a sibling
  store without `census.json`, a nested subdirectory under `stores/`, or a
  path outside `<corpus dir>`), the command refuses with exit status 2
  without deleting anything.
- **Aggregation.** Each selected observer's map shard is read from the store
  through `perf::load` and verified against the run record via
  `invariants::side`.
  - For each `ok` shard with `digests` present: every non-zero
    `digest.indeterminate.<cause>` counter (including `pending.<area>` and
    any other dotted sub-cause) is summed into `causes` (keys, observers
    with at least one, and the first 5 such observers sorted by main file
    path bytes), and every non-zero `digest.cause.<cause>.<word>` counter
    is summed into `cause_texts` (keys and observers). To avoid
    double-counting dotted sub-causes alongside their top-level parent
    (such as `pending` and `pending.<area>`), total `indeterminate_keys`
    sums top-level `digest.indeterminate.<cause>` counters plus any dotted
    `digest.indeterminate.<parent>.<sub>` counter whose `<parent>` is absent
    in that shard, taking `max` with `digest.indeterminate` when present.
  - An `ok` map shard with `digests` absent (`spec/verify.md` §5.3 P3) is
    counted in `not_ok` under status `no_digests` and makes the census
    unclean.
  - `diagnosed` and `rejected` shards (unparsed observers) are counted in
    `unparsed` and grouped in `unparsed_by_status` (`diagnosed`,
    `rejected`); they are listed with their counts and noted in the last
    line, but do **not** make the census unclean (`corpus rename` passes
    `--allow-unparsed`, and unparsed coverage is a separate check).
  - `failed` shards and missing/mismatched shards (`NoJob`, `NoShard`,
    `Absent`, `Other`, grouped as `incomplete`) are counted in `not_ok` and
    `not_ok_by_status` and make the census unclean.
- **Cleanliness.** A census is clean iff `observers > 0`, `not_ok == 0`,
  `indeterminate_keys == 0`, `indeterminate_observers == 0`, and
  `causes.is_empty()`.
- **Output.** Standard output prints `census <corpus>`, `plan <id>`,
  `observers`, `omitted` (printed when `--only` or `--limit` was given: the
  count of plan entries left out by the selection), `ok`, `unparsed` (and
  per-status counts), `not_ok` (and per-status counts),
  `indeterminate_keys`, `indeterminate_observers`, `causes` (sorted by keys
  descending, name ascending; up to 5 observer paths each), `cause_texts`
  (keys descending, name ascending), `run <path>`, `json <path>`, and the
  last line:
  - `census: clean (<n> observers)` when clean and `unparsed == 0`, or
    `census: clean (<n> observers; <u> unparsed (not counted))` when clean
    and `unparsed > 0`;
  - `census: <k> indeterminate keys in <m> of <n> observers, <c> causes; <f> not ok`
    when not clean (with `; <u> unparsed (not counted)` before any selection
    suffix when `unparsed > 0`, or `(no observer selected)` when `n == 0`);
  - suffixed with ` (selection)` when `--only` or `--limit` was given.
- **JSON (`<store>/census.json`).** Written atomically (`census.json.tmp`
  renamed into place) with top-level keys `format` (`"slip.census.v1"`),
  `corpus`, `plan`, `run`, `tool_slip`, `tool_kiln`, `kiln_pin`,
  `slip_digest`, `selection` (`only`, `limit`), `clean`, `observers`,
  `omitted`, `ok`, `unparsed`, `unparsed_by_status`, `not_ok`,
  `not_ok_by_status`, `indeterminate_keys`, `indeterminate_observers`,
  `causes` (array of `{cause, keys, observers, sample_observers}`), and
  `cause_texts` (array of `{name, keys, observers}`).
- **Exit status:** `0` clean, `1` not clean, `2` for any command or usage
  error.

### 9.6 Invariant (c): Rule U's two walks agree

An observer that Rule U makes `unchanged` (`spec/verify.md` §5.5) read
no overlay file, and no rule matched a key of it: its job walks the same
bytes with the same command under what is, for it, the empty table, as
its map parse did. Its two walks therefore have equal group sums. The
run report counts the observers for which they do not
(`verify.unchanged.walks_differ`, in the report's `identical` member and
the `identical:` line of `slip check` and `slip rename`, `spec/edits.md`
§10.5), and names each. The count must be 0 on every run, corpus runs
included; a count not 0 is a determinism defect of Kiln or of the walk,
reported with the observers it names. It does not change the observer's
state: Rule U's soundness rests on the identity check, not on the walks.

## 10. Demo 1

The first demonstration of the trusted base on real code: a correct
mechanical change to headers that every translation unit of a library
shares is **verified**, and each of a catalogue of small wrong edits to
the same code is **found**, with the entity, the file and the line.

```
cargo xtask demo 1 [--slip <path>] [-j <n>] [--case <name>]… [--keep]
```

It is scripted and repeatable: the inputs are committed, the corpus is
pinned (§8), every step is a `slip` command a person could type, and two
runs print the same table up to the times.

### 10.1 Inputs

`bench/demo1/`:

```
demo.toml             corpus, roots, selection
cases/<nn>-<name>/    one directory per case, run in the order of their names
  edit.txt            the edit, as below; absent for the control
  base                optional: the name of a case whose tree this one starts from
  declared.txt        the declared changes (spec/verify.md §2.3); may be absent (nothing declared)
  observers           optional: the observers in which this case's names are resolved, one `--only`
                      substring per line (for `slip declare` and `slip units`); default: the first selected
  expect.txt          what the case must give, as below
  README.md           what the edit is and why it is right, or wrong
```

`demo.toml` (read with the line reader of the lints): `corpus` (a row of
`bench/corpora.toml`), `roots` (an array of directories relative to the
corpus's `src/`: the subject roots), `only` (an array of substrings: the
selection, the `--only` of every `slip` run).

**`edit.txt`** is a list of exact replacements, so that an edit is small,
reviewable and fails loudly when the corpus is not the one it was written
for:

```
file <path relative to src/>
replace [all]
<lines of old text>
with
<lines of new text>
end
create <path relative to src/>
<lines of the file>
end
```

A `replace` applies to the `file` line above it; its old text must occur
in the file exactly once, or at least once with `all`; texts are compared
as bytes and end at the line before `with` or `end` (so a text cannot
hold a line that is exactly `with` or `end`; no edit of the catalogue
needs one). A path that leaves the roots, a `file` that does not exist, a
`create` of one that does, an old text not found or found twice, and an
`edit.txt` with no entry are errors that name the line.

**`expect.txt`** is one line: `verified`, or `mismatch` followed by the
findings the case must have, one per further line:

```
mismatch
  changed llvm::StringRef::find(char, unsigned long) const @ llvm/include/llvm/ADT/StringRef.h:282
  changed <name> @ <file>:<line>
```

A finding line is a kind (`changed`, `removed`, `added` or
`derived_changed`), a unit name, and optionally ` @ ` and a file relative
to `src/` with a line. The **image of a line** is the post-image for
`added` and the pre-image otherwise. A line is

- **found** when the report has a finding group (`spec/verify.md` §7.1)
  of that kind and name and, where a place is given, the group's
  `where.post` (for `removed`: `where.pre`) is that file and line;
  **found, no place** when the group has no `where` (localisation is not
  there yet);
- **wrong place** when the group has a `where` and it is another file or
  line;
- **blocked** when there is no such group and `slip units` shows, in the
  line's image and the case's `observers`, a unit of that name with the
  indeterminate flag: the walk could not digest the unit, so the edit
  cannot be shown to have changed it, and the report has it as
  `indeterminate`;
- **missing** otherwise: the unit was digested in full and the wrong edit
  went through.

### 10.2 The cases

The subset is the translation units of `llvm/lib/Support/` in the `llvm`
corpus (151 observers on the pin of `bench/corpora.toml`); the one
subject root is `llvm`. Every
header named below is included by most of them.

| Case | What is edited | Declared | Expect |
|---|---|---|---|
| `00-control` | nothing: the post-image is a copy | — | `verified` |
| `01-relocate` | the namespace `llvm::hashing::detail` is renamed `llvm::hashing::impl`: both blocks of `llvm/include/llvm/ADT/Hashing.h`, and every use in `llvm/` (`Hashing.h`, `StableHashing.h`, `lib/IR/StructuralHash.cpp`, `unittests/ADT/HashingTest.cpp`) | `relocate llvm::hashing::detail => llvm::hashing :: impl` | `verified` |
| `02-default-argument` | `StringRef::find(char C, size_t From = 0)` gets the default `1` | — | `mismatch`: `changed` the member at its line (a caller that relies on the default is not a finding: `pitfalls.md` E10) |
| `03-overload` | `StringRef` gains `bool starts_with(const char *) const`, which a call with a string literal now prefers to `starts_with(StringRef)` | `created` the new member | `mismatch`: `changed` one named caller in `lib/Support`, at the call |
| `04-adl` | a function template of the name of an `llvm::sys::path` function, taking `StringRef` exactly, is added to namespace `llvm`; a call in `lib/Support/Path.cpp` that converted a `StringRef` to `const Twine &` now reaches it through argument-dependent lookup | `created` the template | `mismatch`: `changed` the caller in `Path.cpp`, at the call |
| `05-shadow` | a declaration inserted in a function body of one `lib/Support` file gives a name used later in that body another meaning (the pattern of `spec/pitfalls.md` E12) | — | `mismatch`: `changed` that function, at the use |
| `06-relocate-and-change` | `01-relocate` (`base`), and one constant inside the relocated namespace changed | as `01-relocate` | `mismatch`: `changed` the unit that holds the constant, under its **old** name, at its line in the post-image |
| `07-relocate-undeclared` | `01-relocate` (`base`), nothing declared | — | `mismatch`: `removed llvm::hashing::detail` and `added llvm::hashing::impl` among others |

- Cases 02 to 05 are the hazards of the brief: a changed default
  argument, an overload that now wins, argument-dependent lookup, a name
  that now finds another entity. 06 is the reason the tool exists: a
  semantic change riding on a mechanical one. 07 shows that the declared
  changes are not taken on trust in either direction.
- Every wrong edit must be **silent**: the tree parses for every selected
  observer. A case one of whose observers is `not_parsed` fails. The
  package that writes the cases also compiles each tree's affected
  translation units with the corpus's compiler and records that in the
  case's `README.md` (tier T2).
- The hazards are fixed; the exact sites are what the package finds to be
  silent on this pin. A site that cannot be made silent is replaced by
  another of the same hazard, and this table is amended with it.
- A wrong edit's `created` line exempts only the added entity. The
  finding the case expects is on a unit nobody declared.

### 10.3 The run

In the corpus directory, under `demo1/` (removed first; `--keep` leaves
the trees of a finished run in place, otherwise they are removed at the
end and the reports stay):

1. `slip plan --db <database> --store demo1/store`, then
   `slip parse --plan <id>` with the selection.
2. From the map run: the selected observers `s`; those whose map shard
   is `ok` and has `digest.indeterminate` 0, `d` (the **determinate**
   observers); and the sums of `digest.units` and `digest.indeterminate`
   over the selection. Every verify run is over the whole selection: an
   observer with an indeterminate unit cannot be `verified`
   (`spec/verify.md` §4.1), and the demo shows that rather than hide it.
3. For each case, in order, with round `k` = its position:
   - the tree `demo1/trees/<case>/<root>` is made for every root, from
     the pristine root or from the `base` case's tree, as §11.3 says:
     what `edit.txt` writes is computed first; every file it writes is
     **created as a new file** (never a link, never opened for writing
     in place), every other file is a hard link to the file it comes
     from (a copy where linking fails), and every written file is read
     back and compared;
   - if `declared.txt` has a line: `slip declare --plan <id> --from
     declared.txt --out demo1/<case>.decl --owned <src>/<root> --root
     <src>/<root> --post <tree>` (one `--owned` for every root of the
     demo) with the case's `observers`;
   - `slip verify --plan <id> --round <k> --root … --post … [--declared
     …] --findings 100000 --locate 1024 --report demo1/<case>.json`, with
     the selection;
   - for a case with finding lines that are not found: `slip units`, with
     the same image and the case's `observers`, once without and once
     with `--post-image`, for the indeterminate flags;
   - the report is checked against `expect.txt` (below).
4. Last, every pristine file an edit touched is hashed and compared with
   its hash before the run; a difference is an error of the demo (an edit
   went through a link).

**The result of a case.** No result is given when an observer is
`not_parsed`, `unverifiable`, `never_parsed` or `failed`: the case is
then `ERROR` (the edit is not silent, or the run is broken).

| `expect.txt` | Result | When |
|---|---|---|
| `verified` | `verified` | the run's verdict is `verified` |
| | `clean` | every observer is `verified`, or `mismatch` with only `indeterminate` and `derived_indeterminate` findings (`indeterminate_only`, `spec/verify.md` §7): no unit that was digested differs, and the run is not verified |
| | `DIFFERENT` | an observer has another finding |
| `mismatch` | `found` | every line is found, and the run's verdict is `not_verified` |
| | `partly` | no line is missing or at a wrong place, and at least one is blocked or found with no place |
| | `MISSED` | a line is missing or at a wrong place; or the run's verdict is `verified` |

`demo 1: ok` admits no `blocked` line and no line found without its
place: one of either makes its case `partly` and the run `PARTIAL`. The
latitude of a blocked line (a name several units share is blocked if any
of them is indeterminate, §10.1) exists in the `PARTIAL` form only.

Standard output:

```
demo 1: <corpus> <pin>, <s> observers, <d> determinate, units <n> indeterminate <m>
map         wall_s <s> cpu_s <s> peak_rss_max <bytes>
<case>      <result>  observers verified <v> indeterminate_only <i> other <o>  units <n> indeterminate <m>
            findings <groups not indeterminate>  reparsed <n>  wall_s <s> cpu_s <s> peak_rss_max <bytes>
  found    <finding line>                                one per finding line of expect.txt:
  no-place <finding line>                                found, no place
  blocked  <finding line>: <cause, from the report's indeterminate group of that name if it has one>
  MISSING  <finding line>
  WRONG    <finding line>: at <file>:<line>
  pre  <file>:<line>:<column> <node> <what>              the `where` of each found finding
  post <file>:<line>:<column> <node> <what>
  <kind> <name> observers <n>                            DIFFERENT: its first ten groups that are not indeterminate
indeterminate <cause counter> <n>                        if m is not 0: the summed `digest.indeterminate.*` and the
                                                         ten largest `digest.cause.*` of the map run
demo 1: ok                       every case `verified` or `found`
     or: PARTIAL (<n> clean, <n> partly)                 no case DIFFERENT, MISSED or ERROR
     or: FAILED (<cases>)
```

The times and sizes are those of the run record of each `slip` run
(§7.1); `units` and `indeterminate` of a case are the sums of
`digest.units` and `digest.indeterminate` over its verify shards (the
post-image), and `reparsed` the sum of `verify.reparsed`. The same
numbers, the plan id, the tool versions and each case's finding groups
that are not indeterminate are written to `demo1/demo1.json`. Exit
status: 0 for `ok`, 4 for `PARTIAL`, 1 for `FAILED`.

### 10.4 What it shows, and what it does not

It may be said of a run that printed `demo 1: ok`:

- for the `s` translation units named, Slip showed that the relocation
  left every entity, type, overload choice and instantiation as it was
  under one declared rule, in the time and memory printed;
- each planted change of meaning was reported, at the entity and line
  printed, and none of the wrong trees was reported verified.

Of a run that printed `PARTIAL`, only this:

- for a `clean` case: of the `n` units of the selection, the `n − m`
  that Slip digests in full are the same in both images under the
  declared rule. The other `m` were not compared, for the causes printed,
  and **the change is not verified**: `slip verify` said so, with exit
  status 1. A unit digested in full says nothing about the units it
  refers to;
- for a `partly` case: the lines printed `found` were found; a `blocked`
  line is a hazard Slip cannot yet show either way, and a `no-place`
  line was found without its line;
- no wrong tree was reported verified.

A `PARTIAL` run is a statement of how far the walk has come, not a
weaker kind of verification. It is the earliest form of the demo, and it
becomes `ok` without any change to the demo when the walk leaves no unit
of the selection indeterminate and localisation has landed.

It may not be said of either that:

- Slip made the edits. They were written by hand; the demo is of
  verification, not of transformation;
- LLVM verifies. The claim is about the selection;
- nothing else can be wrong with an edit that verifies: one front end,
  one configuration, per-observer agreement, generated files and text
  are the limits of `spec/verify.md` §8;
- the catalogue is complete. `spec/pitfalls.md` is the catalogue; these
  are five of its hazards on real code;
- the times are those of a full-corpus run.

### 10.5 Interface

`xtask::demo`:

```rust
pub struct Config { pub corpus: String, pub roots: Vec<String>, pub only: Vec<String> }
pub fn read_config(text: &str) -> Result<Config, String>;
pub enum Entry { Replace { file: String, all: bool, old: Vec<u8>, new: Vec<u8> }, Create { file: String, content: Vec<u8> } }
pub fn read_edit(text: &[u8]) -> Result<Vec<Entry>, String>;                 // errors name the line
pub struct Written { pub path: PathBuf, pub content: Vec<u8>, pub mode: Option<u32> }
pub fn plan_edit(from: &Path, entries: &[Entry]) -> Result<Vec<Written>, String>;   // writes nothing
pub enum Make { Link, Copy }
pub const TREES: Make;                                                       // §11.3
pub trait TreeOps { /* create_dir, hard_link, copy, symlink, write_new, read */ }
pub struct Disk;                                                             // TreeOps on the file system
pub fn build_tree(ops: &mut dyn TreeOps, from: &Path, to: &Path, roots: &[String],
                  written: &[Written], make: Make) -> Result<u64, String>;   // files linked, copied or symlinked
pub fn read_back(ops: &mut dyn TreeOps, to: &Path, written: &[Written]) -> Result<(), String>;
pub enum Expect { Verified, Mismatch(Vec<Wanted>) }
pub struct Wanted { pub kind: String, pub name: String, pub at: Option<(String, u64)> }
pub fn read_expect(text: &str) -> Result<Expect, String>;
/// The names `slip units` printed with the indeterminate flag (spec/exec.md §8.9).
pub fn indeterminate_units(stdout: &str) -> BTreeSet<String>;
pub enum Line { Found, NoPlace, WrongPlace { file: String, line: u64 }, Blocked, Missing }
pub enum CaseResult { Verified, Clean, Different, Found, Partly, Missed, Error(String) }
/// §10.3 "The result of a case"; `pre` and `post` are `indeterminate_units` of the two images.
pub fn check(expect: &Expect, report: &json::Value, src: &Path,
             pre: &BTreeSet<String>, post: &BTreeSet<String>) -> (CaseResult, Vec<Line>);
pub fn main(repo: &Path, args: &[String]) -> ExitCode;
```

## 11. A file system that confuses the names of a hard-linked file

### 11.1 The hazard

On some file systems a file with two names does not keep them apart. On
the workspace's mount (a container bind mount over a host share), with a
file `A` and a hard link `B` to it: unlink `B`, create a new file `B`, and
a read of `A` now and then returns the new `B`'s bytes; rename a new file
over `B`, and a read of `A` returns them almost every time. With `B` a
copy, never a link, no read is wrong. The count is in
`spec/landed/harness/WP-159.md`. The pattern is general: **a name made
again (by create, link or rename) while another name of its old file is
alive** can make that other name read as the new file.

Slip reads what the system gives it and does not work around this in the
product (`spec/edits.md` §10.4 says what a write promises about names).
The harness and the store must not walk into it: Slip's validation must
not depend on a mount behaving.

### 11.2 The probe

```
cargo xtask fscheck <dir> [--rounds <n>] [--row <name>]…
```

Each row repeats a sequence `<n>` times (default 20,000) in a new
directory `<dir>/fscheck.<pid>.<row>`, removed at the end, reusing its
names every seven rounds as a tree made again reuses them, and reads the
names it left with known contents. A **wrong read** is a read that
returns other bytes or fails, or a step of the sequence that fails (a
`create_new` of a name just unlinked that finds it still there); the row
goes on.

| Row | Sequence | Relied on by |
|---|---|---|
| `link-unlink-create` | `B` a link to `A`; `B` unlinked and created again | nothing (the harness's trees before WP-159) |
| `link-rename-over` | `B` a link to `A`; a temporary renamed over `B` | nothing (`--write` refuses a linked file, §11.4) |
| `copy-unlink-create` | `B` a copy of `A`; `B` unlinked and created again | a copied tree |
| `copy-rename-over` | `B` a copy of `A`; a temporary renamed over `B` | the store's publish over an entry, `--write`, `--patch`, `--report` |
| `fresh-beside-links` | a tree of links with one file created fresh in it | the harness's trees (§11.3) |
| `link-read-both` | `B` a link to `A`, read through both | the trees' unedited files, the tests of identity |
| `tmp-again-after-link` | `T` linked to `L` and unlinked; `T` created again | nothing (the store's lock and journal before WP-159) |
| `tmp-again-after-rename` | `T` renamed to `D`; `T` created again | the patch's and a report's temporary, staged names |
| `unique-tmp-link` | `T` linked to `L` and unlinked; `T`'s name never used again | nothing (the store's lock and journal before WP-161) |
| `create-new-read` | `L` created exclusively, written and synced in place, read by name; a claim `C` created exclusively (a name never used again), listed by its directory, removed and no longer listed; `L` read again | the store's lock, its claims and the journal (`spec/exec.md` §2.1) |
| `create-new-xproc` | a claim `C` (a name never used again) created exclusively and a file `J` created exclusively, written and synced (16 MiB every 1,000th round, round 0 among them, a journal of a write of about 100,000 files; 256 KiB every other eighth round, as a journal; else 32 bytes, as a lock), the directory synced; another process (`xtask fscheck-reader`, over a pipe) lists `C` and reads `J` whole; `C` and `J` removed; the other process no longer lists `C`. A reply other than `ok` is a wrong read | the lock's claims seen by other processes, and a journal read whole by the next process (`spec/exec.md` §2.1, `spec/edits.md` §7.3 step 2) |
| `inode-stable` | files created fresh, their device and inode numbers read, read again at once and 2 s later | a test's work directory (§11.5) |

Output: `fscheck: <dir>: <n> rounds per row`, then per row
`<row> rounds <n> wrong <w> <seconds>s  relied on|not relied on: <sequence>`
and, if `w` is not 0, `  first: <name> read <bytes>, not <bytes>` (or
`a step failed: <error>`); last `fscheck: ok`, or
`fscheck: FAILED (<rows>)` naming the relied-on rows with a wrong read
or an error. Exit status 0 for `ok`, 1 for `FAILED` or a `<dir>` that is
not a directory, 2 for a usage error (`--rounds` not a positive integer,
an unknown row or option, a second directory). `--row` runs only the
rows named, in the order of the table.

`inode-stable` creates its files in batches of 1,000 (every other one
written as a temporary and renamed to its name), reads each one's
device and inode numbers as it is made, reads them again when the batch
is made and 2 s later, and removes the batch; a **wrong read** is a
file whose numbers changed (or could not be read), counted once, and
its first is `  first: <name> was <dev>:<ino>, then <dev>:<ino> after
<s>s`. It waits 2 s per batch: 40 s at the default rounds.

The rows not relied on are there to show the hazard; their counts vary
with the load. The second row shows within a few thousand rounds; the
first needs a loaded host and tens of thousands.

### 11.3 What the harness relies on

**A harness never replaces a name that is a hard link.** A tree built from
another (Demo 1's case trees, `crates/slip_cli/tests/names_relocation.rs`)
knows the files its edits write before it is made: every file an edit
writes, or creates, is created as a new file (`create_new`) and is
never a link at any moment; every other file is a hard link to the file
it comes from (`fresh-beside-links`, `link-read-both`), or a copy where
linking fails. After building, every written file is read back and
compared, a check and not the guarantee. Were `fresh-beside-links` not
clean on the mount, the trees would be copied (`demo::Make::Copy`).

### 11.4 Hard links in tests and in the store

A test that needs two names of one file (identity) keeps its hard link
if nothing replaces either name while it reads the other, or the name
replaced gets the same bytes, and says so beside the link. A test that
links only to save a copy copies. The store makes no name again while
another name of its old file is alive (`spec/exec.md` §2.1 "`tmp/`
names"); which of its reads are checked against a digest is
`spec/exec.md` §2.1 "Which reads are checked".

On the workspace mount `unique-tmp-link` is not clean (WP-159): after a
link and the unlink of its source, the new name can read as absent for a
while, never as other bytes. Nothing relies on it: the store's lock and
journal are created exclusively under their own names and written there
(WP-161, `spec/exec.md` §2.1), which is the row `create-new-read` (one
process) and `create-new-xproc` (two), and the store makes no hard link.
These rows are the evidence for the store's assumption (L) (`spec/exec.md`
§2.1), which is about what the processes of one host see; an `fsync` that
the mount does not pass through to the host's disk (a power loss of the
host after a sync returned) is outside (L) and not addressed.

### 11.5 A file system that changes the inode numbers of new files

On the workspace's mount the device and inode numbers of a file just
created change now and then, in bursts: of 4,800 fresh files about 800
had other numbers 2 s later in one run, none in several others, none in
files held open (`spec/landed/harness/WP-162.md`). The front end
identifies a file by these numbers (`kiln_source`: an overlay entry is
keyed when it is added, a file when it is loaded), so a burst between
the two makes the entry miss and the post-image's parse reads the file
from the disk. Slip's guards make that loud (`not_parsed`,
`unverifiable`, `incomplete`; never a wrong `verified`), and a test
fails at random. Row `inode-stable` (§11.2) is the probe; on this mount
it fails now and then, and **one clean run of it does not show that a
directory is safe**: the bursts come and go with the host.

**The rule.** A test's **work directory** (the trees it writes and then
has a front end, `slip` or `slip_apply` read, its stores and databases)
is under `$SLIP_TEST_ROOT` when that variable is set and not empty, and
where it was before otherwise. The value must be an absolute path to a
directory, made if missing; nothing in the repository depends on what
it is. Only work directories move: the build, the target directory and
the `slip` a harness runs stay where they are, and nothing is compiled
under `$SLIP_TEST_ROOT`. A workspace sets it to a directory on a local
file system (its `scripts/env.sh`).

- **`cargo xtask transform`**: the work base is
  `$SLIP_TEST_ROOT/transform/<checkout>/`, `<checkout>` the last
  component of the repository's root (two checkouts never share one),
  else `<target>/transform/`; a test works in `<base>/<area>/<name>/`
  (§6.3), and the line that names a kept directory prints that path.
  A value that is not absolute is `transform: SLIP_TEST_ROOT=<value>: not
  an absolute path`, exit status 1, before any test runs.
- **The crates' tests**: one helper in each crate's `tests/common`
  (`work_root()`, a single file included by each), giving
  `$SLIP_TEST_ROOT/<package>/<test binary>.<pid>.<token>/`, one
  directory per test binary and process, else Cargo's
  `CARGO_TARGET_TMPDIR`. The directory holds a lock on its file `.lock`
  for the life of the process; the first call of a later process of the
  package removes each sibling whose lock is free and that is older than
  10 s, so the root holds the directories of running processes and of
  the last ended ones. Where a lock does not exclude another (the
  workspace's mount) nothing is removed. A test removes what it made as
  it did before; which tests use the helper, and which do not and why,
  is the landed note's list.
- `cargo xtask demo`, `corpus`, `invariants` and `fscheck` take their
  directories from the corpus or the command line and do not read the
  variable.

**The folding root** (`spec/landed/edits/WP-151.md`). A test ABOUT
spelling on a volume that folds case and Unicode normalisation (another
case or normalisation of a path names the same file) needs such a
volume, and `$SLIP_TEST_ROOT` is not one. Its work directory is under
`folding_root()` (beside `work_root()` in `tests/common`, the same
file): `<CARGO_TARGET_TMPDIR>/folding/<package>/<name>/`, `<name>` the
work directory's own when `$SLIP_TEST_ROOT` is set (one per test binary
and process) and swept with it by that directory's lock on the local
file system (a lock on the mount does not exclude); without the
variable, a lock and a sweep of its own as `work_root()`'s. On this
project's host that is the workspace's mount, which folds, and the
hazards above apply there: a fresh file can change inode number, and a
hard link can read another name's content (WP-159). So only these
tests live there, never a hard link, and a test that parses through the
front end only with the evidence that it holds (twenty runs in a row
with no failure of the hazard's shape, `spec/landed/edits/WP-151.md`).
Every such test asks `folding_volume(test)` (or `folding_checked(test)`
for one with a half that runs on either kind): it **fails** when the
source tree's volume folds (the gate's host) and the folding root does
not, and only where no volume folds does it skip, printing one line
with the reason. The guard `s11_5_folding_root` of each crate with
such tests prints which kind each root is, and fails in the same case.

## Tests

- `xtask/tests/lint.rs` — §3: for each lint, a fixture tree that passes and
  one that fails with the expected message.
- `xtask/tests/ci.rs` — §2: step selection, order, output lines, exit status,
  with fake `cargo`; §2.1 slices end to end.
- `xtask/tests/ci_github.rs` — §2.1: `--shard` parsing, the cost table, the
  partition (every item in exactly one slice, a binary or test added later
  too, on synthetic lists and the checked-in table), the `check` scripts on
  fixture artifacts,
  the selection's `--exact` parts, libtest's list format, and the shape of
  `.github/workflows/ci.yml`.
- `xtask/tests/wp.rs` — §4.
- `xtask/tests/jobserver.rs` — §5, over fifos the test makes and holds
  open: `status` (tokens left in place), `refill` short, full and above
  `<n>`, `<n>` from `$SLIP_JOBS` and the default, fifo precedence
  `--fifo` > `MAKEFLAGS` > `$SLIP_JOBSERVER_FIFO` (and the descriptor form
  falling through), the default resolved without opening it, `<n>` precedence, bad
  `<n>` from either source, a missing path, a regular file and a directory,
  a character device (refused with nothing taken), `SLIP_JOBSERVER_STRICT`
  (`spec/exec.md` §3), the usage errors, and the executable with the host's
  variables cleared.
- `xtask/tests/perf.rs` — §7, over stores the test writes (plan, shards,
  run record built with `slip_model`), with golden output in
  `xtask/tests/golden/perf/`: path shapes, records disagreeing with their
  path, every counter row, a missing shard, a shard of another observer,
  phase or round, an invalid shard, overflow, counter-name collision, an
  observer not in the plan, percentiles and measured over 0, 1, 2, 100 and
  101 jobs, seconds rounding, summary goldens of a full and a cancelled run
  with ties, efficiency `-`, the ten entry limit and escaped paths, two
  records through the executable, the baseline golden, partial coverage
  refused, `record` then `check`, every kind of check difference, malformed
  baselines, and the executable's usage, unknown-corpus and
  unreadable-record errors.
- `crates/slip_cli/tests/transform_conformance.rs` — §6.7.1: every case
  through the real `slip`, each shipped example with at least six, each
  wrong twin; `an_unwitnessed_site_is_counted` for the counter no script
  transform reaches (§6.7.3).
- `xtask/tests/corpus_scorecard.rs` and the unit tests of
  `xtask/src/corpus/scorecard.rs` — §6.7.2 to §6.7.4 over a corpus of one
  file with a stand-in `slip`: the registry's errors, `wrong` and false
  refusals, declared differences, a line per run, each round-trip outcome.
- `xtask/tests/transform.rs` — §6.2 to §6.4 with a fake `slip`: every
  directive and its default, each malformed-test error, each outcome, the
  normalisation of ids and paths, `--bless` and its refusals, the
  post-image comparison (a file or directory added, missing, different in
  bytes or mode, of another kind), the output's structure, each lie of the
  store's records, a write the result does not permit, writes outside the
  tree, the timeout, discovery, each oracle passing, failing and skipped,
  the mutation sample for 1, 8 and 100 edits, a skipped clang and
  `SLIP_REQUIRE_ALL`.
- `tests/transform/` — the transform tests themselves, run by the
  `transform` step of the gate.
- `xtask/tests/corpus_rename.rs` — §6.5 over a local corpus of three
  units (a `.git`, a link and a subdirectory beside them) with stand-in
  `slip`, clang, `cmake` and `make` and the real `patch`: a rename that
  verifies through every check, with the calls it makes (`--patch` on
  the corpus, `--write` only on the copy) and the steps' lines in order;
  `--expect refused`, and a refused result without it; a `reduce` that
  gives another edit set id; `--accept` with a unit rejected on both
  images (passes) and one rejected only on the post-image (fails); the
  result file's members; counters that differ fail and leave the file,
  times do not; a failing `back` and a failing build keeping a copy that
  is a true copy; usage errors; the copy and the tree comparison.
- `xtask/src/corpus/targets.rs` (unit tests) and `xtask/tests/corpus_migrate.rs`
  (`target_run_*`) — §6.6.1: inheritance over two levels and what is not
  inherited, each lint refusal, the repository's registry, the filtered
  database byte for byte (spacing, escapes, an entry outside the root, a
  unit without an entry, malformed arrays), the arguments, the line and
  `moved %`, the plot's histories and its refusal of a foreign line; a run
  over a local corpus with stand-in `slip` that passes the policy, writes
  the target's result and appends to its history in `--history-dir`
  (never the curve's), a `--plan-only` run that spawns only
  `slip migrate run` and counts `unjudged`, and the refusal of a target
  with tests without `--no-tests`.
- `xtask/src/corpus/asked.rs` (unit tests), `xtask/tests/corpus_migrate.rs`
  (`target_run_*witness*`) and `crates/slip_cli/tests/migrate_run/wp397_*.rs`
  — §6.6.2: a witness on each side, a unit outside both sides, a witness
  binding nothing named in the error, batches within 64 that count a
  needle's other observers, the kept counts and the policy counts; a run
  that binds its witnesses with `slip units` on its own plan and store and
  prints `policy`, `witnesses` and `kept`, one whose witness ended on the
  other side (`vacuous`, `wrong` 0), one whose witness binds nothing, and
  one whose fold failed (no witness checked, `witnesses=-`); a real `slip
  migrate run` whose policy entries are honoured, held by S7 and held by a
  pin, and whose report and sides agree with its `stay-explain.<round>`;
  the real `slip units --name` binding what the fold bound, on the side the
  summary reports; and a read-only dependency the stay set holds (S1) that
  the policy report, the sides and the stay explanation all count a
  stayer.
- `xtask/tests/corpus.rs` — §8: rows and their Kiln pins, every
  malformed-row error, the committed `llvm` row (§8.1); root and layout
  (§8.2); `path`, `list` and usage errors through the binary (§8.3); the
  missing-tool message (§8.3); stamps with fake `cmake` and `make` (§8.4);
  the generated check including a dependency's outputs (§8.6); the lock
  (§8.5); fetch and configure of a local git repository with a three-file
  CMake project and one generated header, and a fetch of a missing tag
  (reported `SKIP` without `git`, `cmake`, `make` and a compiler). Unit
  tests in `xtask/src/corpus/build_tree.rs`: the database entry count and a
  target's outputs.
- `xtask/tests/invariants.rs` — §9, over stores and reports the test
  writes and a fake `slip` (a script that prints fixed lines and writes
  fixed files): `find_slip`; `compare_runs` for equal, different,
  failed in one, failed in both, an observer missing from a run; the
  output of `a` and `b` and their exit statuses; `check_identity` for
  each state; a `slip` that exits 3; a corpus that is not configured;
  `remove_tree` refusing a path outside the corpus directory.
- `xtask/tests/census.rs` — §9.5, over stores the test writes and a fake
  `slip` with stand-in counters (`xtask` is Kiln-free and does not run the
  real `slip` binary): `summarize` over clean, indeterminate (including
  `pending` + `pending.<area>` without double-counting, dotted non-pending
  causes, total-only `digest.indeterminate`, sample observers capped at 5 by
  path), unparsed (`diagnosed`, `rejected` listed and not counted toward
  uncleanliness for both `u == 0` and `u > 0`), unclean shards (`failed`,
  `no_digests`, `NoJob`, `NoShard`, `Absent`, `Other`), `is_clean` guards,
  store reuse and invalidation (`slip_digest`, `kiln_pin`, `plan`,
  `latest_map_run == prev.run` rejecting foreign newer runs, `selection`,
  round 0, missing shards, observer set, positive `inputs` on disk, negative
  inputs existence including dangling symlinks, missing `negatives` when
  `inputs` is present, and missing `inputs`), separate deterministic default
  stores (`stores/census-<hex16>`) for `--only`/`--limit` selections leaving
  `stores/census` untouched, `omitted` plan-entry count in stdout and JSON,
  `--store` deletion guard (refusing `<corpus>/src`, sibling stores without
  `census.json`, and nested directories; allowing default store and direct
  children of `stores/` with `census.json`), `--only` `(selection)`, binary
  exit statuses (0, 1, 2), and usage errors.
- `xtask/tests/demo.rs` — §10 without a corpus: `demo.toml`; every form
  and every error of `edit.txt`; `plan_edit` and `build_tree` on a tree
  the test makes (§11.3), with the pristine file unchanged and never
  linked by an edited name, the calls recorded to show that a written
  name is only ever created new, and a planted difference found by the
  read-back; `expect.txt`; `check` against report goldens: every row of the
  result table, each kind of line (found, no place, a place that is one
  line off, blocked, missing, `removed` taking the pre site, `added`
  blocked by the post-image), a `clean` run never printed as `verified`,
  an observer `not_parsed`; the table and the three last lines with a
  fake `slip`, and the three exit statuses.
- `xtask/tests/fscheck.rs` — §11.2 over a temporary directory: the
  command line, every row run with its line and nothing left behind,
  status 0 where every relied-on row is clean, a wrong read planted
  through the reader failing a relied-on row and not one that is not
  relied on, a directory that does not exist; §11.5's `inode-stable`
  waiting and clean here, and a change of numbers planted through the
  reader of numbers failing it.
- §11.5 — `xtask/tests/transform.rs`: the work base with
  `$SLIP_TEST_ROOT` set, empty, unset and relative; a run with it set
  works under it, makes nothing under the target directory, removes a
  passing test's directory and prints a kept one's path there. Each
  crate whose tests use the helper runs its `s11_5_work_root`: the
  directory is under the variable (one per process, locked) or is the
  fallback, and a sweep removes an ended process's directory only.
- The corpus runs themselves (`invariants a llvm`, `invariants b llvm`,
  `demo 1`) are not in the gate: they need the corpus, and are run and
  recorded by the packages that land them and by the merge tier (§2).

### WP-283

- Build environment and jobserver.
  `wp283_build_makeflags_is_the_fifo_word_only`,
  `wp283_jobserver_fifo_path_shapes`,
  `wp283_build_env_equals_its_list_under_a_hostile_caller`,
  `wp283_real_make_and_cmake_under_a_hostile_caller` and
  `wp283_corpus_configure_runs_in_the_build_environment`.
- Clang configuration reports.
  `wp283_build_probe_refuses_a_configuration_file`,
  `wp283_clang_no_default_config_is_honoured`,
  `wp283_accept_refuses_a_run_reporting_a_configuration_file`,
  `wp283_migrate_refuses_a_run_reporting_a_configuration_file`,
  `wp283_gate_refuses_a_probe_reporting_a_configuration_file` and
  `wp283_config_file_line_shapes`.
- Process constructors and their enforcement.
  `wp283_clippy_refuses_every_spelling`,
  `wp283_oracle_spawn_keeps_the_rule_on`,
  `wp283_oracle_spawn_holds_the_config_premise_to_its_test`,
  `wp283_proc_refuses_the_oracle_by_value`,
  `wp283_oracle_processes_have_their_exact_shape`,
  `wp283_link_oracle_ignores_path_ld` and `wp283_spawn_census_matches`.
- K7 proofs. `k7_partial_wrong_images_rebind_in_clang19`,
  `clang_proof_cohort_rejects_a_macro_leak`, `wp283_k7_proof_judge_rejects`,
  `wp283_k7_proof_inventory_checks_names_and_disk` and
  `wp283_k7_proof_macro_dump_compares_whole_lines`.
- Probe cache. `wp283_probe_cache_mtime_change_misses`,
  `wp283_probe_cache_preserves_raw_bytes_and_exact_flags`,
  `wp283_probe_cache_main_env_is_uncached`,
  `wp283_probe_cache_uncached_identity_control`,
  `wp283_probe_cache_never_caches_stand_ins` and
  `wp283_migrate_judge_identity_is_the_gates`.

## Open questions

- **`back` on a corpus needs a second tree** (§6.5): the inverse run has
  to parse the post-image as a pre-image, and a run cannot yet take an
  overlay as its subject. With that (wanted anyway for running one
  transform after another, M3), `back` and `--accept` would need no copy.
- **`--build` is expensive**: a copy of the source directory, a configured
  tree and a full clang build, per target renamed. Whether a release
  needs it for every sample of invariant (c), or for one target per run
  with `--accept` for the rest.
- **An independent equivalence oracle** for transforms (tier T3 of
  `docs/design/03-equivalence.md`): compiling both images with clang and
  comparing the objects' symbols and code modulo the declared renames.
  Not specified.
- The baseline of a corpus holds every `digest.*` counter once §9.3's
  run is recorded, so each change of the walk changes the baseline. A
  second file per corpus for the counters that are expected to move, or
  a check that compares only the `inputs.*`, `pp.*`, `plan.*` and
  `shard.*` families exactly, would keep `perf check` useful while the
  walk is being written.
- Invariant (a) costs two map runs of the corpus (§9.1). Reusing the run
  of the baseline as the first would halve it; it needs the baseline run's
  store kept.
- Demo 1 (§10) has a `PARTIAL` form for a walk that is not finished.
  `blocked` trusts `slip units` for the indeterminate flag of a name,
  and a name that several units share is blocked if any of them is
  indeterminate; a hazard hidden behind such a name would be `blocked`
  where it should be `MISSING`. Accepted for `PARTIAL` only: `ok` admits
  no blocked line (§10.3).
- A libc++ corpus: a row of `bench/corpora.toml` for libc++'s own
  headers and tests under its own build, with its baseline and the two
  invariants of §9. It is a later package and not part of M1's exit,
  which is stated on the LLVM corpus (§9.2). The LLVM corpus is built
  against the host's standard library, so it says little about libc++'s
  headers as a subject.
- Whether a `PARTIAL` run is something to show outside the project is
  the operator's call; §10.4 says what it may be said to show.
- `edit.txt` (§10.1) is one more small format. A unified diff would be
  the obvious one; it was not chosen because applying one faithfully
  (fuzz, offsets, file modes) is more than the demo needs, and `patch`
  is one more tool on `PATH`.
- The demo does not compile the trees with the corpus's compiler itself
  (§10.2): doing so needs the tree image's command rewriting
  (`spec/verify.md` §5.1) a second time in xtask, or a `slip` command
  that prints the post command.
- The `inputs.*` counters include system headers, so a baseline is exact
  only for one set of installed headers (the host compiler's and the
  standard library's). The baseline does not record which; a change of the
  container image shows up as a counter difference with no stated cause.
- Nothing checks that a shard in the store is the one the record's job
  wrote (`Job.shard` is its content id): a later run of the same plan,
  phase and round replaces shards. Counters of shards that are not `failed`
  are the same either way, which is why this is left open.
- `measured` has no gate. A regression budget (Kiln fails at a stated
  percentage on dedicated hardware) needs a quiet host; ours is shared.
- Hosted CI (GitHub Actions, §2.1) runs every gate step, but `check` is not
  yet a required status and the merge gate is still the full local run.
  `pull_request` runs test the merge with the base at push time, not the
  head; before `check` gates merges, a strict up-to-date rule or a merge
  queue (with a `merge_group:` trigger) is needed. The skips both sides
  share (§2.1) have no gate yet.
- `forbid-unsafe` looks for crate roots in the standard places only
  (`src/lib.rs`, `src/main.rs`, `src/bin/`). No member sets a `[lib]` or
  `[[bin]]` `path` elsewhere today; if one must, the lint has to follow it.
- Whether Slip and Kiln should share harness code as one crate (request KM2
  in `docs/design/05-kiln-interface.md`). Until then Slip ports what it
  needs, with attribution.
- `git` and `cmake` (§8.3) are not jobserver clients and run without a
  token (§1 principle 5). Starting them through `slip_exec::process`, which
  holds one, would account for them on the shared host.
- The corpus lock is a file holding a process id, which only excludes within
  one container (`flock` does not exclude on the bind-mounted workspace).
  Corpora shared between containers need something else.
- `corpus configure` does not report a generator target that the row's
  `generate` list fails to reach; a pin change can leave the list short and
  only a failed parse would show it.
