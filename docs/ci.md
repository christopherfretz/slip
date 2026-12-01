# CI and Sharded Gate (`cargo xtask ci`)

Slip has **one definition of the gate**: `xtask ci` ([`spec/harness.md`](../spec/harness.md) §2). Both local runs and GitHub Actions invoke the same subcommand; the workflow only chooses slices and aggregates their verdicts into a single `gate` job. Locally it is `cargo xtask ci`, the `xtask` of the checkout; on Actions it is **the judge**, `xtask` built from the base commit (below), run over the commit under test.

## What runs where

The full gate has eight steps (`lint`, `fmt`, `clippy`, `test`, `kiln`, `transform`, `clang-lint`, `release`). In the GitHub Actions workflow ([`.github/workflows/ci.yml`](../.github/workflows/ci.yml); the coordinator placed it there, since the implementers' app has no `workflows` permission):

| Job | Command | Matrix | Notes |
|---|---|---|---|
| `quick` | `ci --step lint --step fmt --step clippy` | 1 | Kiln-free lints, formatting, and default-member clippy |
| `test` | `ci --step test --shard <i>/3` | 3 shards | 88 default-member test binaries partitioned by duration; doc tests on shard 1 only |
| `kiln` | `ci --step kiln --shard <i>/4` | 4 shards | 97 Kiln-linking test binaries (`slip_kiln::test::ranges` split 4 ways, `slip_script::test::subject_calls` split 2 ways); `KILN_CRATES` clippy and doc tests on shard 1 only |
| `transform` | `ci --step transform` | 1 | Transform fixture suite and oracles |
| `clang-lint` | `ci --step clang-lint` | 1 | Clang-19 pre/post syntax lint over `migrate` fixtures |
| `release` | `ci --step release` | 1 | `cargo check --workspace --release --all-targets` |
| `gate-files` | `ci --gate-files-unchanged origin/main --head <commit>` | 1 | On pull requests only (on `main` it says `main` defines the gate and passes) |
| `gate` | — | 1 | `needs: [gate-files, quick, test, kiln, transform, clang-lint, release]`, `if: always()`; passes **only** if every upstream job concluded `success` |

Every command in the table is run by the judge, `"$JUDGE" ci …` in `pr/`.

**Which commit.** Every job checks out the same commit into `pr/`, `${{ github.event.pull_request.head.sha || github.sha }}`: the pull request's head commit for `pull_request` (not the merge commit GitHub would make), else the pushed or dispatched commit. The `gate` job prints it; its verdict is about that commit and no other. A pull request's head that is behind `main` is gated as it is, so merge `main` into the branch first when `main` has moved (the coordinator's rule: one gate per code merge).

Triggers: `pull_request` to `main`, `push` to `main`, and `workflow_dispatch`. `concurrency` allows one active run per ref and cancels superseded runs, except on `main` (`cancel-in-progress: ${{ github.ref != 'refs/heads/main' }}`), where every merge keeps its own verdict.

**The judge.** Every job but `gate` also checks out the base commit into `judge/`, a sibling of `pr/` (`github.event.pull_request.base.sha`; on `main` the pushed commit; otherwise `main`), and builds `xtask` there before any tool from or in `pr/` runs (before it, a job only checks out, reads both `rust-toolchain.toml` files with `sed` and Kiln's revision with `git`, and installs clang; `pr/`'s toolchain and the cache come after it, and `gate-files` has neither, since a legacy `rust-toolchain` file in `pr/` can name any program as the toolchain and rust-cache runs `cargo metadata` in its workspace): `cargo build --locked -p xtask --bin xtask --manifest-path "$GITHUB_WORKSPACE/judge/Cargo.toml" --target-dir "$GITHUB_WORKSPACE/judge/target"`, with `judge/` as the working directory, so `judge/`'s `rust-toolchain.toml`, `.cargo/config.toml` and `Cargo.lock` apply and none of `pr/`'s do (`pr/` is not an ancestor of `judge/`). The job's last step runs that binary over `pr/` (`CARGO_MANIFEST_DIR="$GITHUB_WORKSPACE/pr/xtask" "$JUDGE" ci …`); its `transform` and `clang-lint` steps run `transform` with the same binary, never `cargo xtask`. So a pull request cannot change the judge by changing `xtask/`, `xtask`'s dependencies (`slip_model`, `slip_exec`, `slip_verify`), their build scripts or `Cargo.lock`: on Actions, those are code under test. A pull request that changes `xtask/` fails `gate-files` (judged by the base's `xtask`) and is gated locally; until it is merged, the base's `xtask` may not know the flags the new workflow passes, so its other jobs may fail too.

**No step after the judge.** The judge's run is the last step of its job, so whatever code under test writes to `$GITHUB_ENV` or `$GITHUB_PATH` reaches no step that decides the verdict. It must stay so.

The shard of a matrix job is its place in the matrix: `--shard $((strategy.job-index + 1))/${{ strategy.job-total }}`, checked against `matrix.shard`, so a matrix and its shard count cannot disagree. The union of a step's shards is the unsharded step's binaries and tests (spec/harness.md §2), so adding a shard is a one-line matrix change and `xtask/ci-shards.toml` only moves work between them.

## Runner environment, `clang-19`, and `libc++`

Hosted `ubuntu-24.04` runners (pinned: `ubuntu-latest` moved to 26.04, which apt.llvm.org does not serve for LLVM 19) have 4 vCPU, 16 GiB RAM, and no make jobserver:

- `SLIP_CI_JOBS=4`: up to 4 test binaries concurrently per shard.
- `RUST_TEST_THREADS=1`: avoids multiplying libtest threads across concurrent binaries (the local default is 8).
- `SLIP_CI=1`: a test that would skip for lack of a tool these jobs install (clang 19, libc++ 19, `patch`, `git`, `python3`, a C++26 compiler) fails instead ([`spec/harness.md`](../spec/harness.md) §1). Skips for properties of the file system (hard links, case folding, inode reuse) and corpus tests (`#[ignore]`) are unchanged. `SLIP_REQUIRE_ALL=1` is not set: it also errors on transform tests that `require: case-insensitive`, which ext4 runners cannot give.
- **No per-binary RSS cap.** The local `SLIP_TEST_RSS_CAP_KB` is enforced by `scripts/capped-run.sh`, the cargo runner of the development host (`scripts/env.sh`); Actions runs no such wrapper, so the variable would only change how many binaries run at once. A runaway test on Actions is stopped by the job's `timeout-minutes` and the runner's memory, not by a cap.
- `SLIP_TEST_ROOT` and `CARGO_TARGET_DIR` are not set: cargo's target directory is `target/` in the checkout, and test scratch directories fall back to it (`crates/slip_cli/src/ownership_fold.rs` reads `SLIP_TEST_ROOT`, then `CARGO_TARGET_DIR`, at run time, then the workspace's `target/`; nothing goes to `/tmp`).
- `CARGO_INCREMENTAL=0`: matches the local gate and keeps target caches compact.
- `MAKEFLAGS` is explicitly unset before the judge's build and its run.
- Rust toolchain version is parsed directly from [`rust-toolchain.toml`](../rust-toolchain.toml) (`1.95.0` with `rustfmt` and `clippy`) of `pr/`, and the judge's from `judge/`'s; `latest` is never used.
- Every GitHub Action is pinned by full 40-hex commit SHA with a version comment. Every checkout sets `persist-credentials: false`: no step needs the token after checkout.
- Cargo caching uses `Swatinem/rust-cache` over `pr/target` only, after the judge is built (never over `judge/target`, so a restore cannot replace the judge; the judge is built cold, 10–15 s), and not at all in `gate-files`; keyed on the Kiln submodule commit (`git -C pr/kiln rev-parse HEAD`) and both checkouts' `Cargo.lock` and `rust-toolchain.toml`. Caches are saved only from `main` (`save-if: ${{ github.ref == 'refs/heads/main' }}`, and only by the first job of a matrix), so a pull request reads `main`'s caches and never writes one another run would restore.

### Compiler and standard library availability

- **`clang-19`, `libc++-19-dev`, `libc++abi-19-dev`:** installed from `apt.llvm.org` in `test`, `kiln`, `transform`, and `clang-lint`, after checking that the downloaded signing key is exactly one key with fingerprint `6084F3CF814B57C1CF12EFD515CF4D18AF4F7421` (`LLVM_KEY_FPR`); any other key fails the job. The step then checks `/usr/include/c++/v1/utility` exists.
- Tests that invoke `clang++-19` (`slip_apply::insertions`, `slip_script::subject_calls`, `slip_cli::pitfalls`, `slip_cli::g1`, `slip_refactor::relocate_render`, `transform`, and `clang-lint`) and tests that need libc++ headers (`slip_digest::k6_tu`, `slip_kiln::parse`) find them; under `SLIP_CI=1` a missing one fails the test instead of skipping it. Every such guard goes through `xtask/src/tools.rs`, a gate file (each crate's `tests/common` includes it by `#[path]`, and the `tools-module` lint refuses a `mod tools` or `mod r#tools` that names another file, and anything renamed `tools` with `as`; it is **best-effort** too, since it reads lines: a declaration split across lines, or one a macro writes, is a review item), and the `tool-guards` lint refuses the ad-hoc forms ([`spec/harness.md`](../spec/harness.md) §3). That lint is **best-effort**: it reads the plain forms and the shapes reviews have found, not every way Rust can write a guard, so a guard written another way is a review item and review is the backstop; the transform runner's clang oracle, skipped for want of a compiler, is an `ERROR` under `SLIP_CI=1`.
- `slip_script::header` needs a C++26 compiler (`g++-14` or newer); `ubuntu-24.04` runners ship `g++-14`.

## Reproducing a shard locally

Run the exact command of any matrix job with the repository's normal environment:

```bash
cargo xtask ci --step test --shard 2/3
cargo xtask ci --step kiln --shard 2/4
```

Key properties of `--shard <i>/<n>` (1-based):

- `--shard 1/1` is no shard: the same code path as a run without `--shard` (no `--list`, no `--exact`, no shard note, the same binaries in the same order).
- When [`xtask/ci-shards.toml`](../xtask/ci-shards.toml) has `[durations]`, work items are assigned greedily longest-first to the lightest shard; unknown binaries go to the lightest shard, and missing or stale entries never fail the run. When no `[durations]` table is present, sorted binaries are assigned round-robin.
- Binaries listed in `[splits]` are queried via `--list`, partitioned deterministically into pairwise-disjoint subsets (self-checked to equal the full `--list` set), and executed with `--exact <names...>`. Empty partitions are never invoked unfiltered. The `--list` output must end with exactly one libtest summary line whose count equals the names listed, and list at least one test; each slice must record exactly the slice's names in its libtest `--logfile` (see *Inputs pinned before the build*). A binary that ignores `--list` or `--exact` (a custom harness) therefore fails instead of passing with nothing run.
- Doc tests (and `kiln` clippy) run on shard 1 only.
- A shard that receives 0 binaries prints a note naming the shard and passes.

## Local overlap (`--parallel-steps`)

`cargo xtask ci --parallel-steps` overlaps the `[transform, clang-lint]` lane concurrently with `[test, kiln]` (after `lint`, `fmt`, `clippy` pass, and before `release`). `transform` and `clang-lint` stay sequential relative to each other so they never collide on shared transform work directories. `--parallel-steps` is **off by default**.

- **Output.** The `[test, kiln]` lane writes live. The other lane captures its lines and its children's output and prints them after the first lane, each step's under its own `==> <step>` header, so the log reads like the sequential gate's.
- **Failure.** A failing step in either lane is named in `ci: FAILED (...)`, in gate order; without `--keep-going`, the other lane starts no new step and `release` does not run.
- **Tokens.** Under a jobserver (`MAKEFLAGS`), the process's implicit token belongs to the first lane (its cargo and its first test binary). While one of its steps runs, the second lane holds a byte of the fifo for its own child, so the process never runs more jobs than it holds tokens; once the first lane is done it stops waiting for the byte. The `test` step's memory bound (`SLIP_CI_EST_RSS_KB`) does not count the `transform` lane.

## Regenerating `xtask/ci-shards.toml`

Measure fresh per-binary durations locally and update `[durations]` in place (preserving `[splits]`):

```bash
cargo xtask ci --step test --step kiln --record-durations xtask/ci-shards.toml
```

`--record-durations` cannot be combined with `--shard <i>/<n>` for `n > 1` so partial split slices never overwrite full-binary timings.

## Security and gate-files trusted-base rule

- The workflow uses `permissions: contents: read`, no secrets, no `pull_request_target`, no persisted checkout credentials, and no merge/approve/label/push or write-intent GitHub API step. Merging stays with the coordinator.
- **Gate definition changes require local gating and trusted-base review.** A green Actions `gate` job counts for a commit **only** when its gate files equal `main`'s. The gate files are what decides what "green" means:
  - `.github/` (the workflow)
  - `.cargo/` (a `config.toml` can set a test runner, rustflags or an alias)
  - `xtask/` (the gate itself, its tests, its manifest, `ci-shards.toml`, the lint allow lists)
  - the root `Cargo.toml` (workspace members, lints, profiles, `[patch]`)
  - `rust-toolchain.toml`, `rust-toolchain`, `rustfmt.toml`, `.rustfmt.toml`, `clippy.toml`, `.clippy.toml` at any depth

  Paths match with ASCII case folded, since a case-insensitive checkout reads `.CARGO/config` as `.cargo/config`; the `case-collisions` lint (in the `quick` step) refuses two tracked paths that are equal so folded. A path that is not ASCII is a gate file whatever it names (a case-insensitive file system folds Unicode case and normalization too: `xta\u{17f}k/` can be `xtask/`), and the `ascii-paths` lint refuses it.

  `xtask`'s dependencies (`slip_model`, `slip_exec`, `slip_verify`) are not gate files: on Actions the judge is built from the base commit, so the pull request's copies of them are code under test. Member manifests are not gate files, but the `test-targets` lint ([`spec/harness.md`](../spec/harness.md) §3) refuses one that drops the workspace's lints or takes a target out of `cargo test` (`test`, `doctest`, `harness`, `autotests`, `autobins`, `autolib` = `false`, or `required-features`) outside its allow list, which is in `xtask/`.

The check:

```bash
cargo xtask ci --gate-files-unchanged origin/main --head <commit>
```

It judges the commit `<commit>` (default `HEAD`), not the working tree: it prints the commit ids of the base and the head, and whether the head contains the base (`gate-files-unchanged: head contains base: yes`, or `no (…)`: then the verdict is about the head alone, not the head merged with the base; `git merge-base --is-ancestor`, never part of the verdict), and exits `0` (`gate-files-unchanged: ok (head <sha> against base origin/main)`) only when `git diff --no-renames origin/main <commit>` names no gate file (content, mode, addition, deletion; a rename is a deletion and an addition) and changes no entry of `xtask`'s closure in `Cargo.lock` (`Cargo.lock` itself is no gate file, but a local gate's judge is built from those entries: `changed: Cargo.lock (xtask's dependencies)`); else it exits `1` naming each changed path. When the commits agree but the index or working tree differs from `<commit>` under the gate files (staged, unstaged, untracked or ignored files), it is an error, exit `1`: the tree on disk would not be the commit judged.

The `gate-files` job runs it on every pull request, and `gate` fails when it does: such a pull request changes what the gate is, so its Actions verdict does not count and it is gated locally. On `pull_request`, the workflow that runs is the pull request's own (`.github/` is a gate file), so a pull request that changes it can make every job say anything: **the coordinator's check is the one that counts**.

### The merge procedure (coordinator)

1. Run the check with `main`'s `xtask`, from a clean checkout of `main` with the pull request's head fetched, naming that head (`--head <sha>`, the commit the `gate` job printed). A head whose gate files differ is reported as changed or, if only the tree differs, refused. It also prints whether `main` is an ancestor of the head.
2. Unchanged gate files: the Actions `gate` verdict on that head counts.
3. Changed gate files: gate the head locally (`cargo xtask ci`) and review it as trusted base.
4. **The local gate runs the pull request's own `xtask`**, built with the pull request's `slip_model`, `slip_exec`, `slip_verify` and `Cargo.lock`. So whatever the gate files say, a change to `xtask/`, to any `build.rs`, or to `crates/slip_model/`, `crates/slip_exec/` or `crates/slip_verify/` is read by the coordinator before a local verdict on it is trusted.
5. Code under test is adversarial only through review: a test, a build script or a proc-macro can do anything the job's user can, and no in-job check stops all of it (what the gate does check is below, *Inputs pinned before the build*). Review is where a test that writes outside its scratch directory, rewrites another binary, or behaves differently under the runner is refused; the `ci-env` lint refuses the plain way to tell (`crates/` naming `CI`, `GITHUB_*` or `RUNNER_*`).

### Inputs pinned before the build

Before the first cargo call of a run (`fmt`, the first build of code under test), the gate resolves and records what it decides with, and after every cargo call and every batch of test binaries it checks them again:

- **The test runner** (`CARGO_TARGET_<TRIPLE>_RUNNER`, else the configs' `runner`), resolved to an absolute path and passed explicitly to every test binary the gate runs; a runner a build script configures is never read. Each check resolves it again and it must resolve to the same thing.
- **The programs**: cargo, resolved to an absolute path that every later cargo call runs; rustc as `rustc -vV` finds it (`RUSTC`, else `rustc` on `PATH`); the runner's program; the gate's own executable, which the `transform` and `clang-lint` steps run again (locally `target/debug/xtask`, in the target directory the tests write to); the toolchain's own `cargo`, `rustc`, `rustdoc`, `clippy-driver`, `cargo-clippy`, `rustfmt` and `cargo-fmt` in the `bin/` of the sysroot `rustc --print sysroot` names in the root (under rustup the proxies on `PATH` run these); `cargo-clippy` and `cargo-fmt` as cargo finds them (`$CARGO_HOME/bin`, then `PATH`); and `git`, which every git call of the gate runs by the absolute path it resolved first; each by its path and the file's identity there (device, size, modification and change times: a rewrite or a rename onto the path gives a new change time, which no process can set back; not the inode number, which a FUSE mount such as this host's virtiofs workspace gives a file at lookup and changes after the kernel forgets it), or its absence. A build script that puts a `rustc` or a runner of the same name in an earlier `PATH` directory, or a test that rewrites one of these files (a runner script in the tree, the judge, `cargo-clippy` before the `kiln` step's clippy), is seen. A `cargo` or a `git` planted in an earlier `PATH` directory never runs: every later call runs the absolute path pinned (and a `git` that now resolves elsewhere fails the step).
- **`xtask/ci-shards.toml`**, read once when the run is sharded.
- **Every file cargo and rustup take settings from**, by content (or absence): `.cargo/config` and `.cargo/config.toml` (cargo reads `config` when both exist) and `rust-toolchain` and `rust-toolchain.toml` in the root and every directory above it, `config` and `config.toml` in `CARGO_HOME`, `settings.toml` in `RUSTUP_HOME`; and clippy's and rustfmt's (`clippy.toml`, `.clippy.toml`, `rustfmt.toml`, `.rustfmt.toml`) in every directory above the root and in `$XDG_CONFIG_HOME/rustfmt/` (those in the root and below are gate files).
- **Git's own settings**, in a git checkout: the values, in every scope (`git config --show-origin --get-regexp`), of the keys that decide what `git status` reports (`GIT_STATUS_KEYS` in `xtask/src/ci/pins.rs`: filter drivers, `core.fsmonitor`, `core.attributesFile`, line endings, case folding, includes, …), and the attributes files `info/attributes` and `$XDG_CONFIG_HOME/git/attributes` by content (or absence). A checkout does not ship these (a `.gitattributes` filter without a driver does nothing), but code under test can write them. Other keys (a branch's upstream, say) may change.
- **The gate files**, by `git status --porcelain --ignored=matching --untracked-files=all` and the content of each path it lists; by the index's entries over them (`git ls-files -v -s`: object, mode, stage and the skip-worktree or assume-unchanged tag) and the content of each; and by `HEAD` and `refs/replace`. `git status` compares with `HEAD` and the index, which code under test can change too: a build script that commits a gate file, or marks one skip-worktree and rewrites it, leaves it clean. The `**/` names are looked for where the tools read them: the root and every directory that holds a tracked `.rs` file or `Cargo.toml`, and those between it and the root (a walk of every directory takes tens of seconds on the development host's workspace volume). Outside a git checkout, every gate file's content.

**Cargo's terminal settings are the gate's.** Every cargo call, the `xtask` the gate runs again and every test binary run with `CARGO_TERM_COLOR=never`, `CARGO_TERM_QUIET=false`, `CARGO_TERM_VERBOSE=false`, `CARGO_TERM_PROGRESS_WHEN=never` and `CARGO_TERM_HYPERLINKS=false` (`TERM_ENV` in `xtask/src/ci.rs`), whatever the shell or the job set (the workflow sets `CARGO_TERM_COLOR: always`). The step's text, and the text of a cargo a test runs, is then the same locally and on Actions: a check of `Compiling tiny` that passed locally failed on Actions before (fix round 4, WD1). What the gate itself reads of cargo is JSON (`--message-format`, `cargo metadata`) and libtest's `--list` and `--logfile` record, none of which these settings change.

A difference fails the step (`error: <what> during <cargo call>: a gate input changed`), and every later check and step of the run fails too. The `--record-durations` file is the gate's own output and is not compared.

Under `SLIP_CI=1` the gate refuses to start (`ci: cannot pin the gate's inputs: …`, `ci: FAILED (inputs)`) when cargo would read a config outside the repository's own `.cargo/`, clippy or rustfmt one outside the repository, or the gate files are not clean. Locally a worktree under the main checkout reads the main checkout's `.cargo/config.toml` and `rustfmt.toml`, so there such a config is named on stderr and pinned like the rest.

Also in the test steps:

- every libtest binary, run whole or as a slice of a split one, runs with `--logfile <scratch file>`, and the record libtest itself writes there (`ok`, `failed` or `ignored` and the name, per test) must name each test of its `--list` (taken through the runner just before the run, or the names of the slice) exactly once and nothing else. Standard output is not read for the count: a test's child (a nested `cargo test`, a shell `echo`) shares it and can print any `test result:` line. A runner such as `true` writes no record, and a test that ends the process with status 0 leaves tests out, so both fail. `--logfile` is deprecated in libtest but honoured on the pinned toolchain (its warning is removed from the binary's standard error); a toolchain that drops it fails every counted binary, loudly. Only the `harness = false` targets on `TEST_TARGET_ALLOW` are not counted. The cargo calls of a step do not inherit `xtask`'s standard output either: their output goes to the step's;
- `cargo metadata` must show no workspace target that `cargo test` leaves out (`test` or, for a library, `doctest` false, or `required-features`) outside `TEST_TARGET_ALLOW`, whatever TOML form the manifest used;
- a build script's `cargo:rustc-env` (which cargo, and the gate, give to the test binary) must not set a variable of the gate's own: `SLIP_CI`, `SLIP_REQUIRE_ALL`, `SLIP_BLESS`, `SLIP_TEST_*`, `SLIP_DIGEST_*`, `PATH`, `HOME`, the jobserver's, rustc's and rustup's, `RUSTFLAGS`, `RUSTDOCFLAGS`, `LD_PRELOAD`, `LD_LIBRARY_PATH`, or any `CARGO_TARGET_*`, `CARGO_BUILD_*`, `CARGO_PROFILE_*`, `CARGO_TERM_*`.

