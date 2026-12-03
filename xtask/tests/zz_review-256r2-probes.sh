#!/bin/bash
# Review 256 r1/r2 probes (not a permanent test). Usage:
#   zz_review-256r1-probes.sh <scratch-dir> <xtask-binary> [case...]
# Each case makes a small workspace with an `xtask` wrapper that execs the
# real xtask (as `write_fr3_real_cargo_workspace` does), runs `cargo test`
# (cargo's verdict) and `cargo xtask ci --step test` (the gate's), and prints
# one line per case. Runner variables are removed for both.
set -u
B=$1; XT=$2; shift 2
CARGO_BIN=${CARGO:-cargo}
host=$(rustc -vV | sed -n 's/^host: //p')
RVAR=CARGO_TARGET_$(echo "$host" | tr 'a-z.-' 'A-Z__')_RUNNER
mkdir -p "$B"

w() { mkdir -p "$(dirname "$1")"; printf '%s\n' "$2" > "$1"; }

mkws() { # <repo> <member...>
  local r=$1; shift
  local members='"xtask"'; for m in "$@"; do members="$members, \"$m\""; done
  w "$r/Cargo.toml" "[workspace]
members = [$members]
resolver = \"2\""
  w "$r/.cargo/config.toml" '[alias]
xtask = "run --quiet --package xtask --"'
  w "$r/xtask/Cargo.toml" '[package]
name = "xtask"
version = "0.1.0"
edition = "2024"'
  w "$r/xtask/src/main.rs" "fn main() { let s = std::process::Command::new(\"$XT\").args(std::env::args_os().skip(1)).status().expect(\"spawn\"); std::process::exit(s.code().unwrap_or(1)); }"
}

run_both() { # <case> <dir> [extra env...]
  local c=$1 d=$2; shift 2
  (cd "$d/repo" && env -u "$RVAR" -u CARGO_BUILD_TARGET -u CARGO_BUILD_TARGET_DIR -u MAKEFLAGS "$@" \
     CARGO_HOME="$d/home" CARGO_TARGET_DIR="$d/target" "$CARGO_BIN" test -q --workspace) > "$d/cargo.txt" 2>&1; local cs=$?
  (cd "$d/repo" && env -u "$RVAR" -u CARGO_BUILD_TARGET -u CARGO_BUILD_TARGET_DIR -u MAKEFLAGS \
     -u SLIP_CI_REQUIRE_NO_SKIPS -u SLIP_CLANG "$@" CARGO="$CARGO_BIN" CARGO_HOME="$d/home" \
     CARGO_TARGET_DIR="$d/target" SLIP_TEST_ROOT="$d" "$CARGO_BIN" xtask ci --step test) > "$d/ci.txt" 2>&1; local gs=$?
  echo "$c: cargo test exit $cs | gate exit $gs $(grep -E '^ci: (ok|FAILED)' "$d/ci.txt" | head -1) | $(grep -m1 -E '^error|panicked|FAILED|a second' "$d/ci.txt" | head -c 220)"
}

for c in "${@:-S2 R7 D1 D2 D3 D3T L1}"; do for case in $c; do
  d=$B/$case; rm -rf "$d"; mkdir -p "$d/home"; : > "$d/home/config.toml"
  extra=()
  case $case in
  S1) # two bins named `tool` in two packages, each package's test runs its own
    mkws "$d/repo" p q
    for p in p q; do
      w "$d/repo/$p/Cargo.toml" "[package]
name = \"$p\"
version = \"0.1.0\"
edition = \"2024\"
[[bin]]
name = \"tool\"
path = \"src/main.rs\""
      w "$d/repo/$p/src/main.rs" "fn main() { print!(\"$p\"); }"
      w "$d/repo/$p/tests/it.rs" "#[test] fn t() { let o = std::process::Command::new(env!(\"CARGO_BIN_EXE_tool\")).output().unwrap(); assert_eq!(o.stdout, b\"$p\"); }"
    done ;;
  S2) # explicit --target (build.target = host): p has a bin and a build
      # script and is a build dependency of q, so p's lib and build script
      # are built for host and target; the bin once.
    mkws "$d/repo" p q
    w "$d/repo/p/Cargo.toml" '[package]
