# Source this in every shell: . tools/env.sh
# Two variables say where things go; set them before, or take the defaults.
#   SLIP_WORK         a large disk for toolchain, target directories, worktrees, results (default: $TM_BUILD_DIR, else /build)
#   SLIP_CORPUS_DIR   the corpora (default: $SLIP_WORK/corpus)
export SLIP_WORK="${SLIP_WORK:-${TM_BUILD_DIR:-/build}}"
export SLIP_CORPUS_DIR="${SLIP_CORPUS_DIR:-$SLIP_WORK/corpus}"
export SLIP_TOOLS="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
export RUSTUP_HOME="$SLIP_WORK/rustup" CARGO_HOME="$SLIP_WORK/cargo"
case ":$PATH:" in *":$CARGO_HOME/bin:"*) ;; *) export PATH="$CARGO_HOME/bin:$PATH";; esac
export KILN_LLVM_DIR="${KILN_LLVM_DIR:-/usr/lib/llvm-19}" GCC16="${GCC16:-$SLIP_WORK/gcc16}"
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0 CARGO_TERM_COLOR=never
export RUSTFLAGS="-C link-arg=-fuse-ld=lld -C link-arg=-B$KILN_LLVM_DIR/bin"
# How many cargos compile at once, how many test runs at once, and the threads of each. The shared job tokens bound jobs, not memory: the
# front end's largest crate takes about 3 GB, and each cargo runs one job without a token. 12/4/6 suits 200 GB and 64 cores.
export SLIP_HEAVY_SLOTS="${SLIP_HEAVY_SLOTS:-4}" SLIP_TEST_SLOTS="${SLIP_TEST_SLOTS:-2}" RUST_TEST_THREADS="${RUST_TEST_THREADS:-4}"
# A make job server that the host shares among builds, if there is one. Never pass -j to cargo, never write to the FIFO.
if [ -n "${TM_JOBSERVER_FIFO:-}" ] && [ -p "$TM_JOBSERVER_FIFO" ]; then
  export SLIP_JOBSERVER_FIFO="$TM_JOBSERVER_FIFO"
  SLIP_JOBS="$(python3 -c 'import json; print(json.load(open("/run/tm-jobs/status.json"))["tokens"])')" && export SLIP_JOBS
  export MAKEFLAGS="-j$SLIP_JOBS --jobserver-auth=fifo:$TM_JOBSERVER_FIFO"
  unset CARGO_BUILD_JOBS
fi
mkdir -p "$SLIP_WORK/locks" "$SLIP_WORK/results"