What this does not reach is code under test acting on purpose: a test that rewrites a binary of a later batch, a test that runs cargo itself (its own cargo reads what it likes), a write reverted before the next check, and a test, or a child given its arguments, that writes the record: one that reads its own `--logfile` argument and writes the record itself, or one that runs its own binary again with all its own arguments (`--logfile` among them), so that the child writes a full record, and then ends the process with 0 while another test would fail. There is no cheap close for the last: libtest runs inside the test process and the path is in its arguments, so a fresh path per run does not help, and the check against `--list` is one the forger can match. No test in the workspace passes its own arguments on today (every re-run uses `--exact`). Those are review items (item 5 above).

## Timings

### Local baseline (measured on 2026-11-30, 8-token jobserver, `RUST_TEST_THREADS=1`)

Recorded into [`xtask/ci-shards.toml`](../xtask/ci-shards.toml) via `cargo xtask ci --step test --step kiln --record-durations xtask/ci-shards.toml`:

- `test`: 84 binaries, 196.6 s wall time (longest: `xtask::test::fscheck` 95.1 s, `xtask::test::demo` 91.1 s, `xtask::test::invariants` 88.8 s, `slip_exec::test::pool` 24.8 s).
  - Across **3 shards**, the three ~90 s binaries land on separate shards (~110–120 s summed CPU per shard; ~95 s longest binary).
