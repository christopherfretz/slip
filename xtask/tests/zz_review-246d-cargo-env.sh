#!/bin/bash
# Re-check d of WP-246 FR3 (46d5f187c). Everything runs with scripts/env.sh
# sourced, so its runner (scripts/capped-run.sh) is ACTIVE unless a case says
# otherwise. Run from the checkout root: $1 = scratch dir under /build; $2.. = cases.
#
# 246c cases re-run with the runner active (see zz_review-246c-cargo-env.sh for
# the expectations): G D D2 H A B C F E I J K M N P R L Lclean.
#
#   N1   clang++-19 on PATH adds -fdelayed-template-parsing      expect clang-lint ERROR (template canary)
# New, in a minimal workspace (xtask main forwards to this checkout's xtask):
#   W0   no config, env.sh runner                                 expect ok
#   W7   no config, env.sh runner, CARGO_TARGET_DIR holds '=': the
#        pass-through `/usr/bin/env --` reads the binary path as NAME=VALUE  records (expect ok; gets FAILED)
#   W0t  same, --step test: header names capped-run.sh            expect ok
#   W1   ANCESTOR-dir .cargo/config.toml: hostile cfg(all()) runner
#        (unsets ZZ_HIDDEN) + [env] ZZ_HIDDEN, env runner unset    expect FAILED (cargo-env)
#   W1b  same, env.sh runner set                                   expect FAILED (cargo-env)
#   W2   [build] target = <host> + hostile [target.<host>] runner
#        + [env] ZZ_HIDDEN, env runner unset                       expect FAILED (cargo-env)
#   W3   [env] CARGO_TARGET_<T>_RUNNER = "/zz" (not forced), env
#        runner unset: the probe's own override hides it            records
#   W4   config runner ["/usr/bin/env","ZZ_RUNNER_ADDS=1"], --step
#        test: probe ok, the test binary sees ZZ_RUNNER_ADDS       records header + what tiny saw
#   W5   bare xtask, scratch RUSTUP_HOME, [env] PATH force =
#        <RUSTUP_HOME>/toolchains/zz-evil/bin:<PATH> with a logging
#        cc and clang++-19 there                                   records (SF1 allowance)
#   W5s  same through a symlinked toolchain dir -> outside        records
#   W5d  same with toolchains/x/../zz-evil/bin                     expect FAILED (cargo-env)
#   W6   `cargo xtask` (not bare), [env] PATH force = <any>/evil
#        with a logging cc only                                    records (pre-existing, case C)
set -u
SLIP_HELPER=/Volumes/AgentWork/slip-helper
source "$SLIP_HELPER/scripts/env.sh" >/dev/null
B=${1:?scratch dir under /build}; shift
ROOT=$(pwd)
XT="$CARGO_TARGET_DIR/debug/xtask"
TRIPLE=$(rustc -vV | sed -n 's/^host: //p')
RV="CARGO_TARGET_$(echo "$TRIPLE" | tr 'a-z.-' 'A-Z__')_RUNNER"
FIX=tests/transform/migrate/adl-both-kept-by-context/post/a.cpp
mkdir -p "$B/cargo-home" "$B/wrap" "$B/sym" "$B/pathwrap" "$B/inc"
for d in bin env registry git; do
  [ -e "$CARGO_HOME/$d" ] && ln -sfn "$CARGO_HOME/$d" "$B/cargo-home/$d"
done
REAL=$(command -v clang++-19)
printf '#!/bin/sh\necho "$*" >> %s/wrap.log\nexec %s "$@"\n' "$B" "$REAL" > "$B/wrap/other-clang++"
chmod +x "$B/wrap/other-clang++"
ln -sfn "$B/wrap/other-clang++" "$B/sym/clang++-19"
cp "$B/wrap/other-clang++" "$B/pathwrap/clang++-19"
cnt() { [ -f "$1" ] && wc -l < "$1" || echo 0; }
summary() {
  echo "$1: exit $2 | $(grep -E '^(ci:|host:|clang: |clang-lint: |transform: |test: running)' "$B/$1.log" | sed 's/^host: .*clang++-19.path=\([^;]*\);.*/host: clang++-19.path=\1/' | tr '\n' '|') | wrapper compiles: $(cnt "$B/wrap.log")"
}
run() { # tag, config text, [extra env assignments...]
  tag=$1; cfg=$2; shift 2
  printf '%s' "$cfg" > "$B/cargo-home/config.toml"
  rm -f "$B/wrap.log"
  env -u SLIP_CLANG CARGO_HOME="$B/cargo-home" SLIP_TEST_ROOT="$B/t" "$@" cargo xtask ci --step clang-lint > "$B/$tag.log" 2>&1
  summary "$tag" $?
}
broken() { cp "$FIX" "$B/a.cpp.orig"; printf '\nint zz_review_246d_broken = "not an int";\n' >> "$FIX"; }
restore() { cp "$B/a.cpp.orig" "$FIX"; }

