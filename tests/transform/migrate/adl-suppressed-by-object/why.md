09 §6.2 R6a (ii), R4 (M4-R2 companion to review 2 `shape-r6a_adl_suppressed`):
a non-function declaration (`acme::tag`, a function object) on the moving
context's new chain turns off ADL, so R6a (ii) fails and R4 qualifies the call.
Pre-image: read-only `legacy::Dep`, `legacy::tag(Dep) == 1`, and object
`acme::tag` returning `2`; moved `legacy::g()` calls `tag(d)` (`== 1`).
Post-image: `tag(d)` becomes `legacy::tag(d)`. Wrong edit: keeping `tag(d)`
invokes `acme::tag(d) == 2`, failing `static_assert(acme::g() == 1)`.
