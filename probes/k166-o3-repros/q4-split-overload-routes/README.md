# q4: reference whose overloads project to different owners

Rule: `legacy` to `acme`. Policy: empty. `cl::expand(int)` is declared and
never defined, so it stays (declared only); `cl::expand(int, int)` is
defined in `a.cpp` and moves.

`main` calls `legacy::cl::expand(1, 2)` (a.cpp+105). Expected:
`acme::cl::expand(1, 2)` in some form. The selected overload moves; the
qualified set after the edit keeps it and loses only the overload that
stays.

Seen (`with_split_segments`): `kiln_qualifier_unstable`. Kiln:
`projected_ref_owner`. The reference's routes are complete and the
projected owners of two routes differ.

Slice shape: `bool cl::expandResponseFiles(...)` (a declared-only overload
stays beside moved ones), `void llvm::report_fatal_error(const char *...)`,
`friend void llvm::PrintStatistics();`.

Request: for a call, decide by the selected declaration's projected owner,
with the after-set check that `check_qualified_candidates` does (a subset
of the call's candidates that keeps the selection).