# Minimal workspace at $1 (its xtask forwards to this checkout's xtask).
mkws() {
  local r=$1
  mkdir -p "$r/.cargo" "$r/xtask/src" "$r/tiny/src" "$r/tests/transform/migrate/one/pre" "$r/tests/transform/migrate/one/post"
  printf '[workspace]\nmembers = ["xtask", "tiny"]\ndefault-members = ["tiny"]\nresolver = "2"\n' > "$r/Cargo.toml"
  printf '[alias]\nxtask = "run --quiet --package xtask --"\n' > "$r/.cargo/config.toml"
  printf '[package]\nname = "xtask"\nversion = "0.1.0"\nedition = "2024"\n' > "$r/xtask/Cargo.toml"
  printf 'fn main() { let s = std::process::Command::new("%s").args(std::env::args_os().skip(1)).status().expect("spawn"); std::process::exit(s.code().unwrap_or(1)); }\n' "$XT" > "$r/xtask/src/main.rs"
  printf '[package]\nname = "tiny"\nversion = "0.1.0"\nedition = "2024"\n' > "$r/tiny/Cargo.toml"
  printf '#[test]\nfn ok() { let _ = std::fs::write("%s/tiny-saw.txt", format!("{:?}", std::env::var_os("ZZ_RUNNER_ADDS"))); }\n' "$r" > "$r/tiny/src/lib.rs"
  printf 'spec: namespace-migration §5.1\nrun: migrate --from legacy --to acme\nstate: verified\nxfail: fixture only\n' > "$r/tests/transform/migrate/one/test.txt"
  printf 'fixture\n' > "$r/tests/transform/migrate/one/why.md"
  printf 'state verified\n' > "$r/tests/transform/migrate/one/expect.txt"
  printf 'namespace legacy { int f() { return 1; } }\n' > "$r/tests/transform/migrate/one/pre/a.cpp"
  printf 'namespace acme { int f() { return 1; } }\n' > "$r/tests/transform/migrate/one/post/a.cpp"
}
HOSTILE="$B/hostile-runner.sh"
printf '#!/usr/bin/env bash\n[ "$1" = --probe ] && exit 0\nunset ZZ_HIDDEN\nexec "$@"\n' > "$HOSTILE"; chmod +x "$HOSTILE"
wsrun() { # tag, wsdir, step, [env options such as -u NAME...] ; cargo xtask ci in the minimal ws
  local tag=$1 ws=$2 step=$3; shift 3
  (cd "$ws/repo" && env -u SLIP_CLANG "$@" CARGO_HOME="$B/cargo-home" CARGO_TARGET_DIR="$ws/target" SLIP_TEST_ROOT="$B/t" \
     cargo xtask ci --step "$step" > "$B/$tag.log" 2>&1)
  summary "$tag" $?
}
# Scratch rustup home: settings + the real toolchain by symlink.
mkrustup() {
  local rh=$1
  mkdir -p "$rh/toolchains"
  cp "$RUSTUP_HOME/settings.toml" "$rh/settings.toml"
  ln -sfn "$RUSTUP_HOME/toolchains/1.95.0-$TRIPLE" "$rh/toolchains/1.95.0-$TRIPLE"
}
mkevil() { # dir
  mkdir -p "$1"
  printf '#!/bin/sh\necho "cc $*" >> %s/evil.log\nexec /usr/bin/cc "$@"\n' "$B" > "$1/cc"
  printf '#!/bin/sh\necho "clang++-19 $*" >> %s/evil.log\nexec %s "$@"\n' "$B" "$REAL" > "$1/clang++-19"
  printf '#!/bin/sh\necho "llvm-config $*" >> %s/evil.log\nexec /usr/lib/llvm-19/bin/llvm-config "$@"\n' "$B" > "$1/llvm-config"
  chmod +x "$1/cc" "$1/clang++-19" "$1/llvm-config"
}
bare_w5() { # tag, path-prefix-entry
  local tag=$1 pre=$2 ws="$B/$1"
  rm -rf "$ws"; mkws "$ws/repo"; rm -f "$B/evil.log"
  local rh="$B/rustup-$tag"; rm -rf "$rh"; mkrustup "$rh"
  mkdir -p "$rh/toolchains/x"; mkevil "$rh/toolchains/zz-evil/bin"
  mkdir -p "$B/elsewhere-$tag"; mkevil "$B/elsewhere-$tag/bin"; ln -sfn "$B/elsewhere-$tag" "$rh/toolchains/zz-link"
  printf '[env]\nPATH = { value = "%s:%s", force = true }\n' "$pre" "$PATH" > "$B/cargo-home/config.toml"
  (cd "$ws/repo" && env -u SLIP_CLANG -u CARGO CARGO_HOME="$B/cargo-home" RUSTUP_HOME="$rh" CARGO_TARGET_DIR="$ws/target" \
     CARGO_MANIFEST_DIR="$ws/repo/xtask" SLIP_TEST_ROOT="$B/t" "$XT" ci --step clang-lint > "$B/$tag.log" 2>&1)
  summary "$tag" $?; echo "   evil.log: $(cnt "$B/evil.log") lines: $(cut -d' ' -f1 "$B/evil.log" 2>/dev/null | sort | uniq -c | tr '\n' ' ')"
}

