#!/bin/sh
# Review 246 probe F0: a cargo config `[env]` SLIP_CLANG reaches the gate's
# clang oracle although `ci` removes SLIP_CLANG from cargo's environment
# (cargo re-applies `[env]` to `cargo xtask transform`, a `cargo run`).
# Run from the checkout root after `source scripts/env.sh`. At ff958fed0:
# `ci: ok`, the host: line names clang++-19, and every clang-lint compile
# (390) ran through the wrapper.
set -eu
B=${1:?scratch dir under /build}
mkdir -p "$B/cargo-home" "$B/wrap"
for d in bin env registry git; do
  [ -e "$CARGO_HOME/$d" ] && ln -sfn "$CARGO_HOME/$d" "$B/cargo-home/$d"
done
printf '#!/bin/sh\necho "$*" >> %s/wrap.log\nexec clang++-19 "$@"\n' "$B" > "$B/wrap/other-clang++"
chmod +x "$B/wrap/other-clang++"
printf '[env]\nSLIP_CLANG = "%s/wrap/other-clang++"\n' "$B" > "$B/cargo-home/config.toml"
rm -f "$B/wrap.log"
env -u SLIP_CLANG CARGO_HOME="$B/cargo-home" SLIP_TEST_ROOT="$B" cargo xtask ci --step clang-lint
echo "oracle compiles through the unchecked wrapper: $(wc -l < "$B/wrap.log")"