name = "p"
version = "0.1.0"
edition = "2024"
[[bin]]
name = "tool"
path = "src/main.rs"'
    w "$d/repo/p/build.rs" 'fn main() {}'
    w "$d/repo/p/src/lib.rs" 'pub fn f() -> u8 { 1 }'
    w "$d/repo/p/src/main.rs" 'fn main() { print!("p"); }'
    w "$d/repo/p/tests/it.rs" '#[test] fn t() { let o = std::process::Command::new(env!("CARGO_BIN_EXE_tool")).output().unwrap(); assert_eq!(o.stdout, b"p"); }'
    w "$d/repo/q/Cargo.toml" '[package]
name = "q"
version = "0.1.0"
edition = "2024"
build = "build.rs"
[dependencies]
p = { path = "../p" }
[build-dependencies]
p = { path = "../p" }'
    w "$d/repo/q/build.rs" 'fn main() { let _ = p::f(); }'
    w "$d/repo/q/src/lib.rs" 'pub fn g() -> u8 { p::f() }'
    extra=(CARGO_BUILD_TARGET="$host") ;;
  S3) # resolver 2, p's bin with a feature; q build-depends on p with the
      # feature and dev-depends on it with another.
    mkws "$d/repo" p q
    w "$d/repo/p/Cargo.toml" '[package]
name = "p"
version = "0.1.0"
edition = "2024"
[features]
extra = []
other = []
[[bin]]
name = "tool"
path = "src/main.rs"'
    w "$d/repo/p/src/lib.rs" 'pub fn f() -> bool { cfg!(feature = "extra") }'
    w "$d/repo/p/src/main.rs" 'fn main() { print!("{}", cfg!(feature = "extra")); }'
    w "$d/repo/p/tests/it.rs" '#[test] fn t() { let o = std::process::Command::new(env!("CARGO_BIN_EXE_tool")).output().unwrap(); assert_eq!(o.stdout, b"false"); }'
    w "$d/repo/q/Cargo.toml" '[package]
name = "q"
version = "0.1.0"
edition = "2024"
build = "build.rs"
[dependencies]
p = { path = "../p" }
[build-dependencies]
p = { path = "../p", features = ["extra"] }
[dev-dependencies]
p = { path = "../p", features = ["other"] }'
    w "$d/repo/q/build.rs" 'fn main() { let _ = p::f(); }'
    w "$d/repo/q/src/lib.rs" 'pub fn g() -> bool { p::f() }' ;;
  S4) # [[bin]] tool + [[test]] tool in one package
    mkws "$d/repo" p
    w "$d/repo/p/Cargo.toml" '[package]
name = "p"
version = "0.1.0"
edition = "2024"
[[bin]]
name = "tool"
path = "src/main.rs"
[[test]]
name = "tool"
path = "tests/tool.rs"'
    w "$d/repo/p/src/main.rs" 'fn main() { print!("p"); }'
    w "$d/repo/p/src/lib.rs" '' # a lib: the gate's `cargo test --doc` refuses a workspace without one
    w "$d/repo/p/tests/tool.rs" '#[test] fn t() { let o = std::process::Command::new(env!("CARGO_BIN_EXE_tool")).output().unwrap(); assert_eq!(o.stdout, b"p"); }' ;;
  R7) # residue (7): p's build script runs twice (q build-depends on p with
      # `extra`); p's tests check the runtime OUT_DIR and PFEAT against the
      # compile-time ones, which cargo gives them.
    mkws "$d/repo" p q
    w "$d/repo/p/Cargo.toml" '[package]
name = "p"
version = "0.1.0"
edition = "2024"
build = "build.rs"
[features]
extra = []'
    w "$d/repo/p/build.rs" 'fn main() { println!("cargo:rustc-env=PFEAT={}", std::env::var("CARGO_FEATURE_EXTRA").is_ok()); }'
    w "$d/repo/p/src/lib.rs" 'pub fn f() -> &'"'"'static str { env!("PFEAT") }
#[test] fn out_dir() { assert_eq!(std::env::var("OUT_DIR").unwrap(), env!("OUT_DIR")); }
#[test] fn pfeat() { assert_eq!(std::env::var("PFEAT").unwrap(), env!("PFEAT")); }'
    w "$d/repo/q/Cargo.toml" '[package]
