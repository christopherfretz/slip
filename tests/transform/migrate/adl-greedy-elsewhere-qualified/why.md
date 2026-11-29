09 §6.2 R6a (iii), R4: when `opcapture(F)` holds the name because of a
greedy template in `acme`, but `home(E)` is `legacy` (not containing the greedy
template), R6a (iii) qualifies the call by R4 instead of refusing.
Pre-image: read-only `legacy::Dep`, `legacy::process(const Dep&) == 1`, and
`acme::process(T&) == 2`; moved `legacy::g()` calls `process(d)` (`== 1`).
Post-image: `process(d)` becomes `legacy::process(d)` (R4). Wrong edit: keeping
`process(d)` selects `acme::process(T&) == 2`, failing `static_assert`.
