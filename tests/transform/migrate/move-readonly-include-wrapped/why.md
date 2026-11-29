09 §5.3: a read-only `#include` at member level of a block declares dependency
entities (S1) and is wrapped as a unit at tier 0 in the owned file, like a run
of one stayer.
Pre-image: `namespace legacy` has `m1`, `#include "dep/list.def"` (read-only),
and `m2`.
Post-image: `#include "dep/list.def"` is wrapped in `legacy` while `m1` and `m2`
move to `acme`. Wrong edit: leaving the `#include` in `acme` breaks
`static_assert(legacy::dep_a == 1)`.
