# Placement after an inactive constant fallback

Kiln `8cf3da2062fc765c0d761362501575eb3d2e9461` on Linux with glibc.
`uint64-max.cpp` is one C++17 translation unit. At byte 164, immediately
before `int stay();`, strict placement, A6 alone, and A6 with the
qualified A5 names each return `ConditionalArmChangesScope`. Both chain
and arm point to `#if !defined(UINT64_MAX)` at byte 21. Kiln records that
arm as `NotTaken`. It contains only the fallback macro definition, and
the chain closes at byte 87.

Discovery accepts the cut with `Known({"UINT64_MAX"})` for A5 and no A6
dependency. The external macro neutrality query returns
`Unknown(MacroAlias)` for `UINT64_MAX` from glibc's `<stdint.h>`. Inspect
whether Kiln can prove neutrality for this numeric token-paste alias, or
certify that the inactive fallback arm is immaterial to this cut and
return the A6 arm receipt. The A5 allowlist excludes the name until
there is a proof.

From the probe checkout, initialize the `kiln` submodule and build
`slip_kiln` and `slip_model` in a fresh target directory. Link the runner
against the `kiln_driver`, `slip_kiln` and `slip_model` rlibs from that
same target. The runner requests skipped include resolution and the
preprocessor and declaration records. It runs each policy against the
same parsed command.

```sh
export KILN_RESOURCE_DIR="$PWD/kiln/resource"
export CARGO_TARGET_DIR="$PWD/target/repro-placement"
cargo build --locked -p slip_kiln -p slip_model
deps="$CARGO_TARGET_DIR/debug/deps"
rustc --edition=2024 -L "dependency=$deps" \
    --extern "kiln_driver=$(find "$deps" -maxdepth 1 -name 'libkiln_driver-*.rlib' -print -quit)" \
    --extern "slip_kiln=$(find "$deps" -maxdepth 1 -name 'libslip_kiln-*.rlib' -print -quit)" \
    --extern "slip_model=$(find "$deps" -maxdepth 1 -name 'libslip_model-*.rlib' -print -quit)" \
    evidence/217-placement-live/repro.rs -o "$CARGO_TARGET_DIR/repro"
mkdir -p "$CARGO_TARGET_DIR/scratch"
"$CARGO_TARGET_DIR/repro" "$CARGO_TARGET_DIR/scratch" \
    evidence/217-placement-live/uint64-max.cpp
clang++ -fsyntax-only -std=c++17 evidence/217-placement-live/uint64-max.cpp
```