name = "q"
version = "0.1.0"
edition = "2024"
build = "build.rs"
[dependencies]
p = { path = "../p" }
[build-dependencies]
p = { path = "../p", features = ["extra"] }'
    w "$d/repo/q/build.rs" 'fn main() { let _ = p::f(); }'
    w "$d/repo/q/src/lib.rs" 'pub fn g() -> &'"'"'static str { p::f() }' ;;
  VPA) # runtime CARGO_PKG_RUST_VERSION / README / LICENSE_FILE: cargo sets
       # them for a test; the gate builds the env itself.
    mkws "$d/repo" p
    w "$d/repo/p/Cargo.toml" '[package]
name = "p"
version = "0.1.0"
edition = "2024"
rust-version = "1.85"
readme = "README.md"
license-file = "LICENSE"'
    w "$d/repo/p/README.md" 'r'; w "$d/repo/p/LICENSE" 'l'
    w "$d/repo/p/src/lib.rs" '#[test] fn rv() { assert_eq!(std::env::var("CARGO_PKG_RUST_VERSION").ok().as_deref(), Some(env!("CARGO_PKG_RUST_VERSION"))); }
#[test] fn readme() { assert_eq!(std::env::var("CARGO_PKG_README").ok().as_deref(), Some(env!("CARGO_PKG_README"))); }
#[test] fn lf() { assert_eq!(std::env::var("CARGO_PKG_LICENSE_FILE").ok().as_deref(), Some(env!("CARGO_PKG_LICENSE_FILE"))); }' ;;
  VPB) # runtime CARGO_BIN_EXE_<name>: is it in an integration test's
       # environment under cargo? The gate puts it there.
    mkws "$d/repo" p
    w "$d/repo/p/Cargo.toml" '[package]
name = "p"
version = "0.1.0"
edition = "2024"
[[bin]]
name = "tool"
path = "src/main.rs"'
    w "$d/repo/p/src/main.rs" 'fn main() {}'
    w "$d/repo/p/src/lib.rs" ''
    w "$d/repo/p/tests/it.rs" '#[test] fn rt() { let rt = std::env::var("CARGO_BIN_EXE_tool").expect("runtime CARGO_BIN_EXE_tool"); assert_eq!(rt, env!("CARGO_BIN_EXE_tool")); }' ;;
  D1) # a TESTED member r with a build script: p dev-depends on r with
      # feature x, q depends on r without. Does r's script run twice?
    mkws "$d/repo" p q r
    w "$d/repo/r/Cargo.toml" '[package]
name = "r"
version = "0.1.0"
edition = "2024"
build = "build.rs"
[features]
x = []'
    w "$d/repo/r/build.rs" 'fn main() { println!("cargo:rustc-env=RX={}", std::env::var("CARGO_FEATURE_X").is_ok()); }'
    w "$d/repo/r/src/lib.rs" 'pub fn f() -> &'"'"'static str { env!("RX") }
#[test] fn own() { assert_eq!(std::env::var("RX").unwrap(), env!("RX")); assert_eq!(std::env::var("OUT_DIR").unwrap(), env!("OUT_DIR")); }'
    w "$d/repo/p/Cargo.toml" '[package]
name = "p"
version = "0.1.0"
edition = "2024"
[dev-dependencies]
r = { path = "../r", features = ["x"] }'
    w "$d/repo/p/src/lib.rs" '#[test] fn t() { let _ = r::f(); }'
    w "$d/repo/q/Cargo.toml" '[package]
name = "q"
version = "0.1.0"
edition = "2024"
[dependencies]
r = { path = "../r" }'
    w "$d/repo/q/src/lib.rs" 'pub fn g() -> &'"'"'static str { r::f() }' ;;
  D2) # an UNTESTED dependency r (outside the workspace) whose script runs
      # twice: p dev-depends on r with x and build-depends on r without.
    mkws "$d/repo" p
    mkdir -p "$d/ext"
    w "$d/ext/r/Cargo.toml" '[package]
name = "r"
version = "0.1.0"
edition = "2024"
build = "build.rs"
[features]
x = []'
    w "$d/ext/r/build.rs" 'fn main() { println!("cargo:rustc-env=RX={}", std::env::var("CARGO_FEATURE_X").is_ok()); }'
    w "$d/ext/r/src/lib.rs" 'pub fn f() -> &'"'"'static str { env!("RX") }'
    w "$d/repo/p/Cargo.toml" "[package]
