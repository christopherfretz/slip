09 §15.1 MF4 & MF12, §2 Closure, §6.2 R2/R3/R5 (c1) (review 2 `inline_ns2`):
`capture(F)` walks inline namespaces of the destination (`acme::__1`).
Pre-image: global `S::v == 1`; read-only `acme::__1::S::v == 2`; moved `g()`
returns `S::v` (`== 1`).
Post-image: `S` is in `acme`'s closure so `S` is in `capture(a.cpp)`; R2 fails
on first identifier `S` and R3 writes `::S::v`. Wrong edit (shape's naive `POST`):
keeping `S::v` finds `acme::__1::S::v == 2` and fails `static_assert(g() == 1)`.
