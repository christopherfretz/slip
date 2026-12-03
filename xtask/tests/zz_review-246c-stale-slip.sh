#!/bin/sh
# Re-check c of WP-246 FR2: the `transform` step's `slip` is not the one cargo built.
# `xtask transform` runs `cargo build -p slip_cli`, then executes
# `$CARGO_TARGET_DIR/debug/slip` (else `<root>/target/debug/slip`), whatever
# directory cargo actually built into (`build.target-dir` in a cargo config,
# `CARGO_BUILD_TARGET_DIR`, `build.target`/`CARGO_BUILD_TARGET`).
# Run from the checkout root after `source scripts/env.sh` and a `cargo build -p slip_cli`;
# $1 = scratch dir, $2 = the target dir that holds the fresh build.
set -u
B=${1:?scratch dir}; T=${2:?target dir with a fresh slip}
ROOT=$(pwd)
mkdir -p "$B/cargo-home" "$ROOT/target/debug"
for d in bin env registry git; do
  [ -e "$CARGO_HOME/$d" ] && ln -sfn "$CARGO_HOME/$d" "$B/cargo-home/$d"
done
printf '[build]\ntarget-dir = "%s"\n' "$T" > "$B/cargo-home/config.toml"
# The "stale" slip: logs, then runs a copy of the real one (so the step stays green).
cp "$T/debug/slip" "$B/stale-slip-copy"
printf '#!/bin/sh\necho "$*" >> %s/stale.log\nexec %s/stale-slip-copy "$@"\n' "$B" "$B" > "$ROOT/target/debug/slip"
chmod +x "$ROOT/target/debug/slip"
rm -f "$B/stale.log"
env -u CARGO_TARGET_DIR -u SLIP_TARGET_AUTO CARGO_HOME="$B/cargo-home" SLIP_TEST_ROOT="$B/t" \
  cargo xtask ci --step transform > "$B/S.log" 2>&1
echo "S: exit $? | $(grep -E '^(ci:|host:|clang: |transform: |error)' "$B/S.log" | tr '\n' '|') | stale slip runs: $( [ -f "$B/stale.log" ] && wc -l < "$B/stale.log" || echo 0)"