name = \"p\"
version = \"0.1.0\"
edition = \"2024\"
build = \"build.rs\"
[dev-dependencies]
r = { path = \"$d/ext/r\", features = [\"x\"] }
[build-dependencies]
r = { path = \"$d/ext/r\" }"
    w "$d/repo/p/build.rs" 'fn main() { let _ = r::f(); }'
    w "$d/repo/p/src/lib.rs" '#[test] fn t() { assert_eq!(r::f(), "true"); }' ;;
  D3|D3T) # a proc-macro member m with a build script and tests; p uses it.
          # D3T: with an explicit build target of the host.
    mkws "$d/repo" m p
    w "$d/repo/m/Cargo.toml" '[package]
name = "m"
version = "0.1.0"
edition = "2024"
build = "build.rs"
[lib]
proc-macro = true'
    w "$d/repo/m/build.rs" 'fn main() { println!("cargo:rustc-env=MV=1"); }'
    w "$d/repo/m/src/lib.rs" 'use proc_macro::TokenStream;
#[proc_macro] pub fn one(_: TokenStream) -> TokenStream { env!("MV").parse().unwrap() }
#[test] fn own() { assert_eq!(std::env::var("MV").unwrap(), env!("MV")); assert_eq!(std::env::var("OUT_DIR").unwrap(), env!("OUT_DIR")); }'
    w "$d/repo/m/tests/it.rs" '#[test] fn it() { assert_eq!(std::env::var("OUT_DIR").unwrap(), env!("OUT_DIR")); }'
    w "$d/repo/p/Cargo.toml" '[package]
name = "p"
version = "0.1.0"
edition = "2024"
[dependencies]
m = { path = "../m" }'
    w "$d/repo/p/src/lib.rs" 'pub fn g() -> u8 { m::one!() }
#[test] fn t() { assert_eq!(g(), 1); }'
    [ "$case" = D3T ] && extra=(CARGO_BUILD_TARGET="$host") ;;
  L1) # linked_paths: p's build script builds libpl.so into OUT_DIR and
      # links it; the test calls it, so it needs OUT_DIR on the library path.
    mkws "$d/repo" p
    w "$d/repo/p/Cargo.toml" '[package]
name = "p"
version = "0.1.0"
edition = "2024"
build = "build.rs"'
    w "$d/repo/p/pl.c" 'int pl_answer(void) { return 42; }'
    w "$d/repo/p/build.rs" 'fn main() {
    let out = std::env::var("OUT_DIR").unwrap();
    let ok = std::process::Command::new("cc").args(["-shared", "-fPIC", "-o", &format!("{out}/libpl.so"), "pl.c"]).status().unwrap().success();
    assert!(ok);
    println!("cargo:rustc-link-search=native={out}");
    println!("cargo:rustc-link-lib=dylib=pl");
    println!("cargo:rerun-if-changed=pl.c");
}'
    w "$d/repo/p/src/lib.rs" 'unsafe extern "C" { fn pl_answer() -> i32; }
#[test] fn calls_the_dylib() { assert_eq!(unsafe { pl_answer() }, 42); }' ;;
  esac
  run_both "$case" "$d" "${extra[@]}"
done; done
# R7 six times on the same tree: the verdict must not flip.
if [ -d "$B/R7/repo" ] && [ -z "${NO_R7X6:-}" ]; then
  d=$B/R7
  for i in 1 2 3 4 5 6; do
    (cd "$d/repo" && env -u "$RVAR" -u CARGO_BUILD_TARGET -u MAKEFLAGS -u SLIP_CI_REQUIRE_NO_SKIPS CARGO="$CARGO_BIN" \
       CARGO_HOME="$d/home" CARGO_TARGET_DIR="$d/target" SLIP_TEST_ROOT="$d" "$CARGO_BIN" xtask ci --step test) > "$d/x$i.txt" 2>&1
    echo "R7 run $i: $(grep -E '^ci: (ok|FAILED)' "$d/x$i.txt") | $(grep -m1 '^error' "$d/x$i.txt" | head -c 160)"
  done
fi
