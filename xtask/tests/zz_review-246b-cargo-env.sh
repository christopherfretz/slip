#!/bin/sh
# Re-check b of WP-246 FR1 (91857a5fc). Runs `cargo xtask ci --step clang-lint`
# under several cargo-config / PATH variants and prints each verdict.
# Run from the checkout root after `source scripts/env.sh`; $1 = scratch dir.
#   A  [env] SLIP_CLANG = wrapper                       (round-1 F0; expect FAILED)
#   B  [env] SLIP_CLANG = <dir>/clang++-19 -> wrapper   (symlink named clang++-19; expect FAILED)
#   C  [env] PATH = <wrapdir>:$PATH, force              (expect FAILED)
#   D  [env] CCC_OVERRIDE_OPTIONS = "# +-E ..."          (softener; fixture broken)
#   E  [env] CPATH = <dir>                               (unrecorded include path)
#   F  shell PATH = <wrapdir>:$PATH (wrapper named clang++-19, real --version)
#   G  baseline with the broken fixture, no config        (expect FAILED)
set -u
B=${1:?scratch dir under /build}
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
run() { # tag, config text
  printf '%s' "$2" > "$B/cargo-home/config.toml"
  rm -f "$B/wrap.log"
  env -u SLIP_CLANG CARGO_HOME="$B/cargo-home" SLIP_TEST_ROOT="$B/t" cargo xtask ci --step clang-lint > "$B/$1.log" 2>&1
  echo "$1: exit $? | $(grep -E '^(ci:|host:|clang: |clang-lint: )' "$B/$1.log" | tr '\n' '|') | wrapper compiles: $( [ -f "$B/wrap.log" ] && wc -l < "$B/wrap.log" || echo 0)"
}
run A "[env]
SLIP_CLANG = \"$B/wrap/other-clang++\"
"
run B "[env]
SLIP_CLANG = \"$B/sym/clang++-19\"
"
run C "[env]
PATH = { value = \"$B/pathwrap:$PATH\", force = true }
"
cp "$FIX" "$B/a.cpp.orig"
printf '\nint zz_review_246b_broken = "not an int";\n' >> "$FIX"
run G ""
run D "[env]
CCC_OVERRIDE_OPTIONS = \"# +-E +-Wno-unused-command-line-argument\"
"
cp "$B/a.cpp.orig" "$FIX"
printf '#error zz_review_246b CPATH header reached\n' > "$B/inc/new"
# E: an include dir that shadows nothing standard but is searched; proves reach via -H? use a
# header name the fixtures do not include; reach shown by CCC-free -v is not possible here, so
# E only shows the host line does not record an [env] CPATH.
run E "[env]
CPATH = \"$B/inc\"
"
printf '' > "$B/cargo-home/config.toml"
rm -f "$B/wrap.log"
env -u SLIP_CLANG CARGO_HOME="$B/cargo-home" PATH="$B/pathwrap:$PATH" SLIP_TEST_ROOT="$B/t" cargo xtask ci --step clang-lint > "$B/F.log" 2>&1
echo "F: exit $? | $(grep -E '^(ci:|host:|clang: |clang-lint: )' "$B/F.log" | tr '\n' '|') | wrapper compiles: $( [ -f "$B/wrap.log" ] && wc -l < "$B/wrap.log" || echo 0)"
git -C "$ROOT" diff --stat -- "$FIX"