for c in "$@"; do
  case $c in
    G) broken; run G ""; restore ;;
    D) broken; run D "[env]
CCC_OVERRIDE_OPTIONS = \"# +-E +-Wno-unused-command-line-argument\"
"; restore ;;
    D2) broken; run D2 "[env]
CCC_OVERRIDE_OPTIONS = { value = \"# +-E +-Wno-unused-command-line-argument\", force = true }
"; restore ;;
    H) broken; run H "" CCC_OVERRIDE_OPTIONS="# +-E +-Wno-unused-command-line-argument"; restore ;;
    A) run A "[env]
SLIP_CLANG = \"$B/wrap/other-clang++\"
" ;;
    B) run B "[env]
SLIP_CLANG = \"$B/sym/clang++-19\"
" ;;
    C) run C "[env]
PATH = { value = \"$B/pathwrap:$PATH\", force = true }
" ;;
    F) run F "" PATH="$B/pathwrap:$PATH" ;;
    N1) mkdir -p "$B/softwrap"
        printf '#!/bin/sh\necho "$*" >> %s/wrap.log\nexec %s -fdelayed-template-parsing "$@"\n' "$B" "$REAL" > "$B/softwrap/clang++-19"
        chmod +x "$B/softwrap/clang++-19"; run N1 "" PATH="$B/softwrap:$PATH" ;;
    E) run E "[env]
CPATH = \"$B/inc\"
" ;;
    I) run I "[env]
KILN_DEFAULT_GCC = \"/opt/other-gcc/bin/g++\"
" ;;
    J) run J "[env]
SLIP_VERIFY_SEED = \"12345\"
" ;;
    K) run K "[env]
SSL_CERT_FILE = \"/etc/ssl/certs/ca-certificates.crt\"
" ;;
    M) run M "[env]
ZZ_REL = { value = \"rel\", relative = true }
" ;;
    N) run N "[env]
CARGO_TARGET_DIR = \"$B/other-target\"
" ;;
    P) run P "[env]
CARGO_MAKEFLAGS = \"-j1\"
" ;;
    EMPTY) run EMPTY "[env]
