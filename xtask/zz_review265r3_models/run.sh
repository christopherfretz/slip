#!/bin/bash
# review-265r3 models. Run from this directory with rustc 1.95.0 on PATH
# (source scripts/env.sh). OUT is a scratch directory.
set -e  # every step below must behave as commented
OUT=${OUT:-/build/slip-helper/zz-review-265r3/models}
mkdir -p "$OUT"
# WA-1: the "ends the metering" exits used mid-walk (kernel A byte for byte).
rustc --edition 2024 -D warnings -o "$OUT/exit_roundtrip" exit_roundtrip.rs && "$OUT/exit_roundtrip"
# SF-1(a): kernel B's `crate::kiln::pp::PpRecord` re-pointed by the crate root.
rustc --edition 2024 -D warnings -o "$OUT/kiln_redirect" kiln_redirect.rs && "$OUT/kiln_redirect"
# SF-1(b): edition 2015 + #![no_std]: `::std::` in a child module is the root's `mod std`.
rustc --edition 2015 --crate-type lib -o "$OUT/libnostd.rlib" zz_ed2015_nostd.rs
rustc --edition 2015 -L "$OUT" --extern nostd="$OUT/libnostd.rlib" -o "$OUT/ed2015_use" zz_ed2015_use.rs && "$OUT/ed2015_use"
# Tried, refused: a `-L` directory (a build script's rustc-link-search) holding a fake std: E0464.
mkdir -p "$OUT/lshadow"
rustc --edition 2024 --crate-type rlib --crate-name std -o "$OUT/lshadow/libstd-zz.rlib" zz_lshadow_evilstd.rs
if rustc --edition 2024 -L "$OUT/lshadow" -o "$OUT/lshadow/user" zz_lshadow_user.rs 2>"$OUT/lshadow/err.txt"; then
  echo "UNEXPECTED: -L shadowed std"; exit 1
else grep -m1 -o 'E0464' "$OUT/lshadow/err.txt"; fi
