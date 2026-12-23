# The runs that #425 still owes

At the head to be landed, in this order, one at a time:

    bash run.sh <tree> tp.dependency-stays clang <out>/tp-clang
    bash run.sh <tree> tp.dependency-stays gxx   <out>/tp-gxx
    bash run.sh <tree> support             gxx   <out>/support-gxx

A run leaves its two trees in `$CARGO_TARGET_DIR/corpus-targets/<target>`.
Remove them before the next run of the same target. Every run uses
`--judged-control --judge-rounds 40`. `support` has been published with these
options before, with clang 19: 7,688 of 7,698 moved, wrong 0.

Expected:

- exit 0 (`met=` may be false), wrong 0, a non-empty patch;
- no `frozen-changed`, `frozen-missing`, `witness-failed`, `tree-not-fresh` or
  "migration changed nothing";
- "owned files the units read": 2 for `tp.dependency-stays`, 31 for `support`;
- progress lines for owned files: 0 on the migrated side, 2 and 23 on the
  baseline side (the control: it shows that the search finds such lines);
- "the same names on both sides", for objects and for compiles. The baseline is
  the build without the key: the key changes nothing in its commands. For
  `tp.dependency-stays` it has 307 objects with clang;
- gxx: `CMAKE_CXX_COMPILER` is g++-14 on both sides.

A compile error in migrated code is a finding about the product. A `frozen-*` or
`witness-failed` line, or a generator that runs on the migrated side, is a
finding about the harness. Keep both trees in either case.
