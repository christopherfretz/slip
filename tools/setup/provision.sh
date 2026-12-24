#!/usr/bin/env bash
# Debian 13, x86_64, as root. Installs what the tools and the gate need. Safe to run again.
set -euo pipefail
export DEBIAN_FRONTEND=noninteractive
. "$(dirname "${BASH_SOURCE[0]}")/../env.sh"
P=(ca-certificates curl git build-essential pkg-config patch coreutils python3 cmake ninja-build procps time ripgrep
   clang-19 llvm-19 lld-19 llvm-19-dev libc++-19-dev libc++abi-19-dev python3-clang-19 g++-13 libstdc++-13-dev g++-14)
missing=(); for p in "${P[@]}"; do dpkg -s "$p" >/dev/null 2>&1 || missing+=("$p"); done
[ ${#missing[@]} = 0 ] || { apt-get update -qq; apt-get install -y -qq --no-install-recommends "${missing[@]}" >/dev/null; }
[ -x "$CARGO_HOME/bin/rustup" ] || curl -sSf https://sh.rustup.rs | RUSTUP_INIT_SKIP_SUDO_CHECK=yes sh -s -- -y --no-modify-path --profile minimal --default-toolchain none
"$CARGO_HOME/bin/rustup" toolchain install 1.95.0 --profile minimal -c rustfmt -c clippy >/dev/null
echo "provisioned: $(clang++-19 --version | head -1); g++-13 $(g++-13 -dumpfullversion); $("$CARGO_HOME/bin/rustup" --version 2>/dev/null)"
