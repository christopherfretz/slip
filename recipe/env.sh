# Source this in EVERY new shell before cargo, make or git work on Slip:
#   source <slot>/recipe/env.sh
# It is sourced, so it sets no shell options of its own (bash only). It needs
# the output of fixed.sh. It starts nothing and holds no job slot.
#
# Every build and test takes its parallelism from the manager's job slots
# (/run/tm-jobs/tm-jobs). Never pass -j to cargo, make, xtask or slip.
#
#   cargo ...                    wrapped: own target directory per checkout, job slots
#   tm_build CMD...              any other command that follows MAKEFLAGS
#   tm_slots [MiB-per-job]       prints K, a slot count for a tool that does not
#   tm_fixed K CMD...            runs CMD holding K slots; give the tool the same K
#   slip_test ARGS [-- ARGS]     cargo test: builds, then runs with K test threads
#   gate_step STEP...            cargo xtask ci --step STEP...
#   slip_probe_identity          reviewers: the anonymous commit identity

RECIPE_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
export RECIPE_DIR
export RECIPE_FIXED=/build/fixed/slip
export RECIPE_TM_JOBS=/run/tm-jobs/tm-jobs
# Used only where the manager's job slots are absent; every use says so.
export RECIPE_FALLBACK_JOBS=4

# Scratch space of this one agent slot, told apart by where its recipe lies.
# It lies on the build volume (`TM_BUILD_DIR`, else /build); set RECIPE_WORK to
# move it. Nothing in it needs to survive.
# A reviewer's slot has its own work directory, which the slot's end empties:
# everything a review makes stays inside it. An implementer has no slot.
if [ -z "${RECIPE_WORK:-}" ]; then
  if [ -n "${REVIEW_WORK:-}" ]; then
    RECIPE_WORK="$REVIEW_WORK/slip"
  else
    RECIPE_WORK="${TM_BUILD_DIR:-/build}/slip-work/$(printf %s "$RECIPE_DIR" | sha256sum | cut -c1-8)"
  fi
fi
export RECIPE_WORK
if ! mkdir -p "$RECIPE_WORK/cargo-home" "$RECIPE_WORK/test" "$RECIPE_WORK/locks"; then
  echo "recipe: cannot write the work directory $RECIPE_WORK: set RECIPE_WORK (or TM_BUILD_DIR) to a directory you own, then source this again" >&2
  unset RECIPE_WORK
  return 1
fi

# --- Toolchain and fixed inputs (shared, read-only) ------------------------
export RUSTUP_HOME="$RECIPE_FIXED/rust/rustup"
# A changed pin must fail loudly, not download into the shared directory.
export RUSTUP_AUTO_INSTALL=0
export CARGO_HOME="$RECIPE_WORK/cargo-home"
case ":$PATH:" in
  *":$RECIPE_FIXED/rust/cargo/bin:"*) ;;
  *) export PATH="$RECIPE_FIXED/rust/cargo/bin:$PATH" ;;
esac
if [ -r "$RECIPE_FIXED/corpus-current" ]; then
  SLIP_CORPUS_DIR="$(cat "$RECIPE_FIXED/corpus-current")"
  export SLIP_CORPUS_DIR
else
  echo "recipe: $RECIPE_FIXED is not complete: run fixed.sh first" >&2
fi
# Without this the front end picks the newest LLVM installed, and the corpus
# judge refuses any clang but 19.
export KILN_LLVM_DIR=/usr/lib/llvm-19

# --- Build settings (the hosted gate's) ------------------------------------
export CARGO_INCREMENTAL=0
export CARGO_PROFILE_DEV_DEBUG=0
export RUSTFLAGS="-C link-arg=-fuse-ld=lld -C link-arg=-B/usr/lib/llvm-19/bin"
export SLIP_TEST_ROOT="$RECIPE_WORK/test"
# One target directory for several checkouts leaves stale binaries behind, so
# an inherited one is dropped. Set RECIPE_TARGET_DIR to choose one by hand.
unset CARGO_TARGET_DIR CARGO_BUILD_JOBS
# A plain fifo is the job-slot channel that every Slip revision reads; those
# before main daaebf90b cannot use the pseudo-terminal channel.
# The project lead drops this line when no open branch is older than that.
export TM_JOBS_CHANNEL="${TM_JOBS_CHANNEL:-fifo}"

