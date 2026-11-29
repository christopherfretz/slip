09 §15.1 MF9, §6.2 R3, R5 (c5), R10 (review 2 `r3_components`): when a scope
enclosing a place in `F` declares `acme` (`other::acme`), `acme` enters
`capture(F)` via (c5) and R10 prefixes the written root with `::`.
Pre-image: owned `legacy::X == 1`; read-only `other::acme::X == 2`; inside
`namespace other`, `g()` returns `legacy::X` (`== 1`).
Post-image: `legacy::X` is respelled `::acme::X` (R3 + R10). Wrong edit (shape's
naive `POST`): writing `acme::X` finds `other::acme::X == 2` and fails
`static_assert(g() == 1)`.
