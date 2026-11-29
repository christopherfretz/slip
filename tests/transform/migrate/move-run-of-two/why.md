09 §5.1 M3: a run is a maximal sequence of stayers with only white space and
comments between them in the file's bytes, wrapped once as a single run.
Pre-image: `m1()`, `s1()`, a comment, `s2()`, `m2()` in `namespace legacy`,
with `s1` and `s2` pinned by S3.
Post-image: one wrap encloses both `s1` and `s2` and the comment between them.
Wrong edit: wrapping only `s1` leaves `s2` in `acme` and breaks
`static_assert(legacy::s2() == 3)`.