# --- Memory ----------------------------------------------------------------
# The container's memory limit in KiB; nothing when there is none ("max").
_recipe_mem_kb() {
  local m
  m="$(cat /sys/fs/cgroup/memory.max 2>/dev/null || echo max)"
  case "$m" in '' | *[!0-9]*) return 0 ;; esac
  echo $((m / 1024))
}
# What this container could use at most, in KiB: the smallest of its own limit,
# its pool's (a pool of containers can share one) and the machine's memory. It
# only bounds how many jobs run side by side.
_recipe_room_kb() {
  local f m best
  best="$(awk '/^MemTotal:/ { print $2 }' /proc/meminfo)"
  for f in /sys/fs/cgroup/memory.max /run/tm-pool/memory.max; do
    m="$(cat "$f" 2>/dev/null || true)"
    case "$m" in '' | *[!0-9]*) continue ;; esac
    [ $((m / 1024)) -ge "$best" ] || best=$((m / 1024))
  done
  echo "$best"
}
# The watchdog's cap per test binary. 4 GiB is the hosted gate's own cap, so a
# binary fails here exactly when it fails there. It is lower only where the
# container could not hold two such binaries.
SLIP_TEST_RSS_CAP_KB=4194304
_recipe_lim="$(_recipe_mem_kb)"
if [ -n "$_recipe_lim" ] && [ $((_recipe_lim / 2)) -lt "$SLIP_TEST_RSS_CAP_KB" ]; then
  SLIP_TEST_RSS_CAP_KB=$((_recipe_lim / 2))
  echo "recipe: this container has under 8 GiB: test cap $SLIP_TEST_RSS_CAP_KB KiB; a test killed at it proves nothing" >&2
fi
unset _recipe_lim
export SLIP_TEST_RSS_CAP_KB
_recipe_triple="$(uname -m)-unknown-linux-gnu"
_recipe_triple="${_recipe_triple^^}"
export "CARGO_TARGET_${_recipe_triple//-/_}_RUNNER=$RECIPE_DIR/capped-run.sh"
unset _recipe_triple
# One thread per test binary: one slot, one thread. slip_test raises it, and
# holds as many slots.
export RUST_TEST_THREADS=1

# --- Job slots -------------------------------------------------------------
# The pool's size; nothing when it cannot be read.
# Reads the top-level integer "tokens" of the manager's status file; if the
# file or the field is absent, the fixed fallback count is used and said.
_recipe_tokens() {
  python3 -I -c '
import json
try:
    n = json.load(open("/run/tm-jobs/status.json"))["tokens"]
    if type(n) is int and n > 0:
        print(n)
except Exception:
    pass'
}
_recipe_no_slots() {
  echo "recipe: $RECIPE_TM_JOBS is absent: using a fixed $RECIPE_FALLBACK_JOBS jobs" >&2
}
tm_slots() {
  local per="${1:-0}" n mem most
  n="$(_recipe_tokens)"
  [ -x "$RECIPE_TM_JOBS" ] && [ -n "$n" ] || n="$RECIPE_FALLBACK_JOBS"
  if [ "$per" -gt 0 ]; then
    mem="$(_recipe_room_kb)"
    # Three quarters of it: the rest is for the agent and the file cache.
    most=$((mem * 3 / 4 / 1024 / per))
    [ "$most" -ge "$n" ] || n="$most"
  fi
  [ "$n" -ge 1 ] || n=1
  echo "$n"
}
# _recipe_run K CMD...: K empty means "CMD follows MAKEFLAGS". A command that
# already runs under job slots is run directly, never wrapped twice.
_recipe_run() {
  local k="$1"
  shift
  if [ -n "${RECIPE_IN_JOBS:-}" ]; then
    command "$@"
  elif [ -x "$RECIPE_TM_JOBS" ]; then
    if [ -n "$k" ]; then
      RECIPE_IN_JOBS=1 "$RECIPE_TM_JOBS" run -n "$k" -- "$@"
    else
      RECIPE_IN_JOBS=1 "$RECIPE_TM_JOBS" run -- "$@"
    fi
  else
    _recipe_no_slots
    if [ -n "$k" ]; then
      # What the job-slot tool would set: the count really given.
      [ "$k" -le "$RECIPE_FALLBACK_JOBS" ] || k="$RECIPE_FALLBACK_JOBS"
      local -x TM_JOBS_SLOTS="$k"
    fi
    RECIPE_IN_JOBS=1 CARGO_BUILD_JOBS="$RECIPE_FALLBACK_JOBS" \
      MAKEFLAGS="-j$RECIPE_FALLBACK_JOBS" command "$@"
  fi
}
# tm_build [-n K] CMD...: the same form as the reviewer kit's function.
tm_build() {
  if [ "${1:-}" = -n ]; then
    shift
    tm_fixed "$@"
    return
  fi
  if [ "${1:-}" = cargo ]; then
    shift
    cargo "$@"
  else
    _recipe_run "" "$@"
  fi
}
tm_fixed() {
  local k="$1"
  shift
  if [ "${1:-}" = cargo ]; then
    shift
    RECIPE_K="$k" cargo "$@"
  else
    _recipe_run "$k" "$@"
  fi
}

