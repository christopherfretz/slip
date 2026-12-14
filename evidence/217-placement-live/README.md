# Placement after conditional macro definitions

## Inactive constant fallback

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

## Live visibility attribute arm

`visibility.cpp` is one C++17 translation unit with no extra flags. At
byte 235, before `int stay();`, strict, A6 alone and qualified A5+A6 all
return `ConditionalArmChangesScope`. The refusal names the taken
`#if !defined(ALT)` arm at byte 38. Its inactive sibling starts at
120 and the chain closes at 152. The two macro bodies contain a balanced
visibility attribute or an empty replacement. The file also tests the
externally open macro name and later undefines it.

Discovery accepts the cut with A5 dependencies `Unknown` and no A6
dependency. Removing the one use of the macro from the declaration
makes strict placement succeed. This isolates the same live-arm
refusal and discovery shape seen through `abi-breaking.h` when
placing cuts in CommandLine.h and ADL.h.

The two repros give the same typed results on Kiln
`365857a7cd616d40009da5dc01cec50e9495dd71`, which includes K-5.
On that pin, removing only `#undef HIDDEN_VISIBILITY` changes A5
discovery from unknown to `Known({"HIDDEN_VISIBILITY"})`. Running the
unchanged source with `-DALT` takes the empty-definition arm and
still reports unknown A5, no A6, and the same CACS chain and arm
indices. The arm index in the refusal can therefore name a
`NotTaken` row even though the chain has a taken sibling.

## Commands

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
"$CARGO_TARGET_DIR/repro" "$CARGO_TARGET_DIR/scratch" \
    evidence/217-placement-live/visibility.cpp
clang++ -fsyntax-only -std=c++17 evidence/217-placement-live/uint64-max.cpp
clang++ -fsyntax-only -std=c++17 evidence/217-placement-live/visibility.cpp
```

## Discovery route on Kiln integration

On Kiln `e22447b9114d909f107597aa32525be511b58c36`, strict placement
still refuses the live visibility repro. A6 alone returns a receipt
for the inactive `#else` at byte 120. The combined DiscoverAll+A6
request returns A5 `Unknown` and no A6 dependency for the same cut.
An external-macro allowlist excluding `HIDDEN_VISIBILITY` succeeds
with the A6 receipt when A6 is enabled. The combined discovery reply
leaves the caller with no arm to close before enabling A6.

The `discovery/` fixture uses two closed-world compile commands that
read the same header with the inactive alternative. Build Slip
integration freeze `19a0866cb14dcc2a2624258e9897f049315b2013` and run
the script with a fresh scratch directory and the same Kiln resource
directory as that checkout.

```sh
export KILN_RESOURCE_DIR=/path/to/slip-integration/kiln/resource
CXX=clang++-19 bash evidence/217-placement-live/discovery/run.sh \
    /path/to/slip-integration/target/debug/slip /tmp/wrap-discovery
```

The measured tool returns six unknown A5 dependencies, zero closed
A6 arms or cuts, and an empty patch after round 1 pins both movers
on `placement:conditional_arm_changes_scope`. A future producer or
consumer must supply the exact A6 receipt before Slip closes it
across observers. A configuration that takes the alternative must
still prevent the waiver.

In the `UINT64_MAX` repro, the same integration pin changes
neutrality to `Unknown(SkippedDefine)`. Discovery still reports the
named A5 dependency with no A6 receipt and the qualified query
still refuses the cut.

WP-5295 corrects this fixture on Kiln `68b7b8fa4b054194a8cf769c869fad3d87212af9`
with Slip `4abe7032d9002a2d3cb4409647db8d655a4b74f8`. The combined
request returns the `#else` receipt for bytes [120,125) with A5
dependencies `None`. The same two commands close 10 cuts and one
arm with zero unknown A5 dependencies. Both entities move in round
1. Its round ledger reports two A6 receipts, and Clang 19 accepts
both post-image commands. The UINT64_MAX query remains unchanged
from the previous integration pin.
