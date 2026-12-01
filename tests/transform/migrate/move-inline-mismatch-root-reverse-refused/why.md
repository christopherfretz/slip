09 §5.3 `inline_mismatch`, the root form in reverse (WP-193 fix round 2, WB1):
the destination is inline where the renamed root is not.
Pre-image: read-only `dep/acme.h` declares `inline namespace acme`; `a.cpp`
declares non-inline `namespace legacy` with `f()`.
Naive post-image: renaming the opening to `namespace acme` compiles with only a
warning (`-Winline-namespace-reopened-noninline`), but the reopening is part of
the inline namespace, so `f()` becomes reachable as `::f()`: a lookup change.
Expected refusal: `refuse(inline_mismatch)` at `a.cpp:2:1` pinning `legacy::f()`,
the block's movers; nothing is edited.
