# Reference figures of the slice

Two results compare only if **all** of these are equal: the command and its
flags, the closed or open world, the C++ standard, the clang compatibility level,
the standard library, the architecture, and whether the valgrind header was
installed when the corpus was configured. A count from any other run says nothing
about a pull request.

`slice.sh` runs the reference command:

```
cargo xtask corpus target run lib-support-slice --judged-control --judge-rounds 40 --keep --verify-timeout 3600
```

The harness adds the closed world for this target by itself. Without
`--judged-control --judge-rounds 40` the same command runs an older mode, which
moves fewer declarations and does not compare with these figures.

All figures: C++17, clang compatibility level 19, libstdc++ 14, closed world.

## x86_64

- Moved: **3,088 of 3,090**. Wrong: **0**.
- Units: 157, of which 17 verified, 129 verified by outcome, 11 unchanged.
- Patch: 359 files, 1,001 hunks.

| Valgrind header | Patch bytes | Patch sha256 starts with |
|---|---|---|
| absent (what `image.sh` gives) | 417,492 | `0344d91e390bb05b` |
| present | 417,536 | `9f5d0b5e285d9286` |

The header matters because LLVM's configure step then makes the other half of
an `#if` in `llvm/lib/Support/Valgrind.cpp` live. The line "valgrind header" in
`/build/fixed/slip/corpus-facts` says which row is yours.

Last confirmed byte-equal on 2026-12-24 at heads holding Slip main `1850d76c5`,
and at the head that moved the front-end pin to `3c6aabacd` (main `e477b3f87`
is the merge of the two). If your first slice on a later main differs although
your change cannot explain it, measure main once (below) and tell the
project lead: the reference may have moved with a landing.

## aarch64

- Moved: **3,087 of 3,089**. Wrong: **0**.
- Units: 157, of which 17 verified, 129 verified by outcome, 11 unchanged.
- Patch: 359 files, 999 hunks.

| Valgrind header | Patch bytes | Patch sha256 starts with |
|---|---|---|
| absent (what `image.sh` gives) | 416,337 | `ed06ea550ef554c9` |
| present | not measured | not measured |

The two declarations that stay are `llvm::DisableABIBreakingChecks` and
`llvm::VerifyDisableABIBreakingChecks` (rule `S1g:rebuilt_opening`).

Measured on 2026-12-24 at main `e477b3f87` (front end `3c6aabacd`), three runs
with the same patch, one of them through the build and link of the migrated
library (`build=ok link=ok met=true`). The closed world was on.

The whole LLVM compile database has 4,069 entries on aarch64 and 4,073 on
x86_64, so the figures of the two do not compare.

## Cost

Measured on aarch64 with 4 jobs, not on x86_64:

- CPU time: 36 minutes, and 11 more to build Slip the first time.
- Elapsed: 10 minutes, and 3 more for that first build.
- Memory: 1.1 GiB in the largest `slip` process, 2.5 GiB for all processes
  together. The first build of Slip needs more: 4.4 GiB in one `rustc`, 5.8 GiB
  together.
- Disk: 2.9 GiB for the first slice of a checkout, 0.7 GiB for each later one
  (the kept run directory).

## Measuring a missing reference

Do this only when your architecture has no reference above.

1. Check out `origin/main` in its own worktree, with its submodule. Note the
   commit.
2. Run `slice.sh` there, once.
3. Read `assumptions` in the kept run's `summary.json`. If the closed-world
   assumptions are off, the figure is not a reference; report that instead.
4. Send the project lead the result line, the patch's bytes and sha256, the
   commit, and `corpus-facts`. Reuse the result for later rounds while main is
   at that commit.

## Reading a difference

- `wrong` above 0 is always a finding of the highest grade.
- `slice.sh` exits 0 only if the migrated library also built and linked
  (`build=ok link=ok`). With `build=fail` read the log that the last lines name:
  the cause can be the machine and not the change.
- Fewer declarations moved than the reference is a finding, unless the package
  announces that loss and says why.
- The same counts with another checksum mean the output changed. The pull
  request must say so and say why. Compare the two `final.patch` files.
- If main moved past the reference's commit and the difference may come from
  there, say so in the verdict and name the figure for the project lead to check.
