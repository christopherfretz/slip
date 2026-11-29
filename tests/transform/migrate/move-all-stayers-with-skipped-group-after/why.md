09 §5.1 M4 (byte-defined) and §5.2: an all-stayer block with a skipped
conditional group at member level is treated as mixed (M3/M4), and the skipped
group is reported uncovered.
Pre-image: the sole visible stayer `s()` (pinned by S3) precedes
`#ifdef NEVER ... #endif` inside `namespace legacy`.
Post-image: `s()` is first after `{` (only whitespace between), so M4 keeps
`namespace legacy {`, while the skipped group lies between `s()` and `}` so
`s()` is not last and only the trailing half `} namespace acme {` is inserted
after `s()`. Wrong edit: renaming the opening without wrapping `s()` breaks
`static_assert(legacy::s() == 1)`.