- `kiln`: 91 binaries, 1,171.8 s wall time (longest: `slip_kiln::test::ranges` 304.3 s [52 tests -> 4 slices of 13 tests, ~76.1 s each], `slip_digest::test::records` 105.9 s, `slip_digest::test::reach` 102.5 s, `slip_digest::test::rule_use` 94.5 s, `slip_digest::lib::slip_digest` 65.6 s, `slip_script::test::subject_calls` 44.7 s [86 tests -> 2 slices of 43 tests, ~22.3 s each], `slip_script::test::isolation` 44.3 s, `slip_script::test::api` 40.3 s).
  - Across **4 shards**, each shard receives ~250–280 s of summed binary CPU time with one slice of `ranges` (~76 s) and a single-binary ceiling of ~106 s, keeping every shard comfortably under 10 minutes on a 4-core `ubuntu-24.04` runner.

### GitHub Actions shard timings

Run [46371143909](https://github.com/christopherfretz/slip/actions/runs/46371143909) (2026-11-30, branch `wp/213-actions-ci-coord` before fix round 1, no cache: "No cache found" in every job). Build is `cargo test --no-run` inside the step; tests is the step's test phase; wall is the whole job, setup included.

| Job | Wall | Build | Tests |
|---|---|---|---|
| `quick` | 53 s | | |
| `test (1/3)` | 100 s | 24 s | 14 s |
| `test (2/3)` | 85 s | 27 s | 15 s |
| `test (3/3)` | 97 s | 28 s | 25 s |
| `kiln (1/4)` | 670 s | 437 s | 163 s |
| `kiln (2/4)` | 657 s | 466 s | 138 s |
| `kiln (3/4)` | 576 s | 416 s | 114 s |
| `kiln (4/4)` | 798 s | 388 s | 338 s |
| `transform` | 275 s | | |
| `clang-lint` | 51 s | | |
| `release` | 81 s | | |
| `gate` | 2 s | | |

`[durations]` in `xtask/ci-shards.toml` now holds that run's per-binary times (Actions is about 1.2 to 2.5 times slower per binary than this host), so the balance is computed for the runners it is used on.

**The floor of `kiln`.** `kiln (4/4)` was not unbalanced by the table: one test, `slip_kiln::test::ranges::s5_4_test4_property_over_digest_pair_tests_shard_01`, takes 281 s alone on this host (the binary's other 51 tests take about 25 s together) and about 300 s on Actions. The split gives every `ranges` slice the same estimate, so the slice holding that test (`ranges [2/4]`, 338 s) is about three times its estimate. Its shard's test phase cannot be shorter than that test, whatever the shard count: a fifth `kiln` shard would not shorten the longest job, and is not added. The longest job is therefore cold build (390–470 s) plus about 340 s, about 13 minutes, over the 10-minute target; with a cache restored from `main`, the build part shrinks. Shortening it below that needs the test itself split (a product change, outside this package). The coordinator adds the next run's per-job times here.

### What the proof runs show, and what they do not

The new workflow cannot run on its own pull request into `main` (its judge is built from `main`, which lacks it), so it was proven on throwaway branches: `zz/213-proof-base` (this branch with two lines changed: `pull_request` also on `zz/213-proof-base`, and `gate-files` judged against it) and `zz/213-proof-head` (one doc-only commit on top). Run [46646850497](https://github.com/christopherfretz/slip/actions/runs/46646850497) (2026-12-01, fix round 4, head `f75482418` on `a0c6272c9`, green on its first attempt, no cache) covers the pull-request path end to end: the judge built from the base (`f61b6d13f`), `gate-files` against the base branch ("head contains base: yes"), every shard, and the aggregation in `gate`. Its test names equal a local `--list` of the same commit: `test` 88 binaries and 1,772 names (1,770 passed, 2 ignored), `kiln` 97 binaries and 3,135 names (3,101 passed, 34 ignored); `transform` 111 passed, 1 skipped, 203 xfail and `clang-lint` 203 passed, as locally. Wall times: `gate-files` 53 s, `quick` 101 s, `release` 104 s, `clang-lint` 78 s, `transform` 318 s, `test` 204/150/172 s, `kiln` 926/771/619/863 s, `gate` 4 s. The push before it (run 46646716437) was cancelled by it, so `cancel-in-progress` works for pull requests. The run before that (46641439402, head `b62ba4cbb`) was green only on a rerun of `kiln (2/4)`: `slip_digest::depth_dag`'s `mf1_typedef_dag_asymmetric` has a 10 s wall-clock guard and took 11.4 s on the runner. Still unproven until `main`'s first push run:

- the push-to-`main` path, with `gate-files` passing a head already on `main`;
- the cache: it is saved only from `main`, so no run so far restored one;
- `cancel-in-progress`'s exception for `main` (a run on `main` is never cancelled);
- `workflow_dispatch`;
- the exact `main`-targeted workflow text (the proof base differs from it in those two lines).
