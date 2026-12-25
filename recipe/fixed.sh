#!/usr/bin/env bash
# The large inputs every Slip agent of a machine shares, read-only:
#   /build/fixed/slip/rust             the pinned Rust toolchain
#   /build/fixed/slip/corpus-<hash>    LLVM 19.1.7, sources and compile database
#   /build/fixed/slip/corpus-current   names the corpus copy to use
#   /build/fixed/slip/corpus-facts     what the corpus was configured with
# Runs once per machine or build volume as the agent's user, after image.sh.
# In a container that user is root, so nothing here may depend on permission
# bits holding: the read-only bits set below guard a reader who is not root
# against accidents, no more. Public downloads only; writes only below
# /build/fixed/slip (and /tmp, /dev).
#
# The layer belongs to the user who made it. A run as another user stops and
# names the owner, so that no file inside ends up owned by someone the owner
# cannot overwrite. Everything is made readable for every user (umask 022).
#
# Safe to run again at any time: each step leaves a marker named after the hash
# of its own text and inputs, so only changed steps run. A changed corpus copy
# gets a new directory, so agents at work keep theirs; old ones are left.
set -euo pipefail

SLIP_URL=https://github.com/christopherfretz/slip.git
# The project lead moves this with Slip's main when bench/corpora.toml or
# `xtask corpus` changes; any other landing leaves the corpus as it is.
SLIP_COMMIT=e477b3f871d6b0bff0a8317cd194fa5231d401a4
RUST_VERSION=1.95.0
RUSTUP_VERSION=1.29.3

FIXED=/build/fixed/slip
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
umask 022
if [ -e "$FIXED" ] && [ "$(stat -c %u "$FIXED")" != "$(id -u)" ]; then
  echo "fixed.sh: $FIXED belongs to uid $(stat -c %u "$FIXED"), you are uid $(id -u): run it as that user" >&2
  exit 1
fi
mkdir -p "$FIXED/done" "$FIXED/tmp" "$FIXED/home"
exec 9>"$FIXED/lock"
flock 9

export HOME="$FIXED/home" TMPDIR="$FIXED/tmp"
export RUSTUP_HOME="$FIXED/rust/rustup" CARGO_HOME="$FIXED/rust/cargo"
export PATH="$FIXED/rust/cargo/bin:$PATH"
export CARGO_TARGET_DIR=/build/fixed/slip/target-xtask
export CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0
export KILN_LLVM_DIR=/usr/lib/llvm-19
export TM_JOBS_CHANNEL="${TM_JOBS_CHANNEL:-fifo}"

# Some machines reach github.com only through a front that wants a credential
# even for public repositories; GH_TOKEN then holds it. HOME is moved above, so
# the user's own git settings are not read, and git gets the token here. git
# asks this helper only after a 401 answer: with open access, or without
# GH_TOKEN, nothing changes. The token itself is written nowhere.
export GIT_TERMINAL_PROMPT=0
if [ -n "${GH_TOKEN:-}" ]; then
  n="${GIT_CONFIG_COUNT:-0}"
  export "GIT_CONFIG_KEY_$n=credential.https://github.com.helper"
  export "GIT_CONFIG_VALUE_$n=!f() { [ \"\$1\" != get ] || printf 'username=x-access-token\\npassword=%s\\n' \"\$GH_TOKEN\"; }; f"
  export GIT_CONFIG_COUNT=$((n + 1))
fi

# Builds take their parallelism from the manager's job slots.
tm_build() {
  if [ -x /run/tm-jobs/tm-jobs ]; then
    /run/tm-jobs/tm-jobs run -- "$@" 9>&-
  else
    echo "fixed.sh: /run/tm-jobs/tm-jobs is absent: cargo uses a fixed 4 jobs, make runs one" >&2
    CARGO_BUILD_JOBS=4 MAKEFLAGS=-j4 "$@" 9>&-
  fi
}
hash_of() { sha256sum | cut -c1-12; }
# step NAME INPUTS: runs step_NAME unless this very text ran to the end before.
step() {
  local mark
  mark="$FIXED/done/$1-$({ declare -f "step_$1"; echo "$2"; } | hash_of)"
  if [ -e "$mark" ]; then
    echo "fixed.sh: $1: done before"
    return
  fi
  echo "fixed.sh: $1"
  "step_$1"
  touch "$mark"
}

