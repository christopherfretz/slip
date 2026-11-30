# CI and Sharded Gate (`cargo xtask ci`)

Slip has **one definition of the gate**: `cargo xtask ci` ([`spec/harness.md`](../spec/harness.md) §2). Both local runs and GitHub Actions invoke the same subcommand; the workflow only chooses slices and aggregates their verdicts into a single `gate` job.

## What runs where

The full gate has eight steps (`lint`, `fmt`, `clippy`, `test`, `kiln`, `transform`, `clang-lint`, `release`). In the GitHub Actions workflow ([`.github/workflows/ci.yml`](../.github/workflows/ci.yml); the coordinator placed it there, since the implementers' app has no `workflows` permission):

| Job | Command | Matrix | Notes |
|---|---|---|---|
| `quick` | `cargo xtask ci --step lint --step fmt --step clippy` | 1 | Kiln-free lints, formatting, and default-member clippy |
| `test` | `cargo xtask ci --step test --shard <i>/3` | 3 shards | 84 default-member test binaries partitioned by duration; doc tests on shard 1 only |
| `kiln` | `cargo xtask ci --step kiln --shard <i>/4` | 4 shards | 91 Kiln-linking test binaries (`slip_kiln::test::ranges` split 4 ways, `slip_script::test::subject_calls` split 2 ways); `KILN_CRATES` clippy and doc tests on shard 1 only |
| `transform` | `cargo xtask ci --step transform` | 1 | Transform fixture suite and oracles |
| `clang-lint` | `cargo xtask ci --step clang-lint` | 1 | Clang-19 pre/post syntax lint over `migrate` fixtures |
| `release` | `cargo xtask ci --step release` | 1 | `cargo check --workspace --release --all-targets` |
| `gate` | — | 1 | `needs: [quick, test, kiln, transform, clang-lint, release]`, `if: always()`; passes **only** if every upstream job concluded `success` |

Triggers: `pull_request` to `main`, `push` to `main` and `wp/**`, and `workflow_dispatch`. `concurrency` allows one active run per ref and cancels superseded runs.

## Runner environment, `clang-19`, and `libc++`

Hosted `ubuntu-24.04` runners (pinned: `ubuntu-latest` moved to 26.04, which apt.llvm.org does not serve for LLVM 19) have 4 vCPU, 16 GiB RAM, and no make jobserver:

- `SLIP_CI_JOBS=4`: up to 4 test binaries concurrently per shard.
- `RUST_TEST_THREADS=1`: avoids multiplying libtest threads across concurrent binaries.
- `SLIP_TEST_RSS_CAP_KB=4194304`: 4 GiB per-binary RSS cap (well above `kiln` binaries' ~1.5 GiB peak).
- `CARGO_INCREMENTAL=0`: matches the local gate and keeps target caches compact.
- `MAKEFLAGS` is explicitly unset before every `cargo xtask ci` invocation.
- Rust toolchain version is parsed directly from [`rust-toolchain.toml`](../rust-toolchain.toml) (`1.95.0` with `rustfmt` and `clippy`); `latest` is never used.
- Every GitHub Action is pinned by full 40-hex commit SHA with a version comment.
- Cargo caching uses `Swatinem/rust-cache` keyed on the Kiln submodule commit (`git -C kiln rev-parse HEAD`), `Cargo.lock`, and `rust-toolchain.toml`, with `save-if: ${{ matrix.shard == 1 }}` on matrix jobs.

### Compiler and standard library availability

- **`clang-19`:** installed from `apt.llvm.org` in `test`, `kiln`, `transform`, and `clang-lint`. All tests that invoke `clang++-19` (`slip_apply::insertions`, `slip_script::subject_calls`, `slip_cli::pitfalls`, `transform`, and `clang-lint`) find and run against `clang++-19`.
- **`libc++`:** `slip_digest::k6_tu` checks `/usr/include/c++/v1/utility`. On runners without `libc++` headers installed at that path, it runs all `libstdc++` cases and prints `k6_tu: no libc++ headers at /usr/include/c++/v1; libc++ cases not run`, skipping the `libc++` cases identically to a local container without `libc++`.

## Reproducing a shard locally

Run the exact command of any matrix job with the repository's normal environment:

```bash
cargo xtask ci --step test --shard 2/3
cargo xtask ci --step kiln --shard 2/4
```

Key properties of `--shard <i>/<n>` (1-based):

- `--shard 1/1` matches unsharded `cargo xtask ci` behavior and binary order exactly.
- When [`xtask/ci-shards.toml`](../xtask/ci-shards.toml) has `[durations]`, work items are assigned greedily longest-first to the lightest shard; unknown binaries go to the lightest shard, and missing or stale entries never fail the run. When no `[durations]` table is present, sorted binaries are assigned round-robin.
- Binaries listed in `[splits]` are queried via `--list`, partitioned deterministically into pairwise-disjoint subsets (self-checked to equal the full `--list` set), and executed with `--exact <names...>`. Empty partitions are never invoked unfiltered.
- Doc tests (and `kiln` clippy) run on shard 1 only.
- A shard that receives 0 binaries prints a note naming the shard and passes.

## Local overlap (`--parallel-steps`)

`cargo xtask ci --parallel-steps` overlaps the `[transform, clang-lint]` lane concurrently with `[test, kiln]` (after `lint`, `fmt`, `clippy` pass, and before `release`). Both lanes share the host jobserver (`MAKEFLAGS`), while `transform` and `clang-lint` stay sequential relative to each other so they never collide on shared transform work directories. `--parallel-steps` is **off by default**.

## Regenerating `xtask/ci-shards.toml`

Measure fresh per-binary durations locally and update `[durations]` in place (preserving `[splits]`):

```bash
cargo xtask ci --step test --step kiln --record-durations xtask/ci-shards.toml
```

`--record-durations` cannot be combined with `--shard <i>/<n>` for `n > 1` so partial split slices never overwrite full-binary timings.

## Security and gate-files trusted-base rule

- The workflow uses `permissions: contents: read`, no secrets, no `pull_request_target`, and no merge/approve/label/push or write-intent GitHub API step. Merging stays with the coordinator.
- **Gate definition changes require local gating and trusted-base review.** A green Actions `gate` job counts for a PR **only** when the PR does not modify any gate-defining path relative to `main`:
  - `.github/`
  - `xtask/ci-shards.toml`
  - `xtask/src/ci.rs`
  - `xtask/src/test_runner.rs`

The coordinator checks this with:

```bash
cargo xtask ci --gate-files-unchanged origin/main
```

It exits `0` (`gate-files-unchanged: ok (base origin/main)`) only when none of those paths differ from `<base>` (including committed diffs, renames, working-tree edits, and untracked files under `.github/`), and exits `1` naming every changed path otherwise.

## Timings

### Local baseline (measured on 2026-11-30, 8-token jobserver, `RUST_TEST_THREADS=1`)

Recorded into [`xtask/ci-shards.toml`](../xtask/ci-shards.toml) via `cargo xtask ci --step test --step kiln --record-durations xtask/ci-shards.toml`:

- `test`: 84 binaries, 196.6 s wall time (longest: `xtask::test::fscheck` 95.1 s, `xtask::test::demo` 91.1 s, `xtask::test::invariants` 88.8 s, `slip_exec::test::pool` 24.8 s).
  - Across **3 shards**, the three ~90 s binaries land on separate shards (~110–120 s summed CPU per shard; ~95 s longest binary).
- `kiln`: 91 binaries, 1,171.8 s wall time (longest: `slip_kiln::test::ranges` 304.3 s [52 tests -> 4 slices of 13 tests, ~76.1 s each], `slip_digest::test::records` 105.9 s, `slip_digest::test::reach` 102.5 s, `slip_digest::test::rule_use` 94.5 s, `slip_digest::lib::slip_digest` 65.6 s, `slip_script::test::subject_calls` 44.7 s [86 tests -> 2 slices of 43 tests, ~22.3 s each], `slip_script::test::isolation` 44.3 s, `slip_script::test::api` 40.3 s).
  - Across **4 shards**, each shard receives ~250–280 s of summed binary CPU time with one slice of `ranges` (~76 s) and a single-binary ceiling of ~106 s, keeping every shard comfortably under 10 minutes on a 4-core `ubuntu-24.04` runner.

### GitHub Actions shard timings

*(To be recorded from the first green Actions runs.)*
