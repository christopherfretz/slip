09 §5.2 as amended by WP-194 fix round 3 (ruling 3, MF-C1/SF-C1): a root where
no entity moves in any observer is kept whole, whatever conditional groups it
skips. A group no observer parses is in no observer's program: it holds nothing
to move.
Pre-image: `#ifdef NEVER ... #endif` precedes the sole visible stayer `s()`
(pinned by S3) inside `namespace legacy`.
Post-image: unchanged. Until fix round 3 the opening was renamed to
`namespace acme {` and `} namespace legacy {` inserted before `s()`, an edit
with nothing to move. Wrong edit: any rewrite of the file; renaming the opening
without wrapping `s()` would also break `static_assert(legacy::s() == 1)`.
