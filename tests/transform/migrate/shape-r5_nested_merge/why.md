09 §15.1 MF5, §6.2 R4, R5 (c1) (review 2 `r5_nested_merge`): `capture(F)`
includes identifiers declared pre-image in every nested namespace a moved one
merges with (`acme::sub`), not only the destination root (`acme`).
Pre-image: global `log(double) == 1`; read-only `acme::sub::log(int) == 2`;
`legacy::sub::g()` calls `log(1.5)` (`== 1`).
Post-image: `log` is in `capture(a.cpp)` (c1), so R4 qualifies it to `::log(1.5)`.
Wrong edit (shape's naive `POST`): keeping `log(1.5)` binds to
`acme::sub::log(int) == 2` and fails `static_assert(g() == 1)`.
