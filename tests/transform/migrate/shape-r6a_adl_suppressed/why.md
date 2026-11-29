09 §15.1 MF6, §6.2 R6a (ii), R4 (review 2 `r6a_adl_suppressed`): a non-function
declaration (`acme::f`, a customisation-point object) on the moving context's
new chain turns off ADL, so R6a (ii) fails and R4 qualifies the call.
Pre-image: read-only `legacy::Dep`, `legacy::f(Dep) == 1`, and object `acme::f`
returning `2`; moved `legacy::g()` calls `f(d)` (`== 1`).
Post-image: `Dep` becomes `legacy::Dep` and `f(d)` becomes `legacy::f(d)` (R4).
Wrong edit (shape's naive `POST`): keeping `f(d)` invokes `acme::f(d) == 2` and
fails `static_assert(g() == 1)`.
