#!/bin/bash
# Review 256 probes (not a permanent test). Usage:
#   zz_review-256-probes.sh <xtask-binary> <out-dir>
# Each probe makes a tiny `slip_cli` workspace whose real `slip` exits 2
# (passes a `state: usage` test) and leaves a marker; a planted `slip`
# logs and exits 99. Prints one line per probe.
set -u
XTASK=$1
OUT=$2
CARGO_BIN=${CARGO:-cargo}
mkdir -p "$OUT"

mkws() { # <dir>
  local d=$1
  mkdir -p "$d/repo/crates/slip_cli/src" "$d/repo/tests/transform/rename/one/pre" "$d/cargo-home"
  : > "$d/cargo-home/config.toml"
  printf '[workspace]\nmembers = ["crates/slip_cli"]\nresolver = "2"\n' > "$d/repo/Cargo.toml"
  printf '[package]\nname = "slip_cli"\nversion = "0.1.0"\nedition = "2024"\n\n[[bin]]\nname = "slip"\npath = "src/main.rs"\n' \
    > "$d/repo/crates/slip_cli/Cargo.toml"
  cat > "$d/repo/crates/slip_cli/src/main.rs" <<EOF
fn main() {
    if std::env::args().nth(1).as_deref() == Some("--probe") { return; }
    let _ = std::fs::write("$d/real.ran", "real");
    std::process::exit(2);
}
EOF
  printf 'spec: harness §6.2\nrun: rename --from a::f --to g\nstate: usage\nexit: 2\n' \
    > "$d/repo/tests/transform/rename/one/test.txt"
  echo 'namespace a { int f() { return 1; } }' > "$d/repo/tests/transform/rename/one/pre/a.cpp"
  : > "$d/repo/tests/transform/rename/one/expect.txt"
}

plant() { # <path> <log>
  mkdir -p "$(dirname "$1")"
  printf '#!/bin/sh\n[ "$1" = --probe ] && exit 0\necho "$*" >> %s\nexit 99\n' "$2" > "$1"
  chmod 755 "$1"
}

run_transform() { # <dir> [env...]
  local d=$1; shift
  (cd "$d/repo" && env -u CARGO_TARGET_DIR -u CARGO_BUILD_TARGET_DIR -u CARGO_BUILD_TARGET -u MAKEFLAGS \
     CARGO="$CARGO_BIN" CARGO_HOME="$d/cargo-home" CARGO_MANIFEST_DIR="$d/repo/xtask" SLIP_TEST_ROOT="$d" "$@" \
     "$XTASK" transform --no-clang) > "$d/out.txt" 2>&1
  echo $?
}

verdict() { # <name> <dir> <code>
  local d=$2
  local planted=no real=no
  [ -s "$d/planted.log" ] && planted=yes
  [ -f "$d/real.ran" ] && real=yes
  echo "$1: exit=$3 planted_ran=$planted real_ran=$real summary=$(grep -m1 'transform:' "$d/out.txt" | tr -d '\n')"
}

# P1: parent-directory config `[build] target-dir`, planted <root>/target/debug/slip.
d=$OUT/p1-parent-config; rm -rf "$d"; mkws "$d"
mkdir -p "$d/.cargo"; printf '[build]\ntarget-dir = "%s/other"\n' "$d" > "$d/.cargo/config.toml"
plant "$d/repo/target/debug/slip" "$d/planted.log"
verdict P1-parent-config "$d" "$(run_transform "$d")"

# P2: relative `[build] target-dir` in the parent config (relative to the config's parent dir).
d=$OUT/p2-parent-relative; rm -rf "$d"; mkws "$d"
mkdir -p "$d/.cargo"; printf '[build]\ntarget-dir = "rel-tgt"\n' > "$d/.cargo/config.toml"
plant "$d/repo/target/debug/slip" "$d/planted.log"
plant "$d/repo/rel-tgt/debug/slip" "$d/planted.log"
verdict P2-parent-relative "$d" "$(run_transform "$d")"

# P3: planted binary AT cargo's reported (uplifted) path after a fresh build:
# does cargo re-link the uplift on a fresh unit?
d=$OUT/p3-plant-at-uplift; rm -rf "$d"; mkws "$d"
(cd "$d/repo" && CARGO_HOME="$d/cargo-home" env -u CARGO_TARGET_DIR "$CARGO_BIN" build -q -p slip_cli) >/dev/null 2>&1
rm -f "$d/repo/target/debug/slip"; plant "$d/repo/target/debug/slip" "$d/planted.log"
touch -d '+1 hour' "$d/repo/target/debug/slip" 2>/dev/null
verdict P3-plant-at-uplift "$d" "$(run_transform "$d")"

# P4: uplift deleted after a build (cargo then reports `fresh`?).
d=$OUT/p4-uplift-deleted; rm -rf "$d"; mkws "$d"
(cd "$d/repo" && CARGO_HOME="$d/cargo-home" env -u CARGO_TARGET_DIR "$CARGO_BIN" build -q -p slip_cli) >/dev/null 2>&1
rm -f "$d/repo/target/debug/slip"
(cd "$d/repo" && CARGO_HOME="$d/cargo-home" env -u CARGO_TARGET_DIR "$CARGO_BIN" build -p slip_cli --message-format=json 2>/dev/null) \
  | grep -o '"executable":"[^"]*","fresh":[a-z]*' > "$d/msg.txt"
echo "P4-uplift-deleted: cargo says $(cat "$d/msg.txt"); exists=$([ -x "$d/repo/target/debug/slip" ] && echo yes || echo no)"

# P5: CARGO_TARGET_DIR relative, with a parent config target-dir too (env wins in cargo).
d=$OUT/p5-env-relative; rm -rf "$d"; mkws "$d"
mkdir -p "$d/.cargo"; printf '[build]\ntarget-dir = "%s/other"\n' "$d" > "$d/.cargo/config.toml"
plant "$d/other/debug/slip" "$d/planted.log"
plant "$d/repo/target/debug/slip" "$d/planted.log"
verdict P5-env-relative "$d" "$(run_transform "$d" CARGO_TARGET_DIR=reltgt)"

# P6: `[build] target = [host, host]` (a list): one artifact or two?
d=$OUT/p6-target-list; rm -rf "$d"; mkws "$d"
host=$(rustc -vV | sed -n 's/^host: //p')
printf '[build]\ntarget = ["%s", "%s"]\n' "$host" "$host" > "$d/cargo-home/config.toml"
plant "$d/repo/target/debug/slip" "$d/planted.log"
verdict P6-target-list "$d" "$(run_transform "$d")"

# P7: whitespace + `=` in the gate's target dir: the probe's runner falls back to `env --`.
echo "P7: see the ci probe (run separately)"