# --- cargo -----------------------------------------------------------------
# The target directory of the checkout the current directory is in.
recipe_target_dir() {
  local top
  if [ -n "${RECIPE_TARGET_DIR:-}" ]; then
    echo "$RECIPE_TARGET_DIR"
    return
  fi
  top="$(git rev-parse --show-toplevel 2>/dev/null || pwd)"
  echo "$RECIPE_WORK/target-$(basename "$top")-$(printf %s "$top" | sha256sum | cut -c1-8)"
}
cargo() {
  case "${1:-}" in
    '' | fmt | metadata | locate-project | tree | version | help | -V | --version | --list)
      command cargo "$@"
      return
      ;;
  esac
  local target fd="" n lim i told="" rc=0
  target="$(recipe_target_dir)"
  # Only where the container has a memory limit: at most one cargo of this
  # slot per 6 GiB of it (links are the peaks). The wait comes BEFORE any job
  # slot is taken. The lock files are this slot's own.
  lim="$(_recipe_mem_kb)"
  if [ -n "$lim" ] && [ -z "${RECIPE_IN_JOBS:-}" ]; then
    n=$((lim / 1024 / 1024 / 6))
    [ "$n" -ge 1 ] || n=1
    while [ -z "$fd" ]; do
      i=1
      while [ "$i" -le "$n" ]; do
        exec {fd}>"$RECIPE_WORK/locks/cargo-$i"
        flock -n "$fd" && break
        exec {fd}>&-
        fd=""
        i=$((i + 1))
      done
      [ -n "$fd" ] && break
      [ -n "$told" ] || echo "recipe: waiting for another cargo of this slot (memory limit)" >&2
      told=1
      sleep 3
    done
  fi
  (
    # No child inherits the lock, so an orphan cannot keep it.
    [ -z "$fd" ] || exec {fd}>&-
    export CARGO_TARGET_DIR="$target"
    _recipe_run "${RECIPE_K:-}" cargo "$@"
  ) || rc=$?
  [ -z "$fd" ] || exec {fd}>&-
  return "$rc"
}

# --- Tests -----------------------------------------------------------------
slip_test() {
  local k most
  local -a pre=()
  while [ "$#" -gt 0 ] && [ "$1" != -- ]; do
    pre+=("$1")
    shift
  done
  # The build follows the job slots. The run does not (libtest ignores
  # MAKEFLAGS), so it holds K slots for K threads: 512 MiB a thread under the cap.
  cargo test --no-run "${pre[@]}" || return
  k="$(tm_slots 512)"
  most=$((SLIP_TEST_RSS_CAP_KB / 524288))
  [ "$most" -ge 1 ] || most=1
  [ "$k" -le "$most" ] || k="$most"
  # TM_JOBS_SLOTS is what the command really got (K, or the pool if smaller).
  tm_fixed "$k" env RECIPE_K_ASKED="$k" bash -c \
    'export RUST_TEST_THREADS="${TM_JOBS_SLOTS:-$RECIPE_K_ASKED}"; cargo test "$@"' _ "${pre[@]}" "$@"
}
# The gate runs test binaries side by side and takes one slot for each; with
# RUST_TEST_THREADS=1 a slot is one thread.
gate_step() {
  local s
  local -a args=()
  for s in "$@"; do args+=(--step "$s"); done
  [ "${#args[@]}" -gt 0 ] || { echo "usage: gate_step STEP..." >&2; return 2; }
  SLIP_CI_JOBS="$(tm_slots 2048)" cargo xtask ci "${args[@]}"
}

# --- Reviewers' probe commits ----------------------------------------------
# All four variables: they override `git -c user.*` and git's configuration.
slip_probe_identity() {
  export GIT_AUTHOR_NAME=review-probe GIT_COMMITTER_NAME=review-probe
  export GIT_AUTHOR_EMAIL=review-probe@users.noreply.github.com
  export GIT_COMMITTER_EMAIL=review-probe@users.noreply.github.com
}

export -f cargo tm_build tm_fixed tm_slots slip_test gate_step recipe_target_dir
export -f _recipe_run _recipe_mem_kb _recipe_room_kb _recipe_tokens _recipe_no_slots
