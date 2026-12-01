09 §5.3 `inline_mismatch`, the root form (WP-193 fix round 2, WB1): the root
opening itself is renamed, so the destination's inline-ness must match the
root's in every observer.
Pre-image: read-only `dep/acme.h` declares non-inline `namespace acme`; `a.cpp`
declares `inline namespace legacy` with `f()`.
Naive post-image: renaming the opening to `inline namespace acme` is ill-formed
("non-inline namespace cannot be reopened as inline").
Expected refusal: `refuse(inline_mismatch)` at `a.cpp:2:1` pinning `legacy::f()`,
the block's movers; nothing is edited.
