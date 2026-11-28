09 §5.3 `conditional_split`: when the two insertion points of a wrap lie in
different conditional groups (the declaration of `s()` begins outside `#if FLAG`
and its closing brace is inside `#if FLAG`), wrapping would unbalance braces in
the other branch.
Pre-image: `m1`, `s()` (pinned by S3, closing `}` inside `#if FLAG`/`#else`),
and `m2` in `namespace legacy`.
Expected refusal: `refuse(conditional_split)` at `a.cpp:4:1` pinning the movers
of the block (`legacy::m1()`, `legacy::m2()`).