step_rust() {
  local triple url
  triple="$(uname -m)-unknown-linux-gnu"
  url="https://static.rust-lang.org/rustup/archive/$RUSTUP_VERSION/$triple/rustup-init"
  mkdir -p "$FIXED/download"
  curl -fsSL --retry 3 -o "$FIXED/download/rustup-init" "$url"
  # The checksums of rustup-init 1.29.3, as the server gave them on 2026-12-24.
  # Another RUSTUP_VERSION needs its own two lines here.
  local want
  case "$RUSTUP_VERSION/$triple" in
    1.29.3/aarch64-unknown-linux-gnu) want=9f608c142e0e38a78957d0661ba1dfaf0b6fb37184cfaa4b9a0aa57af6184282 ;;
    1.29.3/x86_64-unknown-linux-gnu) want=b1c8cb14e30889e7e2999e6b69e62d9e9b9ffc0f4df8180564d306d9680e6c55 ;;
    *) echo "fixed.sh: no checksum written for rustup-init $RUSTUP_VERSION on $triple" >&2; return 1 ;;
  esac
  echo "$want  $FIXED/download/rustup-init" | sha256sum -c -
  chmod u+x "$FIXED/download/rustup-init"
  "$FIXED/download/rustup-init" -y --no-modify-path --profile minimal \
    --default-toolchain "$RUST_VERSION" --component rustfmt --component clippy
  cargo --version
}

step_checkout() {
  if [ ! -d "$FIXED/src/.git" ]; then
    git clone --no-checkout "$SLIP_URL" "$FIXED/src"
  fi
  git -C "$FIXED/src" fetch origin
  git -C "$FIXED/src" checkout --detach "$SLIP_COMMIT"
  git -C "$FIXED/src" submodule update --init kiln
}

# Downloads LLVM, configures it with clang 19 and builds only the targets that
# generate headers (53), which compiles LLVM's table generators.
step_seed() {
  (
    cd "$FIXED/src"
    export SLIP_CORPUS_DIR="$FIXED/seed"
    mkdir -p "$SLIP_CORPUS_DIR"
    tm_build cargo xtask corpus configure llvm
    tm_build cargo xtask corpus status llvm >"$FIXED/seed-status.txt"
  )
  cat "$FIXED/seed-status.txt"
  grep -q 'generated done' "$FIXED/seed-status.txt"
}

step_copy() {
  local copy="$FIXED/corpus-$COPY_HASH" db valgrind=present
  python3 -I "$HERE/corpus-local.py" "$FIXED/seed" "$copy"
  # A plain file where a run would make its work directory: runs then use the
  # agent's own target directory.
  [ -e "$copy/llvm/migrate" ] || touch "$copy/llvm/migrate"
  (
    cd "$FIXED/src"
    export SLIP_CORPUS_DIR="$copy"
    tm_build cargo xtask corpus status llvm >"$FIXED/copy-status.txt"
  )
  cat "$FIXED/copy-status.txt"
  grep -q 'generated done' "$FIXED/copy-status.txt"
  db="$copy/llvm/build/compile_commands.json"
  if grep -q 'undef HAVE_VALGRIND_VALGRIND_H' "$copy/llvm/build/include/llvm/Config/config.h"; then
    valgrind=absent
  fi
  {
    echo "architecture: $(uname -m)"
    echo "slip commit: $SLIP_COMMIT"
    echo "valgrind header: $valgrind"
    echo "database entries: $(python3 -I -c 'import json, sys; print(len(json.load(open(sys.argv[1]))))' "$db")"
    echo "clang: $(clang++-19 --version | head -n 1)"
    echo "libstdc++: $(dpkg-query -W -f '${Version}' libstdc++-14-dev)"
    cat "$FIXED/copy-status.txt"
  } >"$FIXED/corpus-facts.new"
  # Not src/: a run copies it with its modes (cp -a) and then patches the copy,
  # which fails for a user who is not root when the directories are read-only.
  # Root is not held by these bits; they stop a non-root reader's accident.
  chmod -R a-w "$copy/llvm/build"
  chmod a-w "$copy/llvm" "$copy/llvm/migrate" "$copy/llvm"/*.stamp
  mv "$FIXED/corpus-facts.new" "$FIXED/corpus-facts"
  echo "$copy" >"$FIXED/corpus-current.new"
  mv "$FIXED/corpus-current.new" "$FIXED/corpus-current"
}

# The driver's build output is of no use to the agents, who build their own.
step_clean() { rm -rf /build/fixed/slip/target-xtask; }

SEED_KEY="$SLIP_COMMIT $(declare -f step_seed)"
COPY_KEY="$SEED_KEY $(cat "$HERE/corpus-local.py")"
COPY_HASH="$({ declare -f step_copy; echo "$COPY_KEY"; } | hash_of)"
step rust "$RUST_VERSION $RUSTUP_VERSION"
step checkout "$SLIP_URL $SLIP_COMMIT"
step seed "$SEED_KEY"
step copy "$COPY_KEY"
step clean "$COPY_HASH"
cat "$FIXED/corpus-facts"
