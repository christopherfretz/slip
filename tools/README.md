# Tools for working on Slip

A copy of the scripts used for setting up a machine, running the local gate and the library slices, and judging published images. This branch is
never reviewed or merged: it exists so that a new machine can start from it. It branches off `main`; everything of its own is in `tools/`.

## First command

On an empty Debian 13 machine (x86_64, root), from an empty directory:

    git clone --recurse-submodules -b wip/implementer-tools https://github.com/christopherfretz/slip.git && cd slip && bash tools/setup/provision.sh

Then, in every shell: `. tools/env.sh`. Two variables say where things go, to be set before that line if the defaults do not suit:

| variable | what | default |
|---|---|---|
| `SLIP_WORK` | a large disk: toolchain, target directories, worktrees, results (several hundred GB for many packages; watch `df -i` too) | `$TM_BUILD_DIR`, else `/build` |
| `SLIP_CORPUS_DIR` | the corpora | `$SLIP_WORK/corpus` |

`env.sh` also sets the number of compile slots and test slots, from the job tokens and the memory of the machine (or of its pool).

## 1. Set-up and wrappers (`setup/`)

| script | what it does |
|---|---|
| `provision.sh` | packages, rustup, the Rust toolchain. Safe to run again |
| `fetch-gcc16.sh [dir]` | an installed GCC 16.1 (C++26 with `-freflection`) with a `g++-16` wrapper |
| `heavy.sh <command>` | runs a compiling command in a slot that all worktrees share. `cargo test` compiles in one slot and runs in a test slot |
| `checks.sh [log]` | format, lint and both Clippy forms, for the worktree in the current directory |
| `corpus.sh`, `corpus23.sh` | the LLVM corpus, and a second copy whose database says C++23 |
| `slice.sh <label> <commit> <modes>` | a library slice per mode: `ord`, `lad`, `jud`; with `23` for C++23, with `ir` for lib/IR |
| `slice-runner.sh` | works off a list of slices that may be edited while it runs |
| `prune.sh` | drops the stores of finished library runs |
| `watch-ci.sh <owner/repo> <commit>` | waits for the hosted checks of a commit |
| `push-state.sh <worktree> <name>` | scans for private words (`PRIVATE_WORDS`) and pushes HEAD to `wip/<name>` |

One worktree and one target directory per package; two worktrees in one target directory mix their crates without a word:

    git worktree add $SLIP_WORK/wt/<package> -b work/<package> origin/main && git -C $SLIP_WORK/wt/<package> submodule update --init kiln
    export CARGO_TARGET_DIR=$SLIP_WORK/target/<package>
    bash tools/setup/heavy.sh cargo test -p slip_verify --test relaxed

- `timeout` belongs around a test binary or a probe, never around cargo. A cargo that is killed while it compiles loses its job tokens for
  every build of the machine.
- A slip binary needs the worktree it was built in (Kiln's builtin headers). Name kept binaries by commit.
- `xtask`'s own tests want `env -u KILN_LLVM_DIR`.

## 2. Comparing the source with the published image (`compare/`)

`README.txt` there says what the comparison reads and what it does not.

| script | what it does |
|---|---|
| `try.py <slip> [dir]` | one small program through Slip in each mode and standard, with its exit value before and after. Without a directory: an example that has to publish 7 -> 7 |
| `compare.py` | compares what the compiler emits for source and image, a line per compile command of a run |
| `units.sh` | names for the unit ids, which `compare.py` needs |
| `pair.py` | the same comparison for one program, without a run of Slip |
| `walk.py`, `selftest.py`, `programs.py` | checks of the comparison itself |
| `cxx26-tree.py`, `trees/` | C++26 trees: reflected types as template arguments. Plans the move, builds and runs both sides, compares each file at -O0 and -O2 |

    python3 tools/compare/walk.py g++-13
    python3 tools/compare/selftest.py <slip> <empty dir> g++-13 clang++-19
    python3 tools/compare/cxx26-tree.py --slip <slip> --new-gcc $GCC16/usr/local --new-cxx $GCC16/g++-16 --compare tools/compare --work <empty dir>

## 3. Header sweep (`header-sweep/`)

`sweep.py <label> <slip> <row> <headers | all> [eng | lad | ord]`: for each standard header, one program with the header and one struct to move.
Says for which headers the move is published, and for the others which findings remain. Rows, for example: `22-13-23` (libstdc++ 13,
C++23), `22-16-26` (libstdc++ 16.1, C++26); the first number is the front end's Clang compatibility level.

    J=8 python3 tools/header-sweep/sweep.py first <slip> 22-13-23 memory,string,vector eng
