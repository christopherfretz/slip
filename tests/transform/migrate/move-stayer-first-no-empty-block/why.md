09 §5.1 M4: when a stayer run is the first thing after the root opening's brace,
the opening keeps its name `legacy` and only the trailing half `} namespace acme {`
is inserted (no empty `namespace acme { }` block is created).
Pre-image: `s()` (pinned by S3) then `m()` in `namespace legacy`.
Post-image: `namespace legacy {` stays unchanged; `} namespace acme {` is
inserted after `s()`. Wrong edit: renaming the opening without wrapping `s()`
breaks `static_assert(legacy::s() == 1)`.