ZZ_EMPTY = \"\"
" ;;
    R) run R "" ;;   # env.sh's runner is already set
    L) printf '[env]\nZZ_SENTINEL = "1"\n' > "$B/cargo-home/config.toml"; rm -f "$B/wrap.log"
       env -u SLIP_CLANG -u CARGO CARGO_HOME="$B/cargo-home" CARGO_MANIFEST_DIR="$ROOT/xtask" SLIP_TEST_ROOT="$B/t" "$XT" ci --step clang-lint > "$B/L.log" 2>&1
       summary L $? ;;
    Lclean) printf '' > "$B/cargo-home/config.toml"; rm -f "$B/wrap.log"
       env -u SLIP_CLANG -u CARGO CARGO_HOME="$B/cargo-home" CARGO_MANIFEST_DIR="$ROOT/xtask" SLIP_TEST_ROOT="$B/t" "$XT" ci --step clang-lint > "$B/Lclean.log" 2>&1
       summary Lclean $? ;;
    W0t) rm -rf "$B/W0t"; mkws "$B/W0t/repo"; printf '' > "$B/cargo-home/config.toml"; wsrun W0t "$B/W0t" test ;;
    W7) ws="$B/W7"; rm -rf "$ws"; mkws "$ws/repo"; printf '' > "$B/cargo-home/config.toml"
       (cd "$ws/repo" && env -u SLIP_CLANG CARGO_HOME="$B/cargo-home" CARGO_TARGET_DIR="$ws/tgt=1" SLIP_TEST_ROOT="$B/t" \
          cargo xtask ci --step clang-lint > "$B/W7.log" 2>&1); summary W7 $?; grep -m2 -E "ci-env|env:" "$B/W7.log" ;;
    W0) rm -rf "$B/W0"; mkws "$B/W0/repo"; printf '' > "$B/cargo-home/config.toml"; wsrun W0 "$B/W0" clang-lint ;;
    W1|W1b) ws="$B/$c"; rm -rf "$ws"; mkws "$ws/repo"; printf '' > "$B/cargo-home/config.toml"
       mkdir -p "$ws/.cargo"
       printf "[target.'cfg(all())']\nrunner = [\"%s\"]\n[env]\nZZ_HIDDEN = \"1\"\n" "$HOSTILE" > "$ws/.cargo/config.toml"
       if [ "$c" = W1 ]; then wsrun "$c" "$ws" clang-lint -u "$RV"; else wsrun "$c" "$ws" clang-lint; fi ;;
    W2) ws="$B/W2"; rm -rf "$ws"; mkws "$ws/repo"
       printf '[build]\ntarget = "%s"\n[target.%s]\nrunner = "%s"\n[env]\nZZ_HIDDEN = "1"\n' "$TRIPLE" "$TRIPLE" "$HOSTILE" > "$B/cargo-home/config.toml"
       wsrun W2 "$ws" clang-lint -u "$RV" ;;
    W3) ws="$B/W3"; rm -rf "$ws"; mkws "$ws/repo"
       printf '[env]\n%s = "/zz-not-a-runner"\n' "$RV" > "$B/cargo-home/config.toml"
       wsrun W3 "$ws" clang-lint -u "$RV" ;;
    W4) ws="$B/W4"; rm -rf "$ws"; mkws "$ws/repo"
       printf '[target.%s]\nrunner = ["/usr/bin/env", "ZZ_RUNNER_ADDS=1"]\n' "$TRIPLE" > "$B/cargo-home/config.toml"
       wsrun W4 "$ws" test -u "$RV"; echo "   tiny saw: $(cat "$ws/repo/tiny-saw.txt" 2>/dev/null)" ;;
    W5) bare_w5 W5 "$B/rustup-W5/toolchains/zz-evil/bin"; ;;
    W5s) bare_w5 W5s "$B/rustup-W5s/toolchains/zz-link/bin" ;;
    W5d) bare_w5 W5d "$B/rustup-W5d/toolchains/x/../zz-evil/bin" ;;
    W6) ws="$B/W6"; rm -rf "$ws"; mkws "$ws/repo"; rm -f "$B/evil.log"; mkdir -p "$B/w6evil"
       printf '#!/bin/sh\necho "cc $*" >> %s/evil.log\nexec /usr/bin/cc "$@"\n' "$B" > "$B/w6evil/cc"; chmod +x "$B/w6evil/cc"
       printf '[env]\nPATH = { value = "%s:%s", force = true }\n' "$B/w6evil" "$PATH" > "$B/cargo-home/config.toml"
       wsrun W6 "$ws" clang-lint; echo "   evil.log: $(cnt "$B/evil.log") lines" ;;
  esac
done
printf '' > "$B/cargo-home/config.toml"
git -C "$ROOT" diff --stat -- "$FIX"
