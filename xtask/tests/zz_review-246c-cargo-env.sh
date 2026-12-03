#!/bin/sh
# Re-check c of WP-246 FR2 (61afc7f0f). Runs `cargo xtask ci --step clang-lint`
# under cargo-config / PATH / export variants and prints each verdict.
# Run from the checkout root after `source scripts/env.sh`; $1 = scratch dir; $2.. = cases.
#   G  broken fixture, no config                          expect FAILED (clang-lint)
#   D  broken fixture, [env] CCC_OVERRIDE_OPTIONS "# +-E" expect FAILED (cargo-env)
#   D2 broken fixture, same with force = true             expect FAILED (cargo-env)
#   H  broken fixture, CCC_OVERRIDE_OPTIONS exported      expect FAILED (clang-lint)
#   A  [env] SLIP_CLANG = wrapper                         expect FAILED (cargo-env)
#   B  [env] SLIP_CLANG = <dir>/clang++-19 -> wrapper     expect FAILED (cargo-env)
#   C  [env] PATH = <wrapdir>:$PATH, force                expect ok, wrapper path on host line (R1)
#   F  shell PATH = <wrapdir>:$PATH                       expect ok, wrapper path on host line (R1)
#   E  [env] CPATH                                        expect FAILED (cargo-env)
#   I  [env] KILN_DEFAULT_GCC                             expect FAILED (cargo-env)
#   J  [env] SLIP_VERIFY_SEED                             expect FAILED (cargo-env)
#   K  [env] SSL_CERT_FILE                                expect ok (R3)
#   M  [env] ZZ_REL relative = true                       expect FAILED (cargo-env)
#   N  [env] CARGO_TARGET_DIR = elsewhere                 expect FAILED (cargo-env)
#   L  bare xtask binary, [env] ZZ_SENTINEL               expect FAILED (cargo-env)
#   P  [env] CARGO_MAKEFLAGS (exempt)                     records what happens
#   R  no config, the repo's own runner (scripts/capped-run.sh, a bash script) as
#      CARGO_TARGET_<triple>_RUNNER, as scripts/env.sh sets it   expect ok (FR2: FAILED (cargo-env) PWD, SHLVL)
# Cases other than R are meant to run with the runner unset (env -u CARGO_TARGET_<TRIPLE>_RUNNER).
set -u
B=${1:?scratch dir under /build}; shift
ROOT=$(pwd)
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
summary() {
  echo "$1: exit $2 | $(grep -E '^(ci:|host:|clang: |clang-lint: |transform: )' "$B/$1.log" | tr '\n' '|') | wrapper compiles: $( [ -f "$B/wrap.log" ] && wc -l < "$B/wrap.log" || echo 0)"
}
run() { # tag, config text, [extra env assignments...]
  tag=$1; cfg=$2; shift 2
  printf '%s' "$cfg" > "$B/cargo-home/config.toml"
  rm -f "$B/wrap.log"
  env -u SLIP_CLANG CARGO_HOME="$B/cargo-home" SLIP_TEST_ROOT="$B/t" "$@" cargo xtask ci --step clang-lint > "$B/$tag.log" 2>&1
  summary "$tag" $?
}
broken() { cp "$FIX" "$B/a.cpp.orig"; printf '\nint zz_review_246c_broken = "not an int";\n' >> "$FIX"; }
restore() { cp "$B/a.cpp.orig" "$FIX"; }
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
    R) RV="CARGO_TARGET_$(rustc -vV | sed -n 's/^host: //p' | tr 'a-z.-' 'A-Z__')_RUNNER"
       run R "" "$RV=$ROOT/../../../scripts/capped-run.sh" ;;
    L) printf '[env]\nZZ_SENTINEL = "1"\n' > "$B/cargo-home/config.toml"; rm -f "$B/wrap.log"
       env -u SLIP_CLANG CARGO_HOME="$B/cargo-home" SLIP_TEST_ROOT="$B/t" "$CARGO_TARGET_DIR/debug/xtask" ci --step clang-lint > "$B/L.log" 2>&1
       summary L $? ;;
  esac
done
printf '' > "$B/cargo-home/config.toml"
git -C "$ROOT" diff --stat -- "$FIX"
