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
# A make job server that the host shares among builds, if there is one. Never pass -j to cargo, never write to the FIFO.
SLIP_JOBS="$(nproc)"
if [ -n "${TM_JOBSERVER_FIFO:-}" ] && [ -p "$TM_JOBSERVER_FIFO" ]; then
  export SLIP_JOBSERVER_FIFO="$TM_JOBSERVER_FIFO"
  SLIP_JOBS="$(python3 -c 'import json; print(json.load(open("/run/tm-jobs/status.json"))["tokens"])')"
  export MAKEFLAGS="-j$SLIP_JOBS --jobserver-auth=fifo:$TM_JOBSERVER_FIFO"
  unset CARGO_BUILD_JOBS
fi
export SLIP_JOBS
# How many cargos compile at once, how many test runs at once, and the threads of each. No number of one machine stands here: they come from
# the job tokens (without a job server, the processors) and the memory, of the pool where there is one. Job tokens bound jobs, not memory: a
# compile slot is counted with 16 GB and 10 jobs, a test slot with 8 GB and 16 jobs. Set the variables beforehand to choose other numbers.
slip_mem() { # GB of the smallest limit that applies
  local f v m=$(($(awk '/^MemTotal/{print $2}' /proc/meminfo) / 1048576))
  for f in /run/tm-pool/memory.max /sys/fs/cgroup/memory.max; do
    v="$(cat "$f" 2>/dev/null)"; case "$v" in ''|max) ;; *) v=$((v / 1073741824)); [ "$v" -lt "$m" ] && m=$v;; esac
  done; echo "$m"
}
slip_slots() { local a=$(($(slip_mem) / $1)) b=$((SLIP_JOBS / $2)); [ "$a" -lt "$b" ] && b=$a; [ "$b" -lt 1 ] && b=1; echo "$b"; }
export SLIP_HEAVY_SLOTS="${SLIP_HEAVY_SLOTS:-$(slip_slots 16 10)}" SLIP_TEST_SLOTS="${SLIP_TEST_SLOTS:-$(slip_slots 8 16)}" RUST_TEST_THREADS="${RUST_TEST_THREADS:-4}"
mkdir -p "$SLIP_WORK/locks" "$SLIP_WORK/results"
