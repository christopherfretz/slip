#!/bin/bash
# review-265r2 rustc models. Run: xtask/zz_review265r2_models/run.sh <scratch dir>
# 1. store_bypass.rs: an outside `ListStore` impl scans the guarded elements of
#    kernel A's ChainList uncounted (expect: visits=0 scanned_uncounted=124750).
# 2. ext_main.rs with `--extern std=libevil.rlib`: `::std` redirected without any
#    `extern crate` item in the consumer (expect: "evil std used").
set -e
here=$(cd "$(dirname "$0")" && pwd); repo=$(cd "$here/../.." && pwd); d=$1; mkdir -p "$d"
cp "$repo/crates/slip_digest/src/metered.rs" "$d/kernel_digest.rs"
cp "$here/store_bypass.rs" "$here/ext_evil.rs" "$here/ext_main.rs" "$d/"
cd "$d"
rustc --edition 2024 -D warnings store_bypass.rs -o store_bypass && ./store_bypass
rustc --edition 2024 --crate-type rlib --crate-name evil ext_evil.rs -o libevil.rlib
rustc --edition 2024 --extern std=libevil.rlib ext_main.rs -o ext_main && ./ext_main
