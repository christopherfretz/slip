09 §15.1 MF4, §6.2 R2, R3, R5 (c1) (review 2 `r2a_qualifier_first`): the first
identifier of a kept qualified name (`Y` in `Y::X`) is looked up unqualified
and must be tested against `capture(F)`.
Pre-image: global `Y::X == 1`, dependency `acme::Y::X == 2`; moved `legacy::g()`
returns `Y::X` (`== 1`).
Post-image: `Y` is in `capture(a.cpp)` (c1), so R2 fails and R3 writes `::Y::X`.
Wrong edit (shape's naive `POST`): keeping `Y::X` finds `acme::Y::X == 2` and
fails `static_assert(g() == 1)`.
