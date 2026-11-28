09 §5.1 M4 (byte-defined) and §5.2: an all-stayer block with a skipped
conditional group at member level is treated as mixed (M3/M4), and the skipped
group is reported uncovered.
Pre-image: `#ifdef NEVER ... #endif` precedes the sole visible stayer `s()`
(pinned by S3) inside `namespace legacy`.
Post-image: because the skipped group lies between `{` and `s()`, `s()` is not
first after `{`, so the opening is renamed to `namespace acme {` and only the
leading half `} namespace legacy {` is inserted before `s()` (`s()` is last
before `}`). Wrong edit: leaving the opening untouched violates §5.2's mixed
rule for skipped groups; omitting `} namespace legacy {` breaks
`static_assert(legacy::s() == 1)`.
