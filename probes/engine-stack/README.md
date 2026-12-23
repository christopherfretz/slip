# The judged engine with the units it needs for the SupportTests closure

A measurement branch. It is not for landing: each unit lands through its own pull request.

## What is merged

| Unit | Pull request | Head |
|---|---|---|
| WP-584, the judged engine (holds main 3d68afcb99) | #433 | `e0de3de0af8bc5094e1b666c248ab5b83eec92ab` |
| WP-610, keys across passes, one text judged once, the comparison of macro expansions | #449 | `74fc930bea558683ba35d249eaa3701f1836bee0` |
| WP-603, names only the image can judge | #441 | `6728cb50240fc80d69b002884997dcab2f446384` |
| WP-526, a renamed stringized argument in a template pattern | #434 | `a347a8450b36beb5183e08cf0f9181df7589cbd6` |
| WP-586, generated files that a target owns (harness only) | #425 | `93aee2cb2aa4f32a900587411bc2d48359946ad0` |

Front end pin: `93c1f65b6392b0d61a0a34985214c20b509a14d5`, main's.

## Conflicts resolved

Only WP-603 into WP-610 had conflicts. In each, both sides had added something, and both additions are kept.

- `sweep/control/proposals.rs`: WP-610's type `Step` and WP-603's function `directive`.
- `sweep/control/tests.rs` and `slip_reduce/src/ladder/tests.rs`: the new tests of both.
- `tests/migrate_run/wp571_split.rs`: the helpers of both take the flags through one new function, `values_with`.
- `tests/migrate_run/wp584_control.rs`: one expectation, WP-603's (`accepted`, `withdrawn`): the engine tries the original text of a directive last.

WP-610 judges one text once, so some of WP-603's programs take one judgment fewer than its tests at that head say. In the merged tree without the last two units, three of its tests fail on that count alone; stop, patch and verdict of the programs are checked separately. The test counts follow in a later commit. The product code does not change with it.

## The run

    cargo build --release -p slip_cli -p xtask
    cargo xtask corpus target run support --judged-control --judge-rounds 40 --keep --fresh-baseline --verify-timeout 3600

C++17, clang level 19, the row's own compiler `clang++-19`. The row `support` of `bench/targets.toml` is WP-586's: `rebuilt = ["build"]`, and `generated` names the 31 files under `build/` that the closure's units read. Those files are owned: Slip rewrites them like any other file, and the migrated build has the rewritten copies at their paths. Without that key Slip never edits them, and units such as `AArch64TargetParser.cpp` read names of the old root from them.
