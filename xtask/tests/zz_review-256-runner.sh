#!/bin/bash
# Review 256 probes for the `test` step's runner (variant probe 3, R1/R2)
# and the entry probe's `env --` fallback (Q2). Not a permanent test.
#   zz_review-256-runner.sh <xtask-binary> <out-dir>
set -u
XTASK=$1
OUT=$2
CARGO_BIN=${CARGO:-cargo}
host=$(rustc -vV | sed -n 's/^host: //p')
RVAR=CARGO_TARGET_$(echo "$host" | tr 'a-z-' 'A-Z_')_RUNNER
mkdir -p "$OUT"

mkws() { # <repo> <xtask-to-wrap>
  local r=$1 x=$2
  mkdir -p "$r/.cargo" "$r/xtask/src" "$r/tiny/src"
  printf '[workspace]\nmembers = ["xtask", "tiny"]\ndefault-members = ["tiny"]\nresolver = "2"\n' > "$r/Cargo.toml"
  printf '[alias]\nxtask = "run --quiet --package xtask --"\n' > "$r/.cargo/config.toml"
  printf '[package]\nname = "xtask"\nversion = "0.1.0"\nedition = "2024"\n' > "$r/xtask/Cargo.toml"
  cat > "$r/xtask/src/main.rs" <<EOF
fn main() {
    let status = std::process::Command::new("$x").args(std::env::args_os().skip(1)).status().expect("spawn real xtask");
    std::process::exit(status.code().unwrap_or(1));
}
EOF
  printf '[package]\nname = "tiny"\nversion = "0.1.0"\nedition = "2024"\n' > "$r/tiny/Cargo.toml"
  printf '#[test]\nfn ok() { assert_eq!(1 + 1, 2); }\n' > "$r/tiny/src/lib.rs"
}

mkrunner() { # <path> <tag> <log>
  printf '#!/bin/sh\necho %s >> %s\nexec "$@"\n' "$2" "$3" > "$1"; chmod 755 "$1"
}

runci() { # <dir> <steps...>
  local d=$1; shift
  (cd "$d/repo" && env -u "$RVAR" -u CARGO_BUILD_TARGET -u CARGO_BUILD_TARGET_DIR -u MAKEFLAGS -u SLIP_CI_REQUIRE_NO_SKIPS \
    CARGO="$CARGO_BIN" CARGO_HOME="$d/home" CARGO_TARGET_DIR="${TGT:-$d/target}" SLIP_TEST_ROOT="$d" \
    "$CARGO_BIN" xtask ci "$@") > "$d/ci.txt" 2>&1
  echo $?
}
runcargo() { # <dir>
  local d=$1
  (cd "$d/repo" && env -u "$RVAR" -u CARGO_BUILD_TARGET -u MAKEFLAGS CARGO_HOME="$d/home" CARGO_TARGET_DIR="$d/target" \
    "$CARGO_BIN" test -q -p tiny) > "$d/cargo.txt" 2>&1
}

for case in R1 R2 R3; do
  d=$OUT/$case; rm -rf "$d"; mkdir -p "$d/home"
  mkws "$d/repo" "$XTASK"
  for t in A B W; do mkrunner "$d/run$t" "$t" "$d/log"; done
  case $case in
    R1) printf '[target.%s]\nrunner = "%s/runA"\n' "$host" "$d" > "$d/home/config.toml"
        printf "\n[target.'cfg(all())']\nrunner = \"%s/runB\"\n" "$d" >> "$d/repo/.cargo/config.toml" ;;
    R2) printf "[target.'cfg(target_pointer_width = \"64\")']\nrunner = \"%s/runW\"\n" "$d" > "$d/home/config.toml" ;;
    R3) # cargo: a parent-dir config's runner path relative to that config's parent.
        mkdir -p "$d/.cargo"; printf '[target.%s]\nrunner = "rel/runA"\n' "$host" > "$d/.cargo/config.toml"
        mkdir -p "$d/rel" "$d/repo/rel"; mkrunner "$d/rel/runA" A-parent "$d/log"; mkrunner "$d/repo/rel/runA" A-repo "$d/log" ;;
  esac
  : > "$d/log"; runcargo "$d"; c=$(tr '\n' ' ' < "$d/log")
  : > "$d/log"; code=$(runci "$d" --step test); g=$(tr '\n' ' ' < "$d/log")
  hdr=$(grep -m1 -o 'runner=[^ ]*' "$d/ci.txt")
  echo "$case: cargo-test runs [$c] | gate exit=$code runs [$g] header $hdr | $(grep -m1 '^ci: ' "$d/ci.txt")"
done

# Q2: the entry probe's fallback runner when the gate's executable path holds
# whitespace (and `=`): copy the real xtask there, wrap it.
for q in "ws" "ws-eq"; do
  d=$OUT/Q2-$q; rm -rf "$d"; mkdir -p "$d/home"; : > "$d/home/config.toml"
  if [ "$q" = ws ]; then xd="$d/x y"; TGT="$d/t u"; else xd="$d/x y=1"; TGT="$d/t u=1"; fi
  mkdir -p "$xd"; cp "$XTASK" "$xd/xtask"
  mkws "$d/repo" "$xd/xtask"
  code=$(TGT="$TGT" runci "$d" --step clang-lint)
  echo "Q2-$q: exit=$code $(grep -m1 -E '^ci: (ok|FAILED)' "$d/ci.txt") $(grep -m1 'cargo-env\|malformed\|failed (' "$d/ci.txt" | head -c 200)"
done
